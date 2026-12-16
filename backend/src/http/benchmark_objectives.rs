//! `/benchmark-objectives`: o objetivo "ganhar de um índice" (CDI, IPCA + x,
//! Ibovespa, IFIX, S&P 500 em reais). A lista traz o placar por janela, a
//! carteira-sombra, o retorno para empatar e a conta de empate; a folha
//! (`GET /benchmark-objectives/{id}`) soma a frequência histórica dos índices.
//! A conta está em [`crate::benchmark`] e [`crate::domain::benchmark`]; o
//! método, em `docs/estrategias.md` § "Ganhar de um índice".
//!
//! O efeito do aporte (`benchmark_effects` do `POST /plans`) também mora aqui:
//! um aporte não muda o placar (a cota não mexe com aporte), muda a fatia em
//! renda fixa e, com ela, a conta de empate.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{ApiJson, ApiPath, ApiQuery, AppState, CurrentUser};
use crate::benchmark::{
    self as service, BreakEvenReport, Context, Forward, HistoryRow, Report, WindowReport,
};
use crate::domain::asset_class::AssetClass;
use crate::domain::benchmark::to_percent;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::projection::rates::PathSource;
use crate::error::{ApiError, ApiResult};
use crate::history::IndexCode;
use crate::store::assistant_changes::NewChange;
use crate::store::{
    BenchmarkFields, BenchmarkObjective, BenchmarkRule, BenchmarkWindow, ObjectiveOwner, Store,
    BENCHMARK_INDEXES,
};

const PERCENT_DP: u32 = 4;
const HUNDRED: Decimal = Decimal::ONE_HUNDRED;

fn percent(fraction: Decimal) -> f64 {
    to_percent(fraction, PERCENT_DP).to_f64().unwrap_or(0.0)
}

fn money(value: Decimal) -> f64 {
    value.round_dp(2).to_f64().unwrap_or(0.0)
}

fn day(date: Date) -> String {
    date.to_string()
}

// ------------------------------------------------------------- pedidos --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateBenchmarkRequest {
    pub index_code: String,
    pub rule: String,
    pub value: Decimal,
    pub main_window: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateBenchmarkRequest {
    #[serde(default)]
    pub index_code: Option<String>,
    #[serde(default)]
    pub rule: Option<String>,
    #[serde(default)]
    pub value: Option<Decimal>,
    #[serde(default)]
    pub main_window: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkQuery {
    /// O que a renda fixa rende por premissa na conta de empate, em % ao ano.
    /// Ausente: 100% do CDI do Focus.
    #[serde(default)]
    pub fixed_income_rate: Option<Decimal>,
}

fn index_of(text: &str) -> ApiResult<IndexCode> {
    IndexCode::parse(text)
        .filter(|code| BENCHMARK_INDEXES.contains(code))
        .ok_or_else(|| ApiError::validation("index_code: use cdi, ipca, ibov, ifix ou sp500_brl."))
}

fn rule_of(text: &str) -> ApiResult<BenchmarkRule> {
    BenchmarkRule::parse(text)
        .ok_or_else(|| ApiError::validation("rule: use percent_of ou spread."))
}

fn window_of(text: &str) -> ApiResult<BenchmarkWindow> {
    BenchmarkWindow::parse(text).ok_or_else(|| {
        ApiError::validation("main_window: use 12m, 24m, 36m, 60m, since_start ou since_created.")
    })
}

/// O conjunto inteiro, conferido: `percent_of` só com o CDI; de 0 a 500% do
/// CDI; de −50 a 50 pontos ao ano no spread. Quatro casas.
fn checked(fields: BenchmarkFields) -> ApiResult<BenchmarkFields> {
    let value = fields.value.round_dp(4);
    match fields.rule {
        BenchmarkRule::PercentOf if fields.index != IndexCode::Cdi => Err(ApiError::validation(
            "So o CDI aceita a regra em porcentagem (percent_of); nos outros, use spread.",
        )),
        BenchmarkRule::PercentOf if value <= Decimal::ZERO || value > Decimal::from(500) => {
            Err(ApiError::validation("A porcentagem do CDI vai de 0 a 500."))
        }
        BenchmarkRule::Spread if value.abs() > Decimal::from(50) => {
            Err(ApiError::validation("Os pontos ao ano vao de -50 a 50."))
        }
        _ => Ok(BenchmarkFields { value, ..fields }),
    }
}

fn fixed_rate(query: &BenchmarkQuery) -> ApiResult<Option<Decimal>> {
    match query.fixed_income_rate {
        Some(rate) if rate < Decimal::ZERO || rate > HUNDRED => Err(ApiError::validation(
            "fixed_income_rate vai de 0 a 100 (% ao ano).",
        )),
        Some(rate) => Ok(Some(rate / HUNDRED)),
        None => Ok(None),
    }
}

// ------------------------------------------------------------ respostas --

#[derive(Debug, Serialize)]
pub struct IndexBoundsDto {
    code: &'static str,
    label: &'static str,
    /// A primeira e a última data guardadas (desde 2011 quando a fonte dá).
    since: Option<String>,
    until: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ForwardDto {
    /// O CDI e o IPCA dos próximos 12 meses pelo caminho do Focus.
    cdi_12m_percent: Option<f64>,
    ipca_12m_percent: f64,
    cdi_source: PathSource,
    ipca_source: PathSource,
    survey_date: Option<String>,
}

impl From<&Forward> for ForwardDto {
    fn from(f: &Forward) -> Self {
        Self {
            cdi_12m_percent: f.cdi_12m.map(percent),
            ipca_12m_percent: percent(f.ipca_12m),
            cdi_source: f.cdi_source,
            ipca_source: f.ipca_source,
            survey_date: f.survey_date.map(day),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ShadowDto {
    start_value: f64,
    value: f64,
    market_value: f64,
    /// Patrimônio − sombra; `null` com a sombra esgotada.
    difference: Option<f64>,
    exhausted_on: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WindowDto {
    window: &'static str,
    /// `scored`, `short` (a série começa depois), `no_index` (o índice não
    /// cobre a janela) ou `no_series`.
    state: &'static str,
    asked_from: Option<String>,
    from: Option<String>,
    to: Option<String>,
    days: i64,
    portfolio_return_percent: Option<f64>,
    index_return_percent: Option<f64>,
    index_as_of: Option<String>,
    /// A janela para no último dia com índice publicado (IPCA): carteira,
    /// índice e alvo na mesma data, antes de hoje.
    cut_to_index: bool,
    target_return_percent: Option<f64>,
    excess_percent: Option<f64>,
    /// Só em janela de mais de 365 dias.
    excess_annual_percent: Option<f64>,
    /// Só no CDI, com a carteira e o índice positivos (110 = 110% do CDI), com
    /// uma casa, como a tela Desempenho.
    percent_of_index: Option<f64>,
    /// `above`, `tie` ou `below`.
    verdict: Option<&'static str>,
    shadow: Option<ShadowDto>,
    /// O retorno que a carteira precisa nos próximos 12 meses para empatar
    /// (só CDI e IPCA, pelo caminho do Focus).
    catch_up_12m_percent: Option<f64>,
}

impl From<&WindowReport> for WindowDto {
    fn from(w: &WindowReport) -> Self {
        Self {
            window: w.window.as_str(),
            state: w.state.as_str(),
            asked_from: w.asked_from.map(day),
            from: w.from.map(day),
            to: w.to.map(day),
            days: w.days,
            portfolio_return_percent: w.portfolio.map(percent),
            index_return_percent: w.index.map(percent),
            index_as_of: w.index_as_of.map(day),
            cut_to_index: w.cut_to_index,
            target_return_percent: w.target.map(percent),
            excess_percent: w.excess.map(percent),
            excess_annual_percent: w.excess_annual.map(percent),
            percent_of_index: w
                .percent_of_index
                .map(|r| (r * HUNDRED).round_dp(1).to_f64().unwrap_or(0.0)),
            verdict: w.verdict.map(|v| v.as_str()),
            shadow: w.shadow.map(|s| ShadowDto {
                start_value: money(s.start_value),
                value: money(s.value),
                market_value: money(s.market_value),
                difference: s.difference.map(money),
                exhausted_on: s.exhausted_on.map(day),
            }),
            catch_up_12m_percent: w.catch_up.map(percent),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BreakEvenDto {
    target_12m_percent: Option<f64>,
    /// Só a classe Renda Fixa; Treasuries ficam no resto (`rest_needed_percent`).
    fixed_share_percent: f64,
    fixed_rate_percent: Option<f64>,
    /// `true` quando a taxa da renda fixa veio da consulta.
    fixed_rate_informed: bool,
    rest_needed_percent: Option<f64>,
    all_fixed: bool,
    /// `no_forward_path` (índice sem caminho) ou `no_forward_cdi`.
    reason: Option<&'static str>,
}

impl From<&BreakEvenReport> for BreakEvenDto {
    fn from(b: &BreakEvenReport) -> Self {
        Self {
            target_12m_percent: b.target_12m.map(percent),
            fixed_share_percent: percent(b.fixed_share),
            fixed_rate_percent: b.fixed_rate.map(percent),
            fixed_rate_informed: b.fixed_rate_informed,
            rest_needed_percent: b.rest_needed.map(percent),
            all_fixed: b.all_fixed,
            reason: b.gap.map(|g| g.as_str()),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AchievementDto {
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    /// O alvo conquistado (o de agora pode ser outro só até a próxima troca,
    /// que apaga a conquista): índice, regra, valor e janela daquele dia.
    index_code: &'static str,
    index_label: &'static str,
    rule: &'static str,
    value: f64,
    window: &'static str,
    from: String,
    to: String,
    portfolio_return_percent: f64,
    target_return_percent: f64,
    excess_percent: f64,
}

#[derive(Debug, Serialize)]
pub struct HistoryDto {
    other: &'static str,
    label: &'static str,
    months: u32,
    windows: usize,
    above: usize,
    min_percent: Option<f64>,
    median_percent: Option<f64>,
    max_percent: Option<f64>,
    first_end: Option<String>,
    last_end: Option<String>,
    /// Desde quando há dado dos dois lados (o mais tarde).
    since: Option<String>,
}

impl From<&HistoryRow> for HistoryDto {
    fn from(row: &HistoryRow) -> Self {
        let r = row.rolling;
        Self {
            other: row.other.as_str(),
            label: row.other.label(),
            months: row.months,
            windows: r.map_or(0, |r| r.windows),
            above: r.map_or(0, |r| r.above),
            min_percent: r.map(|r| percent(r.min)),
            median_percent: r.map(|r| percent(r.median)),
            max_percent: r.map(|r| percent(r.max)),
            first_end: r.map(|r| day(r.first_end)),
            last_end: r.map(|r| day(r.last_end)),
            since: row.since.map(day),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BenchmarkObjectiveDto {
    id: Uuid,
    index_code: &'static str,
    index_label: &'static str,
    rule: &'static str,
    value: f64,
    main_window: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    /// `active` ou `achieved` (a conquista fica; o placar continua mudando).
    status: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    achieved_at: Option<OffsetDateTime>,
    achievement: Option<AchievementDto>,
    series_start: Option<String>,
    windows: Vec<WindowDto>,
    break_even: BreakEvenDto,
    /// Só na folha (`GET /benchmark-objectives/{id}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    history: Option<Vec<HistoryDto>>,
}

fn objective_dto(
    objective: &BenchmarkObjective,
    report: &Report,
    history: Option<Vec<HistoryRow>>,
) -> BenchmarkObjectiveDto {
    let achievement = objective.achievement.map(|a| AchievementDto {
        at: a.at,
        index_code: a.goal.index.as_str(),
        index_label: a.goal.index.label(),
        rule: a.goal.rule.as_str(),
        value: a.goal.value.to_f64().unwrap_or(0.0),
        window: a.goal.main_window.as_str(),
        from: day(a.from),
        to: day(a.to),
        portfolio_return_percent: percent(a.portfolio_return),
        target_return_percent: percent(a.target_return),
        excess_percent: percent(crate::domain::benchmark::excess(
            a.portfolio_return,
            a.target_return,
        )),
    });
    BenchmarkObjectiveDto {
        id: objective.id,
        index_code: objective.index.as_str(),
        index_label: objective.index.label(),
        rule: objective.rule.as_str(),
        value: objective.value.to_f64().unwrap_or(0.0),
        main_window: objective.main_window.as_str(),
        created_at: objective.created_at,
        status: if achievement.is_some() {
            "achieved"
        } else {
            "active"
        },
        achieved_at: objective.achievement.map(|a| a.at),
        achievement,
        series_start: report.series_start.map(day),
        windows: report.windows.iter().map(WindowDto::from).collect(),
        break_even: BreakEvenDto::from(&report.break_even),
        history: history.map(|rows| rows.iter().map(HistoryDto::from).collect()),
    }
}

#[derive(Debug, Serialize)]
pub struct BenchmarkListDto {
    indexes: Vec<IndexBoundsDto>,
    forward: ForwardDto,
    fixed_share_percent: f64,
    objectives: Vec<BenchmarkObjectiveDto>,
}

fn bounds(ctx: &Context) -> Vec<IndexBoundsDto> {
    BENCHMARK_INDEXES
        .into_iter()
        .map(|code| {
            let range = ctx.bounds(code);
            IndexBoundsDto {
                code: code.as_str(),
                label: code.label(),
                since: range.map(|(first, _)| day(first)),
                until: range.map(|(_, last)| day(last)),
            }
        })
        .collect()
}

/// O placar do objetivo: a leitura do dia, que não grava conquista (só a
/// tarefa diária grava, em fim de mês fechado).
fn evaluate(
    ctx: &Context,
    objective: &BenchmarkObjective,
    fixed: Option<Decimal>,
    with_history: bool,
) -> BenchmarkObjectiveDto {
    let report = service::report(objective, ctx, fixed);
    let history = with_history.then(|| service::history(objective, ctx));
    objective_dto(objective, &report, history)
}

// -------------------------------------------------------------- handlers --

pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<BenchmarkQuery>,
) -> ApiResult<Json<BenchmarkListDto>> {
    let fixed = fixed_rate(&query)?;
    Ok(Json(listing(&state.store, user.id, &scope, fixed).await?))
}

/// A conta de `GET /benchmark-objectives`: a rota e o assistente
/// (`get_objectives`) chamam esta mesma função. `fixed`: a taxa da renda fixa
/// na conta de empate, em fração ao ano (`None`: 100% do CDI do Focus).
pub async fn listing(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    fixed: Option<Decimal>,
) -> ApiResult<BenchmarkListDto> {
    let now = OffsetDateTime::now_utc();
    let ctx = service::context(store, user, scope, now).await?;
    let objectives = store
        .benchmark_objectives(scope)
        .await?
        .iter()
        .map(|objective| evaluate(&ctx, objective, fixed, false))
        .collect();
    Ok(BenchmarkListDto {
        indexes: bounds(&ctx),
        forward: ForwardDto::from(&ctx.forward),
        fixed_share_percent: percent(ctx.fixed_share()),
        objectives,
    })
}

/// A folha de um objetivo: o placar e a frequência histórica dos índices.
pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<BenchmarkQuery>,
) -> ApiResult<Json<BenchmarkObjectiveDto>> {
    let fixed = fixed_rate(&query)?;
    let objective = state
        .store
        .benchmark_objectives(&scope)
        .await?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or_else(ApiError::not_found)?;
    let now = OffsetDateTime::now_utc();
    let ctx = service::context(&state.store, user.id, &scope, now).await?;
    Ok(Json(evaluate(&ctx, &objective, fixed, true)))
}

pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiJson(body): ApiJson<CreateBenchmarkRequest>,
) -> ApiResult<impl IntoResponse> {
    let objective = create_in(&state.store, user.id, &scope, &body, None).await?;
    let now = OffsetDateTime::now_utc();
    let ctx = service::context(&state.store, user.id, &scope, now).await?;
    let dto = evaluate(&ctx, &objective, None, false);
    Ok((StatusCode::CREATED, Json(dto)))
}

/// O alvo de um pedido de criação, conferido (o índice, a regra, a janela e
/// o valor que a regra aceita). A regra da tela e do assistente.
pub(crate) fn new_fields(body: &CreateBenchmarkRequest) -> ApiResult<BenchmarkFields> {
    checked(BenchmarkFields {
        index: index_of(&body.index_code)?,
        rule: rule_of(&body.rule)?,
        value: body.value,
        main_window: window_of(&body.main_window)?,
    })
}

/// Criar um objetivo de índice no alcance, a regra da tela e do assistente
/// (`change`: a ação do assistente, no histórico na mesma transação).
pub(crate) async fn create_in(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    body: &CreateBenchmarkRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<BenchmarkObjective> {
    let fields = new_fields(body)?;
    let owner = ObjectiveOwner {
        user,
        portfolio: scope.one(),
    };
    Ok(store
        .insert_benchmark_objective_with(owner, fields, change)
        .await?)
}

pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateBenchmarkRequest>,
) -> ApiResult<Json<BenchmarkObjectiveDto>> {
    let objective = update_in(&state.store, &scope, id, &body, None).await?;
    let now = OffsetDateTime::now_utc();
    let ctx = service::context(&state.store, user.id, &scope, now).await?;
    Ok(Json(evaluate(&ctx, &objective, None, false)))
}

/// O alvo depois de um `PATCH`, conferido: o que veio troca, o resto fica
/// como `stored`. A regra da tela e do assistente.
pub(crate) fn updated_fields(
    stored: &BenchmarkObjective,
    body: &UpdateBenchmarkRequest,
) -> ApiResult<BenchmarkFields> {
    checked(BenchmarkFields {
        index: body
            .index_code
            .as_deref()
            .map(index_of)
            .transpose()?
            .unwrap_or(stored.index),
        rule: body
            .rule
            .as_deref()
            .map(rule_of)
            .transpose()?
            .unwrap_or(stored.rule),
        value: body.value.unwrap_or(stored.value),
        main_window: body
            .main_window
            .as_deref()
            .map(window_of)
            .transpose()?
            .unwrap_or(stored.main_window),
    })
}

/// Mudar um objetivo de índice do alcance, a regra da tela e do assistente
/// (`change`: a ação do assistente, no histórico na mesma transação; nada
/// muda, nada se grava). Fora do alcance é 404.
pub(crate) async fn update_in(
    store: &Store,
    scope: &Scope,
    id: Uuid,
    body: &UpdateBenchmarkRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<BenchmarkObjective> {
    let stored = store
        .benchmark_objectives(scope)
        .await?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or_else(ApiError::not_found)?;
    let fields = updated_fields(&stored, body)?;
    store
        .update_benchmark_objective(scope, id, fields, change)
        .await?
        .ok_or_else(ApiError::not_found)
}

pub async fn delete(
    State(state): State<AppState>,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    delete_in(&state.store, &scope, id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Apagar um objetivo de índice do alcance, a regra da tela e do assistente
/// (`change`: a ação do assistente, no histórico na mesma transação). Fora
/// do alcance é 404.
pub(crate) async fn delete_in(
    store: &Store,
    scope: &Scope,
    id: Uuid,
    change: Option<&NewChange<'_>>,
) -> ApiResult<()> {
    if store.delete_benchmark_objective(scope, id, change).await? {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

// ------------------------------------------------------ benchmark_effects --

/// Um objetivo de índice antes e depois de um aporte: o placar não muda; a
/// fatia em renda fixa e a conta de empate, sim.
#[derive(Debug, Serialize)]
pub struct BenchmarkEffectDto {
    objective_id: Uuid,
    /// `portfolio` (o objetivo da carteira) ou `all` (o de "Todas").
    scope: &'static str,
    index_code: &'static str,
    index_label: &'static str,
    rule: &'static str,
    value: f64,
    break_even_before: BreakEvenDto,
    break_even_after: BreakEvenDto,
}

/// O que o aporte compra por classe.
#[derive(Debug, Clone, Copy)]
pub struct ClassPurchase {
    pub asset_class: AssetClass,
    pub value: Decimal,
}

/// Os objetivos de índice da carteira e os de "Todas", com a conta de empate
/// antes e depois das compras.
pub async fn benchmark_effects(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    purchases: &[ClassPurchase],
) -> ApiResult<Vec<BenchmarkEffectDto>> {
    let all = Scope::All {
        user,
        ids: store.active_portfolio_ids(user).await?,
    };
    let invested: Decimal = purchases.iter().map(|p| p.value).sum();
    let fixed_added: Decimal = purchases
        .iter()
        .filter(|p| p.asset_class == AssetClass::FixedIncome)
        .map(|p| p.value)
        .sum();
    let mut out = Vec::new();
    let mut forward: Option<Forward> = None;
    for (scope, label) in [(Scope::One(portfolio), "portfolio"), (all, "all")] {
        let objectives = store.benchmark_objectives(&scope).await?;
        if objectives.is_empty() {
            continue;
        }
        let now = OffsetDateTime::now_utc();
        let today = crate::performance::local_date(now);
        if forward.is_none() {
            let outlook = crate::projection::Outlook::load(store, today).await?;
            forward = Some(Forward::of(&outlook, today));
        }
        let Some(path) = forward.as_ref() else {
            continue;
        };
        let view = crate::service::portfolio(store, user, &scope).await?;
        let fixed = service::fixed_income_value(&view);
        let share = |part: Decimal, whole: Decimal| {
            if whole > Decimal::ZERO {
                (part / whole).clamp(Decimal::ZERO, Decimal::ONE)
            } else {
                Decimal::ZERO
            }
        };
        let before = share(fixed, view.total_value);
        let after = share(fixed + fixed_added, view.total_value + invested);
        for objective in &objectives {
            out.push(BenchmarkEffectDto {
                objective_id: objective.id,
                scope: label,
                index_code: objective.index.as_str(),
                index_label: objective.index.label(),
                rule: objective.rule.as_str(),
                value: objective.value.to_f64().unwrap_or(0.0),
                break_even_before: BreakEvenDto::from(&service::break_even_report(
                    objective, path, before, None,
                )),
                break_even_after: BreakEvenDto::from(&service::break_even_report(
                    objective, path, after, None,
                )),
            });
        }
    }
    Ok(out)
}
