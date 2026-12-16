//! Objetivos: rotas, DTOs e a conta das premissas. A simulação (três
//! cenários, em reais de hoje) está em `domain::projection::goal`; de onde vem
//! cada premissa padrão, em `docs/projecao.md`.
//!
//! O nome é `objectives`; `goals` são as metas por classe. A meta de renda
//! mensal é um objetivo como os outros aqui (uma por pessoa) e continua também
//! em `/income/goal`, que a tela Renda usa.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::{decimal, decimal_out, optional_decimal, patch_decimal, patch_value};
use super::objective_need::{need_of, NeedDto};
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::asset_class::AssetClass;
use crate::domain::income::{today_in_brazil, ObjectiveKind, ProgressBasis, YearMonth};
use crate::domain::objectives::{
    annualize, average_new_money, cdi_net_annual, deflate, is_reached, month_label, net_of_cdi_tax,
    new_money_months, percent_done, ContributionSource, Eta, ReturnSource,
    CONTRIBUTION_WINDOW_MONTHS, FALLBACK_REAL_RETURN,
};
use crate::domain::performance::{months_before, period_return, QuotaPoint};
use crate::domain::portfolio::Scope;
use crate::domain::projection::goal::{
    ceiling, chart_horizon, chart_step, curve, months_to, IncomeMode, Measure, Premises, Start,
    TargetBasis,
};
use crate::domain::projection::need::{missing, months_until, parse_month};
use crate::domain::projection::progress::{closed_received, received_reaches};
use crate::domain::projection::rates::first_day;
use crate::domain::projection::{fraction, to_decimal, to_f64, Scenario, DEFAULT_SPREAD_PERCENT};
use crate::domain::strategy::Basis;
use crate::error::{ApiError, ApiResult};
use crate::income::{IncomeService, PortfolioIncome};
use crate::objectives::{
    class_value, current_value, estimated_income, income_progress, needs_estimate, received_income,
};
use crate::projection::{
    net_yield_percent, portfolio_shape, scope_income, InflationSource, Outlook,
};
use crate::service::{self, PortfolioView};
use crate::store::assistant_changes::NewChange;
use crate::store::{
    ContributionFlows, IncomeEvent, NewObjective, Objective, ObjectiveChanges, ObjectiveOwner,
    ObjectivePremises, Store, StoreError,
};

/// Quantos itens o corpo de `/objectives/impact` aceita (o plano tem um por ativo).
const MAX_IMPACT_ITEMS: usize = 200;
/// Teto de valores em reais: o mesmo das outras rotas.
fn max_money() -> Decimal {
    Decimal::new(1_000_000_000_000_000, 0)
}

/// Os limites de cada premissa em % ao ano (iguais aos `check` da tabela).
struct Range {
    name: &'static str,
    min: i64,
    max: i64,
}

const REAL_RETURN: Range = Range {
    name: "A rentabilidade real",
    min: -50,
    max: 50,
};
const INFLATION: Range = Range {
    name: "A inflacao",
    min: -10,
    max: 50,
};
const INCOME_GROWTH: Range = Range {
    name: "O crescimento dos proventos",
    min: -50,
    max: 50,
};
const INCOME_YIELD: Range = Range {
    name: "O rendimento do dinheiro novo",
    min: 0,
    max: 50,
};
const SPREAD: Range = Range {
    name: "A amplitude dos cenarios",
    min: 0,
    max: 20,
};

// ---------------------------------------------------------------- entrada --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateObjectiveRequest {
    pub kind: ObjectiveKind,
    #[serde(default)]
    pub asset_class: Option<AssetClass>,
    #[serde(deserialize_with = "decimal")]
    pub target: Decimal,
    /// Só na meta de renda.
    #[serde(default)]
    pub income_mode: Option<IncomeMode>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub monthly_contribution: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub real_return: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub inflation: Option<Decimal>,
    #[serde(default)]
    pub reinvest_income: Option<bool>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub income_growth: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub income_yield: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub scenario_spread: Option<Decimal>,
    /// O prazo desejado, `AAAA-MM`, depois do mês de hoje.
    #[serde(default)]
    pub target_date: Option<String>,
}

/// O tipo e a classe não mudam: para trocar, apague e crie outro. `null` numa
/// premissa volta ao padrão.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateObjectiveRequest {
    #[serde(default, deserialize_with = "optional_decimal")]
    pub target: Option<Decimal>,
    #[serde(default, deserialize_with = "patch_value")]
    pub income_mode: Option<Option<IncomeMode>>,
    #[serde(default, deserialize_with = "patch_decimal")]
    pub monthly_contribution: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "patch_decimal")]
    pub real_return: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "patch_decimal")]
    pub inflation: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "patch_value")]
    pub reinvest_income: Option<Option<bool>>,
    #[serde(default, deserialize_with = "patch_decimal")]
    pub income_growth: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "patch_decimal")]
    pub income_yield: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "patch_decimal")]
    pub scenario_spread: Option<Option<Decimal>>,
    /// `AAAA-MM`; `null` tira o prazo.
    #[serde(default, deserialize_with = "patch_value")]
    pub target_date: Option<Option<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpactRequest {
    pub items: Vec<ImpactItem>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpactItem {
    pub asset_class: AssetClass,
    #[serde(deserialize_with = "decimal")]
    pub value: Decimal,
}

fn positive_money(name: &str, value: Decimal) -> ApiResult<Decimal> {
    if value <= Decimal::ZERO || value > max_money() {
        return Err(ApiError::validation(format!(
            "{name} precisa ser maior que zero."
        )));
    }
    Ok(value.round_dp(2))
}

fn contribution_input(value: Decimal) -> ApiResult<Decimal> {
    if value < Decimal::ZERO || value > max_money() {
        return Err(ApiError::validation(
            "O aporte mensal precisa estar entre 0 e 10^15.",
        ));
    }
    Ok(value.round_dp(2))
}

fn rate_input(range: &Range, value: Decimal) -> ApiResult<Decimal> {
    if value < Decimal::from(range.min) || value > Decimal::from(range.max) {
        return Err(ApiError::validation(format!(
            "{} precisa estar entre {}% e {}% ao ano.",
            range.name, range.min, range.max
        )));
    }
    Ok(value.round_dp(4))
}

/// O mês de um prazo (`AAAA-MM`), que precisa ser depois do mês de hoje:
/// no mês de hoje ou antes, não há aporte que chegue a tempo.
pub(super) fn deadline_month(value: &str, today: Date) -> ApiResult<YearMonth> {
    let month = parse_month(value)
        .ok_or_else(|| ApiError::validation("O prazo precisa estar no formato AAAA-MM."))?;
    let now = YearMonth::of(today);
    if months_until(now, month) <= 0 {
        return Err(ApiError::deadline_in_the_past(format!(
            "O prazo precisa ser depois de {:02}/{:04}.",
            now.month, now.year
        )));
    }
    Ok(month)
}

/// O prazo de uma conta: o da consulta ("só para ver"), senão o guardado no
/// objetivo. O da consulta precisa ser depois do mês de hoje (422); o guardado
/// que já passou fica sem meses (`passed`), sem conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DeadlineChoice {
    pub month: Option<YearMonth>,
    /// `query` ou `saved`; `None` sem prazo.
    pub source: Option<&'static str>,
    /// Meses do mês de hoje até o prazo; `None` sem prazo ou com o guardado
    /// vencido.
    pub months: Option<u32>,
}

impl DeadlineChoice {
    pub fn passed(&self) -> bool {
        self.month.is_some() && self.months.is_none()
    }
}

pub(super) fn choose_deadline(
    asked: Option<&str>,
    saved: Option<Date>,
    today: Date,
) -> ApiResult<DeadlineChoice> {
    let asked = asked.map(|d| deadline_month(d, today)).transpose()?;
    let (month, source) = match (asked, saved.map(YearMonth::of)) {
        (Some(month), _) => (Some(month), Some("query")),
        (None, Some(month)) => (Some(month), Some("saved")),
        (None, None) => (None, None),
    };
    let months = month
        .map(|d| months_until(YearMonth::of(today), d))
        .and_then(|n| u32::try_from(n).ok().filter(|n| *n > 0));
    Ok(DeadlineChoice {
        month,
        source,
        months,
    })
}

/// O prazo como a tabela guarda: o dia 1 do mês.
fn deadline_date(value: &str, today: Date) -> ApiResult<Date> {
    let month = deadline_month(value, today)?;
    first_day(month)
        .ok_or_else(|| ApiError::validation("O prazo precisa estar no formato AAAA-MM."))
}

/// `AAAA-MM` do prazo guardado.
pub(super) fn deadline_label(date: Date) -> String {
    YearMonth::of(date).label()
}

fn optional<T>(
    value: Option<Decimal>,
    check: impl Fn(Decimal) -> ApiResult<T>,
) -> ApiResult<Option<T>> {
    value.map(check).transpose()
}

fn patched(
    value: Option<Option<Decimal>>,
    check: impl Fn(Decimal) -> ApiResult<Decimal>,
) -> ApiResult<Option<Option<Decimal>>> {
    value.map(|v| optional(v, &check)).transpose()
}

// ------------------------------------------------------------------ saída --

/// De onde veio uma premissa que não tem outra fonte além do padrão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PremiseSource {
    Informed,
    Default,
}

/// De onde veio o rendimento do dinheiro novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum YieldSource {
    Informed,
    /// A renda estimada da Renda sobre o valor de hoje (da classe, no
    /// objetivo de classe).
    Measured,
    /// Meta de renda: o rendimento do dinheiro novo pela meta da carteira, na
    /// base do cenário (a média de até 5 anos): `12·(meta − I0) ÷ x*` no
    /// caminho do balanceado (`docs/estrategias.md`).
    Scenario,
}

/// O que a pessoa informou; `null` = o padrão.
#[derive(Debug, Serialize)]
pub struct PremisesDto {
    #[serde(with = "decimal_out::option")]
    monthly_contribution: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    real_return: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    inflation: Option<Decimal>,
    reinvest_income: Option<bool>,
    #[serde(with = "decimal_out::option")]
    income_growth: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    income_yield: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    scenario_spread: Option<Decimal>,
}

impl From<&ObjectivePremises> for PremisesDto {
    fn from(p: &ObjectivePremises) -> Self {
        Self {
            monthly_contribution: p.monthly_contribution,
            real_return: p.real_return,
            inflation: p.inflation,
            reinvest_income: p.reinvest_income,
            income_growth: p.income_growth,
            income_yield: p.income_yield,
            scenario_spread: p.scenario_spread,
        }
    }
}

/// As premissas que a conta usou, sempre expostas: sem elas a data não diz
/// nada. Taxas em % ao ano.
#[derive(Debug, Clone, Serialize)]
pub struct AssumptionsDto {
    /// Reais de hoje por mês.
    #[serde(with = "decimal_out")]
    monthly_contribution: Decimal,
    contribution_source: ContributionSource,
    /// Com o aporte do livro: de quantos meses sai a média do dinheiro novo
    /// (1 a 12; 0 sem compra). Com poucos, a tela avisa que a média muda
    /// rápido. `null` com o aporte informado.
    contribution_months: Option<u32>,
    #[serde(with = "decimal_out")]
    real_return_percent: Decimal,
    return_source: ReturnSource,
    #[serde(with = "decimal_out")]
    inflation_percent: Decimal,
    inflation_source: InflationSource,
    reinvest_income: bool,
    reinvest_source: PremiseSource,
    #[serde(with = "decimal_out")]
    income_growth_percent: Decimal,
    income_growth_source: PremiseSource,
    #[serde(with = "decimal_out")]
    income_yield_percent: Decimal,
    income_yield_source: YieldSource,
    #[serde(with = "decimal_out")]
    scenario_spread_percent: Decimal,
    spread_source: PremiseSource,
    /// O ponto de partida: o valor de hoje e a renda mensal estimada de hoje
    /// (da Renda; da classe, no objetivo de classe).
    #[serde(with = "decimal_out")]
    starting_value: Decimal,
    #[serde(with = "decimal_out")]
    starting_income: Decimal,
    /// Só na meta de renda: a renda de partida pelos 12 meses (a estimativa
    /// da Renda), ao lado da do cenário.
    #[serde(with = "decimal_out::option")]
    starting_income_12m: Option<Decimal>,
    /// Só na meta de renda: o rendimento do dinheiro novo pelos 12 meses.
    #[serde(with = "decimal_out::option")]
    income_yield_12m_percent: Option<Decimal>,
}

impl AssumptionsDto {
    pub(super) fn premises(&self) -> Premises {
        Premises {
            monthly_contribution: to_f64(self.monthly_contribution),
            real_return: fraction(self.real_return_percent),
            inflation: fraction(self.inflation_percent),
            reinvest: self.reinvest_income,
            income_growth: fraction(self.income_growth_percent),
            income_yield: fraction(self.income_yield_percent),
            spread: fraction(self.scenario_spread_percent),
        }
    }

    pub(super) fn start(&self) -> Start {
        Start {
            value: to_f64(self.starting_value),
            monthly_income: to_f64(self.starting_income),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectionDto {
    /// `reached`, `eta`, `unreachable` ou `beyond`.
    state: &'static str,
    /// Meses até a meta (só em `eta`).
    months: Option<u32>,
    /// `AAAA-MM`, o mês estimado (só em `eta`).
    month: Option<String>,
    /// Só em `unreachable`: onde a conta estaciona, em reais de hoje (o valor,
    /// ou a renda por mês na meta de renda), abaixo da meta. `null` quando a
    /// conta não tem teto (nada a faz crescer, ou a meta cresce mais rápido).
    #[serde(with = "decimal_out::option")]
    ceiling: Option<Decimal>,
}

impl ProjectionDto {
    fn new(eta: Eta, today: Date) -> Self {
        Self::with_ceiling(eta, today, None)
    }

    /// `ceiling` é o teto da conta no cenário ([`ceiling`]); só sai em
    /// `unreachable`.
    pub(super) fn with_ceiling(eta: Eta, today: Date, ceiling: Option<f64>) -> Self {
        let (state, months) = match eta {
            Eta::Reached => ("reached", None),
            Eta::In(months) => ("eta", Some(months)),
            Eta::Unreachable => ("unreachable", None),
            Eta::Beyond => ("beyond", None),
        };
        Self {
            state,
            months,
            month: months.map(|m| month_label(today, m)),
            ceiling: (eta == Eta::Unreachable)
                .then_some(ceiling)
                .flatten()
                .map(|top| to_decimal(top, 2)),
        }
    }
}

/// A data de um cenário, com a meta lida dos dois jeitos.
#[derive(Debug, Serialize)]
pub struct ScenarioDto {
    /// A meta como foi digitada, em reais da época.
    nominal: ProjectionDto,
    /// A meta com o poder de compra de hoje.
    today: ProjectionDto,
}

#[derive(Debug, Serialize)]
pub struct ScenariosDto {
    pessimistic: ScenarioDto,
    base: ScenarioDto,
    optimistic: ScenarioDto,
}

#[derive(Debug, Serialize)]
pub struct CurvePointDto {
    /// Meses a partir de hoje.
    months: u32,
    /// `AAAA-MM`.
    month: String,
    /// Em reais da época.
    #[serde(with = "decimal_out")]
    low: Decimal,
    #[serde(with = "decimal_out")]
    base: Decimal,
    #[serde(with = "decimal_out")]
    high: Decimal,
    /// Em reais de hoje.
    #[serde(with = "decimal_out")]
    low_today: Decimal,
    #[serde(with = "decimal_out")]
    base_today: Decimal,
    #[serde(with = "decimal_out")]
    high_today: Decimal,
}

#[derive(Debug, Serialize)]
pub struct CurveDto {
    /// `value`, `income_average` ou `income_floor`: o que a curva mede.
    measure: &'static str,
    points: Vec<CurvePointDto>,
}

#[derive(Debug, Serialize)]
pub struct ObjectiveDto {
    id: Uuid,
    kind: ObjectiveKind,
    asset_class: Option<AssetClass>,
    #[serde(with = "decimal_out")]
    target: Decimal,
    /// Só na meta de renda: `average` ou `floor`.
    income_mode: Option<IncomeMode>,
    premises: PremisesDto,
    #[serde(with = "decimal_out")]
    current: Decimal,
    /// De 0 a 100 (na meta de renda pode passar de 100, como em Renda).
    #[serde(with = "decimal_out")]
    percent: Decimal,
    /// Só na meta de renda: o número vem do recebido ou da estimativa.
    basis: Option<ProgressBasis>,
    /// O prazo desejado, `AAAA-MM`.
    target_date: Option<String>,
    /// Quanto falta, em reais (por mês na meta de renda), em reais de hoje:
    /// a meta menos o ponto de partida da projeção (o valor de hoje; na
    /// renda, a renda de partida no modo da meta). Zero no concluído.
    #[serde(with = "decimal_out")]
    missing: Decimal,
    /// Só na meta de renda, no modo dela: o recebido nos 12 meses fechados (a
    /// média, ou o menor mês; `null` no piso sem nada recebido).
    #[serde(with = "decimal_out::option")]
    income_received_closed: Option<Decimal>,
    /// Só na meta de renda concluída: o recebido no modo dela (a média ou o
    /// menor dos 12 meses fechados) no dia da conquista, pelo livro de hoje.
    #[serde(with = "decimal_out::option")]
    received_at_achievement: Option<Decimal>,
    /// `active` ou `achieved`.
    status: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    achieved_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    /// `null` num objetivo concluído: já não há conta a fazer.
    assumptions: Option<AssumptionsDto>,
    /// O cenário base, com a meta em reais da época.
    projection: ProjectionDto,
    scenarios: Option<ScenariosDto>,
    curve: Option<CurveDto>,
    /// Só na meta de renda ativa: a capacidade da carteira de hoje pelo
    /// cenário e pelos 12 meses, com as marcas.
    income_capacity: Option<super::strategy::IncomeCapacityDto>,
    /// A estratégia que a pessoa deixou escolhida (vem marcada no Aportar).
    strategy: Option<super::strategy::StrategyDto>,
    /// Só na meta de renda ativa com o recebido abaixo da meta: quando o
    /// recebido chega lá só com os ativos de hoje.
    received_eta: Option<ReceivedEtaDto>,
}

/// Quando o **recebido** nos 12 meses chega à meta só com os ativos de hoje,
/// sem aporte (decisão do dono de 2026-12-04: o objetivo de renda conta pelo
/// recebido; a estimativa é previsão): os meses fechados de verdade e, daí em
/// diante, o calendário das cotas de hoje, pela média de até 5 anos e pelos
/// 12 meses. `null` quando, nessa base, os ativos de hoje não cobrem a meta
/// (aí vale a projeção com aporte).
#[derive(Debug, Clone, Serialize)]
pub struct ReceivedEtaDto {
    /// `AAAA-MM`: o mês que fecha a primeira janela de 12 meses na meta.
    month: Option<String>,
    month_12m: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FocusDto {
    /// A data da pesquisa das medianas guardadas.
    #[serde(with = "iso_date")]
    survey_date: Date,
    #[serde(with = "time::serde::rfc3339::option")]
    fetched_at: Option<OffsetDateTime>,
}

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

#[derive(Debug, Serialize)]
pub struct DefaultsDto {
    /// O aporte médio da carteira (o dinheiro novo dos últimos 12 meses, com
    /// os proventos reinvestidos, o padrão): o mesmo número que um objetivo
    /// de patrimônio sem aporte informado usa, e o que as calculadoras
    /// pré-preenchem.
    #[serde(with = "decimal_out")]
    monthly_contribution: Decimal,
    #[serde(with = "decimal_out")]
    real_return_percent: Decimal,
    return_source: ReturnSource,
    #[serde(with = "decimal_out")]
    inflation_percent: Decimal,
    inflation_source: InflationSource,
    /// Os anos do Focus que entram na média da inflação.
    inflation_years: Option<[i32; 2]>,
    /// O ano do Focus de onde veio o CDI da rentabilidade (`cdi_focus`).
    cdi_year: Option<i32>,
    reinvest_income: bool,
    #[serde(with = "decimal_out")]
    income_growth_percent: Decimal,
    /// O rendimento líquido da carteira de hoje.
    #[serde(with = "decimal_out")]
    income_yield_percent: Decimal,
    #[serde(with = "decimal_out")]
    scenario_spread_percent: Decimal,
    focus: Option<FocusDto>,
}

#[derive(Debug, Serialize)]
pub struct ObjectivesDto {
    defaults: DefaultsDto,
    objectives: Vec<ObjectiveDto>,
}

#[derive(Debug, Serialize)]
pub struct ImpactEntryDto {
    id: Uuid,
    kind: ObjectiveKind,
    asset_class: Option<AssetClass>,
    #[serde(with = "decimal_out")]
    target: Decimal,
    #[serde(with = "decimal_out")]
    current: Decimal,
    /// O valor com este aporte.
    #[serde(with = "decimal_out")]
    after: Decimal,
    #[serde(with = "decimal_out")]
    percent_before: Decimal,
    #[serde(with = "decimal_out")]
    percent_after: Decimal,
    assumptions: AssumptionsDto,
    /// A data (cenário base, meta em reais da época) contada a partir do valor
    /// com este aporte.
    projection: ProjectionDto,
    /// A mesma data com a meta em reais de hoje (a leitura do título).
    projection_today: ProjectionDto,
}

#[derive(Debug, Serialize)]
pub struct ImpactDto {
    objectives: Vec<ImpactEntryDto>,
}

// ------------------------------------------------------------- a conta -----

/// A premissa de inflação padrão e de rentabilidade padrão, como o
/// `Evaluator` as acha.
#[derive(Debug, Clone, Copy)]
struct Defaults {
    real_return: Decimal,
    return_source: ReturnSource,
    inflation: Decimal,
    inflation_source: InflationSource,
    inflation_years: Option<(i32, i32)>,
    /// O ano do Focus de onde veio o CDI, em `CdiFocus`.
    cdi_year: Option<i32>,
}

/// Tudo o que uma resposta precisa para avaliar objetivos — a carteira de
/// agora, a estimativa de renda, o Focus, as premissas padrão e os fluxos do
/// livro (o aporte médio) por classe —, cada coisa buscada uma vez só.
pub(super) struct Evaluator<'a> {
    store: &'a Store,
    user: Uuid,
    /// Onde os objetivos são medidos: a carteira, ou a soma ("Todas").
    scope: Scope,
    now: OffsetDateTime,
    pub(super) today: Date,
    pub(super) view: PortfolioView,
    income: PortfolioIncome,
    outlook: Outlook,
    defaults: Option<Defaults>,
    flows: HashMap<Option<AssetClass>, ContributionFlows>,
    entries: Option<Vec<crate::domain::income::Entry>>,
    /// A carteira pela conta das estratégias (o rendimento do cenário),
    /// carregada na primeira meta de renda.
    scenario: Option<crate::strategy::Loaded>,
}

impl<'a> Evaluator<'a> {
    pub(super) async fn new(state: &'a AppState, user: Uuid, scope: &Scope) -> ApiResult<Self> {
        Self::over(&state.store, &state.income, user, scope).await
    }

    /// O mesmo, só com o banco e a estimativa de renda (o cálculo do aporte
    /// pelo assistente, que não tem o `AppState`).
    pub(super) async fn over(
        store: &'a Store,
        income: &IncomeService,
        user: Uuid,
        scope: &Scope,
    ) -> ApiResult<Self> {
        let now = OffsetDateTime::now_utc();
        let today = today_in_brazil(now);
        let view = service::portfolio(store, user, scope).await?;
        let income = income.estimate(&view, today).await;
        let outlook = Outlook::load(store, today).await?;
        Ok(Self {
            store,
            user,
            scope: scope.clone(),
            now,
            today,
            view,
            income,
            outlook,
            defaults: None,
            flows: HashMap::new(),
            entries: None,
            scenario: None,
        })
    }

    /// A carteira pela conta das estratégias, carregada uma vez.
    pub(super) async fn scenario(&mut self) -> ApiResult<&crate::strategy::Loaded> {
        if self.scenario.is_none() {
            let loaded =
                crate::strategy::load(self.store, self.user, &self.scope, self.now).await?;
            self.scenario = Some(loaded);
        }
        self.scenario.as_ref().ok_or_else(ApiError::internal)
    }

    /// A inflação e a rentabilidade real de quem não informou as suas.
    ///
    /// Rentabilidade: a do Desempenho (cota da carteira, 12 meses, anualizada,
    /// com pelo menos 6 meses de série) descontado o IPCA do mesmo período;
    /// senão o CDI líquido de IR descontada a inflação padrão — o CDI que o
    /// Focus espera no último ano publicado ou, sem Focus, o de hoje; senão o
    /// padrão do Prumo. O CDI de hoje parado por décadas é premissa frágil: a
    /// Selic de um ciclo alto não dura o prazo de um objetivo (proposta
    /// § 2.4, P2).
    async fn defaults(&mut self) -> ApiResult<Defaults> {
        if let Some(found) = self.defaults {
            return Ok(found);
        }
        let inflation = self.outlook.default_inflation(self.today);
        let expected = fraction(inflation.percent);
        let points: Vec<QuotaPoint> = crate::performance::stored_series(self.store, &self.scope)
            .await?
            .into_iter()
            .map(|p| QuotaPoint {
                date: p.date,
                value: p.quota_value,
            })
            .collect();
        let measured =
            period_return(&points, months_before(self.today, 12), self.today).and_then(|w| {
                let annual = annualize(w.ret, (w.to - w.from).whole_days())?;
                let ipca = self.outlook.ipca_between(w.from, w.to).unwrap_or(expected);
                deflate(annual, to_decimal(ipca, 6))
            });
        let expected = to_decimal(expected, 6);
        let focus_cdi = self.outlook.focus.long_run_cdi().and_then(|(cdi, year)| {
            let real = deflate(net_of_cdi_tax(to_decimal(cdi, 6)), expected)?;
            Some((real, year))
        });
        let today_cdi = || {
            self.outlook
                .cdi_series
                .last()
                .and_then(|(_, rate)| cdi_net_annual(*rate))
                .and_then(|net| deflate(net, expected))
        };
        let (real, source, cdi_year) = if let Some(real) = measured {
            (real, ReturnSource::Performance, None)
        } else if let Some((real, year)) = focus_cdi {
            (real, ReturnSource::CdiFocus, Some(year))
        } else {
            match today_cdi() {
                Some(real) => (real, ReturnSource::CdiNet, None),
                None => (FALLBACK_REAL_RETURN, ReturnSource::Fallback, None),
            }
        };
        let found = Defaults {
            real_return: (real * Decimal::ONE_HUNDRED).round_dp(2),
            return_source: source,
            inflation: inflation.percent,
            inflation_source: inflation.source,
            inflation_years: inflation.years,
            cdi_year,
        };
        self.defaults = Some(found);
        Ok(found)
    }

    /// O aporte médio (o dinheiro novo dos últimos 12 meses), no total ou
    /// numa classe. `reinvest` diz se os proventos recebidos saem da conta
    /// (a premissa do objetivo; ver `average_new_money`).
    async fn average(&mut self, class: Option<AssetClass>, reinvest: bool) -> ApiResult<Decimal> {
        if !self.flows.contains_key(&class) {
            let since = months_before(self.today, CONTRIBUTION_WINDOW_MONTHS);
            let flows = self
                .store
                .contribution_flows(&self.scope, class, since)
                .await?;
            self.flows.insert(class, flows);
        }
        let flows = self.flows.get(&class).ok_or_else(ApiError::internal)?;
        Ok(average_new_money(
            &flows.buys,
            &flows.withdrawals,
            &flows.income,
            flows.first_buy,
            self.today,
            reinvest,
        ))
    }

    async fn entries(&mut self) -> ApiResult<&[crate::domain::income::Entry]> {
        if self.entries.is_none() {
            let ledger = self.store.income_ledger(&self.scope).await?;
            self.entries = Some(ledger.iter().filter_map(IncomeEvent::entry).collect());
        }
        Ok(self.entries.as_deref().unwrap_or(&[]))
    }

    /// O valor e a renda de hoje do que o objetivo olha: a classe ou a
    /// carteira.
    fn scope(&self, objective: &Objective) -> (Decimal, Decimal) {
        let class = match objective.kind {
            ObjectiveKind::ClassValue => objective.asset_class,
            _ => None,
        };
        let value = class.map_or(self.view.total_value, |c| class_value(&self.view, c));
        (value, scope_income(&self.view, &self.income, class))
    }

    /// O rendimento líquido de hoje (em % ao ano) do que o objetivo olha. A
    /// classe ainda vazia usa o da carteira.
    fn measured_yield(&self, objective: &Objective) -> Decimal {
        let (value, income) = self.scope(objective);
        net_yield_percent(income, value)
            .or_else(|| net_yield_percent(self.income.monthly_total, self.view.total_value))
            .unwrap_or(Decimal::ZERO)
    }

    pub(super) async fn assumptions(&mut self, objective: &Objective) -> ApiResult<AssumptionsDto> {
        let p = objective.premises;
        let class = match objective.kind {
            ObjectiveKind::ClassValue => objective.asset_class,
            _ => None,
        };
        let reinvest_income = p.reinvest_income.unwrap_or(true);
        let (monthly_contribution, contribution_source, contribution_months) =
            match p.monthly_contribution {
                Some(informed) => (informed, ContributionSource::Informed, None),
                None => {
                    let average = self.average(class, reinvest_income).await?;
                    let first_buy = self.flows.get(&class).and_then(|f| f.first_buy);
                    (
                        average,
                        ContributionSource::Ledger,
                        Some(new_money_months(first_buy, self.today)),
                    )
                }
            };
        let defaults = self.defaults().await?;
        let (real_return_percent, return_source) = match p.real_return {
            Some(informed) => (informed, ReturnSource::Informed),
            None => (defaults.real_return, defaults.return_source),
        };
        let (inflation_percent, inflation_source) = match p.inflation {
            Some(informed) => (informed, InflationSource::Informed),
            None => (defaults.inflation, defaults.inflation_source),
        };
        let informed = |v: bool| {
            if v {
                PremiseSource::Informed
            } else {
                PremiseSource::Default
            }
        };
        let (starting_value, mut starting_income) = self.scope(objective);
        let (mut starting_income_12m, mut income_yield_12m_percent) = (None, None);
        let (income_yield_percent, income_yield_source) =
            if objective.kind == ObjectiveKind::MonthlyIncome {
                // A meta de renda parte da capacidade do cenário (a média de até 5
                // anos) e o dinheiro novo rende o do balanceado nessa base: a
                // mesma conta da tela Estratégias (proposta § 3.2, P3), com quem
                // não paga provento fora do caminho.
                let book = &self.scenario().await?.income_book();
                let scenario = super::strategy::new_money_yield(
                    book,
                    objective.target,
                    monthly_contribution,
                    Basis::Scenario,
                );
                let recent = super::strategy::new_money_yield(
                    book,
                    objective.target,
                    monthly_contribution,
                    Basis::Recent,
                );
                starting_income = book.capacity(Basis::Scenario).round_dp(2);
                starting_income_12m = Some(book.capacity(Basis::Recent).round_dp(2));
                income_yield_12m_percent = Some(p.income_yield.unwrap_or(recent));
                match p.income_yield {
                    Some(informed) => (informed, YieldSource::Informed),
                    None => (scenario, YieldSource::Scenario),
                }
            } else {
                match p.income_yield {
                    Some(informed) => (informed, YieldSource::Informed),
                    None => (self.measured_yield(objective), YieldSource::Measured),
                }
            };
        Ok(AssumptionsDto {
            monthly_contribution,
            contribution_source,
            contribution_months,
            real_return_percent,
            return_source,
            inflation_percent,
            inflation_source,
            reinvest_income,
            reinvest_source: informed(p.reinvest_income.is_some()),
            income_growth_percent: p.income_growth.unwrap_or(Decimal::ZERO),
            income_growth_source: informed(p.income_growth.is_some()),
            income_yield_percent,
            income_yield_source,
            scenario_spread_percent: p.scenario_spread.unwrap_or(DEFAULT_SPREAD_PERCENT),
            spread_source: informed(p.scenario_spread.is_some()),
            starting_value,
            starting_income,
            starting_income_12m,
            income_yield_12m_percent,
        })
    }

    /// O que a simulação mede para o objetivo.
    pub(super) fn measure(&self, objective: &Objective) -> Measure {
        match (objective.kind, objective.income_mode.unwrap_or_default()) {
            (ObjectiveKind::MonthlyIncome, IncomeMode::Average) => Measure::IncomeAverage,
            // O calendário da carteira pelo cenário, quando já carregado (as
            // premissas da meta de renda carregam); senão o da Renda.
            (ObjectiveKind::MonthlyIncome, IncomeMode::Floor) => Measure::IncomeFloor {
                shape: self.scenario.as_ref().map_or_else(
                    || portfolio_shape(&self.income),
                    |loaded| super::strategy::calendar_shape(loaded.book.months(Basis::Scenario)),
                ),
                start: YearMonth::of(self.today),
            },
            _ => Measure::Value,
        }
    }

    /// Na meta de renda com o recebido abaixo da meta: quando o recebido chega
    /// lá só com os ativos de hoje, nas duas bases (`None` com a meta já
    /// recebida).
    pub(super) async fn received_eta(
        &mut self,
        objective: &Objective,
    ) -> ApiResult<Option<ReceivedEtaDto>> {
        let mode = objective.income_mode.unwrap_or_default();
        let received = self.income_received(objective).await?.unwrap_or_default();
        if received >= objective.target {
            return Ok(None);
        }
        let today = self.today;
        let closed = closed_received(self.entries().await?, today);
        let book = &self.scenario().await?.book;
        let month_zero = YearMonth::of(today);
        let when = |basis: Basis| {
            received_reaches(&closed, book.months(basis), today, mode, objective.target)
                .map(|m| month_zero.shift(i32::try_from(m).unwrap_or(0)).label())
        };
        Ok(Some(ReceivedEtaDto {
            month: when(Basis::Scenario),
            month_12m: when(Basis::Recent),
        }))
    }

    /// O recebido em cada um dos 12 meses fechados antes do mês de hoje, do
    /// mais velho para o mais novo.
    pub(super) async fn closed_received(&mut self) -> ApiResult<[Decimal; 12]> {
        let today = self.today;
        Ok(closed_received(self.entries().await?, today))
    }

    /// Na meta de renda, no modo dela: o recebido nos 12 meses fechados (a
    /// média, ou o menor mês).
    pub(super) async fn income_received(
        &mut self,
        objective: &Objective,
    ) -> ApiResult<Option<Decimal>> {
        let today = self.today;
        let received = received_income(self.entries().await?, today);
        Ok(match objective.income_mode.unwrap_or_default() {
            IncomeMode::Average => Some(received.average),
            IncomeMode::Floor => received.floor,
        })
    }

    /// O ponto de partida de "quanto falta": na meta de renda, a capacidade
    /// do cenário (a média de até 5 anos) no modo da meta, a mesma de
    /// `income_capacity`; no resto, o valor de partida da projeção.
    pub(super) async fn current_measure(
        &mut self,
        objective: &Objective,
        start: Start,
        measure: Measure,
    ) -> ApiResult<Decimal> {
        if objective.kind != ObjectiveKind::MonthlyIncome {
            return Ok(starting_measure(start, measure));
        }
        let book = &self.scenario().await?.book;
        Ok(match objective.income_mode.unwrap_or_default() {
            IncomeMode::Average => book.capacity(Basis::Scenario).round_dp(2),
            IncomeMode::Floor => book.floor(Basis::Scenario).round_dp(2),
        })
    }

    /// O valor de hoje, o percentual, a base (meta de renda) e se chegou.
    async fn progress(
        &mut self,
        objective: &Objective,
    ) -> ApiResult<(Decimal, Decimal, Option<ProgressBasis>, bool)> {
        if objective.kind == ObjectiveKind::MonthlyIncome {
            let today = self.today;
            let received = received_income(self.entries().await?, today);
            let estimated = if needs_estimate(objective, received) {
                estimated_income(&self.income)
            } else {
                Default::default()
            };
            let progress = income_progress(objective, received, estimated);
            return Ok((
                progress.current_monthly,
                progress.percent,
                Some(progress.basis),
                progress.reached,
            ));
        }
        let current = current_value(&self.view, objective).ok_or_else(ApiError::internal)?;
        Ok((
            current,
            percent_done(current, objective.target),
            None,
            is_reached(current, objective.target),
        ))
    }

    /// O objetivo com progresso, premissas, as datas dos três cenários e a
    /// curva. Se chegou à meta pela primeira vez, a data fica registrada: meta
    /// atingida não volta a ativa quando o valor cai.
    async fn evaluate(&mut self, mut objective: Objective) -> ApiResult<ObjectiveDto> {
        let (current, percent, basis, reached) = self.progress(&objective).await?;
        if objective.achieved_at.is_none() && reached {
            objective.achieved_at = self
                .store
                .mark_objective_achieved(self.user, objective.id, self.now)
                .await?;
        }
        let achieved = objective.achieved_at.is_some();
        let mut dto = ObjectiveDto {
            id: objective.id,
            kind: objective.kind,
            asset_class: objective.asset_class,
            target: objective.target,
            income_mode: (objective.kind == ObjectiveKind::MonthlyIncome)
                .then(|| objective.income_mode.unwrap_or_default()),
            premises: PremisesDto::from(&objective.premises),
            current,
            percent: if achieved && basis.is_none() {
                Decimal::ONE_HUNDRED
            } else {
                percent
            },
            basis,
            target_date: objective.target_date.map(deadline_label),
            missing: Decimal::ZERO,
            income_received_closed: None,
            received_at_achievement: None,
            status: if achieved { "achieved" } else { "active" },
            achieved_at: objective.achieved_at,
            created_at: objective.created_at,
            assumptions: None,
            projection: ProjectionDto::new(Eta::Reached, self.today),
            scenarios: None,
            curve: None,
            income_capacity: None,
            strategy: self
                .store
                .objective_strategies(&[objective.id])
                .await?
                .remove(&objective.id)
                .map(|s| super::strategy::StrategyDto::stored(&s, objective.id)),
            received_eta: None,
        };
        if objective.kind == ObjectiveKind::MonthlyIncome {
            dto.income_received_closed = self.income_received(&objective).await?;
            if let Some(at) = objective.achieved_at {
                let day = today_in_brazil(at);
                let received = received_income(self.entries().await?, day);
                dto.received_at_achievement = match objective.income_mode.unwrap_or_default() {
                    IncomeMode::Average => Some(received.average),
                    IncomeMode::Floor => received.floor,
                };
            }
        }
        if achieved {
            return Ok(dto);
        }
        let assumptions = self.assumptions(&objective).await?;
        let measure = self.measure(&objective);
        let premises = assumptions.premises();
        let start = assumptions.start();
        if objective.kind != ObjectiveKind::MonthlyIncome {
            dto.missing = missing(starting_measure(start, measure), objective.target);
        }
        let target = to_f64(objective.target);
        let eta = |scenario, basis| months_to(start, target, measure, &premises, scenario, basis);
        let projection = |scenario, basis| {
            ProjectionDto::with_ceiling(
                eta(scenario, basis),
                self.today,
                ceiling(start, measure, &premises, scenario),
            )
        };
        let pair = |scenario| ScenarioDto {
            nominal: projection(scenario, TargetBasis::Nominal),
            today: projection(scenario, TargetBasis::Today),
        };
        // O desenho vai até a data mais distante que a tela cita (as do título,
        // em reais de hoje, e as da época ao lado) e até o prazo guardado, que
        // tem o traço em pé.
        let deadline = objective
            .target_date
            .map(|d| months_until(YearMonth::of(self.today), YearMonth::of(d)))
            .and_then(|n| u32::try_from(n).ok().filter(|n| *n > 0))
            .map_or(Eta::Reached, Eta::In);
        let horizon = chart_horizon(&[
            eta(Scenario::Base, TargetBasis::Nominal),
            eta(Scenario::Base, TargetBasis::Today),
            eta(Scenario::Pessimistic, TargetBasis::Nominal),
            eta(Scenario::Pessimistic, TargetBasis::Today),
            deadline,
        ]);
        let month_zero = YearMonth::of(self.today);
        let points = curve(start, measure, &premises, horizon, chart_step(horizon))
            .into_iter()
            .map(|p| CurvePointDto {
                months: p.month,
                month: month_zero
                    .shift(i32::try_from(p.month).unwrap_or(0))
                    .label(),
                low: to_decimal(p.nominal[0], 2),
                base: to_decimal(p.nominal[1], 2),
                high: to_decimal(p.nominal[2], 2),
                low_today: to_decimal(p.today[0], 2),
                base_today: to_decimal(p.today[1], 2),
                high_today: to_decimal(p.today[2], 2),
            })
            .collect();
        dto.projection = projection(Scenario::Base, TargetBasis::Nominal);
        dto.scenarios = Some(ScenariosDto {
            pessimistic: pair(Scenario::Pessimistic),
            base: pair(Scenario::Base),
            optimistic: pair(Scenario::Optimistic),
        });
        dto.curve = Some(CurveDto {
            measure: match measure {
                Measure::Value => "value",
                Measure::IncomeAverage => "income_average",
                Measure::IncomeFloor { .. } => "income_floor",
            },
            points,
        });
        dto.assumptions = Some(assumptions);
        if objective.kind == ObjectiveKind::MonthlyIncome {
            // Na renda, quanto falta é o do recebido nos 12 meses fechados, no
            // modo da meta (decisão do dono, 2026-12-04): é o mesmo número que
            // marca a conclusão. A capacidade do cenário (a média de até 5
            // anos, e os 12 meses) vai junto como previsão, e é dela que saem
            // o capital e o aporte (`/need`, Estratégias).
            let received = dto.income_received_closed.unwrap_or_default();
            dto.missing = missing(received, objective.target);
            dto.received_eta = self.received_eta(&objective).await?;
            let loaded = self.scenario().await?;
            let capacity = super::strategy::IncomeCapacityDto::new(
                loaded,
                objective.target,
                objective.income_mode.unwrap_or_default(),
            );
            dto.income_capacity = Some(capacity);
        }
        Ok(dto)
    }

    async fn defaults_dto(&mut self) -> ApiResult<DefaultsDto> {
        let d = self.defaults().await?;
        let monthly_contribution = self.average(None, true).await?;
        Ok(DefaultsDto {
            monthly_contribution,
            real_return_percent: d.real_return,
            return_source: d.return_source,
            inflation_percent: d.inflation,
            inflation_source: d.inflation_source,
            inflation_years: d.inflation_years.map(|(a, b)| [a, b]),
            cdi_year: d.cdi_year,
            reinvest_income: true,
            income_growth_percent: Decimal::ZERO,
            income_yield_percent: net_yield_percent(
                self.income.monthly_total,
                self.view.total_value,
            )
            .unwrap_or(Decimal::ZERO),
            scenario_spread_percent: DEFAULT_SPREAD_PERCENT,
            focus: self
                .outlook
                .focus
                .survey_date()
                .map(|survey_date| FocusDto {
                    survey_date,
                    fetched_at: self.outlook.fetched_at,
                }),
        })
    }
}

/// O que a conta mede no ponto de partida: o valor, a renda média ou o pior
/// mês dela pelo calendário da carteira.
pub(super) fn starting_measure(start: Start, measure: Measure) -> Decimal {
    let value = match measure {
        Measure::Value => start.value,
        Measure::IncomeAverage => start.monthly_income,
        Measure::IncomeFloor { shape, .. } => start.monthly_income * shape.min(),
    };
    to_decimal(value, 2)
}

// --------------------------------------------------------------- handlers --

/// Os objetivos do alcance: os da carteira, ou os de "Todas" (medidos sobre a
/// soma das carteiras). "Todas" não lista os de cada carteira.
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
) -> ApiResult<Json<ObjectivesDto>> {
    Ok(Json(
        listing(&state.store, &state.income, user.id, &scope).await?,
    ))
}

/// A conta de `GET /objectives`: a rota e o assistente (`get_objectives`, que
/// não tem o `AppState`) chamam esta mesma função, com o mesmo número.
pub async fn listing(
    store: &Store,
    income: &IncomeService,
    user: Uuid,
    scope: &Scope,
) -> ApiResult<ObjectivesDto> {
    ObjectivesReading::open(store, income, user, scope)
        .await?
        .listing()
        .await
}

/// A página Objetivos de um alcance, lida uma vez: os objetivos guardados e o
/// avaliador (a carteira, a renda estimada, o Focus), para a lista e o
/// "quanto aportar" saírem da mesma leitura. As rotas `GET /objectives` e
/// `GET /objectives/{id}/need` e o assistente (`get_objectives`) usam esta.
pub struct ObjectivesReading<'a> {
    evaluator: Evaluator<'a>,
    stored: Vec<Objective>,
}

impl<'a> ObjectivesReading<'a> {
    /// Lê os objetivos do alcance e monta o avaliador.
    pub async fn open(
        store: &'a Store,
        income: &IncomeService,
        user: Uuid,
        scope: &Scope,
    ) -> ApiResult<Self> {
        let stored = store.objectives(scope).await?;
        Self::with(store, income, user, scope, stored).await
    }

    /// O mesmo, com os objetivos do alcance já lidos (o assistente procura o
    /// pedido entre os alcances antes de avaliar).
    pub async fn with(
        store: &'a Store,
        income: &IncomeService,
        user: Uuid,
        scope: &Scope,
        stored: Vec<Objective>,
    ) -> ApiResult<Self> {
        Ok(Self {
            evaluator: Evaluator::over(store, income, user, scope).await?,
            stored,
        })
    }

    /// Os objetivos guardados do alcance, com a conquista gravada pela
    /// [`ObjectivesReading::listing`] já dentro.
    pub fn stored(&self) -> &[Objective] {
        &self.stored
    }

    /// A conta de `GET /objectives`. Como a rota (e a tarefa diária), grava a
    /// data de conquista do objetivo que chegou à meta pela primeira vez.
    pub async fn listing(&mut self) -> ApiResult<ObjectivesDto> {
        let defaults = self.evaluator.defaults_dto().await?;
        let mut objectives = Vec::with_capacity(self.stored.len());
        for objective in &mut self.stored {
            let dto = self.evaluator.evaluate(objective.clone()).await?;
            objective.achieved_at = dto.achieved_at;
            objectives.push(dto);
        }
        Ok(ObjectivesDto {
            defaults,
            objectives,
        })
    }

    /// A conta de `GET /objectives/{id}/need`, com o prazo "só para ver" ou o
    /// guardado. Um id fora do alcance é 404.
    pub async fn need(&mut self, id: Uuid, deadline: Option<&str>) -> ApiResult<NeedDto> {
        let objective = self
            .stored
            .iter()
            .find(|o| o.id == id)
            .ok_or_else(ApiError::not_found)?;
        need_of(&mut self.evaluator, objective, deadline).await
    }
}

/// O que as calculadoras de Planejar vêm preenchidas (`CalculatorScreen.tsx`
/// › `usePrefill`): o patrimônio de hoje (o `total_value` de `GET
/// /portfolio`), o aporte médio e o rendimento líquido da carteira (os
/// `defaults` de `GET /objectives`), em reais e em % ao ano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalculatorPrefill {
    pub total_value: Decimal,
    pub monthly_contribution: Decimal,
    pub income_yield_percent: Decimal,
}

/// O preenchimento das calculadoras, pelas mesmas contas da carteira e dos
/// `defaults` dos objetivos.
pub async fn calculator_prefill(
    store: &Store,
    income: &IncomeService,
    user: Uuid,
    scope: &Scope,
) -> ApiResult<CalculatorPrefill> {
    let mut evaluator = Evaluator::over(store, income, user, scope).await?;
    let defaults = evaluator.defaults_dto().await?;
    Ok(CalculatorPrefill {
        total_value: evaluator.view.total_value,
        monthly_contribution: defaults.monthly_contribution,
        income_yield_percent: defaults.income_yield_percent,
    })
}

fn premises_of(body: &CreateObjectiveRequest) -> ApiResult<ObjectivePremises> {
    Ok(ObjectivePremises {
        monthly_contribution: optional(body.monthly_contribution, contribution_input)?,
        real_return: optional(body.real_return, |v| rate_input(&REAL_RETURN, v))?,
        inflation: optional(body.inflation, |v| rate_input(&INFLATION, v))?,
        reinvest_income: body.reinvest_income,
        income_growth: optional(body.income_growth, |v| rate_input(&INCOME_GROWTH, v))?,
        income_yield: optional(body.income_yield, |v| rate_input(&INCOME_YIELD, v))?,
        scenario_spread: optional(body.scenario_spread, |v| rate_input(&SPREAD, v))?,
    })
}

/// Cria o objetivo da carteira do prefixo, ou de "Todas" (`/portfolios/all/`).
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiJson(body): ApiJson<CreateObjectiveRequest>,
) -> ApiResult<impl IntoResponse> {
    let dto = create_in(&state.store, &state.income, user.id, &scope, &body, None).await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// O objetivo novo de um pedido, conferido: a classe só no objetivo por
/// classe (e obrigatória nele), o modo só na meta de renda, a meta positiva,
/// as premissas nos limites e o prazo depois do mês de `today`. A regra da
/// tela e do assistente.
pub(crate) fn new_objective(body: &CreateObjectiveRequest, today: Date) -> ApiResult<NewObjective> {
    let asset_class = match (body.kind, body.asset_class) {
        (ObjectiveKind::ClassValue, Some(class)) => Some(class),
        (ObjectiveKind::ClassValue, None) => {
            return Err(ApiError::validation(
                "O objetivo por classe precisa da asset_class.",
            ))
        }
        (_, None) => None,
        (_, Some(_)) => {
            return Err(ApiError::validation(
                "So o objetivo por classe tem asset_class.",
            ))
        }
    };
    if body.income_mode.is_some() && body.kind != ObjectiveKind::MonthlyIncome {
        return Err(ApiError::validation(
            "So a meta de renda mensal tem income_mode.",
        ));
    }
    Ok(NewObjective {
        kind: body.kind,
        asset_class,
        target: positive_money("A meta", body.target)?,
        premises: premises_of(body)?,
        income_mode: body.income_mode,
        target_date: body
            .target_date
            .as_deref()
            .map(|d| deadline_date(d, today))
            .transpose()?,
    })
}

/// Criar um objetivo no alcance, a regra da tela e do assistente (`change`:
/// a ação do assistente, no histórico na mesma transação). A avaliação (que
/// grava a conquista de quem já nasce na meta) vem depois do commit.
pub(crate) async fn create_in(
    store: &Store,
    income: &IncomeService,
    user: Uuid,
    scope: &Scope,
    body: &CreateObjectiveRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<ObjectiveDto> {
    let new = new_objective(body, today_in_brazil(OffsetDateTime::now_utc()))?;
    let owner = ObjectiveOwner {
        user,
        portfolio: scope.one(),
    };
    let objective = match store.insert_objective_with(owner, &new, change).await {
        Ok(objective) => objective,
        Err(StoreError::Duplicate) => {
            return Err(ApiError::validation(
                "Ja existe uma meta de renda mensal. Edite a que existe.",
            ))
        }
        Err(error) => return Err(error.into()),
    };
    Evaluator::over(store, income, user, scope)
        .await?
        .evaluate(objective)
        .await
}

pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateObjectiveRequest>,
) -> ApiResult<Json<ObjectiveDto>> {
    let dto = update_in(
        &state.store,
        &state.income,
        user.id,
        &scope,
        id,
        &body,
        None,
    )
    .await?;
    Ok(Json(dto))
}

/// O que um `PATCH` troca, conferido: a meta positiva, as premissas nos
/// limites (`null` volta ao padrão) e o prazo depois do mês de `today`
/// (`null` tira). A regra da tela e do assistente.
pub(crate) fn objective_changes(
    body: &UpdateObjectiveRequest,
    today: Date,
) -> ApiResult<ObjectiveChanges> {
    Ok(ObjectiveChanges {
        target: optional(body.target, |v| positive_money("A meta", v))?,
        monthly_contribution: patched(body.monthly_contribution, contribution_input)?,
        real_return: patched(body.real_return, |v| rate_input(&REAL_RETURN, v))?,
        inflation: patched(body.inflation, |v| rate_input(&INFLATION, v))?,
        reinvest_income: body.reinvest_income,
        income_growth: patched(body.income_growth, |v| rate_input(&INCOME_GROWTH, v))?,
        income_yield: patched(body.income_yield, |v| rate_input(&INCOME_YIELD, v))?,
        scenario_spread: patched(body.scenario_spread, |v| rate_input(&SPREAD, v))?,
        income_mode: body.income_mode,
        target_date: body
            .target_date
            .as_ref()
            .map(|d| d.as_deref().map(|d| deadline_date(d, today)).transpose())
            .transpose()?,
    })
}

/// Mudar um objetivo do alcance, a regra da tela e do assistente (`change`:
/// a ação do assistente, no histórico na mesma transação; nada muda, nada se
/// grava): o modo só na meta de renda; fora do alcance é 404. A avaliação vem
/// depois do commit.
pub(crate) async fn update_in(
    store: &Store,
    income: &IncomeService,
    user: Uuid,
    scope: &Scope,
    id: Uuid,
    body: &UpdateObjectiveRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<ObjectiveDto> {
    let changes = objective_changes(body, today_in_brazil(OffsetDateTime::now_utc()))?;
    if changes.income_mode.is_some() {
        let stored = store.objectives(scope).await?;
        match stored.iter().find(|o| o.id == id) {
            None => return Err(ApiError::not_found()),
            Some(o) if o.kind != ObjectiveKind::MonthlyIncome => {
                return Err(ApiError::validation(
                    "So a meta de renda mensal tem income_mode.",
                ))
            }
            Some(_) => {}
        }
    }
    let objective = store
        .update_objective(scope, id, &changes, change)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Evaluator::over(store, income, user, scope)
        .await?
        .evaluate(objective)
        .await
}

pub async fn delete(
    State(state): State<AppState>,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    delete_in(&state.store, &scope, id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Apagar um objetivo do alcance, a regra da tela e do assistente
/// (`change`: a ação do assistente, no histórico na mesma transação): a
/// estratégia escolhida sai junto e os aportes ligados ficam sem objetivo;
/// fora do alcance é 404.
pub(crate) async fn delete_in(
    store: &Store,
    scope: &Scope,
    id: Uuid,
    change: Option<&NewChange<'_>>,
) -> ApiResult<()> {
    if store.delete_objective(scope, id, change).await? {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

/// O que um aporte faz com os objetivos de valor ativos: o percentual com ele
/// e a data estimada (cenário base, meta em reais da época) contada a partir
/// do valor que a carteira passa a ter. A tela do Aportar manda o que o plano
/// compra, por classe. A meta de renda não entra: a renda que o aporte soma já
/// está no plano (`income.added_monthly`).
pub async fn impact(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiJson(body): ApiJson<ImpactRequest>,
) -> ApiResult<Json<ImpactDto>> {
    if body.items.len() > MAX_IMPACT_ITEMS {
        return Err(ApiError::validation(format!(
            "No maximo {MAX_IMPACT_ITEMS} itens."
        )));
    }
    let mut added: HashMap<AssetClass, Decimal> = HashMap::new();
    for item in &body.items {
        if item.value < Decimal::ZERO || item.value > max_money() {
            return Err(ApiError::validation(
                "O valor do item precisa ser positivo.",
            ));
        }
        *added.entry(item.asset_class).or_default() += item.value;
    }
    let total_added: Decimal = added.values().sum();

    let stored = state.store.objectives(&scope).await?;
    let mut evaluator = Evaluator::new(&state, user.id, &scope).await?;
    let mut entries = Vec::new();
    for objective in stored
        .into_iter()
        .filter(|o| o.achieved_at.is_none() && o.kind != ObjectiveKind::MonthlyIncome)
    {
        let current = current_value(&evaluator.view, &objective).ok_or_else(ApiError::internal)?;
        // Já está na meta (a lista ainda vai marcar): não há o que projetar.
        if is_reached(current, objective.target) {
            continue;
        }
        let gain = match objective.kind {
            ObjectiveKind::ClassValue => objective
                .asset_class
                .and_then(|class| added.get(&class).copied())
                .unwrap_or_default(),
            _ => total_added,
        };
        let after = current + gain;
        let assumptions = evaluator.assumptions(&objective).await?;
        let start = Start {
            value: to_f64(after),
            ..assumptions.start()
        };
        let premises = assumptions.premises();
        let eta = months_to(
            start,
            to_f64(objective.target),
            Measure::Value,
            &premises,
            Scenario::Base,
            TargetBasis::Nominal,
        );
        let top = ceiling(start, Measure::Value, &premises, Scenario::Base);
        let eta_today = months_to(
            start,
            to_f64(objective.target),
            Measure::Value,
            &premises,
            Scenario::Base,
            TargetBasis::Today,
        );
        entries.push(ImpactEntryDto {
            id: objective.id,
            kind: objective.kind,
            asset_class: objective.asset_class,
            target: objective.target,
            current,
            after,
            percent_before: percent_done(current, objective.target),
            percent_after: percent_done(after, objective.target),
            assumptions,
            projection: ProjectionDto::with_ceiling(eta, evaluator.today, top),
            projection_today: ProjectionDto::with_ceiling(eta_today, evaluator.today, top),
        });
    }
    Ok(Json(ImpactDto {
        objectives: entries,
    }))
}
