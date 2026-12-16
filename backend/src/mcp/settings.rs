//! Os ajustes que gravam pelo MCP (docs/mcp.md, "Ajustes"; frente C do PR 2):
//! o limite por ativo de uma carteira, as regras da análise, a chave dos
//! proventos automáticos, as preferências dos alertas (vincular o Telegram é
//! só no app) e os ajustes da cesta. A mesma regra da tela, com histórico e
//! Desfazer pelo motor de valores (`store::assistant_changes::settings`): só
//! as chaves mexidas, com o valor de antes e o de depois.
//!
//! Esqueleto: o catálogo vale; as chamadas recusam até a frente C preencher.

use rmcp::model::{JsonObject, Tool};
use serde_json::json;

use super::tools::{schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::write_hints;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::SetAssetLimit.as_str(),
            "Muda o limite por ativo de uma carteira (o quanto um ativo pode pesar nela), ou o \
             desliga (null). O limite é escolha da pessoa: não proponha números. Diga o valor de \
             hoje e o novo e confirme com a pessoa antes. Fica no histórico e se desfaz \
             (undo_last_batch ou o Desfazer no app).",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": { "type": "string", "description": "A carteira (uma só)." },
                    "max_asset_percent": { "type": ["number", "null"], "exclusiveMinimum": 0,
                                           "maximum": 100,
                                           "description": "O limite em %, ou null para desligar." }
                },
                "required": ["portfolio", "max_asset_percent"]
            })),
        )
        .with_title("Limite por ativo")
        .with_annotations(write_hints("Limite por ativo", true, true)),
        Tool::new(
            ToolName::SetAnalysisRules.as_str(),
            "Muda as regras da análise (ligar, desligar, o limite de cada uma) e as referências \
             de preço (Bazin, prêmios). Só as chaves mandadas mudam. Diga o valor de hoje e o \
             novo e confirme com a pessoa antes. Fica no histórico e se desfaz.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": { "type": "string",
                                   "description": "A carteira, ou Todas para mudar só as referências." },
                    "rules": { "type": "object",
                               "description": "{código: {enabled, threshold}}, os códigos de get_analysis." }
                }
            })),
        )
        .with_title("Regras da análise")
        .with_annotations(write_hints("Regras da análise", true, true)),
        Tool::new(
            ToolName::SetIncomeAuto.as_str(),
            "Liga ou desliga os proventos automáticos (os anunciados que o Prumo lança \
             sozinho). Desligar apaga os automáticos lançados; o Desfazer os refaz. Confirme com \
             a pessoa antes. Fica no histórico e se desfaz.",
            schema(json!({
                "type": "object",
                "properties": { "enabled": { "type": "boolean" } },
                "required": ["enabled"]
            })),
        )
        .with_title("Proventos automáticos")
        .with_annotations(write_hints("Proventos automáticos", true, true)),
        Tool::new(
            ToolName::SetAlerts.as_str(),
            "Muda as preferências dos alertas: o horário, esconder valores e cada tipo (ligado e \
             limite). Vincular ou desvincular o Telegram é só no app. Só as chaves mandadas \
             mudam. Confirme com a pessoa antes. Fica no histórico e se desfaz.",
            schema(json!({
                "type": "object",
                "properties": {
                    "send_at": { "type": "string", "description": "HH:MM." },
                    "hide_values": { "type": "boolean" },
                    "types": { "type": "object",
                               "description": "{tipo: {enabled, threshold}}." }
                }
            })),
        )
        .with_title("Alertas")
        .with_annotations(write_hints("Alertas", true, true)),
        Tool::new(
            ToolName::SetBasketSettings.as_str(),
            "Muda os ajustes da cesta: o tamanho, a liquidez mínima e o máximo por segmento. \
             Campo ausente fica como está. Confirme com a pessoa antes. Fica no histórico e se \
             desfaz.",
            schema(json!({
                "type": "object",
                "properties": {
                    "basket_size": { "type": "integer", "minimum": 3, "maximum": 10 },
                    "min_liquidity": { "type": "number", "minimum": 0,
                                       "description": "Em reais." },
                    "max_per_segment": { "type": "integer", "minimum": 1, "maximum": 10 }
                }
            })),
        )
        .with_title("Ajustes da cesta")
        .with_annotations(write_hints("Ajustes da cesta", true, true)),
    ]
}

pub(super) async fn asset_limit(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn analysis_rules(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn income_auto(
    _arguments: &JsonObject,
    _ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn alerts(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}

pub(super) async fn basket(_arguments: &JsonObject, _ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    Err(Refusal::new("failed", "Ainda não disponível."))
}
