//! Os ajustes que gravam pelo MCP (docs/mcp.md, "Ajustes"; frente C do PR 2):
//! o limite por ativo de uma carteira, as regras da análise, a chave dos
//! proventos automáticos, as preferências dos alertas (vincular o Telegram é
//! só no app) e os ajustes da cesta. A mesma regra da tela, com histórico e
//! Desfazer pelo motor de valores (`store::assistant_changes::settings`): só
//! as chaves mexidas, com o valor de antes e o de depois.
//!
//! Cada ajuste só grava as chaves que o pedido muda; pedido igual ao de hoje
//! responde `changed: false`, sem linha no histórico.

use rmcp::model::{JsonObject, Tool};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};

use super::changes::action_change;
use super::contribute::{means_all, one_portfolio};
use super::inputs::{self, dto_json, optional_decimal, PortfolioRef};
use super::tools::{args, schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::{write_hints, UNDO_HINT};
use crate::alerts::tax_year_covered;
use crate::domain::alerts::{format_send_at, AlertKind};
use crate::domain::analysis::{AnalysisConfig, RuleId};
use crate::domain::assistant_changes::ChangeAction;
use crate::domain::income::today_in_brazil;
use crate::domain::portfolio::Scope;
use crate::http::alerts::{save_in as save_alerts_in, AlertsRequest};
use crate::http::allocation::{save_settings_in as save_limit_in, AllocationSettingsDto};
use crate::http::analysis::{save_rules_in, ConfigRequest};
use crate::http::criteria::{save_settings_in as save_basket_in, StrategySettingsDto};
use crate::http::dto::patch_decimal;
use crate::http::income_auto::save_in as save_income_auto_in;
use crate::store::assistant_changes::NewChange;
use crate::store::{rules_portfolio, SettingsPatch};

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
                               "description": "{código: {enabled, threshold}}, os códigos de get_analysis. O limite na unidade da regra (% ou quantidade)." },
                    "bazin_yield": { "type": "number", "description": "O rendimento-alvo do Bazin das ações da B3, em % ao ano." },
                    "bazin_yield_us": { "type": "number", "description": "O rendimento-alvo do Bazin dos papéis dos EUA, em % ao ano." },
                    "brick_premium": { "type": "number", "description": "O prêmio dos FIIs de tijolo, em pontos percentuais." },
                    "paper_premium": { "type": "number", "description": "O prêmio dos FIIs de papel, em pontos percentuais." }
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

/// A resposta de um ajuste: o que a ferramenta devolve, mais `changed`,
/// `change_id` e a frase com o aviso do Desfazer. Nada mudou: sem
/// `change_id`.
pub(super) fn done(
    mut object: Value,
    changed: bool,
    change: &NewChange<'_>,
    said: String,
) -> Outcome {
    object["changed"] = json!(changed);
    object["change_id"] = if changed {
        json!(change.id)
    } else {
        Value::Null
    };
    object["message"] = json!(if changed {
        format!("{said} {UNDO_HINT}")
    } else {
        format!("Nada mudou: {said}")
    });
    let mut outcome = Outcome::ok(object);
    outcome.count = Some(u32::from(changed));
    outcome
}

// ----------------------------------------------------- limite por ativo --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitArgs {
    portfolio: String,
    #[serde(default, deserialize_with = "patch_decimal")]
    max_asset_percent: Option<Option<Decimal>>,
}

fn limit_text(percent: Option<f64>) -> String {
    percent.map_or_else(|| "desligado".to_owned(), |p| format!("{p}%"))
}

pub(super) async fn asset_limit(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: LimitArgs = args(arguments)?;
    let Some(percent) = a.max_asset_percent else {
        return Err(Refusal::invalid(
            "Mande max_asset_percent: o limite em %, ou null para desligar.",
        ));
    };
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = one_portfolio(
        &active,
        Some(&a.portfolio),
        "O limite por ativo vale para uma carteira só, não para todas.",
    )?;
    let before = ctx.store.allocation_limits(portfolio.id).await?;
    let change = NewChange {
        portfolio: Some(portfolio.id),
        target: Some(format!("asset_limit:{}", portfolio.id.as_uuid())),
        ..action_change(ctx, ChangeAction::SetAssetLimit)
    };
    let (limits, changed) =
        save_limit_in(ctx.store, ctx.user, portfolio.id, percent, Some(&change)).await?;
    let (was, now) = (
        AllocationSettingsDto::from(before).max_asset_percent,
        AllocationSettingsDto::from(limits).max_asset_percent,
    );
    let said = if changed {
        format!(
            "O limite por ativo de {} passou de {} para {}.",
            portfolio.name,
            limit_text(was),
            limit_text(now)
        )
    } else {
        format!(
            "o limite por ativo de {} já era {}.",
            portfolio.name,
            limit_text(now)
        )
    };
    let object = json!({ "portfolio": portfolio.json(), "max_asset_percent": now });
    Ok(done(object, changed, &change, said))
}

// ------------------------------------------------- regras da análise --

/// A carteira das regras: a pedida; "Todas" (ou, sem regra no pedido e sem
/// carteira, as referências da pessoa) é o alcance de todas.
async fn rules_scope(
    ctx: &Ctx<'_>,
    raw: Option<&str>,
    has_rules: bool,
) -> Result<(Scope, Option<PortfolioRef>), Refusal> {
    let active = inputs::active_portfolios(ctx).await?;
    let all = ctx.store.person_scope(ctx.user).await?;
    match inputs::pick_portfolio(&active, raw) {
        Ok(Some(chosen)) => Ok((Scope::One(chosen.id), Some(chosen))),
        Ok(None) if !has_rules => Ok((all, None)),
        Ok(None) => {
            let chosen = inputs::writable(&active, None)?;
            Ok((Scope::One(chosen.id), Some(chosen)))
        }
        Err(_) if raw.is_some_and(means_all) => Ok((all, None)),
        Err(refusal) => Err(refusal),
    }
}

/// As regras de `asked` como estão agora (só as que o pedido citou).
fn rules_now(config: &AnalysisConfig, asked: &[RuleId]) -> Value {
    Value::Object(
        asked
            .iter()
            .map(|rule| {
                let setting = config.get(*rule);
                (
                    rule.as_str().to_owned(),
                    json!({ "enabled": setting.enabled,
                            "threshold": setting.threshold.and_then(|t| t.to_f64()) }),
                )
            })
            .collect(),
    )
}

pub(super) async fn analysis_rules(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let mut rest = arguments.clone();
    let raw = match rest.remove("portfolio") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text),
        Some(_) => return Err(Refusal::invalid("portfolio é o nome ou o id da carteira.")),
    };
    let body: ConfigRequest = args(&rest)?;
    let (scope, chosen) = rules_scope(ctx, raw.as_deref(), !body.rules.is_empty()).await?;
    let change = NewChange {
        portfolio: chosen.as_ref().map(|p| p.id),
        target: Some("analysis_rules".to_owned()),
        ..action_change(ctx, ChangeAction::SetAnalysisRules)
    };
    let asked: Vec<RuleId> = body.rules.keys().copied().collect();
    let changed = save_rules_in(ctx.store, ctx.user, &scope, body, Some(&change)).await?;
    let config = ctx.store.analysis_config(rules_portfolio(&scope)).await?;
    let refs = ctx.store.reference_settings(ctx.user).await?;
    let object = json!({
        "portfolio": inputs::scope_json(chosen.as_ref()),
        "rules": rules_now(&config, &asked),
        "references": {
            "bazin_yield": refs.bazin_yield.to_f64(),
            "bazin_yield_us": refs.bazin_yield_us.to_f64(),
            "brick_premium": refs.premiums.brick.to_f64(),
            "paper_premium": refs.premiums.paper.to_f64(),
        },
    });
    let said = if changed {
        "As regras da análise foram atualizadas.".to_owned()
    } else {
        "as regras e as referências já estavam assim.".to_owned()
    };
    Ok(done(object, changed, &change, said))
}

// ------------------------------------------- proventos automáticos --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IncomeAutoArgs {
    enabled: bool,
}

pub(super) async fn income_auto(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: IncomeAutoArgs = args(arguments)?;
    let change = NewChange {
        target: Some("income_auto".to_owned()),
        ..action_change(ctx, ChangeAction::SetIncomeAuto)
    };
    let saved = save_income_auto_in(ctx.store, ctx.user, a.enabled, Some(&change)).await?;
    let mut object = json!({ "enabled": a.enabled });
    if saved.changed && !a.enabled {
        object["deleted"] = json!(saved.deleted);
    }
    let said = match (saved.changed, a.enabled) {
        (false, true) => "os proventos automáticos já estavam ligados.".to_owned(),
        (false, false) => "os proventos automáticos já estavam desligados.".to_owned(),
        (true, true) if saved.regenerated => "Proventos automáticos ligados e refeitos.".to_owned(),
        (true, true) => "Proventos automáticos ligados; entram na próxima rodada.".to_owned(),
        (true, false) => format!(
            "Proventos automáticos desligados; {} automáticos lançados saíram.",
            saved.deleted
        ),
    };
    Ok(done(object, saved.changed, &change, said))
}

// ---------------------------------------------------------- alertas --

/// As preferências de agora, sem o chat do Telegram: o horário, esconder
/// valores e os tipos que o pedido citou.
async fn alerts_now(ctx: &Ctx<'_>, asked: &[String]) -> Result<Value, Refusal> {
    let settings = ctx.store.alert_settings(ctx.user).await?;
    let (config, _) = ctx.store.alert_config(ctx.user).await?;
    let types: serde_json::Map<String, Value> = asked
        .iter()
        .filter_map(|name| {
            let kind = AlertKind::parse(name)?;
            let setting = config.get(kind);
            Some((
                name.clone(),
                json!({ "enabled": setting.enabled,
                        "threshold": setting.threshold.and_then(|t| t.to_f64()) }),
            ))
        })
        .collect();
    Ok(json!({
        "send_at": format_send_at(settings.send_at),
        "hide_values": settings.hide_values,
        "types": types,
    }))
}

pub(super) async fn alerts(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let body: AlertsRequest = args(arguments)?;
    let asked: Vec<String> = body
        .types
        .iter()
        .flat_map(|types| types.keys().cloned())
        .collect();
    let tax_rules = tax_year_covered(today_in_brazil(ctx.now).year());
    let change = NewChange {
        target: Some("alerts".to_owned()),
        ..action_change(ctx, ChangeAction::SetAlerts)
    };
    let changed = save_alerts_in(ctx.store, ctx.user, tax_rules, body, Some(&change)).await?;
    let object = alerts_now(ctx, &asked).await?;
    let said = if changed {
        "As preferências dos alertas foram atualizadas.".to_owned()
    } else {
        "as preferências dos alertas já estavam assim.".to_owned()
    };
    Ok(done(object, changed, &change, said))
}

// ------------------------------------------------------------ cesta --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BasketArgs {
    basket_size: Option<u8>,
    #[serde(default, deserialize_with = "optional_decimal")]
    min_liquidity: Option<Decimal>,
    max_per_segment: Option<u8>,
}

pub(super) async fn basket(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: BasketArgs = args(arguments)?;
    let patch = SettingsPatch {
        basket_size: a.basket_size,
        min_liquidity: a.min_liquidity,
        max_per_segment: a.max_per_segment,
    };
    if patch == SettingsPatch::default() {
        return Err(Refusal::invalid(
            "Mande ao menos um: basket_size, min_liquidity ou max_per_segment.",
        ));
    }
    let change = NewChange {
        target: Some("basket_settings".to_owned()),
        ..action_change(ctx, ChangeAction::SetBasketSettings)
    };
    let (settings, changed) = save_basket_in(ctx.store, ctx.user, &patch, Some(&change)).await?;
    let object = json!({ "settings": dto_json(&StrategySettingsDto::from(settings))? });
    let said = if changed {
        "Os ajustes da cesta foram atualizados.".to_owned()
    } else {
        "os ajustes da cesta já estavam assim.".to_owned()
    };
    Ok(done(object, changed, &change, said))
}
