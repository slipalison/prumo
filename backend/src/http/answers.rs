//! As respostas do questionário fora da carteira, o histórico e o
//! "Desfazer" (docs/api.md, "Respostas do questionário: estudo, histórico e
//! Desfazer"). Rotas da pessoa; nenhuma vai à rede.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::study_list::{study_list_full, study_symbol};
use super::{ApiJson, ApiPath, ApiQuery, AppState, CurrentUser};
use crate::answers::{b3_symbol, resolve_b3, resolve_us, sheet, Progress, Target};
use crate::domain::answers::{Action, Origin, Tally};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::auto_answers::Reason;
use crate::domain::sorting::{lookup, Direction, KeyEntry};
use crate::error::{ApiError, ApiResult};
use crate::follows::{self, Follow};
use crate::store::answers::{
    market_text, AnswerEvent, BatchSummary, EventMeta, Requested, UndoTarget,
};

/// Quantos dias o "lote mais novo do assistente" da página olha para trás.
const LATEST_BATCH_DAYS: i64 = 7;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/market/assets/{symbol}/answers", get(b3_answers))
        .route("/market/us/{symbol}/answers", get(us_answers))
        .route("/market/assets/{symbol}/answers/events", get(b3_events))
        .route("/market/us/{symbol}/answers/events", get(us_events))
        .route(
            "/market/assets/{symbol}/answers/{question_id}",
            put(put_b3_answer),
        )
        .route(
            "/market/us/{symbol}/answers/{question_id}",
            put(put_us_answer),
        )
        .route("/market/assets/{symbol}/answers/clear", post(clear_b3))
        .route("/market/us/{symbol}/answers/clear", post(clear_us))
        .route("/market/answers/undo", post(undo))
}

pub fn asset_in_portfolio() -> ApiError {
    ApiError {
        status: StatusCode::CONFLICT,
        code: "asset_in_portfolio",
        title: "Esse ativo esta na carteira",
        detail: "Na carteira, a resposta vai pela aba Nota do ativo.".to_owned(),
        extensions: Vec::new(),
    }
}

fn answer_changed() -> ApiError {
    ApiError {
        status: StatusCode::CONFLICT,
        code: "answer_changed",
        title: "A resposta mudou depois",
        detail: "Essa resposta ja mudou de novo depois dessa mudanca; nada foi desfeito."
            .to_owned(),
        extensions: Vec::new(),
    }
}

// ------------------------------------------------------------------ DTOs --

/// Um evento do histórico (docs/api.md, "O evento").
#[derive(Debug, Serialize)]
pub struct EventDto {
    id: Uuid,
    batch_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    scope: &'static str,
    asset_id: Option<Uuid>,
    portfolio_id: Option<Uuid>,
    market: String,
    symbol: String,
    question_id: Option<Uuid>,
    prompt: Option<String>,
    before: Option<bool>,
    after: Option<bool>,
    origin: Origin,
    action: Action,
    client_name: Option<String>,
    note: Option<String>,
    undone: bool,
}

impl From<AnswerEvent> for EventDto {
    fn from(e: AnswerEvent) -> Self {
        Self {
            scope: if e.asset_id.is_some() {
                "portfolio"
            } else {
                "study"
            },
            id: e.id,
            batch_id: e.batch_id,
            at: e.at,
            asset_id: e.asset_id,
            portfolio_id: e.portfolio_id,
            market: e.market,
            symbol: e.symbol,
            question_id: e.question_id,
            prompt: e.prompt,
            before: e.before,
            after: e.after,
            origin: e.origin,
            action: e.action,
            client_name: e.client_name,
            note: e.note,
            undone: e.undone,
        }
    }
}

/// Um lote do assistente.
#[derive(Debug, Serialize)]
pub struct BatchDto {
    batch_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    client_name: Option<String>,
    market: String,
    symbol: String,
    count: u32,
    undone: bool,
    undo_batch_id: Option<Uuid>,
}

impl From<BatchSummary> for BatchDto {
    fn from(b: BatchSummary) -> Self {
        Self {
            batch_id: b.batch_id,
            at: b.at,
            client_name: b.client_name,
            market: b.market,
            symbol: b.symbol,
            count: b.count,
            undone: b.undone,
            undo_batch_id: b.undo_batch_id,
        }
    }
}

#[derive(Debug, Serialize)]
struct AutoDto {
    answer: Option<bool>,
    reason: Option<Reason>,
    evidence: serde_json::Value,
    #[serde(with = "time::serde::rfc3339::option")]
    computed_at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize)]
struct MineDto {
    answer: bool,
    origin: Origin,
    client_name: Option<String>,
    note: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize)]
struct QuestionDto {
    question_id: Uuid,
    checklist: &'static str,
    order: u32,
    prompt: String,
    rule: Option<&'static str>,
    rule_label: Option<&'static str>,
    auto: Option<AutoDto>,
    mine: Option<MineDto>,
    effective: Option<bool>,
    last_event_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
struct RangeDto {
    min: i32,
    max: i32,
}

#[derive(Debug, Serialize)]
struct CalculableDto {
    rules: u32,
    yes: u32,
    no: u32,
    no_data: u32,
}

#[derive(Debug, Serialize)]
pub struct AnswersDto {
    symbol: String,
    market: &'static str,
    asset_class: AssetClass,
    questionnaire: &'static str,
    followed: bool,
    in_portfolio: bool,
    asset_id: Option<Uuid>,
    auto_follow_on_answer: bool,
    questions: Vec<QuestionDto>,
    counts: Tally,
    score_so_far: i32,
    full_score_range: RangeDto,
    calculable: CalculableDto,
    latest_mcp_batch: Option<BatchDto>,
    events_total: u32,
    events: Vec<EventDto>,
}

/// O andamento do questionário nas listas (seguidos e lista de estudo), com
/// a nota: o mesmo número e o mesmo intervalo da página do ativo
/// (`Tally::score` e `Tally::full_range`, os de [`AnswersDto`]).
#[derive(Debug, Serialize)]
pub struct QuestionnaireProgressDto {
    answered: u32,
    total: u32,
    unanswered: u32,
    score_so_far: i32,
    full_score_range: RangeDto,
    last_answer: Option<LastAnswerDto>,
}

#[derive(Debug, Serialize)]
struct LastAnswerDto {
    origin: Origin,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
}

impl From<&Progress> for QuestionnaireProgressDto {
    fn from(p: &Progress) -> Self {
        let (min, max) = p.tally.full_range();
        Self {
            answered: p.tally.answered,
            total: p.tally.total,
            unanswered: p.tally.unanswered,
            score_so_far: p.tally.score(),
            full_score_range: RangeDto { min, max },
            last_answer: p.last.map(|(origin, at)| LastAnswerDto { origin, at }),
        }
    }
}

fn reason_of(evidence: &serde_json::Value) -> Option<Reason> {
    serde_json::from_value(evidence.get("reason")?.clone()).ok()
}

// ----------------------------------------------------------------- leitura --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassQuery {
    class: Option<AssetClass>,
}

async fn b3_target(state: &AppState, user: Uuid, raw: &str) -> ApiResult<Target> {
    let symbol = b3_symbol(raw).ok_or_else(ApiError::not_found)?;
    resolve_b3(&state.store, user, &symbol)
        .await?
        .ok_or_else(ApiError::not_found)
}

async fn us_target(
    state: &AppState,
    user: Uuid,
    raw: &str,
    class: Option<AssetClass>,
) -> ApiResult<Target> {
    let symbol =
        study_symbol(raw).ok_or_else(|| ApiError::validation("Simbolo dos EUA invalido."))?;
    if class.is_some_and(|c| !matches!(c, AssetClass::IntlStocks | AssetClass::UsReits)) {
        return Err(ApiError::validation("A classe e intl_stocks ou us_reits."));
    }
    Ok(resolve_us(&state.store, user, &symbol, class).await?)
}

async fn answers_dto(state: &AppState, user: Uuid, t: &Target) -> ApiResult<AnswersDto> {
    let store = &state.store;
    let s = sheet(store, user, t).await?;
    let first = t.held.first().map(|h| h.asset.id);
    let last = store.last_events(user, t.market, &t.symbol, first).await?;
    let since = OffsetDateTime::now_utc() - Duration::days(LATEST_BATCH_DAYS);
    let latest = store
        .latest_mcp_batch(user, t.market, &t.symbol, since)
        .await?;
    // O questionário lê o valor de antes e o último lote daqui: sempre da
    // mudança mais nova para a mais velha (a ordem escolhida pela pessoa é a
    // do histórico, em `…/answers/events`).
    let (events, events_total) = store
        .answer_events(user, t.market, &t.symbol, Direction::Desc)
        .await?;
    let (rules, yes, no, no_data) = s.calculable();
    let (min, max) = s.tally.full_range();
    let questions = s
        .questions
        .iter()
        .map(|q| {
            let rule = q.rule();
            QuestionDto {
                question_id: q.question.id,
                checklist: q.question.checklist.as_str(),
                order: q.order,
                prompt: q.question.prompt.clone(),
                rule: rule.map(|r| r.code()),
                rule_label: rule.map(|r| r.label()),
                auto: rule.and(q.auto.as_ref()).map(|a| AutoDto {
                    answer: a.answer,
                    reason: reason_of(&a.evidence),
                    evidence: a.evidence.clone(),
                    computed_at: a.computed_at,
                }),
                mine: q.mine.as_ref().map(|m| MineDto {
                    answer: m.answer,
                    origin: m.origin,
                    client_name: m.client_name.clone(),
                    note: m.note.clone(),
                    at: m.at,
                }),
                effective: q.answered().effective(),
                last_event_id: last.get(&q.question.id).copied(),
            }
        })
        .collect();
    Ok(AnswersDto {
        symbol: t.symbol.clone(),
        market: market_text(t.market),
        asset_class: t.class,
        questionnaire: t.questionnaire.code(),
        followed: t.followed,
        in_portfolio: t.in_portfolio(),
        asset_id: first,
        auto_follow_on_answer: !t.in_portfolio() && !t.followed,
        questions,
        counts: s.tally,
        score_so_far: s.tally.score(),
        full_score_range: RangeDto { min, max },
        calculable: CalculableDto {
            rules,
            yes,
            no,
            no_data,
        },
        latest_mcp_batch: latest.map(BatchDto::from),
        events_total,
        events: events.into_iter().map(EventDto::from).collect(),
    })
}

/// `GET /market/assets/{symbol}/answers`.
async fn b3_answers(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<Json<AnswersDto>> {
    let t = b3_target(&state, user.id, &symbol).await?;
    Ok(Json(answers_dto(&state, user.id, &t).await?))
}

/// `GET /market/us/{symbol}/answers?class=`.
async fn us_answers(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
    ApiQuery(query): ApiQuery<ClassQuery>,
) -> ApiResult<Json<AnswersDto>> {
    let t = us_target(&state, user.id, &symbol, query.class).await?;
    Ok(Json(answers_dto(&state, user.id, &t).await?))
}

/// O histórico de respostas de um símbolo, na ordem pedida.
#[derive(Debug, Serialize)]
pub struct EventsDto {
    /// Até 200, por data (`at`), no sentido pedido.
    events: Vec<EventDto>,
    /// Quantas mudanças há ao todo.
    events_total: u32,
}

/// A única chave do histórico: a data, da mais nova primeiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EventSort {
    At,
}

const EVENT_KEYS: [KeyEntry<EventSort>; 1] = [("at", EventSort::At, Direction::Desc)];

/// O sentido do histórico. `sort` pode faltar: a única chave é `at`, e
/// `direction` sozinho basta.
fn events_direction(sort: Option<&str>, direction: Option<&str>) -> ApiResult<Direction> {
    let sort = sort.or(direction.map(|_| "at"));
    Ok(
        super::sorting::requested(sort, direction, |key| lookup(&EVENT_KEYS, key))?
            .map_or(Direction::Desc, |order| order.direction),
    )
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventsQuery {
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsEventsQuery {
    class: Option<AssetClass>,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

async fn events_dto(
    state: &AppState,
    user: Uuid,
    t: &Target,
    direction: Direction,
) -> ApiResult<EventsDto> {
    let (events, events_total) = state
        .store
        .answer_events(user, t.market, &t.symbol, direction)
        .await?;
    Ok(EventsDto {
        events: events.into_iter().map(EventDto::from).collect(),
        events_total,
    })
}

/// `GET /market/assets/{symbol}/answers/events?direction=`.
async fn b3_events(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
    ApiQuery(query): ApiQuery<EventsQuery>,
) -> ApiResult<Json<EventsDto>> {
    let direction = events_direction(query.sort.as_deref(), query.direction.as_deref())?;
    let t = b3_target(&state, user.id, &symbol).await?;
    Ok(Json(events_dto(&state, user.id, &t, direction).await?))
}

/// `GET /market/us/{symbol}/answers/events?class=&direction=`.
async fn us_events(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
    ApiQuery(query): ApiQuery<UsEventsQuery>,
) -> ApiResult<Json<EventsDto>> {
    let direction = events_direction(query.sort.as_deref(), query.direction.as_deref())?;
    let t = us_target(&state, user.id, &symbol, query.class).await?;
    Ok(Json(events_dto(&state, user.id, &t, direction).await?))
}

// ----------------------------------------------------------------- escrita --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerRequest {
    answer: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct AnswerResultDto {
    followed_now: bool,
    event_id: Option<Uuid>,
    batch_id: Option<Uuid>,
}

/// Segue (B3) ou põe na lista de estudo (EUA) quem ainda não está, antes de
/// gravar. `true`: passou a seguir agora.
async fn follow_first(state: &AppState, user: Uuid, t: &Target) -> ApiResult<bool> {
    if t.followed {
        return Ok(false);
    }
    let now = OffsetDateTime::now_utc();
    let followed = match t.market {
        // O alvo da B3 já saiu do universo (`resolve_b3`): fora dele, 404.
        Market::B3 => follows::follow_b3(&state.store, &state.quotes, user, &t.symbol, now, None)
            .await?
            .ok_or_else(ApiError::not_found)?,
        _ => follows::follow_us(&state.store, user, &t.symbol, t.class, now, None).await?,
    };
    match followed {
        Follow::Added => Ok(true),
        Follow::Kept => Ok(false),
        Follow::Full if t.market == Market::B3 => Err(super::market::follow_limit()),
        Follow::Full => Err(study_list_full()),
    }
}

async fn put_answer(
    state: &AppState,
    user: Uuid,
    t: &Target,
    question: Uuid,
    answer: Option<bool>,
) -> ApiResult<AnswerResultDto> {
    if t.in_portfolio() {
        return Err(asset_in_portfolio());
    }
    // A pergunta é conferida antes de seguir: pergunta errada não segue nada.
    let belongs = state
        .store
        .questions(user)
        .await?
        .iter()
        .any(|q| q.id == question && t.questionnaire.contains(q.checklist));
    if !belongs {
        return Err(ApiError::validation(
            "Essa pergunta nao e do questionario deste ativo.",
        ));
    }
    let followed_now = follow_first(state, user, t).await?;
    let batch = Uuid::new_v4();
    let events = state
        .store
        .write_study_answers(
            &t.study_key(user),
            &t.checklists(),
            &[Requested {
                question_id: question,
                answer,
                note: None,
            }],
            &EventMeta::app(OffsetDateTime::now_utc()),
            batch,
        )
        .await?;
    Ok(AnswerResultDto {
        followed_now,
        event_id: events.first().copied(),
        batch_id: (!events.is_empty()).then_some(batch),
    })
}

/// `PUT /market/assets/{symbol}/answers/{question_id}`.
async fn put_b3_answer(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath((symbol, question)): ApiPath<(String, Uuid)>,
    ApiJson(body): ApiJson<AnswerRequest>,
) -> ApiResult<Json<AnswerResultDto>> {
    let t = b3_target(&state, user.id, &symbol).await?;
    Ok(Json(
        put_answer(&state, user.id, &t, question, body.answer).await?,
    ))
}

/// `PUT /market/us/{symbol}/answers/{question_id}?class=`.
async fn put_us_answer(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath((symbol, question)): ApiPath<(String, Uuid)>,
    ApiQuery(query): ApiQuery<ClassQuery>,
    ApiJson(body): ApiJson<AnswerRequest>,
) -> ApiResult<Json<AnswerResultDto>> {
    let t = us_target(&state, user.id, &symbol, query.class).await?;
    Ok(Json(
        put_answer(&state, user.id, &t, question, body.answer).await?,
    ))
}

#[derive(Debug, Serialize)]
pub struct ClearedDto {
    cleared: u32,
    batch_id: Option<Uuid>,
}

async fn clear(state: &AppState, user: Uuid, t: &Target) -> ApiResult<ClearedDto> {
    if t.in_portfolio() {
        return Err(asset_in_portfolio());
    }
    let batch = Uuid::new_v4();
    let events = state
        .store
        .clear_study_answers(
            &t.study_key(user),
            &EventMeta::app(OffsetDateTime::now_utc()),
            batch,
        )
        .await?;
    Ok(ClearedDto {
        cleared: u32::try_from(events.len()).unwrap_or(u32::MAX),
        batch_id: (!events.is_empty()).then_some(batch),
    })
}

/// `POST /market/assets/{symbol}/answers/clear`.
async fn clear_b3(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<Json<ClearedDto>> {
    let t = b3_target(&state, user.id, &symbol).await?;
    Ok(Json(clear(&state, user.id, &t).await?))
}

/// `POST /market/us/{symbol}/answers/clear?class=`.
async fn clear_us(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
    ApiQuery(query): ApiQuery<ClassQuery>,
) -> ApiResult<Json<ClearedDto>> {
    let t = us_target(&state, user.id, &symbol, query.class).await?;
    Ok(Json(clear(&state, user.id, &t).await?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndoRequest {
    event_id: Option<Uuid>,
    batch_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct UndoDto {
    undone: u32,
    skipped: u32,
    batch_id: Option<Uuid>,
}

/// `POST /market/answers/undo`.
async fn undo(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<UndoRequest>,
) -> ApiResult<Json<UndoDto>> {
    let target = match (body.event_id, body.batch_id) {
        (Some(event), None) => UndoTarget::Event(event),
        (None, Some(batch)) => UndoTarget::Batch(batch),
        _ => {
            return Err(ApiError::validation(
                "Envie event_id ou batch_id (um dos dois).",
            ))
        }
    };
    let done = state
        .store
        .undo_answers(user.id, target, &EventMeta::app(OffsetDateTime::now_utc()))
        .await?;
    if matches!(target, UndoTarget::Event(_)) && done.undone == 0 {
        return Err(answer_changed());
    }
    Ok(Json(UndoDto {
        undone: done.undone,
        skipped: done.skipped,
        batch_id: done.batch_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflicts_have_their_codes() {
        assert_eq!(asset_in_portfolio().code, "asset_in_portfolio");
        assert_eq!(asset_in_portfolio().status, StatusCode::CONFLICT);
        assert_eq!(answer_changed().code, "answer_changed");
    }

    #[test]
    fn the_reason_is_read_from_the_evidence() {
        let evidence = serde_json::json!({ "reason": "pending" });
        assert_eq!(reason_of(&evidence), Some(Reason::Pending));
        assert_eq!(
            reason_of(&serde_json::json!({ "reason": "invented" })),
            None
        );
        assert_eq!(reason_of(&serde_json::json!({})), None);
    }

    #[test]
    fn the_history_reads_the_direction_alone() {
        assert_eq!(events_direction(None, None), Ok(Direction::Desc));
        assert_eq!(events_direction(None, Some("asc")), Ok(Direction::Asc));
        assert_eq!(events_direction(Some("at"), None), Ok(Direction::Desc));
        assert_eq!(
            events_direction(Some("at"), Some("asc")),
            Ok(Direction::Asc)
        );
        assert!(events_direction(Some("prompt"), None).is_err());
        assert!(events_direction(None, Some("up")).is_err());
    }
}
