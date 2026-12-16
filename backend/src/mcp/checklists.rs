//! As perguntas do questionário que gravam pelo MCP (docs/mcp.md, "Filtros e
//! perguntas"; frente D do PR 2): criar, editar e apagar pergunta — apagar a
//! já respondida leva as respostas, e o Desfazer as devolve (decisão 11(b)) —
//! e usar o dado no lugar da resposta da pessoa (`adopt_auto_answers`, um
//! lote de respostas com origem mcp). Restaurar o padrão do questionário fica
//! só no app.
//!
//! Esqueleto: o catálogo vale; as chamadas recusam até a frente D preencher.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::write_hints;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::ManageChecklist.as_str(),
            "Cria, edita ou apaga uma pergunta do questionário (ações: stocks; FIIs: \
             real_estate). Apagar uma pergunta respondida leva as respostas dela; o Desfazer as \
             devolve. Confirme com a pessoa antes. Fica no histórico e se desfaz \
             (undo_last_batch ou o Desfazer no app).",
            schema(json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["add", "update", "delete"] },
                    "checklist": { "type": "string", "enum": ["stocks", "real_estate"],
                                   "description": "O questionário (no add)." },
                    "question": { "type": "string",
                                  "description": "O id ou o texto exato da pergunta (no update e no delete)." },
                    "prompt": { "type": "string", "minLength": 1, "maxLength": 300 },
                    "auto_rule": { "type": ["string", "null"],
                                   "description": "A regra automática, ou null para só a pessoa responder." }
                },
                "required": ["action"]
            })),
        )
        .with_title("Gerir pergunta")
        .with_annotations(write_hints("Gerir pergunta", true, false)),
        Tool::new(
            ToolName::AdoptAutoAnswers.as_str(),
            "Usa o dado no lugar da resposta da pessoa, nas perguntas que a regra automática \
             responde: tira a resposta dela e a automática passa a valer. Com apply false, só \
             mostra a prévia. A resposta da pessoa vence a do dado: confirme com ela antes. \
             Fica no histórico das respostas e se desfaz.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": { "type": "string", "description": "A carteira (uma só)." },
                    "symbols": { "type": "array", "items": { "type": "string" },
                                 "description": "Opcional: só estes ativos." },
                    "apply": { "type": "boolean" }
                },
                "required": ["portfolio", "apply"]
            })),
        )
        .with_title("Usar o dado")
        .with_annotations(write_hints("Usar o dado", true, true)),
    ]
}

pub(super) async fn manage(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn adopt(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}
