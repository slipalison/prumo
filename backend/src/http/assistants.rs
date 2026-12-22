//! Ajustes › Assistentes de IA (docs/api.md, "Assistentes de IA (MCP)"): o
//! estado do servidor MCP, o interruptor da pessoa, os clientes, a atividade
//! e as ações dos assistentes com o "Desfazer". Rotas da pessoa.

use axum::extract::State;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::answers::{BatchDto, EventDto};
use super::{ApiJson, ApiPath, ApiQuery, AppState, CurrentUser};
use crate::domain::answers::Origin;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::{Blocked, ChangeAction, UndoSkip};
use crate::domain::sorting::{lookup, rank, sorted, Direction, KeyEntry, Order, Reading, TextKey};
use crate::error::{ApiError, ApiResult};
use crate::mcp::changes;
use crate::store::answers::BatchSummary;
use crate::store::assistant_changes::AssistantChange;
use crate::store::assistants::{AccessEntry, AssistantClient, ACCESS_LOG_DAYS};

/// Quantos lotes, chamadas e ações a atividade devolve.
const BATCHES_SHOWN: i64 = 100;
const ACCESSES_SHOWN: i64 = 200;
const CHANGES_SHOWN: i64 = 100;
/// Quantas ações a Página do ativo mostra.
const CHANGES_ON_ASSET: i64 = 20;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/settings/assistants", get(settings).put(set_access))
        .route("/settings/assistants/clients/{id}", put(block_client))
        .route("/assistants/activity", get(activity))
        .route("/assistants/changes", get(changes_on))
        .route("/assistants/changes/{id}/undo", post(undo_change))
}

#[derive(Debug, Serialize)]
struct ServerDto {
    enabled: bool,
    url: Option<String>,
    missing: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
struct AccessDto {
    enabled: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    since: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize)]
pub struct ClientDto {
    id: String,
    name: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    first_seen: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    last_seen: OffsetDateTime,
    answers: u32,
    #[serde(with = "time::serde::rfc3339::option")]
    blocked_at: Option<OffsetDateTime>,
}

impl From<AssistantClient> for ClientDto {
    fn from(c: AssistantClient) -> Self {
        Self {
            id: c.key,
            name: c.name,
            first_seen: c.first_seen,
            last_seen: c.last_seen,
            answers: c.answers,
            blocked_at: c.blocked_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SettingsDto {
    server: ServerDto,
    access: AccessDto,
    rate_limit_per_minute: u32,
    access_log_days: i64,
    clients: Vec<ClientDto>,
}

async fn settings_dto(state: &AppState, user: Uuid) -> ApiResult<SettingsDto> {
    let mcp = &state.mcp;
    let access = state.store.assistant_access(user).await?;
    let clients = state.store.assistant_clients(user).await?;
    Ok(SettingsDto {
        server: ServerDto {
            enabled: mcp.enabled(),
            url: mcp.enabled().then(|| mcp.public_url.clone()).flatten(),
            missing: mcp.missing.clone(),
        },
        access: AccessDto {
            enabled: access.enabled,
            since: access.since,
        },
        rate_limit_per_minute: mcp.writes_per_minute,
        access_log_days: ACCESS_LOG_DAYS,
        clients: clients.into_iter().map(ClientDto::from).collect(),
    })
}

/// `GET /settings/assistants`.
async fn settings(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<SettingsDto>> {
    Ok(Json(settings_dto(&state, user.id).await?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessRequest {
    access_enabled: bool,
}

/// `PUT /settings/assistants`: liga ou desliga o acesso da pessoa.
async fn set_access(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<AccessRequest>,
) -> ApiResult<Json<SettingsDto>> {
    state
        .store
        .set_assistant_access(user.id, body.access_enabled, OffsetDateTime::now_utc())
        .await?;
    Ok(Json(settings_dto(&state, user.id).await?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockRequest {
    blocked: bool,
}

/// `PUT /settings/assistants/clients/{id}`: bloqueia ou desbloqueia um
/// cliente que já entrou.
async fn block_client(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<String>,
    ApiJson(body): ApiJson<BlockRequest>,
) -> ApiResult<Json<ClientDto>> {
    let client = state
        .store
        .block_assistant_client(user.id, &id, body.blocked, OffsetDateTime::now_utc())
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(client.into()))
}

/// O período da atividade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum Period {
    #[default]
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "all")]
    All,
}

impl Period {
    fn since(self, now: OffsetDateTime) -> Option<OffsetDateTime> {
        match self {
            Period::Week => Some(now - Duration::days(7)),
            Period::Month => Some(now - Duration::days(30)),
            Period::All => None,
        }
    }
}

/// O que a atividade mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    Answers,
    Access,
    Changes,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityQuery {
    #[serde(default)]
    period: Period,
    #[serde(default)]
    view: View,
    /// A chave da lista da `view` pedida (`docs/api.md`): a de outra visão é
    /// recusada.
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

/// Por onde os lotes ordenam (`view=answers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BatchSort {
    /// O começo do lote.
    At,
    /// O nome do assistente; sem nome (a tela escreve "assistente via MCP")
    /// vai para o fim, como em todas as visões.
    Client,
    Symbol,
    /// Respostas no lote.
    Count,
}

/// Por onde as chamadas ordenam (`view=access`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccessSort {
    At,
    Client,
    Symbol,
    Outcome,
}

/// Por onde as ações ordenam (`view=changes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeSort {
    At,
    Client,
    Symbol,
    Action,
}

const BATCH_KEYS: [KeyEntry<BatchSort>; 4] = [
    ("at", BatchSort::At, Direction::Desc),
    ("client", BatchSort::Client, Direction::Asc),
    ("symbol", BatchSort::Symbol, Direction::Asc),
    ("count", BatchSort::Count, Direction::Desc),
];

const ACCESS_KEYS: [KeyEntry<AccessSort>; 4] = [
    ("at", AccessSort::At, Direction::Desc),
    ("client", AccessSort::Client, Direction::Asc),
    ("symbol", AccessSort::Symbol, Direction::Asc),
    ("outcome", AccessSort::Outcome, Direction::Asc),
];

const CHANGE_KEYS: [KeyEntry<ChangeSort>; 4] = [
    ("at", ChangeSort::At, Direction::Desc),
    ("client", ChangeSort::Client, Direction::Asc),
    ("symbol", ChangeSort::Symbol, Direction::Asc),
    ("action", ChangeSort::Action, Direction::Asc),
];

/// A ordem em que o banco devolve cada lista (a de sem `sort`, e a padrão
/// da tela): do mais novo. Lotes `min(at) desc, batch_id`; acessos `at desc,
/// id`; ações `at desc, id`.
const NEWEST_BATCHES: Order<BatchSort> = Order {
    key: BatchSort::At,
    direction: Direction::Desc,
};
const NEWEST_ACCESSES: Order<AccessSort> = Order {
    key: AccessSort::At,
    direction: Direction::Desc,
};
const NEWEST_CHANGES: Order<ChangeSort> = Order {
    key: ChangeSort::At,
    direction: Direction::Desc,
};

/// Como ler a lista da visão: cada visão tem as suas chaves, e a de outra
/// visão é recusada. Na ordem do banco (sem `sort`, ou `at` do mais novo), o
/// teto sai do SQL; outra ordem lê o período inteiro e corta depois.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivityOrder {
    Answers(Reading<BatchSort>),
    Access(Reading<AccessSort>),
    Changes(Reading<ChangeSort>),
}

impl ActivityOrder {
    fn of(query: &ActivityQuery) -> ApiResult<Self> {
        let (sort, direction) = (query.sort.as_deref(), query.direction.as_deref());
        Ok(match query.view {
            View::Answers => Self::Answers(Reading::of(
                super::sorting::requested(sort, direction, |k| lookup(&BATCH_KEYS, k))?,
                NEWEST_BATCHES,
                BATCHES_SHOWN,
            )),
            View::Access => Self::Access(Reading::of(
                super::sorting::requested(sort, direction, |k| lookup(&ACCESS_KEYS, k))?,
                NEWEST_ACCESSES,
                ACCESSES_SHOWN,
            )),
            View::Changes => Self::Changes(Reading::of(
                super::sorting::requested(sort, direction, |k| lookup(&CHANGE_KEYS, k))?,
                NEWEST_CHANGES,
                CHANGES_SHOWN,
            )),
        })
    }
}

/// O resultado na ordem "pede atenção primeiro": a falha e as recusas, um
/// código que esta lista não conhece logo antes do `ok`, e o `ok` por último.
const OUTCOME_ORDER: [&str; 9] = [
    "failed",
    "refused_blocked",
    "refused_disabled",
    "refused_rate_limit",
    "refused_not_followed",
    "refused_not_held",
    "refused_ambiguous",
    "refused_not_found",
    "refused_invalid",
];

fn outcome_rank(outcome: &str) -> usize {
    match rank(&OUTCOME_ORDER, &outcome) {
        Some(position) => position,
        None if outcome == "ok" => OUTCOME_ORDER.len() + 1,
        None => OUTCOME_ORDER.len(),
    }
}

/// O tipo de mudança na ordem em que as frases da tela começam: "Entrou na
/// carteira", "Entrou nos seus seguidos", "Saiu…", "Teto…" e, depois, a
/// gestão da carteira: "Carteira criada", "Carteira editada", "Metas por
/// classe", "Lançamento…", "Aporte registrado", "Transferência" e
/// "Importação da B3"; por fim, as da 0089, na ordem do menu: objetivos,
/// proventos, IR, titulares, ajustes, filtros e perguntas. A ação de uma
/// versão mais nova (fora da lista) vai para o fim.
const ACTION_ORDER: [ChangeAction; 36] = [
    ChangeAction::AddAsset,
    ChangeAction::Follow,
    ChangeAction::Unfollow,
    ChangeAction::SetCeiling,
    ChangeAction::CreatePortfolio,
    ChangeAction::UpdatePortfolio,
    ChangeAction::SetClassTargets,
    ChangeAction::AddTransaction,
    ChangeAction::UpdateTransaction,
    ChangeAction::DeleteTransaction,
    ChangeAction::RegisterContribution,
    ChangeAction::TransferPosition,
    ChangeAction::B3Import,
    ChangeAction::CreateObjective,
    ChangeAction::UpdateObjective,
    ChangeAction::DeleteObjective,
    ChangeAction::SetObjectiveStrategy,
    ChangeAction::AddIncome,
    ChangeAction::UpdateIncome,
    ChangeAction::DeleteIncome,
    ChangeAction::SetDarfPaid,
    ChangeAction::SetWithholding,
    ChangeAction::SetCarryforward,
    ChangeAction::CreateTaxpayer,
    ChangeAction::RenameTaxpayer,
    ChangeAction::SetAssetLimit,
    ChangeAction::SetAnalysisRules,
    ChangeAction::SetIncomeAuto,
    ChangeAction::SetAlerts,
    ChangeAction::SetBasketSettings,
    ChangeAction::SetSeal,
    ChangeAction::SaveScreen,
    ChangeAction::DeleteScreen,
    ChangeAction::AddQuestion,
    ChangeAction::UpdateQuestion,
    ChangeAction::DeleteQuestion,
];

fn client_key(name: Option<&str>) -> Option<TextKey> {
    name.and_then(TextKey::of)
}

/// Os lotes na ordem pedida; o empate fica na de hoje.
fn sorted_batches(list: Vec<BatchSummary>, order: Order<BatchSort>) -> Vec<BatchSummary> {
    let direction = order.direction;
    match order.key {
        BatchSort::At => sorted(list, direction, |b| Some(b.at)),
        BatchSort::Client => sorted(list, direction, |b| client_key(b.client_name.as_deref())),
        BatchSort::Symbol => sorted(list, direction, |b| TextKey::of(&b.symbol)),
        BatchSort::Count => sorted(list, direction, |b| Some(b.count)),
    }
}

/// As chamadas na ordem pedida; o empate fica na de hoje.
fn sorted_accesses(list: Vec<AccessEntry>, order: Order<AccessSort>) -> Vec<AccessEntry> {
    let direction = order.direction;
    match order.key {
        AccessSort::At => sorted(list, direction, |e| Some(e.at)),
        AccessSort::Client => sorted(list, direction, |e| client_key(e.client_name.as_deref())),
        AccessSort::Symbol => sorted(list, direction, |e| {
            e.symbol.as_deref().and_then(TextKey::of)
        }),
        AccessSort::Outcome => sorted(list, direction, |e| Some(outcome_rank(&e.outcome))),
    }
}

/// As ações na ordem pedida; o empate fica na de hoje.
fn sorted_changes(list: Vec<AssistantChange>, order: Order<ChangeSort>) -> Vec<AssistantChange> {
    let direction = order.direction;
    match order.key {
        ChangeSort::At => sorted(list, direction, |c| Some(c.at)),
        ChangeSort::Client => sorted(list, direction, |c| client_key(c.client_name.as_deref())),
        ChangeSort::Symbol => sorted(list, direction, |c| {
            c.symbol.as_deref().and_then(TextKey::of)
        }),
        ChangeSort::Action => sorted(list, direction, |c| rank(&ACTION_ORDER, &c.action)),
    }
}

fn cut<T>(mut list: Vec<T>, shown: i64) -> Vec<T> {
    list.truncate(usize::try_from(shown).unwrap_or(usize::MAX));
    list
}

#[derive(Debug, Serialize)]
struct CountDto {
    answers: u32,
    assets: u32,
    /// Os lotes de respostas do período, sem o teto de [`BATCHES_SHOWN`]: o
    /// tamanho inteiro da lista de `view=answers`.
    batches: u32,
    accesses: u32,
    changes: u32,
}

#[derive(Debug, Serialize)]
struct CountsDto {
    #[serde(rename = "7d")]
    week: CountDto,
    #[serde(rename = "30d")]
    month: CountDto,
    all: CountDto,
}

#[derive(Debug, Serialize)]
struct ActivityBatchDto {
    #[serde(flatten)]
    batch: BatchDto,
    events: Vec<EventDto>,
}

#[derive(Debug, Serialize)]
struct AccessEntryDto {
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    client_name: Option<String>,
    tool: String,
    market: Option<String>,
    symbol: Option<String>,
    outcome: String,
    count: Option<i32>,
}

impl From<AccessEntry> for AccessEntryDto {
    fn from(e: AccessEntry) -> Self {
        Self {
            at: e.at,
            client_name: e.client_name,
            tool: e.tool,
            market: e.market,
            symbol: e.symbol,
            outcome: e.outcome,
            count: e.count,
        }
    }
}

/// A carteira de uma ação.
#[derive(Debug, Clone, Serialize, PartialEq)]
struct ChangePortfolioDto {
    id: Uuid,
    name: String,
}

/// Quando e por onde uma ação foi desfeita.
#[derive(Debug, Clone, Serialize, PartialEq)]
struct UndoneDto {
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    origin: &'static str,
}

/// Uma ação de assistente, como a tela e o assistente a leem. `before` no
/// teto e nas ações que trocam o que havia (editar carteira, metas, editar e
/// apagar lançamento); `after` é o teto escolhido, o saldo inicial da adição
/// ou o que a ação deixou. Sem mercado e símbolo: a ação na carteira e o
/// aporte de mais de um ativo.
/// A ação de uma versão mais nova vem com o código dela, o mercado e o
/// símbolo como estão (talvez nulos), sem antes nem depois, e nunca se desfaz.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChangeDto {
    id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    client_name: Option<String>,
    action: String,
    market: Option<String>,
    symbol: Option<String>,
    asset_class: Option<&'static str>,
    portfolio: Option<ChangePortfolioDto>,
    before: Option<Value>,
    after: Option<Value>,
    undone: Option<UndoneDto>,
    can_undo: bool,
    blocked: Option<&'static str>,
}

impl ChangeDto {
    /// A ação com o motivo de hoje para não se desfazer (`None`: desfaz, ou
    /// já desfeita).
    pub fn new(change: &AssistantChange, blocked: Option<Blocked>) -> Self {
        let undone = change.undone.map(|(at, origin)| UndoneDto {
            at,
            origin: origin.as_str(),
        });
        let blocked = blocked.filter(|_| undone.is_none());
        let known = change.action != ChangeAction::Unknown;
        Self {
            id: change.id,
            at: change.at,
            client_name: change.client_name.clone(),
            action: change.code.clone(),
            market: change.market.clone(),
            symbol: change.symbol.clone(),
            asset_class: change.asset_class.map(AssetClass::as_str),
            portfolio: change
                .portfolio
                .as_ref()
                .map(|(id, name)| ChangePortfolioDto {
                    id: id.as_uuid(),
                    name: name.clone(),
                }),
            before: change.before.clone().filter(|_| {
                !matches!(
                    change.action,
                    ChangeAction::Follow
                        | ChangeAction::Unfollow
                        | ChangeAction::AddAsset
                        | ChangeAction::Unknown
                )
            }),
            after: change.after.clone().filter(|_| known),
            can_undo: undone.is_none() && blocked.is_none(),
            undone,
            blocked: blocked.map(Blocked::as_str),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ActivityDto {
    period: Period,
    view: View,
    counts: CountsDto,
    batches: Vec<ActivityBatchDto>,
    accesses: Vec<AccessEntryDto>,
    changes: Vec<ChangeDto>,
}

async fn count(state: &AppState, user: Uuid, since: Option<OffsetDateTime>) -> ApiResult<CountDto> {
    let answers = state.store.mcp_answer_counts(user, since).await?;
    let accesses = state.store.assistant_access_count(user, since).await?;
    let changes = state.store.assistant_change_count(user, since).await?;
    Ok(CountDto {
        answers: answers.answers,
        assets: answers.assets,
        batches: answers.batches,
        accesses,
        changes,
    })
}

/// As ações com o estado de hoje.
async fn change_dtos(
    state: &AppState,
    user: Uuid,
    list: &[AssistantChange],
) -> ApiResult<Vec<ChangeDto>> {
    Ok(changes::change_dtos(&state.store, user, list).await?)
}

async fn batches(
    state: &AppState,
    user: Uuid,
    since: Option<OffsetDateTime>,
    reading: Reading<BatchSort>,
) -> ApiResult<Vec<ActivityBatchDto>> {
    let mut summaries = state.store.mcp_batches(user, since, reading.limit).await?;
    if let Some(order) = reading.order {
        summaries = cut(sorted_batches(summaries, order), BATCHES_SHOWN);
    }
    let ids: Vec<Uuid> = summaries.iter().map(|b| b.batch_id).collect();
    let mut events = state.store.batch_events(user, &ids).await?;
    Ok(summaries
        .into_iter()
        .map(|summary| {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut events)
                .into_iter()
                .partition(|e| e.batch_id == summary.batch_id);
            events = rest;
            ActivityBatchDto {
                batch: summary.into(),
                events: mine.into_iter().map(EventDto::from).collect(),
            }
        })
        .collect())
}

/// `GET /assistants/activity?period=&view=&sort=&direction=`.
async fn activity(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiQuery(query): ApiQuery<ActivityQuery>,
) -> ApiResult<Json<ActivityDto>> {
    let order = ActivityOrder::of(&query)?;
    let now = OffsetDateTime::now_utc();
    let counts = CountsDto {
        week: count(&state, user.id, Period::Week.since(now)).await?,
        month: count(&state, user.id, Period::Month.since(now)).await?,
        all: count(&state, user.id, None).await?,
    };
    let since = query.period.since(now);
    let mut dto = ActivityDto {
        period: query.period,
        view: query.view,
        counts,
        batches: Vec::new(),
        accesses: Vec::new(),
        changes: Vec::new(),
    };
    match order {
        ActivityOrder::Answers(reading) => {
            dto.batches = batches(&state, user.id, since, reading).await?;
        }
        ActivityOrder::Access(reading) => {
            let mut list = state
                .store
                .assistant_access_log(user.id, since, reading.limit)
                .await?;
            if let Some(order) = reading.order {
                list = cut(sorted_accesses(list, order), ACCESSES_SHOWN);
            }
            dto.accesses = list.into_iter().map(AccessEntryDto::from).collect();
        }
        ActivityOrder::Changes(reading) => {
            let mut list = state
                .store
                .assistant_changes(user.id, since, reading.limit)
                .await?;
            if let Some(order) = reading.order {
                list = cut(sorted_changes(list, order), CHANGES_SHOWN);
            }
            dto.changes = change_dtos(&state, user.id, &list).await?;
        }
    }
    Ok(Json(dto))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangesQuery {
    market: String,
    symbol: String,
}

/// `GET /assistants/changes?market=&symbol=`: as ações num ativo, da mais
/// nova (a Página do ativo).
async fn changes_on(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiQuery(query): ApiQuery<ChangesQuery>,
) -> ApiResult<Json<Vec<ChangeDto>>> {
    let market = match query.market.as_str() {
        "b3" => Market::B3,
        "us" => Market::Us,
        _ => return Err(ApiError::validation("O mercado e b3 ou us.")),
    };
    let symbol = query.symbol.trim().to_ascii_uppercase();
    if symbol.is_empty() || symbol.len() > 20 {
        return Err(ApiError::validation(
            "Informe o simbolo (ate 20 caracteres).",
        ));
    }
    let list = state
        .store
        .assistant_changes_on(user.id, market, &symbol, CHANGES_ON_ASSET)
        .await?;
    Ok(Json(change_dtos(&state, user.id, &list).await?))
}

/// A resposta do desfazer.
#[derive(Debug, Serialize)]
pub struct UndoChangeDto {
    undone: bool,
    reason: Option<&'static str>,
    change: ChangeDto,
}

/// `POST /assistants/changes/{id}/undo`: desfaz pela tela uma ação de
/// assistente, se a regra deixa (docs/mcp.md, "Desfazer").
async fn undo_change(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<Json<UndoChangeDto>> {
    let report = changes::undo(
        &state.store,
        &state.quotes,
        user.id,
        id,
        Origin::App,
        OffsetDateTime::now_utc(),
    )
    .await?
    .ok_or_else(ApiError::not_found)?;
    Ok(Json(UndoChangeDto {
        undone: report.undone,
        reason: report.skip.map(UndoSkip::as_str),
        change: ChangeDto::new(&report.change, report.blocked),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_period_reads_as_the_chips() {
        let now = OffsetDateTime::now_utc();
        assert_eq!(Period::Week.since(now), Some(now - Duration::days(7)));
        assert_eq!(Period::All.since(now), None);
        let query: ActivityQuery = serde_json::from_str(r#"{"period":"30d"}"#).unwrap();
        assert_eq!(query.period, Period::Month);
        assert_eq!(query.view, View::Answers);
        assert!(serde_json::from_str::<ActivityQuery>(r#"{"period":"1y"}"#).is_err());
        let query: ActivityQuery = serde_json::from_str(r#"{"view":"changes"}"#).unwrap();
        assert_eq!(query.view, View::Changes);
    }

    fn order(query: &str) -> ApiResult<ActivityOrder> {
        ActivityOrder::of(&serde_json::from_str(query).unwrap())
    }

    /// Outra ordem: o período inteiro, ordenado em memória antes do corte.
    fn in_memory<K>(order: Order<K>) -> Reading<K> {
        Reading {
            limit: None,
            order: Some(order),
        }
    }

    /// A ordem do banco: o teto no SQL.
    fn cut_in_sql<K>(shown: i64) -> Reading<K> {
        Reading {
            limit: Some(shown),
            order: None,
        }
    }

    #[test]
    fn each_view_has_its_own_keys() {
        assert_eq!(
            order(r#"{"view":"access","sort":"outcome"}"#),
            Ok(ActivityOrder::Access(in_memory(Order {
                key: AccessSort::Outcome,
                direction: Direction::Asc
            })))
        );
        assert!(order(r#"{"view":"changes","sort":"outcome"}"#).is_err());
        assert!(order(r#"{"sort":"action"}"#).is_err());
        assert_eq!(
            order(r#"{"sort":"count"}"#),
            Ok(ActivityOrder::Answers(in_memory(Order {
                key: BatchSort::Count,
                direction: Direction::Desc
            })))
        );
        assert_eq!(
            order(r#"{"view":"changes","sort":"at","direction":"asc"}"#),
            Ok(ActivityOrder::Changes(in_memory(Order {
                key: ChangeSort::At,
                direction: Direction::Asc
            })))
        );
        assert_eq!(
            order(r#"{"view":"changes"}"#),
            Ok(ActivityOrder::Changes(cut_in_sql(CHANGES_SHOWN)))
        );
        assert!(order(r#"{"direction":"asc"}"#).is_err());
    }

    #[test]
    fn the_newest_first_of_each_view_keeps_the_cap_in_sql() {
        for period in ["7d", "30d", "all"] {
            for sort in [
                String::new(),
                r#","sort":"at""#.to_owned(),
                r#","sort":"at","direction":"desc""#.to_owned(),
            ] {
                let query =
                    |view: &str| format!(r#"{{"period":"{period}","view":"{view}"{sort}}}"#);
                assert_eq!(
                    order(&query("answers")),
                    Ok(ActivityOrder::Answers(cut_in_sql(BATCHES_SHOWN))),
                    "{period} {sort}"
                );
                assert_eq!(
                    order(&query("access")),
                    Ok(ActivityOrder::Access(cut_in_sql(ACCESSES_SHOWN))),
                    "{period} {sort}"
                );
                assert_eq!(
                    order(&query("changes")),
                    Ok(ActivityOrder::Changes(cut_in_sql(CHANGES_SHOWN))),
                    "{period} {sort}"
                );
            }
        }
    }

    #[test]
    fn failures_and_refusals_come_before_ok_and_an_unknown_code_just_before_it() {
        assert_eq!(outcome_rank("failed"), 0);
        assert!(outcome_rank("refused_invalid") < outcome_rank("refused_new_code"));
        assert!(outcome_rank("refused_new_code") < outcome_rank("ok"));
        let mut changes: Vec<AssistantChange> =
            ChangeAction::ALL.into_iter().rev().map(change).collect();
        changes = sorted_changes(
            changes,
            Order {
                key: ChangeSort::Action,
                direction: Direction::Asc,
            },
        );
        let actions: Vec<ChangeAction> = changes.iter().map(|c| c.action).collect();
        assert_eq!(actions, ACTION_ORDER);
        // A de uma versão mais nova vai para o fim, e sem símbolo também.
        let mut newer = change(ChangeAction::Unknown);
        newer.symbol = None;
        let sorted = sorted_changes(
            vec![newer.clone(), change(ChangeAction::Follow)],
            Order {
                key: ChangeSort::Action,
                direction: Direction::Asc,
            },
        );
        assert_eq!(sorted[1].action, ChangeAction::Unknown);
        let sorted = sorted_changes(
            vec![newer, change(ChangeAction::Follow)],
            Order {
                key: ChangeSort::Symbol,
                direction: Direction::Asc,
            },
        );
        assert_eq!(sorted[1].symbol, None);
    }

    fn change(action: ChangeAction) -> AssistantChange {
        AssistantChange {
            id: Uuid::from_u128(7),
            at: OffsetDateTime::UNIX_EPOCH,
            client_name: Some("Assistente".to_owned()),
            action,
            code: action.as_str().to_owned(),
            market: Some("b3".to_owned()),
            symbol: Some("FORT3".to_owned()),
            asset_class: None,
            portfolio: None,
            asset_id: None,
            before: Some(serde_json::json!({ "method": "none", "value": null })),
            after: None,
            ceiling: None,
            state: None,
            undone: None,
        }
    }

    #[test]
    fn a_change_says_whether_it_undoes() {
        let open = ChangeDto::new(&change(ChangeAction::Follow), None);
        assert!(open.can_undo);
        assert_eq!(open.blocked, None);
        assert_eq!(open.before, None, "before é só do teto");
        let ceiling = ChangeDto::new(
            &change(ChangeAction::SetCeiling),
            Some(Blocked::ChangedLater),
        );
        assert!(!ceiling.can_undo);
        assert_eq!(ceiling.blocked, Some("changed_later"));
        assert!(ceiling.before.is_some());
        let mut undone = change(ChangeAction::Unfollow);
        undone.undone = Some((OffsetDateTime::UNIX_EPOCH, Origin::App));
        let dto = ChangeDto::new(&undone, Some(Blocked::Limit));
        assert!(!dto.can_undo);
        assert_eq!(dto.blocked, None, "a desfeita não tem motivo");
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["undone"]["origin"], "app");
        assert_eq!(json["market"], "b3");
        // A ação na carteira não tem ativo: mercado e símbolo nulos; o antes
        // vai junto.
        let mut targets = change(ChangeAction::SetClassTargets);
        targets.market = None;
        targets.symbol = None;
        let json = serde_json::to_value(ChangeDto::new(&targets, None)).unwrap();
        assert_eq!(json["market"], serde_json::Value::Null);
        assert_eq!(json["symbol"], serde_json::Value::Null);
        assert!(json["before"].is_object());
    }

    #[test]
    fn a_change_of_a_newer_version_reads_with_its_code_and_never_undoes() {
        let mut newer = change(ChangeAction::Unknown);
        newer.code = "future_wallet_action".to_owned();
        newer.market = None;
        newer.symbol = None;
        newer.after = Some(serde_json::json!({ "name": "Reserva" }));
        let dto = ChangeDto::new(&newer, Some(Blocked::NewerVersion));
        assert!(!dto.can_undo);
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["action"], "future_wallet_action");
        assert_eq!(json["market"], Value::Null);
        assert_eq!(json["symbol"], Value::Null);
        assert_eq!(json["before"], Value::Null);
        assert_eq!(json["after"], Value::Null, "o depois é de outra versão");
        assert_eq!(json["blocked"], "newer_version");
    }
}
