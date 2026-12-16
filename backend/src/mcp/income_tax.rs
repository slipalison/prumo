//! Os proventos lançados à mão e o IR que gravam pelo MCP (docs/mcp.md,
//! "Renda e impostos"; frente B do PR 2): lançar, editar e apagar provento
//! manual; marcar DARF como pago, informar o IR retido e o saldo de antes do
//! Prumo; criar e renomear titular do IR, só com o nome (nenhum documento
//! entra nem sai). A mesma regra da tela (`http::income`, `http::tax`,
//! `http::taxpayers`), com histórico e Desfazer pelo motor de linhas
//! (`store::assistant_changes::rows`).
//!
//! Esqueleto: o catálogo vale; as chamadas recusam até a frente B preencher.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::write_hints;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::ManageIncome.as_str(),
            "Lança, edita ou apaga um provento lançado à mão (o automático e o importado se \
             apagam só no app). Confirme com a pessoa antes. Fica no histórico e se desfaz \
             (undo_last_batch ou o Desfazer no app).",
            schema(json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["add", "update", "delete"] },
                    "portfolio": { "type": "string", "description": "A carteira (uma só)." },
                    "symbol": { "type": "string", "description": "O ativo da carteira (no add)." },
                    "income": { "type": "string",
                                "description": "O id do provento (no update e no delete), de get_income." }
                },
                "required": ["action"]
            })),
        )
        .with_title("Gerir provento")
        .with_annotations(write_hints("Gerir provento", true, false)),
        Tool::new(
            ToolName::UpdateTaxes.as_str(),
            "Muda dados do IR de um titular: marca ou desmarca DARF como pago, informa ou limpa o \
             IR retido de um mês e muda o saldo de antes do Prumo. Confirme com a pessoa antes. \
             Fica no histórico e se desfaz.",
            schema(json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string",
                                "enum": ["mark_darf_paid", "unmark_darf_paid", "set_withholding",
                                         "clear_withholding", "set_carryforward"] },
                    "taxpayer": { "type": "string",
                                  "description": "O titular: o nome ou o id. Sem ele (nem portfolio), Eu." },
                    "portfolio": { "type": "string",
                                   "description": "Ou a carteira, que dá o titular dela." }
                },
                "required": ["action"]
            })),
        )
        .with_title("Dados do IR")
        .with_annotations(write_hints("Dados do IR", true, false)),
        Tool::new(
            ToolName::ManageTaxpayer.as_str(),
            "Cria ou renomeia um titular do IR, só com o nome: nenhum documento entra (o CPF \
             fica fora). Confirme com a pessoa antes. Fica no histórico e se desfaz.",
            schema(json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["create", "rename"] },
                    "name": { "type": "string", "minLength": 1, "maxLength": 60 },
                    "taxpayer": { "type": "string",
                                  "description": "O titular a renomear: o nome ou o id." }
                },
                "required": ["action", "name"]
            })),
        )
        .with_title("Gerir titular do IR")
        .with_annotations(write_hints("Gerir titular do IR", true, false)),
    ]
}

pub(super) async fn manage_income(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn update_taxes(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn manage_taxpayer(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}
