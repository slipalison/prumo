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
use crate::error::{ApiError, ApiResult};
use crate::mcp::changes;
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
}

#[derive(Debug, Serialize)]
struct CountDto {
    answers: u32,
    assets: u32,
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

/// Uma ação de assistente, como a tela e o assistente a leem. `before` só no
/// teto; `after` é o teto escolhido ou o saldo inicial da adição.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChangeDto {
    id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    client_name: Option<String>,
    action: &'static str,
    market: &'static str,
    symbol: String,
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
        Self {
            id: change.id,
            at: change.at,
            client_name: change.client_name.clone(),
            action: change.action.as_str(),
            market: if change.market() == Market::Us {
                "us"
            } else {
                "b3"
            },
            symbol: change.symbol.clone(),
            asset_class: change.asset_class.map(AssetClass::as_str),
            portfolio: change
                .portfolio
                .as_ref()
                .map(|(id, name)| ChangePortfolioDto {
                    id: id.as_uuid(),
                    name: name.clone(),
                }),
            before: change
                .before
                .clone()
                .filter(|_| change.action == ChangeAction::SetCeiling),
            after: change.after.clone(),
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
    let (answers, assets) = state.store.mcp_answer_counts(user, since).await?;
    let accesses = state.store.assistant_access_count(user, since).await?;
    let changes = state.store.assistant_change_count(user, since).await?;
    Ok(CountDto {
        answers,
        assets,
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
) -> ApiResult<Vec<ActivityBatchDto>> {
    let summaries = state.store.mcp_batches(user, since, BATCHES_SHOWN).await?;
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

/// `GET /assistants/activity?period=&view=`.
async fn activity(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiQuery(query): ApiQuery<ActivityQuery>,
) -> ApiResult<Json<ActivityDto>> {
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
    match query.view {
        View::Answers => dto.batches = batches(&state, user.id, since).await?,
        View::Access => {
            dto.accesses = state
                .store
                .assistant_access_log(user.id, since, ACCESSES_SHOWN)
                .await?
                .into_iter()
                .map(AccessEntryDto::from)
                .collect();
        }
        View::Changes => {
            let list = state
                .store
                .assistant_changes(user.id, since, CHANGES_SHOWN)
                .await?;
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

    fn change(action: ChangeAction) -> AssistantChange {
        AssistantChange {
            id: Uuid::from_u128(7),
            at: OffsetDateTime::UNIX_EPOCH,
            client_name: Some("Assistente".to_owned()),
            action,
            market: "b3".to_owned(),
            symbol: "FORT3".to_owned(),
            asset_class: None,
            portfolio: None,
            asset_id: None,
            before: Some(serde_json::json!({ "method": "none", "value": null })),
            after: None,
            ceiling: None,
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
    }
}
