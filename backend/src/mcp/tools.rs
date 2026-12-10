//! As ferramentas do MCP (docs/mcp.md, "Ferramentas"): o catálogo (nomes em
//! inglês, descrições em português) e o que cada uma faz. Só lê e grava o
//! questionário; nada da carteira (posição, valor, lançamento) sai daqui, e o
//! texto de fora (nome de empresa, setor) vai curto e numa linha.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rmcp::model::{CallToolResult, ContentBlock, JsonObject, Tool, ToolAnnotations};
use rust_decimal::prelude::ToPrimitive;
use serde::Deserialize;
use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::answers::{b3_symbol, resolve_b3, resolve_us, sheet, Progress, Sheet, Target};
use crate::domain::answers::{
    clean_note, parse_answer, short_text, Answered, Client, Origin, Tally,
};
use crate::domain::asset_class::Market;
use crate::domain::portfolio::Scope;
use crate::service;
use crate::store::answers::{
    market_text, study_symbol_ok, EventMeta, PortfolioWrite, Requested, UndoTarget,
};
use crate::store::{Store, StoreError};

/// Quantas respostas uma chamada de `answer_questions` aceita.
pub const MAX_ANSWERS: usize = 50;
/// O tamanho máximo do texto de fora (nome, setor) numa resposta.
const OUTSIDE_TEXT_MAX: usize = 120;

/// As ferramentas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolName {
    ListFollowedAssets,
    GetAssetProfile,
    GetQuestionnaire,
    AnswerQuestions,
    UndoLastBatch,
}

impl ToolName {
    pub const ALL: [ToolName; 5] = [
        ToolName::ListFollowedAssets,
        ToolName::GetAssetProfile,
        ToolName::GetQuestionnaire,
        ToolName::AnswerQuestions,
        ToolName::UndoLastBatch,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ToolName::ListFollowedAssets => "list_followed_assets",
            ToolName::GetAssetProfile => "get_asset_profile",
            ToolName::GetQuestionnaire => "get_questionnaire",
            ToolName::AnswerQuestions => "answer_questions",
            ToolName::UndoLastBatch => "undo_last_batch",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == name)
    }

    /// Grava (conta no limite de escritas).
    pub fn writes(self) -> bool {
        matches!(self, ToolName::AnswerQuestions | ToolName::UndoLastBatch)
    }
}

fn schema(value: Value) -> Arc<JsonObject> {
    match value {
        Value::Object(map) => Arc::new(map),
        _ => Arc::new(JsonObject::new()),
    }
}

fn asset_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "symbol": {
                "type": "string",
                "description": "O código do ativo: da B3 (ex.: um código de ação ou FII) ou dos EUA."
            },
            "market": {
                "type": "string", "enum": ["b3", "us"],
                "description": "O mercado. Sem ele, código no formato da B3 é da B3; o resto, dos EUA."
            }
        },
        "required": ["symbol"]
    })
}

fn read_only(title: &str) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(true)
        .destructive(false)
        .idempotent(true)
        .open_world(false)
}

/// O catálogo, como `tools/list` devolve.
pub fn catalog() -> Vec<Tool> {
    let answer_item = json!({
        "type": "object",
        "properties": {
            "question_id": { "type": "string", "format": "uuid",
                             "description": "O id da pergunta, de get_questionnaire." },
            "answer": { "type": "string", "enum": ["yes", "no", "clear"],
                        "description": "Sim, Não, ou clear para tirar a resposta." },
            "note": { "type": "string", "maxLength": 280,
                      "description": "Opcional: o motivo em uma frase, texto simples (até 280 caracteres)." }
        },
        "required": ["question_id", "answer"]
    });
    let mut answer_schema = asset_schema();
    answer_schema["properties"]["answers"] = json!({
        "type": "array", "minItems": 1, "maxItems": MAX_ANSWERS, "items": answer_item,
        "description": "As respostas, uma por pergunta (até 50). Todas viram um lote só, que se desfaz de uma vez."
    });
    answer_schema["required"] = json!(["symbol", "answers"]);
    vec![
        Tool::new(
            ToolName::ListFollowedAssets.as_str(),
            "Lista os ativos que a pessoa segue (B3), os da lista de estudo (EUA) e os da \
             carteira que têm questionário, com o andamento do questionário de cada um \
             (respondidas pela pessoa, pelo dado público e sem resposta). Não traz \
             quantidade, valor nem nada da carteira.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Ativos seguidos")
        .with_annotations(read_only("Ativos seguidos")),
        Tool::new(
            ToolName::GetAssetProfile.as_str(),
            "O perfil resumido de um ativo seguido, da lista de estudo ou da carteira: nome, \
             tipo, setor, preço de fechamento e os indicadores do rastreador (B3). Sem \
             notícias e sem dados da carteira.",
            schema(asset_schema()),
        )
        .with_title("Perfil do ativo")
        .with_annotations(read_only("Perfil do ativo")),
        Tool::new(
            ToolName::GetQuestionnaire.as_str(),
            "O questionário da pessoa para um ativo: cada pergunta com o id, a resposta do \
             dado público (com a evidência) e a resposta da pessoa (com quem deu: na tela ou \
             via MCP). A resposta da pessoa vence a do dado.",
            schema(asset_schema()),
        )
        .with_title("Questionário do ativo")
        .with_annotations(read_only("Questionário do ativo")),
        Tool::new(
            ToolName::AnswerQuestions.as_str(),
            "Responde perguntas do questionário de um ativo seguido, da lista de estudo ou \
             da carteira: Sim, Não ou limpar, com uma nota curta opcional. Num ativo da \
             carteira, a resposta muda a nota do aporte. Tudo fica no histórico do Prumo, \
             num lote que se desfaz (undo_last_batch, ou o Desfazer na Página do ativo).",
            schema(answer_schema),
        )
        .with_title("Responder o questionário")
        .with_annotations(
            ToolAnnotations::with_title("Responder o questionário")
                .read_only(false)
                .destructive(false)
                .idempotent(true)
                .open_world(false),
        ),
        Tool::new(
            ToolName::UndoLastBatch.as_str(),
            "Desfaz o último lote de respostas dado por assistente nesta conta (o mais novo \
             ainda não desfeito). Uma resposta que a pessoa mudou depois fica como está.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Desfazer o último lote")
        .with_annotations(
            ToolAnnotations::with_title("Desfazer o último lote")
                .read_only(false)
                .destructive(false)
                .idempotent(false)
                .open_world(false),
        ),
    ]
}

/// O que uma ferramenta precisa.
pub struct Ctx<'a> {
    pub store: &'a Store,
    pub user: Uuid,
    pub client: &'a Client,
    pub app_url: Option<&'a str>,
    pub now: OffsetDateTime,
}

/// Por que a ferramenta não fez: o código do registro e a frase para o
/// assistente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub outcome: &'static str,
    pub message: String,
}

impl Refusal {
    pub fn new(outcome: &'static str, message: impl Into<String>) -> Self {
        Self {
            outcome,
            message: message.into(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new("refused_invalid", message)
    }
}

impl From<StoreError> for Refusal {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Invalid(detail) => {
                Refusal::invalid(format!("O Prumo recusou o pedido: {detail}."))
            }
            other => {
                tracing::error!(error = %other, "ferramenta do MCP falhou no banco");
                Refusal::new(
                    "failed",
                    "Não deu para falar com o Prumo agora. Tente de novo em instantes.",
                )
            }
        }
    }
}

/// O resultado de uma chamada, com o que vai para o registro.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub result: Result<Value, Refusal>,
    pub market: Option<String>,
    pub symbol: Option<String>,
    pub count: Option<u32>,
    pub batch_id: Option<Uuid>,
}

impl Outcome {
    pub fn refused(refusal: Refusal) -> Self {
        Self {
            result: Err(refusal),
            market: None,
            symbol: None,
            count: None,
            batch_id: None,
        }
    }

    fn ok(value: Value) -> Self {
        Self {
            result: Ok(value),
            market: None,
            symbol: None,
            count: None,
            batch_id: None,
        }
    }

    fn about(mut self, market: Market, symbol: &str) -> Self {
        self.market = Some(market_text(market).to_owned());
        self.symbol = Some(symbol.to_owned());
        self
    }

    /// O `outcome` do registro.
    pub fn code(&self) -> &'static str {
        match &self.result {
            Ok(_) => "ok",
            Err(refusal) => refusal.outcome,
        }
    }

    pub fn into_result(self) -> CallToolResult {
        match self.result {
            Ok(value) => CallToolResult::structured(value),
            Err(refusal) => CallToolResult::error(vec![ContentBlock::text(refusal.message)]),
        }
    }
}

fn args<T: for<'de> Deserialize<'de>>(arguments: &JsonObject) -> Result<T, Refusal> {
    serde_json::from_value(Value::Object(arguments.clone())).map_err(|error| {
        Refusal::invalid(format!(
            "Argumentos inválidos ({error}). Confira o formato da ferramenta."
        ))
    })
}

/// Roda a ferramenta.
pub async fn run(tool: ToolName, arguments: &JsonObject, ctx: &Ctx<'_>) -> Outcome {
    let outcome = match tool {
        ToolName::ListFollowedAssets => list_followed(ctx).await.map(Outcome::ok),
        ToolName::GetAssetProfile => profile(arguments, ctx).await,
        ToolName::GetQuestionnaire => questionnaire(arguments, ctx).await,
        ToolName::AnswerQuestions => answer(arguments, ctx).await,
        ToolName::UndoLastBatch => undo_last(ctx).await,
    };
    outcome.unwrap_or_else(Outcome::refused)
}

fn rfc3339(at: OffsetDateTime) -> Value {
    at.format(&Rfc3339)
        .map(Value::String)
        .unwrap_or(Value::Null)
}

fn yes_no(answer: Option<bool>) -> Value {
    match answer {
        Some(true) => json!("yes"),
        Some(false) => json!("no"),
        None => Value::Null,
    }
}

fn page_url(ctx: &Ctx<'_>, symbol: &str) -> Value {
    ctx.app_url.map_or(Value::Null, |url| {
        json!(format!(
            "{url}/#/mercado/ativo/{symbol}?secao=seus-criterios"
        ))
    })
}

fn tally_json(tally: &Tally) -> Value {
    json!({
        "total": tally.total, "answered": tally.answered, "mine": tally.mine,
        "by_data": tally.by_data, "unanswered": tally.unanswered,
        "yes": tally.yes, "no": tally.no,
    })
}

fn last_json(last: Option<(Origin, OffsetDateTime)>) -> Value {
    last.map_or(
        Value::Null,
        |(origin, at)| json!({ "origin": origin.as_str(), "at": rfc3339(at) }),
    )
}

// ------------------------------------------------------------- listar --

async fn list_followed(ctx: &Ctx<'_>) -> Result<Value, Refusal> {
    let mut assets: Vec<Value> = Vec::new();
    let held = held_progress(ctx).await?;
    let held_symbols: HashSet<(Market, String)> =
        held.iter().map(|h| (h.market, h.symbol.clone())).collect();
    for h in &held {
        let mut item = followed_json(&h.symbol, h.market, h.name.clone(), &h.progress);
        item["in_portfolio"] = json!(true);
        assets.push(item);
    }
    let follows: Vec<String> = ctx
        .store
        .market_follows(ctx.user)
        .await?
        .into_iter()
        .map(|(symbol, _)| symbol)
        .filter(|s| !held_symbols.contains(&(Market::B3, s.clone())))
        .collect();
    let b3 = crate::answers::b3_progress(ctx.store, ctx.user, &follows).await?;
    let rows = ctx.store.market_screen_rows(&follows).await?;
    for symbol in &follows {
        let (Some(progress), Some(row)) = (b3.get(symbol), rows.get(symbol)) else {
            continue;
        };
        assets.push(followed_json(
            symbol,
            Market::B3,
            short_text(&row.name, OUTSIDE_TEXT_MAX),
            progress,
        ));
    }
    let study: Vec<(String, crate::domain::asset_class::AssetClass)> = ctx
        .store
        .study_list(ctx.user)
        .await?
        .into_iter()
        .filter(|e| !held_symbols.contains(&(Market::Us, e.symbol.clone())))
        .map(|e| (e.symbol, e.asset_class))
        .collect();
    let us = crate::answers::us_progress(ctx.store, ctx.user, &study).await?;
    let readings = crate::study_list::readings(ctx.store, &study).await?;
    for (symbol, class) in &study {
        let Some(progress) = us.get(symbol) else {
            continue;
        };
        let name = readings
            .get(symbol)
            .and_then(|r| r.name.as_deref())
            .and_then(|n| short_text(n, OUTSIDE_TEXT_MAX));
        let mut item = followed_json(symbol, Market::Us, name, progress);
        item["asset_class"] = json!(class.as_str());
        assets.push(item);
    }
    let count = assets.len();
    Ok(json!({
        "assets": assets,
        "count": count,
        "how_to_answer": "Use get_questionnaire com o símbolo para ver as perguntas e answer_questions para responder.",
    }))
}

fn followed_json(symbol: &str, market: Market, name: Option<String>, progress: &Progress) -> Value {
    json!({
        "symbol": symbol, "market": market_text(market), "name": name,
        "in_portfolio": false, "questionnaire": progress.questionnaire.code(),
        "progress": tally_json(&progress.tally),
        "last_answer": last_json(progress.last),
    })
}

/// Um papel da carteira com questionário, sem nada da posição.
struct HeldProgress {
    market: Market,
    symbol: String,
    name: Option<String>,
    progress: Progress,
}

async fn held_progress(ctx: &Ctx<'_>) -> Result<Vec<HeldProgress>, Refusal> {
    let scope: Scope = ctx.store.person_scope(ctx.user).await?;
    let view = service::portfolio(ctx.store, ctx.user, &scope).await?;
    let ids: Vec<Uuid> = view
        .assets
        .iter()
        .flat_map(|a| a.parts.iter().map(|p| p.asset_id))
        .collect();
    let last = ctx.store.portfolio_last_answers(&ids).await?;
    let mut out: Vec<HeldProgress> = Vec::new();
    for asset in &view.assets {
        let market = asset.asset.market();
        let (Some(symbol), Some(questionnaire)) =
            (asset.asset.symbol.clone(), asset.resolution.questionnaire)
        else {
            continue;
        };
        if !matches!(market, Market::B3 | Market::Us) {
            continue;
        }
        if out.iter().any(|h| h.market == market && h.symbol == symbol) {
            continue;
        }
        let tally = Tally::of(
            view.questions
                .iter()
                .filter(|q| questionnaire.contains(q.checklist))
                .map(|q| Answered {
                    mine: asset.answers.get(&q.id).copied(),
                    auto: asset.auto_answers.get(&q.id).and_then(|a| a.answer),
                }),
        );
        let latest = asset
            .parts
            .iter()
            .filter_map(|p| last.get(&p.asset_id).copied())
            .max_by_key(|(_, at)| *at);
        out.push(HeldProgress {
            market,
            name: short_text(&asset.asset.display_name, OUTSIDE_TEXT_MAX),
            symbol,
            progress: Progress {
                questionnaire,
                tally,
                last: latest,
            },
        });
    }
    Ok(out)
}

// ------------------------------------------------------------- um ativo --

#[derive(Deserialize)]
struct AssetArgs {
    symbol: String,
    market: Option<String>,
}

/// O ativo pedido, que tem de ser seguido, da lista de estudo ou da
/// carteira.
async fn target(ctx: &Ctx<'_>, raw: &str, market: Option<&str>) -> Result<Target, Refusal> {
    let upper = raw.trim().to_ascii_uppercase();
    let market = match market.map(str::trim) {
        Some("b3") => Market::B3,
        Some("us") => Market::Us,
        None | Some("") => {
            if b3_symbol(&upper).is_some() {
                Market::B3
            } else {
                Market::Us
            }
        }
        Some(_) => return Err(Refusal::invalid("O mercado é b3 ou us.")),
    };
    let found = match market {
        Market::B3 => {
            let symbol = b3_symbol(&upper)
                .ok_or_else(|| Refusal::invalid(format!("{upper} não é um código da B3.")))?;
            resolve_b3(ctx.store, ctx.user, &symbol).await?
        }
        _ => {
            if !study_symbol_ok(Market::Us, &upper) {
                return Err(Refusal::invalid(format!(
                    "{upper} não é um código dos EUA."
                )));
            }
            Some(resolve_us(ctx.store, ctx.user, &upper, None).await?)
        }
    };
    match found {
        Some(t) if t.followed || t.in_portfolio() => Ok(t),
        _ => Err(Refusal::new(
            "refused_not_followed",
            format!(
                "{upper} não está nos ativos seguidos, na lista de estudo nem na carteira. \
                 A pessoa precisa seguir o ativo no Prumo antes."
            ),
        )),
    }
}

async fn profile(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: AssetArgs = args(arguments)?;
    let t = target(ctx, &a.symbol, a.market.as_deref()).await?;
    let mut out = json!({
        "symbol": t.symbol, "market": market_text(t.market),
        "name": t.name.as_deref().and_then(|n| short_text(n, OUTSIDE_TEXT_MAX)),
        "asset_class": t.class.as_str(), "questionnaire": t.questionnaire.code(),
        "followed": t.followed, "in_portfolio": t.in_portfolio(),
        "page_url": page_url(ctx, &t.symbol),
    });
    if t.market == Market::B3 {
        let row = ctx
            .store
            .market_screen_rows(std::slice::from_ref(&t.symbol))
            .await?
            .remove(&t.symbol);
        if let Some(row) = row {
            let indicators: serde_json::Map<String, Value> = row
                .values
                .iter()
                .filter_map(|(indicator, value)| {
                    Some((indicator.column().to_owned(), json!(value.to_f64()?)))
                })
                .collect();
            let text = |v: &Option<String>| {
                v.as_deref()
                    .and_then(|s| short_text(s, OUTSIDE_TEXT_MAX))
                    .map_or(Value::Null, Value::String)
            };
            out["kind"] = json!(row.kind.as_str());
            out["issuer"] = json!(short_text(&row.issuer, OUTSIDE_TEXT_MAX));
            out["sector"] = text(&row.sector);
            out["subsector"] = text(&row.subsector);
            out["segment"] = text(&row.segment);
            out["close_price"] = json!(row.price.to_f64());
            out["close_date"] = json!(row.price_date.to_string());
            out["judicial_recovery"] = json!(row.judicial_recovery);
            out["indicators"] = Value::Object(indicators);
        }
    } else {
        let readings =
            crate::study_list::readings(ctx.store, &[(t.symbol.clone(), t.class)]).await?;
        if let Some(reading) = readings.get(&t.symbol) {
            out["kind"] = json!(reading.kind.as_str());
        }
    }
    Ok(Outcome::ok(out).about(t.market, &t.symbol))
}

fn sheet_json(t: &Target, s: &Sheet, ctx: &Ctx<'_>) -> Value {
    let questions: Vec<Value> = s
        .questions
        .iter()
        .map(|q| {
            let rule = q.rule();
            json!({
                "question_id": q.question.id,
                "order": q.order,
                "question": q.question.prompt,
                "rule": rule.map(|r| r.label()),
                "data_answer": rule.and(q.auto.as_ref()).map(|a| json!({
                    "answer": yes_no(a.answer),
                    "evidence": a.evidence,
                    "computed_at": a.computed_at.map_or(Value::Null, rfc3339),
                })),
                "person_answer": q.mine.as_ref().map(|m| json!({
                    "answer": yes_no(Some(m.answer)),
                    "origin": m.origin.as_str(),
                    "client_name": m.client_name,
                    "note": m.note,
                    "at": m.at.map_or(Value::Null, rfc3339),
                })),
                "effective": yes_no(q.answered().effective()),
            })
        })
        .collect();
    let (min, max) = s.tally.full_range();
    json!({
        "symbol": t.symbol, "market": market_text(t.market),
        "name": t.name.as_deref().and_then(|n| short_text(n, OUTSIDE_TEXT_MAX)),
        "questionnaire": t.questionnaire.code(),
        "in_portfolio": t.in_portfolio(),
        "answers_go_to": if t.in_portfolio() { "portfolio" } else { "study" },
        "questions": questions,
        "progress": tally_json(&s.tally),
        "score_so_far": s.tally.score(),
        "full_score_range": { "min": min, "max": max },
        "page_url": page_url(ctx, &t.symbol),
    })
}

async fn questionnaire(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: AssetArgs = args(arguments)?;
    let t = target(ctx, &a.symbol, a.market.as_deref()).await?;
    let s = sheet(ctx.store, ctx.user, &t).await?;
    Ok(Outcome::ok(sheet_json(&t, &s, ctx)).about(t.market, &t.symbol))
}

// ------------------------------------------------------------ responder --

#[derive(Deserialize)]
struct AnswerArgs {
    symbol: String,
    market: Option<String>,
    answers: Vec<AnswerItem>,
}

#[derive(Deserialize)]
struct AnswerItem {
    question_id: Uuid,
    answer: String,
    note: Option<String>,
}

/// As respostas pedidas, conferidas: até 50, sem pergunta repetida, resposta
/// `yes`/`no`/`clear` e nota de até 280 caracteres.
fn requested(items: &[AnswerItem]) -> Result<Vec<Requested>, Refusal> {
    if items.is_empty() || items.len() > MAX_ANSWERS {
        return Err(Refusal::invalid(format!(
            "Mande de 1 a {MAX_ANSWERS} respostas por chamada."
        )));
    }
    let mut seen = HashSet::new();
    items
        .iter()
        .map(|item| {
            if !seen.insert(item.question_id) {
                return Err(Refusal::invalid(format!(
                    "A pergunta {} veio mais de uma vez.",
                    item.question_id
                )));
            }
            let answer = parse_answer(&item.answer).ok_or_else(|| {
                Refusal::invalid(format!(
                    "Resposta inválida para {}: use yes, no ou clear.",
                    item.question_id
                ))
            })?;
            let note = match &item.note {
                Some(note) => clean_note(note).map_err(Refusal::invalid)?,
                None => None,
            };
            Ok(Requested {
                question_id: item.question_id,
                answer,
                note,
            })
        })
        .collect()
}

async fn answer(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: AnswerArgs = args(arguments)?;
    let requested = requested(&a.answers)?;
    let t = target(ctx, &a.symbol, a.market.as_deref()).await?;
    let about = |outcome: Outcome| outcome.about(t.market, &t.symbol);
    let questions = ctx.store.questions(ctx.user).await?;
    let checklist_of: HashMap<Uuid, _> = questions
        .iter()
        .filter(|q| t.questionnaire.contains(q.checklist))
        .map(|q| (q.id, q.checklist))
        .collect();
    if let Some(stranger) = requested
        .iter()
        .find(|r| !checklist_of.contains_key(&r.question_id))
    {
        return Err(Refusal::invalid(format!(
            "A pergunta {} não é do questionário de {}. Use get_questionnaire para ver os ids.",
            stranger.question_id, t.symbol
        )));
    }
    let meta = EventMeta {
        origin: Origin::Mcp,
        client_key: Some(ctx.client.key.clone()),
        client_name: ctx.client.name.clone(),
        at: ctx.now,
    };
    let batch = Uuid::new_v4();
    let events = if t.in_portfolio() {
        let per_asset: Vec<Vec<Requested>> = t
            .held
            .iter()
            .map(|h| {
                requested
                    .iter()
                    .filter(|r| {
                        checklist_of
                            .get(&r.question_id)
                            .is_some_and(|c| h.checklists.contains(c))
                    })
                    .cloned()
                    .collect()
            })
            .collect();
        let writes: Vec<PortfolioWrite<'_>> = t
            .held
            .iter()
            .zip(&per_asset)
            .filter(|(_, r)| !r.is_empty())
            .map(|(h, r)| PortfolioWrite {
                asset: &h.asset,
                checklists: &h.checklists,
                requested: r,
            })
            .collect();
        ctx.store
            .write_portfolio_answers_all(ctx.user, &writes, &meta, batch)
            .await?
    } else {
        ctx.store
            .write_study_answers(
                &t.study_key(ctx.user),
                &t.checklists(),
                &requested,
                &meta,
                batch,
            )
            .await?
    };
    let changed = u32::try_from(events.len()).unwrap_or(u32::MAX);
    let place = if t.in_portfolio() {
        "na carteira (muda a nota do aporte)"
    } else {
        "no estudo"
    };
    let message = if changed == 0 {
        format!("Nada mudou em {}: as respostas já eram essas.", t.symbol)
    } else {
        format!(
            "{changed} resposta(s) gravada(s) em {} {place}. Para desfazer: undo_last_batch, \
             ou o Desfazer na Página do ativo.",
            t.symbol
        )
    };
    let batch_id = (changed > 0).then_some(batch);
    let mut outcome = about(Outcome::ok(json!({
        "symbol": t.symbol, "market": market_text(t.market),
        "saved_to": if t.in_portfolio() { "portfolio" } else { "study" },
        "requested": requested.len(), "changed": changed,
        "batch_id": batch_id, "message": message,
        "page_url": page_url(ctx, &t.symbol),
    })));
    outcome.count = Some(changed);
    outcome.batch_id = batch_id;
    Ok(outcome)
}

// ------------------------------------------------------------- desfazer --

async fn undo_last(ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let Some(batch) = ctx.store.latest_open_mcp_batch(ctx.user).await? else {
        let mut outcome = Outcome::ok(json!({
            "undone": 0, "skipped": 0, "undo_batch_id": null,
            "message": "Não há lote de assistente para desfazer.",
        }));
        outcome.count = Some(0);
        return Ok(outcome);
    };
    let meta = EventMeta {
        origin: Origin::Mcp,
        client_key: Some(ctx.client.key.clone()),
        client_name: ctx.client.name.clone(),
        at: ctx.now,
    };
    let done = ctx
        .store
        .undo_answers(ctx.user, UndoTarget::Batch(batch.batch_id), &meta)
        .await?;
    let message = if done.skipped > 0 {
        format!(
            "{} resposta(s) desfeita(s) em {}; {} ficaram como estão porque mudaram depois.",
            done.undone, batch.symbol, done.skipped
        )
    } else {
        format!(
            "{} resposta(s) desfeita(s) em {}.",
            done.undone, batch.symbol
        )
    };
    let mut outcome = Outcome::ok(json!({
        "undone": done.undone, "skipped": done.skipped,
        "undo_batch_id": done.batch_id,
        "batch": {
            "batch_id": batch.batch_id, "symbol": batch.symbol, "market": batch.market,
            "at": rfc3339(batch.at), "count": batch.count,
        },
        "message": message,
        "page_url": page_url(ctx, &batch.symbol),
    }));
    outcome.market = Some(batch.market.clone());
    outcome.symbol = Some(batch.symbol.clone());
    outcome.count = Some(done.undone);
    outcome.batch_id = done.batch_id;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(question: u128, answer: &str, note: Option<&str>) -> AnswerItem {
        AnswerItem {
            question_id: Uuid::from_u128(question),
            answer: answer.to_owned(),
            note: note.map(str::to_owned),
        }
    }

    #[test]
    fn names_go_both_ways_and_only_answer_and_undo_write() {
        for tool in ToolName::ALL {
            assert_eq!(ToolName::parse(tool.as_str()), Some(tool));
        }
        assert_eq!(ToolName::parse("delete_asset"), None);
        let writes: Vec<_> = ToolName::ALL.into_iter().filter(|t| t.writes()).collect();
        assert_eq!(
            writes,
            vec![ToolName::AnswerQuestions, ToolName::UndoLastBatch]
        );
    }

    #[test]
    fn the_catalog_marks_reads_as_read_only() {
        let catalog = catalog();
        assert_eq!(catalog.len(), ToolName::ALL.len());
        for tool in &catalog {
            let name = ToolName::parse(&tool.name).unwrap();
            let read_only = tool
                .annotations
                .as_ref()
                .and_then(|a| a.read_only_hint)
                .unwrap_or(false);
            assert_eq!(read_only, !name.writes(), "{}", tool.name);
        }
    }

    #[test]
    fn requested_answers_are_checked() {
        assert!(requested(&[]).is_err());
        let many: Vec<AnswerItem> = (0..=MAX_ANSWERS as u128)
            .map(|n| item(n, "yes", None))
            .collect();
        assert!(requested(&many).is_err());
        assert!(requested(&[item(1, "yes", None), item(1, "no", None)]).is_err());
        assert!(requested(&[item(1, "talvez", None)]).is_err());
        assert!(requested(&[item(1, "yes", Some(&"x".repeat(281)))]).is_err());
        let ok = requested(&[item(1, "yes", Some(" motivo ")), item(2, "clear", None)]).unwrap();
        assert_eq!(ok[0].answer, Some(true));
        assert_eq!(ok[0].note.as_deref(), Some("motivo"));
        assert_eq!(ok[1].answer, None);
    }

    #[test]
    fn refusals_become_tool_errors() {
        let outcome = Outcome::refused(Refusal::invalid("Algo errado."));
        assert_eq!(outcome.code(), "refused_invalid");
        let result = outcome.into_result();
        assert_eq!(result.is_error, Some(true));
    }
}
