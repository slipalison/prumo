//! A agenda e as notícias dos ativos pelo MCP (docs/mcp.md, "Agenda e notícias").
//!
//! Esqueleto da branch de integração: cada ferramenta recusa até a frente dela
//! chegar.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetAgenda.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Agenda")
        .with_annotations(read_only("Agenda")),
        Tool::new(
            ToolName::GetNews.as_str(),
            "Em construção.",
            schema(json!({ "type": "object", "properties": {} })),
        )
        .with_title("Notícias")
        .with_annotations(read_only("Notícias")),
    ]
}

fn pending() -> Refusal {
    Refusal::invalid("ferramenta em construção")
}

pub(super) async fn get_agenda(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(pending())
}

pub(super) async fn get_news(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(pending())
}
