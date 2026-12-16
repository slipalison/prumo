//! Os objetivos que gravam pelo MCP (docs/mcp.md, "Objetivos"; frente A do
//! PR 2): criar, mudar e apagar objetivos — de patrimônio, de classe, de renda
//! (a meta de renda) e de índice — e escolher ou tirar a estratégia de cada
//! um. A mesma regra da tela (`http::objectives`, `http::benchmark_objectives`,
//! `http::strategy`), com histórico e Desfazer pelo motor de linhas
//! (`store::assistant_changes::rows`).
//!
//! Esqueleto: o catálogo vale; as chamadas recusam até a frente A preencher.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::write_hints;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::ManageObjective.as_str(),
            "Cria, muda ou apaga um objetivo da pessoa: de patrimônio (net_worth), de classe \
             (class_value), de renda por mês (monthly_income, a meta de renda) ou de índice \
             (benchmark, ganhar do CDI ou de um índice). Alvo, prazo e premissas são escolha da \
             pessoa: não proponha números. Confirme com a pessoa antes. Fica no histórico e se \
             desfaz (undo_last_batch ou o Desfazer no app).",
            schema(json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["create", "update", "delete"] },
                    "kind": { "type": "string",
                              "enum": ["net_worth", "class_value", "monthly_income", "benchmark"],
                              "description": "O tipo (no create)." },
                    "objective": { "type": "string",
                                   "description": "O id ou o nome do objetivo (no update e no delete), de get_objectives." },
                    "portfolio": { "type": "string",
                                   "description": "A carteira: o nome, o id ou Todas." }
                },
                "required": ["action"]
            })),
        )
        .with_title("Gerir objetivo")
        .with_annotations(write_hints("Gerir objetivo", true, false)),
        Tool::new(
            ToolName::SetObjectiveStrategy.as_str(),
            "Escolhe a estratégia de aporte de um objetivo (balanced, directed ou basket, com os \
             parâmetros) ou a tira (none). Confirme com a pessoa antes. Fica no histórico e se \
             desfaz.",
            schema(json!({
                "type": "object",
                "properties": {
                    "objective": { "type": "string",
                                   "description": "O id ou o nome do objetivo." },
                    "portfolio": { "type": "string",
                                   "description": "A carteira (uma só)." },
                    "strategy": { "description": "{kind, …parâmetros} ou \"none\" para tirar." }
                },
                "required": ["objective", "strategy"]
            })),
        )
        .with_title("Estratégia do objetivo")
        .with_annotations(write_hints("Estratégia do objetivo", true, true)),
    ]
}

pub(super) async fn manage(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn set_strategy(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}
