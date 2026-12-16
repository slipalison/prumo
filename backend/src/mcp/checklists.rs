//! As perguntas do questionário que gravam pelo MCP (docs/mcp.md, "Filtros e
//! perguntas"; frente D do PR 2): criar, editar e apagar pergunta
//! (`manage_checklist`) — apagar a já respondida leva as respostas, e o
//! Desfazer as devolve (decisão 11(b)) — e usar o dado no lugar da resposta
//! da pessoa (`adopt_auto_answers`, um lote de respostas com origem mcp).
//! Restaurar o padrão do questionário fica só no app (decisão 12).
//!
//! A regra é a da tela: `http::handlers::{add,update,delete}_question_in` e
//! `http::auto_answers::adopt_in`. As perguntas entram no histórico do
//! assistente pelo motor de linhas, com o antes e o depois lidos na
//! transação da escrita; o "usar o dado" vai para o histórico das respostas
//! (`answer_events`), que o `undo_last_batch` e a tela de respostas desfazem.

use rmcp::model::{JsonObject, Tool};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::changes::action_change;
use super::inputs::{self, PortfolioRef};
use super::tools::{args, schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::{write_hints, UNDO_HINT};
use crate::domain::asset_class::Checklist;
use crate::domain::assistant_changes::ChangeAction;
use crate::domain::auto_answers::AutoRule;
use crate::domain::portfolio::Scope;
use crate::http::auto_answers::{adopt_in, AdoptAssetDto, AdoptDto};
use crate::http::dto::{patch_value, QuestionPatchRequest};
use crate::http::handlers::{add_question_in, delete_question_in, update_question_in};
use crate::store::Question;

/// Os códigos dos questionários, na ordem de Ajustes › Critérios.
fn checklist_codes() -> Vec<&'static str> {
    Checklist::ALL.iter().map(|c| c.as_str()).collect()
}

/// As regras automáticas, pelo código, e o `null` de "só a pessoa responde".
fn rule_codes() -> Vec<Value> {
    AutoRule::ALL
        .iter()
        .map(|rule| json!(rule.code()))
        .chain([Value::Null])
        .collect()
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::ManageChecklist.as_str(),
            "Cria, edita ou apaga uma pergunta do questionário da pessoa (ações: stocks; FIIs: \
             real_estate; ETF: as partes etf_*). Criar: checklist e prompt (1 a 300 \
             caracteres); a pergunta entra no fim, e o texto de uma pergunta conhecida já \
             nasce com a regra automática. Editar: question (o id ou o texto exato) e prompt \
             e/ou auto_rule (o código da regra do mesmo questionário, ou null para só a \
             pessoa responder). Apagar: question; apagar a pergunta respondida leva as \
             respostas dela, e o Desfazer as devolve. Com o mesmo texto em mais de um \
             questionário, mande checklist ou o id. Confirme com a pessoa antes. Fica no \
             histórico e se desfaz (undo_last_batch ou o Desfazer no app).",
            schema(json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["add", "update", "delete"] },
                    "checklist": { "type": "string", "enum": checklist_codes(),
                                   "description": "O questionário: obrigatório no add; no update e no delete, só para escolher entre perguntas de mesmo texto." },
                    "question": { "type": "string",
                                  "description": "O id ou o texto exato da pergunta (no update e no delete)." },
                    "prompt": { "type": "string", "minLength": 1, "maxLength": 300,
                                "description": "O texto da pergunta (no add; no update, o novo)." },
                    "auto_rule": { "type": ["string", "null"], "enum": rule_codes(),
                                   "description": "Só no update: a regra automática, ou null para só a pessoa responder." }
                },
                "required": ["action"]
            })),
        )
        .with_title("Gerir pergunta")
        .with_annotations(write_hints("Gerir pergunta", true, false)),
        Tool::new(
            ToolName::AdoptAutoAnswers.as_str(),
            "Usa o dado no lugar da resposta da pessoa, nas perguntas que a regra automática \
             responde (Sim ou Não): tira a resposta dela e a automática passa a valer, com a \
             nota refeita. Com apply false, só mostra a prévia (por ativo: a nota de antes e a \
             de depois e cada resposta que passa ao dado), sem gravar. A resposta da pessoa \
             vence a do dado: mostre a prévia e confirme com ela antes de aplicar. Fica no \
             histórico das respostas, num lote que se desfaz (undo_last_batch ou o Desfazer \
             no app).",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": { "type": "string",
                                   "description": "O nome (ou o id) da carteira. Obrigatório quando a pessoa tem mais de uma carteira ativa." },
                    "symbols": { "type": "array", "items": { "type": "string" }, "minItems": 1,
                                 "description": "Opcional: só estes ativos da carteira. Sem ele, a carteira inteira." },
                    "apply": { "type": "boolean",
                               "description": "false: só a prévia; true: aplica." }
                },
                "required": ["apply"]
            })),
        )
        .with_title("Usar o dado")
        .with_annotations(write_hints("Usar o dado", true, true)),
    ]
}

// ------------------------------------------------------------- perguntas --

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum QuestionAction {
    Add,
    Update,
    Delete,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManageArgs {
    action: QuestionAction,
    checklist: Option<String>,
    question: Option<String>,
    prompt: Option<String>,
    /// Ausente: a regra fica; `null`: só a pessoa responde.
    #[serde(default, deserialize_with = "patch_value")]
    auto_rule: Option<Option<String>>,
}

/// A pergunta na resposta: pequena, com a regra e o que ela quer dizer.
fn question_json(question: &Question) -> Value {
    json!({
        "id": question.id,
        "checklist": question.checklist.as_str(),
        "position": question.position,
        "prompt": question.prompt,
        "auto_rule": question.auto_rule.map(AutoRule::code),
        "auto_rule_label": question.auto_rule.map(AutoRule::label),
    })
}

/// O questionário pedido, pelo código.
fn checklist_of(code: &str) -> Result<Checklist, Refusal> {
    Checklist::parse(code.trim()).ok_or_else(|| {
        Refusal::invalid(format!(
            "Questionário desconhecido: {code}. Use {}.",
            checklist_codes().join(", ")
        ))
    })
}

pub(super) async fn manage(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: ManageArgs = args(arguments)?;
    match a.action {
        QuestionAction::Add => add(a, ctx).await,
        QuestionAction::Update => update(a, ctx).await,
        QuestionAction::Delete => delete(a, ctx).await,
    }
}

/// A resposta de uma escrita na pergunta.
fn written(value: Value, changed: bool) -> Outcome {
    let mut outcome = Outcome::ok(value);
    outcome.count = Some(u32::from(changed));
    outcome
}

async fn add(a: ManageArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if a.question.is_some() || a.auto_rule.is_some() {
        return Err(Refusal::invalid(
            "Para criar, mande só checklist e prompt; a regra automática se escolhe depois, \
             com update.",
        ));
    }
    let (Some(code), Some(prompt)) = (a.checklist, a.prompt) else {
        return Err(Refusal::invalid("Para criar, mande checklist e prompt."));
    };
    let checklist = checklist_of(&code)?;
    let change = action_change(ctx, ChangeAction::AddQuestion);
    let question = add_question_in(
        ctx.store,
        ctx.user,
        checklist.as_str(),
        &prompt,
        Some(&change),
    )
    .await?;
    Ok(written(
        json!({
            "question": question_json(&question),
            "changed": true,
            "change_id": change.id,
            "message": format!(
                "Pergunta criada no fim do questionário {} (posição {}). {UNDO_HINT}",
                checklist.as_str(),
                question.position
            ),
        }),
        true,
    ))
}

/// A pergunta apontada: pelo id ou pelo texto exato (sem diferença de
/// maiúsculas, se só uma bate), só no questionário dado, se veio.
async fn find_question(
    ctx: &Ctx<'_>,
    wanted: Option<&str>,
    checklist: Option<&str>,
) -> Result<Question, Refusal> {
    let wanted = wanted
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .ok_or_else(|| Refusal::invalid("Diga a pergunta (question: o id ou o texto exato)."))?;
    let only = checklist.map(checklist_of).transpose()?;
    let questions: Vec<Question> = ctx
        .store
        .questions(ctx.user)
        .await?
        .into_iter()
        .filter(|q| only.is_none_or(|c| q.checklist == c))
        .collect();
    pick_question(questions, wanted)
}

/// A pergunta de `wanted` entre `questions`: o id; o texto exato; sem ele, o
/// texto sem diferença de maiúsculas. Mais de uma: a pessoa diz qual.
fn pick_question(questions: Vec<Question>, wanted: &str) -> Result<Question, Refusal> {
    if let Ok(id) = Uuid::parse_str(wanted) {
        return questions
            .into_iter()
            .find(|q| q.id == id)
            .ok_or_else(|| not_found(wanted));
    }
    let exact: Vec<&Question> = questions.iter().filter(|q| q.prompt == wanted).collect();
    let found = if exact.is_empty() {
        let lower = wanted.to_lowercase();
        questions
            .iter()
            .filter(|q| q.prompt.to_lowercase() == lower)
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [] => Err(not_found(wanted)),
        [only] => Ok((*only).clone()),
        several => {
            let lists: Vec<&str> = several.iter().map(|q| q.checklist.as_str()).collect();
            Err(Refusal::new(
                "refused_ambiguous",
                format!(
                    "Há mais de uma pergunta com esse texto (questionários: {}). Mande \
                     checklist ou o id.",
                    lists.join(", ")
                ),
            ))
        }
    }
}

fn not_found(wanted: &str) -> Refusal {
    let shown: String = wanted.chars().take(80).collect();
    Refusal::new(
        "refused_not_found",
        format!(
            "Pergunta \"{shown}\" não encontrada. Mande o id (o get_questionnaire mostra) ou o \
             texto exato."
        ),
    )
}

/// O antes e o depois de uma pergunta, como o histórico mostra.
fn shown(question: &Question) -> Value {
    json!({
        "checklist": question.checklist.as_str(),
        "prompt": question.prompt,
        "auto_rule": question.auto_rule.map(AutoRule::code),
    })
}

async fn update(a: ManageArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let found = find_question(ctx, a.question.as_deref(), a.checklist.as_deref()).await?;
    let body = QuestionPatchRequest {
        prompt: a.prompt,
        auto_rule: a.auto_rule,
    };
    let change = action_change(ctx, ChangeAction::UpdateQuestion);
    let (question, changed) =
        update_question_in(ctx.store, ctx.user, found.id, &body, Some(&change)).await?;
    let message = if changed {
        format!("Pergunta editada. {UNDO_HINT}")
    } else {
        "Nada mudou: a pergunta já estava assim.".to_owned()
    };
    Ok(written(
        json!({
            "question": question_json(&question),
            "before": shown(&found),
            "changed": changed,
            "change_id": changed.then_some(change.id),
            "message": message,
        }),
        changed,
    ))
}

async fn delete(a: ManageArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if a.prompt.is_some() || a.auto_rule.is_some() {
        return Err(Refusal::invalid(
            "Para apagar, mande só question (e checklist, se o texto se repetir).",
        ));
    }
    let found = find_question(ctx, a.question.as_deref(), a.checklist.as_deref()).await?;
    let change = action_change(ctx, ChangeAction::DeleteQuestion);
    delete_question_in(ctx.store, ctx.user, found.id, Some(&change)).await?;
    // Quantas respostas saíram com ela: o antes gravado na transação.
    let answers = ctx
        .store
        .assistant_change(ctx.user, change.id)
        .await?
        .and_then(|c| c.before?.get("answers")?.as_u64())
        .unwrap_or(0);
    let tail = match answers {
        0 => String::new(),
        1 => " e a resposta dela".to_owned(),
        n => format!(" e as {n} respostas dela"),
    };
    Ok(written(
        json!({
            "question": question_json(&found),
            "answers_removed": answers,
            "changed": true,
            "change_id": change.id,
            "message": format!("Pergunta apagada{tail}. {UNDO_HINT}"),
        }),
        true,
    ))
}

// ---------------------------------------------------------- usar o dado --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdoptArgs {
    portfolio: Option<String>,
    symbols: Option<Vec<String>>,
    apply: bool,
}

/// Os ativos da carteira com os símbolos pedidos (um símbolo em duas classes
/// leva os dois). Símbolo fora da carteira: recusa.
async fn assets_of(
    ctx: &Ctx<'_>,
    portfolio: &PortfolioRef,
    symbols: &[String],
) -> Result<Vec<Uuid>, Refusal> {
    if symbols.is_empty() {
        return Err(Refusal::invalid(
            "symbols veio vazio: omita para a carteira inteira.",
        ));
    }
    let held = ctx.store.assets(&Scope::One(portfolio.id)).await?;
    let mut ids = Vec::new();
    for raw in symbols {
        let wanted = raw.trim();
        let found: Vec<Uuid> = held
            .iter()
            .filter(|a| {
                a.symbol
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(wanted))
            })
            .map(|a| a.id)
            .collect();
        if found.is_empty() {
            return Err(Refusal::new(
                "refused_not_held",
                format!("{wanted} não está na carteira {}.", portfolio.name),
            ));
        }
        for id in found {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    Ok(ids)
}

/// Um ativo da prévia: a nota de antes e a de depois e as respostas que
/// passam ao dado.
fn adopted_asset_json(asset: &AdoptAssetDto) -> Value {
    json!({
        "asset_id": asset.asset_id,
        "label": asset.label,
        "score_before": asset.score_before,
        "score_source_before": asset.score_source_before,
        "score_after": asset.score_after,
        "score_source_after": asset.score_source_after,
        "answers_changed": asset.changed,
        "handovers": asset.handovers.iter().map(|h| json!({
            "question_id": h.question_id,
            "prompt": h.prompt,
            "from": h.from,
            "to": h.to,
        })).collect::<Vec<_>>(),
    })
}

/// A frase do "usar o dado": prévia, aplicado ou nada a passar.
fn adopt_message(adopted: &AdoptDto, portfolio: &PortfolioRef) -> String {
    let (n, assets) = (adopted.handed_over, adopted.assets.len());
    match (n, adopted.applied) {
        (0, _) => format!(
            "Nada mudou: na carteira {} nenhuma resposta da pessoa está numa pergunta que o \
             dado responde.",
            portfolio.name
        ),
        (_, false) => format!(
            "Prévia: {n} resposta(s) da pessoa passariam ao dado em {assets} ativo(s) da \
             carteira {} ({} mudam de valor). Nada foi gravado: mostre à pessoa e, com a \
             confirmação dela, chame de novo com apply true.",
            portfolio.name, adopted.changed
        ),
        (_, true) => format!(
            "{n} resposta(s) passaram ao dado em {assets} ativo(s) da carteira {}. {UNDO_HINT}",
            portfolio.name
        ),
    }
}

pub(super) async fn adopt(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: AdoptArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = inputs::writable(&active, a.portfolio.as_deref())?;
    let only = match &a.symbols {
        Some(symbols) => Some(assets_of(ctx, &portfolio, symbols).await?),
        None => None,
    };
    let batch = Uuid::new_v4();
    let adopted = adopt_in(
        ctx.store,
        ctx.user,
        portfolio.id,
        only.as_deref(),
        a.apply,
        &ctx.meta(),
        batch,
    )
    .await?;
    let changed = a.apply && adopted.handed_over > 0;
    let batch_id = changed.then_some(batch);
    let mut outcome = Outcome::ok(json!({
        "portfolio": portfolio.json(),
        "applied": adopted.applied,
        "handed_over": adopted.handed_over,
        "answers_changed": adopted.changed,
        "scores_changed": adopted.scores_changed,
        "assets": adopted.assets.iter().map(adopted_asset_json).collect::<Vec<_>>(),
        "changed": changed,
        "batch_id": batch_id,
        "message": adopt_message(&adopted, &portfolio),
    }));
    outcome.count = Some(if changed {
        u32::try_from(adopted.handed_over).unwrap_or(u32::MAX)
    } else {
        0
    });
    outcome.batch_id = batch_id;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(n: u128, checklist: Checklist, prompt: &str) -> Question {
        Question {
            id: Uuid::from_u128(n),
            checklist,
            position: 1,
            prompt: prompt.to_owned(),
            auto_rule: None,
        }
    }

    #[test]
    fn a_question_is_found_by_id_exact_text_or_text_without_case() {
        let list = || {
            vec![
                question(1, Checklist::Stocks, "A gestão é boa?"),
                question(2, Checklist::RealEstate, "A gestão é boa?"),
                question(3, Checklist::Stocks, "Tem lucro?"),
                question(4, Checklist::Stocks, "tem LUCRO?"),
            ]
        };
        let id = Uuid::from_u128(2).to_string();
        assert_eq!(pick_question(list(), &id).unwrap().id, Uuid::from_u128(2));
        assert_eq!(
            pick_question(list(), &Uuid::from_u128(9).to_string())
                .unwrap_err()
                .outcome,
            "refused_not_found"
        );
        assert_eq!(
            pick_question(list(), "Tem lucro?").unwrap().id,
            Uuid::from_u128(3),
            "o texto exato vence o sem caixa"
        );
        assert_eq!(
            pick_question(list(), "TEM LUCRO?").unwrap_err().outcome,
            "refused_ambiguous"
        );
        let twice = pick_question(list(), "A gestão é boa?").unwrap_err();
        assert_eq!(twice.outcome, "refused_ambiguous");
        assert!(twice.message.contains("stocks, real_estate"));
        assert_eq!(
            pick_question(list(), "Outra?").unwrap_err().outcome,
            "refused_not_found"
        );
    }

    #[test]
    fn the_schema_lists_every_checklist_and_rule() {
        assert_eq!(checklist_codes().len(), Checklist::ALL.len());
        assert!(checklist_codes().contains(&"etf_core"));
        let rules = rule_codes();
        assert_eq!(rules.len(), AutoRule::ALL.len() + 1);
        assert_eq!(rules.last(), Some(&Value::Null));
        assert!(checklist_of(" stocks ").is_ok());
        assert!(checklist_of("etf")
            .unwrap_err()
            .message
            .contains("real_estate"));
    }
}
