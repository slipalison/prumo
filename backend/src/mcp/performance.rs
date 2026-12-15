//! O desempenho, o risco e a análise da carteira pelo MCP (docs/mcp.md, "Desempenho, risco e análise").
//!
//! Esqueleto da branch de integração: cada ferramenta recusa até a frente dela
//! chegar.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetPerformance.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Desempenho")
        .with_annotations(read_only("Desempenho")),
        Tool::new(
            ToolName::GetRisk.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Risco")
        .with_annotations(read_only("Risco")),
        Tool::new(
            ToolName::GetAnalysis.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Análise")
        .with_annotations(read_only("Análise")),
    ]
}

fn pending() -> Refusal {
    Refusal::invalid("ferramenta em construção")
}

pub(super) async fn get_performance(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn get_risk(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn get_analysis(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}
