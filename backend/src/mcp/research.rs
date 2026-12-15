//! A composição da carteira, os resultados trimestrais e a comparação de ativos pelo MCP (docs/mcp.md, "Composição, resultados e comparação").
//!
//! Esqueleto da branch de integração: cada ferramenta recusa até a frente dela
//! chegar.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetComposition.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Composição")
        .with_annotations(read_only("Composição")),
        Tool::new(
            ToolName::GetResults.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Resultados trimestrais")
        .with_annotations(read_only("Resultados trimestrais")),
        Tool::new(
            ToolName::CompareAssets.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Comparar ativos")
        .with_annotations(read_only("Comparar ativos")),
    ]
}

fn pending() -> Refusal {
    Refusal::invalid("ferramenta em construção")
}

pub(super) async fn get_composition(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn get_results(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn compare_assets(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}
