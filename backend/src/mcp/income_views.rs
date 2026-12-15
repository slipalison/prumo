//! A renda no tempo pelo MCP (docs/mcp.md, "Renda: histórico e projeção").
//!
//! Esqueleto da branch de integração: cada ferramenta recusa até a frente dela
//! chegar.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetIncomeHistory.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Histórico da renda")
        .with_annotations(read_only("Histórico da renda")),
        Tool::new(
            ToolName::GetIncomeProjection.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Projeção da renda")
        .with_annotations(read_only("Projeção da renda")),
    ]
}

fn pending() -> Refusal {
    Refusal::invalid("ferramenta em construção")
}

pub(super) async fn get_income_history(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn get_income_projection(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}
