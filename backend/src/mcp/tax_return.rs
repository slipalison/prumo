//! A declaração anual do IR pelo MCP (docs/mcp.md, "Declaração anual").
//!
//! Esqueleto da branch de integração: cada ferramenta recusa até a frente dela
//! chegar.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool::new(
        ToolName::GetTaxReturn.as_str(),
        "Em construção.",
        schema(json!({ "type": "object", "properties": {} })),
    )
    .with_title("Declaração anual")
    .with_annotations(read_only("Declaração anual"))]
}

fn pending() -> Refusal {
    Refusal::invalid("ferramenta em construção")
}

pub(super) async fn get_tax_return(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}
