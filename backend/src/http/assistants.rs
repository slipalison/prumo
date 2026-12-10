//! Ajustes › Assistentes de IA (docs/api.md, "Assistentes de IA (MCP)"): o
//! estado do servidor MCP, o interruptor da pessoa, os clientes e a
//! atividade. Rotas da pessoa.

use axum::extract::State;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::answers::{BatchDto, EventDto};
use super::{ApiJson, ApiPath, ApiQuery, AppState, CurrentUser};
use crate::error::{ApiError, ApiResult};
use crate::store::assistants::{AccessEntry, AssistantClient, ACCESS_LOG_DAYS};

/// Quantos lotes e quantas chamadas a atividade devolve.
const BATCHES_SHOWN: i64 = 100;
const ACCESSES_SHOWN: i64 = 200;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/settings/assistants", get(settings).put(set_access))
        .route("/settings/assistants/clients/{id}", put(block_client))
        .route("/assistants/activity", get(activity))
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

#[derive(Debug, Serialize)]
pub struct ActivityDto {
    period: Period,
    view: View,
    counts: CountsDto,
    batches: Vec<ActivityBatchDto>,
    accesses: Vec<AccessEntryDto>,
}

async fn count(state: &AppState, user: Uuid, since: Option<OffsetDateTime>) -> ApiResult<CountDto> {
    let (answers, assets) = state.store.mcp_answer_counts(user, since).await?;
    let accesses = state.store.assistant_access_count(user, since).await?;
    Ok(CountDto {
        answers,
        assets,
        accesses,
    })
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
    let (batches, accesses) = match query.view {
        View::Answers => (batches(&state, user.id, since).await?, Vec::new()),
        View::Access => (
            Vec::new(),
            state
                .store
                .assistant_access_log(user.id, since, ACCESSES_SHOWN)
                .await?
                .into_iter()
                .map(AccessEntryDto::from)
                .collect(),
        ),
    };
    Ok(Json(ActivityDto {
        period: query.period,
        view: query.view,
        counts,
        batches,
        accesses,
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
    }
}
