//! Os objetivos, as estratégias, a cesta e as calculadoras pelo MCP (docs/mcp.md, "Objetivos, estratégias, cesta e calculadoras").
//!
//! Esqueleto da branch de integração: cada ferramenta recusa até a frente dela
//! chegar.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetObjectives.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Objetivos")
        .with_annotations(read_only("Objetivos")),
        Tool::new(
            ToolName::GetObjectiveStrategies.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Estratégias do objetivo")
        .with_annotations(read_only("Estratégias do objetivo")),
        Tool::new(
            ToolName::GetBasketCandidates.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Cesta")
        .with_annotations(read_only("Cesta")),
        Tool::new(
            ToolName::Calculate.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Calculadoras")
        .with_annotations(read_only("Calculadoras")),
    ]
}

fn pending() -> Refusal {
    Refusal::invalid("ferramenta em construção")
}

pub(super) async fn get_objectives(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn get_objective_strategies(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn get_basket_candidates(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn calculate(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(pending())
}
