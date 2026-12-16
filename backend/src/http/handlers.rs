//! Um handler por rota. Validação aqui; regra de negócio em `service` e `domain`.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use uuid::Uuid;

use super::dto::{
    AssetDto, ContributionDto, ContributionItemRequest, ContributionRequest, CreateAssetRequest,
    GoalsRequest, GoalsResponse, InfoResponse, MeResponse, PlanRequest, PortfolioDto, QuestionDto,
    QuestionPatchRequest, QuestionRequest, RefreshDto, ScopeDto, SymbolDto, SymbolQuery,
    UpdateAssetRequest,
};
use super::portfolios::WritablePortfolio;
use super::references::ceiling_choice;
use super::strategy::{PlanAsk, PlanSources};
use super::{treasury, ApiJson, ApiPath, ApiQuery, AppState, CurrentUser};
use crate::ceiling;
use crate::domain::allocation::{round_cents, Targets, FULL_BP};
use crate::domain::asset_class::{normalize_symbol, AssetClass, Checklist, Market, UnitKind};
use crate::domain::auto_answers::AutoRule;
use crate::domain::ceiling::CeilingChoice;
use crate::domain::income::today_in_brazil;
use crate::domain::ledger::{check_for_unit, Kind};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::treasury::Bond;
use crate::error::{ApiError, ApiResult};
use crate::fundamentals::FundamentalsService;
use crate::icons::IconService;
use crate::income::IncomeService;
use crate::quotes::QuoteProvider;
use crate::service::{self, QuoteService};
use crate::store::answers::EventMeta;
use crate::store::assistant_changes::NewChange;
use crate::store::{
    AssetPatch, ContributionAlong, NewAsset, NewContributionItem, OpeningCost, Store, StoreError,
};

/// Teto de valores aceitos (10^15), para número absurdo não virar overflow de `numeric`.
fn max_money() -> Decimal {
    Decimal::new(1_000_000_000_000_000, 0)
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Duplicate => {
                ApiError::asset_already_exists("Esse simbolo ja esta nesta classe.")
            }
            StoreError::NotFound => ApiError::not_found(),
            StoreError::Invalid(detail) => ApiError::validation(detail),
            StoreError::Ledger(error) => super::ledger::ledger_error(&error),
            StoreError::Db(error) => error.into(),
        }
    }
}

pub(super) fn non_negative(name: &str, value: Decimal) -> ApiResult<Decimal> {
    if value < Decimal::ZERO || value > max_money() {
        return Err(ApiError::validation(format!(
            "{name} precisa estar entre 0 e 10^15."
        )));
    }
    Ok(value)
}

fn positive(name: &str, value: Decimal) -> ApiResult<Decimal> {
    if value <= Decimal::ZERO || value > max_money() {
        return Err(ApiError::validation(format!(
            "{name} precisa ser maior que zero."
        )));
    }
    Ok(value)
}

fn score_value(value: i64) -> ApiResult<u8> {
    u8::try_from(value)
        .ok()
        .filter(|v| *v <= 10)
        .ok_or_else(|| ApiError::validation("A nota vai de 0 a 10."))
}

fn text(name: &str, value: &str, max: usize) -> ApiResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return Err(ApiError::validation(format!(
            "{name} precisa ter de 1 a {max} caracteres."
        )));
    }
    Ok(trimmed.to_owned())
}

/// A marca "negociado na B3" como fica gravada. Ações Nacionais e FIIs são
/// sempre da B3; nas outras classes ela é a escolha da pessoa (ETF, BDR).
fn b3_listing(class: AssetClass, requested: Option<bool>) -> ApiResult<bool> {
    if class.accepts_b3_listing() {
        return Ok(requested.unwrap_or(false));
    }
    match requested {
        Some(false) => Err(ApiError::validation(format!(
            "{} sao sempre da B3.",
            class.label()
        ))),
        _ => Ok(true),
    }
}

const NO_OPENING: &str = "Sem quantidade nao ha custo de entrada para informar.";

/// O nome de um ativo cotado quando nem o usuário nem a cotação dão um: o
/// título do Tesouro se chama pelo tipo e o ano; o resto, pelo símbolo.
fn fallback_name(symbol: &str) -> String {
    Bond::from_symbol(symbol).map_or_else(|| symbol.to_owned(), |bond| bond.name())
}

fn checklist(value: &str) -> ApiResult<Checklist> {
    Checklist::parse(value).ok_or_else(ApiError::not_found)
}

/// O dia de hoje em Brasília.
fn today() -> time::Date {
    today_in_brazil(time::OffsetDateTime::now_utc())
}

/// Um ativo da carteira como a API o devolve (com o teto de hoje).
pub(crate) async fn asset_response(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    id: Uuid,
) -> ApiResult<AssetDto> {
    let view = service::portfolio(store, user, &Scope::One(portfolio)).await?;
    let ceilings = ceiling::resolve_ceilings(store, user, &view, today()).await?;
    view.asset(id)
        .map(|a| AssetDto::new(a, ceilings.get(&id).copied().unwrap_or_default()))
        .ok_or_else(ApiError::not_found)
}

pub async fn info(State(state): State<AppState>) -> Json<InfoResponse> {
    Json(InfoResponse {
        version: state.info.version.clone(),
        commit: state.info.commit.clone(),
    })
}

pub async fn me(user: CurrentUser) -> Json<MeResponse> {
    Json(MeResponse { email: user.email })
}

/// A carteira da resposta, como o DTO a descreve.
pub(super) async fn scope_dto(state: &AppState, user: Uuid, scope: &Scope) -> ApiResult<ScopeDto> {
    match scope.one() {
        None => Ok(ScopeDto::all()),
        Some(id) => {
            let found = state
                .store
                .portfolio(user, id)
                .await?
                .ok_or_else(ApiError::not_found)?;
            Ok(ScopeDto::One {
                id,
                name: found.name,
            })
        }
    }
}

pub async fn portfolio(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
) -> ApiResult<Json<PortfolioDto>> {
    let view = service::portfolio(&state.store, user.id, &scope).await?;
    // O teto de hoje de quem escolheu um método (sem nenhum, nada a mais é lido).
    let ceilings = ceiling::resolve_ceilings(&state.store, user.id, &view, today()).await?;
    let described = scope_dto(&state, user.id, &scope).await?;
    Ok(Json(PortfolioDto::new(described, &view, &ceilings)))
}

/// As metas por classe como a tela as manda: cada uma de 0 a 100, com até
/// duas casas, somando 100. A classe que falta fica com zero. A mesma regra
/// da tela e do assistente (`set_class_targets`).
pub(crate) fn goal_targets(
    raw: impl IntoIterator<Item = (AssetClass, serde_json::Value)>,
) -> ApiResult<Targets> {
    let mut targets = Targets::default();
    for (class, raw) in raw {
        let percent = match raw {
            serde_json::Value::Number(n) => n.to_string().parse::<Decimal>().ok(),
            _ => None,
        }
        .filter(|p| *p >= Decimal::ZERO && *p <= Decimal::ONE_HUNDRED && p.scale() <= 2)
        .ok_or_else(|| {
            ApiError::validation(format!(
                "Meta de {} precisa estar entre 0 e 100.",
                class.label()
            ))
        })?;
        let bp = (percent * Decimal::ONE_HUNDRED).to_u32().unwrap_or(0);
        targets.set(class, bp);
    }
    if targets.sum() != FULL_BP {
        let sum = Decimal::from(targets.sum()) / Decimal::ONE_HUNDRED;
        return Err(ApiError::targets_must_sum_100(format!(
            "A soma enviada foi {}%.",
            sum.normalize()
        )));
    }
    Ok(targets)
}

pub async fn set_goals(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<GoalsRequest>,
) -> ApiResult<Json<GoalsResponse>> {
    let targets = goal_targets(body.targets)?;
    state
        .store
        .set_goals(user.id, portfolio, targets, today(), None)
        .await?;
    let response = AssetClass::ALL
        .into_iter()
        .map(|c| (c, f64::from(targets.get(c)) / 100.0))
        .collect();
    Ok(Json(GoalsResponse { targets: response }))
}

pub async fn create_asset(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<CreateAssetRequest>,
) -> ApiResult<impl IntoResponse> {
    let meta = EventMeta::app(time::OffsetDateTime::now_utc());
    let created = create_asset_in(
        &state.store,
        &AssetFeeds::of(&state),
        user.id,
        portfolio,
        &body,
        &meta,
        None,
    )
    .await?;
    let asset = asset_response(&state.store, user.id, portfolio, created.asset.id).await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedAssetDto {
            asset,
            answers_copied: created.answers_copied,
        }),
    ))
}

/// O que cadastrar um ativo usa além do banco: a cotação (o nome do papel) e
/// as buscas em segundo plano (histórico de dividendos, logo, fundamentos).
pub(crate) struct AssetFeeds<'a> {
    pub quotes: &'a QuoteService,
    pub income: &'a Arc<IncomeService>,
    pub icons: &'a Arc<IconService>,
    pub fundamentals: &'a FundamentalsService,
}

impl<'a> AssetFeeds<'a> {
    fn of(state: &'a AppState) -> Self {
        Self {
            quotes: &state.quotes,
            income: &state.income,
            icons: &state.icons,
            fundamentals: &state.fundamentals,
        }
    }
}

/// O ativo cadastrado e quantas respostas de estudo vieram junto.
pub(crate) struct CreatedAsset {
    pub asset: crate::store::Asset,
    pub answers_copied: u32,
}

/// Cadastra o ativo do pedido na carteira, com o saldo inicial: a mesma
/// validação e as mesmas buscas de `POST /assets`, que o assistente também usa
/// pelo MCP (`add_to_portfolio`). `meta` diz quem trouxe as respostas de
/// estudo (na tela ou via MCP); com `change` (o assistente), a adição entra
/// no histórico na mesma transação do cadastro. As buscas e as respostas de
/// estudo vêm depois de gravado.
pub(crate) async fn create_asset_in(
    store: &Store,
    feeds: &AssetFeeds<'_>,
    user: Uuid,
    portfolio: PortfolioId,
    body: &CreateAssetRequest,
    meta: &EventMeta,
    change: Option<&NewChange<'_>>,
) -> ApiResult<CreatedAsset> {
    let (new, cost) = draft_asset(feeds.quotes, body).await?;
    let market = new.asset_class.market_of(new.listed_on_b3, new.treasury);
    let asset = store
        .insert_asset_with_opening(user, portfolio, &new, cost, change)
        .await?;
    // O histórico de dividendos chega em segundo plano, para a estimativa de
    // renda já o encontrar; a resposta não espera.
    feeds.income.prefetch(market, asset.symbol.as_deref());
    feeds.icons.prefetch(market, asset.symbol.as_deref());
    feeds.fundamentals.prefetch(market, asset.symbol.as_deref());
    let answers_copied = if body.bring_study_answers == Some(true) {
        bring_study_answers(store, user, portfolio, &asset, meta).await?
    } else {
        0
    };
    Ok(CreatedAsset {
        asset,
        answers_copied,
    })
}

/// O ativo que o pedido descreve, conferido: classe, mercado, quantidade,
/// custo de entrada, teto e nome (o da cotação, sem um informado).
async fn draft_asset(
    quotes: &QuoteService,
    body: &CreateAssetRequest,
) -> ApiResult<(NewAsset, OpeningCost)> {
    let class = body.asset_class;
    let score_override = body.score_override.map(score_value).transpose()?;
    let treasury = body.treasury.unwrap_or(false);
    if treasury && class == AssetClass::IntlFixedIncome {
        return Err(ApiError::validation(
            "O Treasury americano e cadastrado em POST /api/v1/us-treasuries, pelo CUSIP, com valor de face, data e preco de compra.",
        ));
    }
    if treasury && !class.accepts_treasury() {
        return Err(ApiError::validation(
            "Titulo do Tesouro so cabe em Renda Fixa.",
        ));
    }
    if treasury && body.listed_on_b3 == Some(true) {
        return Err(ApiError::validation("Titulo do Tesouro nao e da B3."));
    }
    let listed_on_b3 = !treasury && b3_listing(class, body.listed_on_b3)?;
    let market = class.market_of(listed_on_b3, treasury);
    match market.unit_kind() {
        UnitKind::Value => {
            let display_name = text(
                "O nome",
                body.display_name.as_deref().unwrap_or_default(),
                120,
            )?;
            let amount =
                non_negative("O valor", body.amount.or(body.quantity).unwrap_or_default())?;
            if body.manual_price.is_some() || body.average_price.is_some() {
                return Err(ApiError::validation(
                    "Renda fixa nao tem preco por unidade; informe o valor.",
                ));
            }
            // Sem preço por unidade, o teto não se aplica: a escolha recusa.
            ceiling_choice(body.ceiling.as_ref(), class, market)?;
            let cost = match body.invested {
                None => OpeningCost::Unknown,
                Some(_) if amount.is_zero() => {
                    return Err(ApiError::validation(NO_OPENING));
                }
                Some(invested) => OpeningCost::Invested(positive("O valor aplicado", invested)?),
            };
            let new = NewAsset {
                asset_class: class,
                symbol: None,
                display_name,
                quantity: amount,
                manual_price: None,
                score_override,
                listed_on_b3,
                treasury,
                ceiling: CeilingChoice::None,
            };
            Ok((new, cost))
        }
        UnitKind::Whole | UnitKind::Fractional | UnitKind::Hundredth => {
            let symbol = body
                .symbol
                .as_deref()
                .and_then(normalize_symbol)
                .ok_or_else(|| ApiError::validation("Informe um simbolo valido, como KNRI11."))?;
            if treasury && !Bond::is_symbol(&symbol) {
                return Err(ApiError::validation(
                    "Escolha o titulo na busca: a chave dele tem a forma TD-IPCA-20350515.",
                ));
            }
            let quantity = non_negative("A quantidade", body.quantity.unwrap_or_default())?;
            // Cota inteira na B3 e nos EUA, centésimos no Tesouro: a mesma
            // regra que vale para cada lançamento do livro.
            check_for_unit(Kind::Opening, quantity, None, market.unit_kind())
                .map_err(ApiError::validation)?;
            let manual_price = body
                .manual_price
                .map(|p| positive("O preco manual", p))
                .transpose()?;
            let ceiling = ceiling_choice(body.ceiling.as_ref(), class, market)?;
            if body.invested.is_some() {
                return Err(ApiError::validation(
                    "Ativo com cotacao tem preco medio (average_price), nao valor aplicado.",
                ));
            }
            let cost = match body.average_price {
                None => OpeningCost::Unknown,
                Some(_) if quantity.is_zero() => {
                    return Err(ApiError::validation(NO_OPENING));
                }
                Some(price) => OpeningCost::AveragePrice(positive("O preco medio", price)?),
            };
            let quote = quotes.quote_now(market, &symbol).await;
            let display_name = match body
                .display_name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
            {
                Some(name) => text("O nome", name, 120)?,
                None => quote
                    .and_then(|q| q.name)
                    .unwrap_or_else(|| fallback_name(&symbol))
                    .chars()
                    .take(120)
                    .collect(),
            };
            let new = NewAsset {
                asset_class: class,
                symbol: Some(symbol),
                display_name,
                quantity,
                manual_price,
                score_override,
                listed_on_b3,
                treasury,
                ceiling,
            };
            Ok((new, cost))
        }
    }
}

/// A resposta de `POST /assets`: o ativo e quantas respostas de estudo vieram
/// junto.
#[derive(Debug, serde::Serialize)]
pub struct CreatedAssetDto {
    #[serde(flatten)]
    asset: AssetDto,
    answers_copied: u32,
}

/// Copia as respostas de estudo do símbolo para o ativo novo (as do
/// questionário dele), num lote "veio do estudo".
async fn bring_study_answers(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    asset: &crate::store::Asset,
    meta: &EventMeta,
) -> ApiResult<u32> {
    let checklists = crate::questionnaire::resolve_one(store, user, portfolio, asset)
        .await?
        .checklists();
    Ok(store
        .copy_study_to_asset(user, asset, &checklists, meta)
        .await?)
}

pub async fn update_asset(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateAssetRequest>,
) -> ApiResult<Json<AssetDto>> {
    let asset = state
        .store
        .asset(&Scope::One(portfolio), id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if asset.treasury && body.listed_on_b3 == Some(true) {
        return Err(ApiError::validation("Titulo do Tesouro nao e da B3."));
    }
    let listed_on_b3 = match body.listed_on_b3 {
        None => asset.listed_on_b3,
        requested => b3_listing(asset.asset_class, requested)?,
    };
    let market = asset.asset_class.market_of(listed_on_b3, asset.treasury);
    let kind = market.unit_kind();
    // Renda fixa por valor não tem ticker, e com ticker não tem valor
    // informado: trocar um pelo outro é outro ativo, não uma edição.
    if (kind == UnitKind::Value) != (asset.market().unit_kind() == UnitKind::Value) {
        return Err(ApiError::validation(
            "Renda fixa com ticker e renda fixa por valor sao cadastros diferentes: remova o ativo e adicione de novo.",
        ));
    }
    let quantity = match (kind, body.quantity, body.amount) {
        (UnitKind::Value, q, a) => a.or(q).map(|v| non_negative("O valor", v)).transpose()?,
        (_, Some(_), Some(_)) | (_, None, Some(_)) => {
            return Err(ApiError::validation(
                "Use quantity para ativos com cotacao.",
            ));
        }
        (_, q, None) => q.map(|v| non_negative("A quantidade", v)).transpose()?,
    };
    // Vale para a quantidade que fica: ligar a B3 num cripto com 0,5 unidade
    // pede a quantidade inteira junto.
    check_for_unit(
        Kind::Adjustment,
        quantity.unwrap_or(asset.quantity),
        None,
        kind,
    )
    .map_err(ApiError::validation)?;
    if kind == UnitKind::Value && body.manual_price.is_some_and(|p| p.is_some()) {
        return Err(ApiError::validation(
            "Renda fixa nao tem preco por unidade; informe o valor.",
        ));
    }
    let ceiling = body
        .ceiling
        .as_ref()
        .map(|request| ceiling_choice(request.as_ref(), asset.asset_class, market))
        .transpose()?;
    let patch = AssetPatch {
        listed_on_b3: body.listed_on_b3.map(|_| listed_on_b3),
        quantity,
        display_name: body
            .display_name
            .as_deref()
            .map(|n| text("O nome", n, 120))
            .transpose()?,
        manual_price: body
            .manual_price
            .map(|p| p.map(|v| positive("O preco manual", v)).transpose())
            .transpose()?,
        score_override: body
            .score_override
            .map(|s| s.map(score_value).transpose())
            .transpose()?,
        ceiling,
        tax_instrument: body.tax_instrument,
        checklist_choice: body
            .questionnaire
            .as_ref()
            .map(|code| super::questionnaire::parse_choice(asset.asset_class, code.as_deref()))
            .transpose()?,
    };
    let updated = state
        .store
        .update_asset(user.id, portfolio, id, &patch)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if let Some(answers) = body.answers {
        let answers: Vec<(Uuid, Option<bool>)> = answers.into_iter().collect();
        // As perguntas do questionário do ativo depois desta edição (a troca
        // de tipo no mesmo pedido já vale).
        let checklists =
            crate::questionnaire::resolve_one(&state.store, user.id, portfolio, &updated)
                .await?
                .checklists();
        state
            .store
            .set_answers(user.id, &updated, &checklists, &answers)
            .await?;
    }
    // Mercado novo, símbolo novo no provedor: cota já, para a resposta vir com
    // preço em vez de esperar a próxima rodada.
    if market != asset.market() {
        if let Some(symbol) = asset.symbol.as_deref() {
            state.quotes.quote_now(market, symbol).await;
        }
        state.income.prefetch(market, asset.symbol.as_deref());
        state.icons.prefetch(market, asset.symbol.as_deref());
        state.fundamentals.prefetch(market, asset.symbol.as_deref());
    }
    Ok(Json(
        asset_response(&state.store, user.id, portfolio, id).await?,
    ))
}

pub async fn delete_asset(
    State(state): State<AppState>,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    if state.store.delete_asset(portfolio, id).await? {
        // O streamer deixa de acompanhar o símbolo, se ninguém mais o tem.
        state.quotes.live().resync();
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

pub async fn add_question(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(name): ApiPath<String>,
    ApiJson(body): ApiJson<QuestionRequest>,
) -> ApiResult<impl IntoResponse> {
    let question = add_question_in(&state.store, user.id, &name, &body.prompt, None).await?;
    Ok((StatusCode::CREATED, Json(QuestionDto::from(&question))))
}

/// Criar uma pergunta, a mesma regra da tela e do assistente
/// (`manage_checklist`): o checklist pelo código (desconhecido: 404) e o
/// texto aparado, de 1 a 300 caracteres. Com `change` (o assistente), a
/// criação entra no histórico na mesma transação.
pub(crate) async fn add_question_in(
    store: &Store,
    user: Uuid,
    checklist_code: &str,
    prompt: &str,
    change: Option<&NewChange<'_>>,
) -> ApiResult<crate::store::Question> {
    let checklist = checklist(checklist_code)?;
    let prompt = text("A pergunta", prompt, 300)?;
    Ok(store.add_question(user, checklist, &prompt, change).await?)
}

pub async fn reset_checklist(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(name): ApiPath<String>,
) -> ApiResult<Json<Vec<QuestionDto>>> {
    let checklist = checklist(&name)?;
    let questions = state.store.reset_checklist(user.id, checklist).await?;
    Ok(Json(questions.iter().map(QuestionDto::from).collect()))
}

/// A resposta de `GET /checklists/{checklist}/reset-preview`.
#[derive(Debug, serde::Serialize)]
pub struct ResetPreviewDto {
    study_answers_affected: u32,
}

/// `GET /checklists/{checklist}/reset-preview`: quantas respostas de estudo o
/// "Restaurar padrão" apagaria (as perguntas saem, e as respostas com elas).
pub async fn reset_preview(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(name): ApiPath<String>,
) -> ApiResult<Json<ResetPreviewDto>> {
    let checklist = checklist(&name)?;
    let study_answers_affected = state.store.study_answers_in(user.id, checklist).await?;
    Ok(Json(ResetPreviewDto {
        study_answers_affected,
    }))
}

pub async fn update_question(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<QuestionPatchRequest>,
) -> ApiResult<Json<QuestionDto>> {
    let (question, _) = update_question_in(&state.store, user.id, id, &body, None).await?;
    Ok(Json(QuestionDto::from(&question)))
}

/// Editar uma pergunta, a mesma regra da tela e do assistente
/// (`manage_checklist`): o texto (1 a 300 caracteres) e/ou a regra (um
/// código do checklist da pergunta, ou `null` para só a pessoa responder);
/// sem nenhum dos dois, recusa. Com `change` (o assistente), a edição entra
/// no histórico na mesma transação; o `bool` diz se o texto ou a regra
/// mudou.
pub(crate) async fn update_question_in(
    store: &Store,
    user: Uuid,
    id: Uuid,
    body: &QuestionPatchRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<(crate::store::Question, bool)> {
    if body.prompt.is_none() && body.auto_rule.is_none() {
        return Err(ApiError::validation(
            "Envie o texto da pergunta (prompt) ou a regra (auto_rule).",
        ));
    }
    let prompt = body
        .prompt
        .as_deref()
        .map(|p| text("A pergunta", p, 300))
        .transpose()?;
    let rule = match &body.auto_rule {
        None => None,
        Some(None) => Some(None),
        Some(Some(code)) => {
            Some(Some(AutoRule::parse(code).ok_or_else(|| {
                ApiError::validation(format!("Regra desconhecida: {code}."))
            })?))
        }
    };
    store
        .update_question_with(user, id, prompt.as_deref(), rule, change)
        .await?
        .ok_or_else(ApiError::not_found)
}

pub async fn delete_question(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    delete_question_in(&state.store, user.id, id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Apagar uma pergunta, a mesma regra da tela e do assistente
/// (`manage_checklist`): as respostas dela saem junto. Com `change` (o
/// assistente), a ação entra no histórico na mesma transação, com o que o
/// desfazer devolve. Não existe: 404.
pub(crate) async fn delete_question_in(
    store: &Store,
    user: Uuid,
    id: Uuid,
    change: Option<&NewChange<'_>>,
) -> ApiResult<()> {
    if store.delete_question(user, id, change).await? {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

pub async fn plan(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<PlanRequest>,
) -> ApiResult<Json<super::strategy::StrategyPlanDto>> {
    // O plano pela estratégia (sem ela, o de sempre), com o efeito na meta da
    // carteira e nos objetivos. Só o cache: o plano não espera o provedor de
    // dividendos, e o aviso de quem está sem teto lê só o que está guardado.
    let planned = super::strategy::plan(
        PlanSources::of(&state),
        user.id,
        portfolio,
        body.amount,
        PlanAsk::Request(body.strategy),
    )
    .await?;
    Ok(Json(planned.dto))
}

/// O aporte registrado como a tela o manda, conferido: o valor, o caixa
/// usado (em centavos) e os itens (pelo menos um, cada ativo uma vez,
/// quantidade e preço positivos). A mesma regra da tela e do assistente
/// (`register_contribution`).
pub(crate) fn contribution_parts(
    amount: Decimal,
    cash_used: Option<Decimal>,
    raw: &[ContributionItemRequest],
) -> ApiResult<(Decimal, Decimal, Vec<NewContributionItem>)> {
    let amount = non_negative("O valor do aporte", amount)?;
    let cash_used = round_cents(non_negative(
        "O caixa usado",
        cash_used.unwrap_or(Decimal::ZERO),
    )?);
    if raw.is_empty() {
        return Err(ApiError::validation(
            "O aporte precisa de pelo menos um item.",
        ));
    }
    let mut seen: HashMap<Uuid, ()> = HashMap::new();
    let mut items = Vec::with_capacity(raw.len());
    for item in raw {
        if seen.insert(item.asset_id, ()).is_some() {
            return Err(ApiError::validation(
                "Cada ativo aparece uma vez no aporte.",
            ));
        }
        items.push(NewContributionItem {
            asset_id: item.asset_id,
            quantity: positive("A quantidade", item.quantity)?,
            unit_price: positive("O preco", item.unit_price)?,
        });
    }
    Ok((amount, cash_used, items))
}

pub async fn record_contribution(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<ContributionRequest>,
) -> ApiResult<impl IntoResponse> {
    let (amount, cash_used, items) = contribution_parts(body.amount, body.cash_used, &body.items)?;
    // A estratégia: o antes e o depois saem da carteira de antes e do que de
    // fato foi comprado, nunca de número do cliente.
    let record = match body.strategy {
        Some(request) => {
            let purchases: Vec<super::strategy::Purchase> = items
                .iter()
                .map(|i| super::strategy::Purchase {
                    asset_id: i.asset_id,
                    quantity: i.quantity,
                    value: round_cents(i.quantity * i.unit_price),
                })
                .collect();
            Some(
                super::strategy::contribution_record(
                    &state, user.id, portfolio, request, &purchases,
                )
                .await?,
            )
        }
        None => None,
    };
    let contribution = state
        .store
        .record_contribution_with(
            user.id,
            portfolio,
            amount,
            cash_used,
            &items,
            ContributionAlong {
                strategy: record.as_ref(),
                change: None,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(ContributionDto::from(&contribution)),
    ))
}

pub async fn symbols(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiQuery(query): ApiQuery<SymbolQuery>,
) -> ApiResult<Json<Vec<SymbolDto>>> {
    Ok(Json(
        search_symbols(&state.store, state.quotes.provider(), &query.query).await?,
    ))
}

/// A busca de ativo (`GET /symbols`, a da Página do ativo), que o assistente
/// também usa pelo MCP (`search_assets`): os títulos do Tesouro do banco na
/// frente e o provedor completa. Se ele cair e o Tesouro já respondeu, a
/// pessoa ainda escolhe o título.
pub(crate) async fn search_symbols(
    store: &Store,
    provider: &dyn QuoteProvider,
    query: &str,
) -> ApiResult<Vec<SymbolDto>> {
    let term = query.trim();
    if term.is_empty() || term.chars().count() > 40 {
        return Err(ApiError::validation(
            "A busca precisa ter de 1 a 40 caracteres.",
        ));
    }
    let mut found = treasury::suggestions(store, term).await?;
    match provider.search(term).await {
        Ok(matches) => found.extend(matches.into_iter().map(|m| SymbolDto {
            symbol: m.symbol,
            display_name: m.display_name,
            exchange: m.exchange,
            suggested_class: m.suggested_class,
            listed_on_b3: m.listed_on_b3,
            treasury: false,
        })),
        Err(error) => {
            tracing::warn!(error = %error, "busca de simbolo falhou");
            if found.is_empty() {
                return Err(ApiError::quote_provider_unavailable());
            }
        }
    }
    Ok(found)
}

pub async fn refresh_quotes(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<RefreshDto>> {
    if !state.take_refresh_slot(user.id).await {
        return Ok(Json(RefreshDto {
            refreshed: 0,
            failed: Vec::new(),
        }));
    }
    // Rota da pessoa: os papéis de todas as carteiras.
    let targets: Vec<(Market, String)> = state
        .store
        .assets(&state.store.person_scope(user.id).await?)
        .await?
        .into_iter()
        .filter_map(|a| {
            let market = a.market();
            a.symbol.map(|s| (market, s))
        })
        .collect();
    let report = state.quotes.refresh(&targets).await;
    Ok(Json(RefreshDto {
        refreshed: report.refreshed,
        failed: report.failed,
    }))
}
