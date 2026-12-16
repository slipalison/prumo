//! Os filtros guardados do Rastreador pelo MCP (docs/mcp.md, "Filtros e
//! perguntas"): guardar e apagar (`manage_saved_screen`). A mesma regra da
//! tela (`http::market::save_screen_in`: o nome de 1 a 60 caracteres, os
//! critérios válidos, o limite de 50 e o nome único), com histórico e
//! Desfazer pelo motor de linhas (`store::assistant_changes::rows`, o filtro
//! guardado é o exemplo inteiro dele).
//!
//! Guardar o mesmo nome com os mesmos critérios não muda nada
//! (`changed: false`, sem linha no histórico); o mesmo nome com outros
//! critérios é recusado (o filtro não se edita: apaga e guarda de novo).

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::write_hints;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![Tool::new(
        ToolName::ManageSavedScreen.as_str(),
        "Guarda ou apaga um filtro do Rastreador (até 50 por pessoa). Guardar: name e \
         criteria (os mesmos campos de critério do screen_assets, sem page, page_size e \
         saved_screen); o mesmo nome com os mesmos critérios não muda nada; outro filtro com o \
         nome é recusado. Apagar: screen, o nome ou o id. Confirme com a pessoa antes. Fica no \
         histórico e se desfaz (undo_last_batch ou o Desfazer no app).",
        schema(json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["save", "delete"] },
                "name": { "type": "string", "minLength": 1, "maxLength": 60,
                          "description": "O nome do filtro (no save)." },
                "criteria": { "type": "object",
                              "description": "Os critérios (no save): universe (stocks ou funds), period, benchmark ou beat, ranges, include_missing, sectors, segments, exclude_judicial_recovery, adherence_min, coverage_min, sort e direction, como no screen_assets." },
                "screen": { "type": "string",
                            "description": "O nome ou o id do filtro (no delete)." }
            },
            "required": ["action"]
        })),
    )
    .with_title("Filtros guardados")
    .with_annotations(write_hints("Filtros guardados", true, false))]
}

pub(super) async fn manage(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}
