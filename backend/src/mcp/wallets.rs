//! A carteira pelo MCP (docs/mcp.md, "Ferramentas"): o caixa (`get_cash`),
//! criar e editar carteira (`create_portfolio`, `update_portfolio`) e as
//! metas por classe (`set_class_targets`). A validação e a escrita são as da
//! tela — `http::portfolios::{create_in, update_in}`,
//! `http::handlers::goal_targets` e `Store::set_goals` —, e cada escrita que
//! muda alguma coisa fica no histórico e se desfaz. O assistente nunca apaga
//! carteira: arquiva.

use std::collections::HashMap;

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::changes::action_change;
use super::inputs::{self, PortfolioRef};
use super::tools::{args, read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::asset_class::AssetClass;
use crate::domain::assistant_changes::{targets_value, ChangeAction};
use crate::domain::income::today_in_brazil;
use crate::error::ApiError;
use crate::http::cash::CashDto;
use crate::http::handlers::goal_targets;
use crate::http::portfolios::{create_in, update_in, UpdatePortfolioRequest};
use crate::store::portfolios::Portfolio;
use crate::store::taxpayers::Taxpayer;

/// A frase do desfazer, igual em toda escrita daqui.
pub(super) const UNDO_HINT: &str = "Para desfazer: undo_last_batch, ou o Desfazer no app.";

fn portfolio_property(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn taxpayer_property() -> Value {
    json!({
        "type": "string",
        "description": "O titular do IR: o nome (ou o id) de um titular da pessoa, ou none para \
                        deixar a carteira fora do IR."
    })
}

pub(super) fn write_hints(title: &str, destructive: bool, idempotent: bool) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(false)
        .destructive(destructive)
        .idempotent(idempotent)
        .open_world(false)
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetCash.as_str(),
            "O caixa da carteira, como a tela Aportar mostra: o saldo para aportar, desde \
             quando conta, os proventos recebidos, as vendas e resgates, o que os aportes já \
             usaram e os movimentos mais novos. O caixa é calculado, não tem lançamento \
             próprio: proventos e vendas entram, o caixa usado em aporte (cash_used de \
             register_contribution) sai. Sem portfolio: a soma das carteiras ativas.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": portfolio_property("O nome (ou o id) da carteira. Sem ele: todas as ativas.")
                }
            })),
        )
        .with_title("Caixa")
        .with_annotations(read_only("Caixa")),
        Tool::new(
            ToolName::CreatePortfolio.as_str(),
            "Cria uma carteira, vazia, no fim da ordem, com o caixa começando hoje. O titular \
             do IR é o da própria pessoa, salvo outro pedido. A pessoa tem até 20 carteiras \
             (arquivadas contam). Confirme com a pessoa antes. Fica no histórico e se desfaz \
             enquanto a carteira estiver vazia e como foi criada.",
            schema(json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "minLength": 1, "maxLength": 60,
                              "description": "O nome da carteira (único entre as da pessoa)." },
                    "taxpayer": taxpayer_property()
                },
                "required": ["name"]
            })),
        )
        .with_title("Criar carteira")
        .with_annotations(write_hints("Criar carteira", false, false)),
        Tool::new(
            ToolName::UpdatePortfolio.as_str(),
            "Muda uma carteira: o nome, a posição na ordem, o titular do IR, ou arquiva e \
             desarquiva (a carteira arquivada sai de Todas e das escritas; nada se apaga; a \
             primeira carteira não se arquiva). O assistente não apaga carteira. Confirme com \
             a pessoa antes. Fica no histórico e se desfaz enquanto cada campo continuar \
             como o assistente deixou.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": portfolio_property("O nome (ou o id) da carteira, arquivada inclusive."),
                    "name": { "type": "string", "minLength": 1, "maxLength": 60,
                              "description": "O nome novo." },
                    "position": { "type": "integer", "minimum": 1,
                                  "description": "A posição nova na ordem (1 = primeira); as outras se ajeitam em volta." },
                    "taxpayer": taxpayer_property(),
                    "archived": { "type": "boolean", "description": "true arquiva; false desarquiva." }
                },
                "required": ["portfolio"]
            })),
        )
        .with_title("Editar carteira")
        .with_annotations(write_hints("Editar carteira", true, true)),
        Tool::new(
            ToolName::SetClassTargets.as_str(),
            "Troca as metas por classe da carteira: o percentual de cada classe, de 0 a 100 \
             com até duas casas, somando 100 (a classe que falta fica com zero). É a meta da \
             tela de metas, não o limite por ativo. Confirme com a pessoa antes. Fica no \
             histórico e se desfaz enquanto as metas forem as que o assistente deixou.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": portfolio_property("O nome (ou o id) da carteira. Obrigatório quando a pessoa tem mais de uma carteira ativa."),
                    "targets": {
                        "type": "object",
                        "description": "O percentual de cada classe.",
                        "properties": {
                            "br_stocks": { "type": "number" }, "br_reits": { "type": "number" },
                            "intl_stocks": { "type": "number" }, "us_reits": { "type": "number" },
                            "crypto": { "type": "number" }, "fixed_income": { "type": "number" },
                            "intl_fixed_income": { "type": "number" }
                        },
                        "additionalProperties": false
                    }
                },
                "required": ["targets"]
            })),
        )
        .with_title("Metas por classe")
        .with_annotations(write_hints("Metas por classe", true, true)),
    ]
}

/// A carteira como o assistente lê.
fn portfolio_json(portfolio: &Portfolio, taxpayers: &[Taxpayer]) -> Value {
    let taxpayer = portfolio
        .taxpayer_id
        .and_then(|id| taxpayers.iter().find(|t| t.id == id))
        .map(|t| json!({ "id": t.id, "name": t.name }));
    json!({
        "id": portfolio.id,
        "name": portfolio.name,
        "position": portfolio.position,
        "archived": portfolio.archived_at.is_some(),
        "taxpayer": taxpayer,
    })
}

async fn taxpayers(ctx: &Ctx<'_>) -> Result<Vec<Taxpayer>, Refusal> {
    Ok(ctx
        .store
        .taxpayers(ctx.user)
        .await?
        .into_iter()
        .map(|t| t.taxpayer)
        .collect())
}

/// O titular pedido: `none` tira do IR; senão o id ou o nome (sem diferença de
/// maiúsculas). `None`: nada pedido.
pub(super) fn taxpayer_choice(
    all: &[Taxpayer],
    raw: Option<&str>,
) -> Result<Option<Option<Uuid>>, Refusal> {
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    if raw.eq_ignore_ascii_case("none") {
        return Ok(Some(None));
    }
    let by_id = raw.parse::<Uuid>().ok();
    let lower = raw.to_lowercase();
    let found: Vec<&Taxpayer> = all
        .iter()
        .filter(|t| Some(t.id) == by_id || t.name.trim().to_lowercase() == lower)
        .collect();
    match found.as_slice() {
        [only] => Ok(Some(Some(only.id))),
        _ => {
            let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
            Err(Refusal::new(
                "refused_not_found",
                format!(
                    "Titular \"{raw}\" não encontrado. Os titulares: {}; ou none, fora do IR.",
                    names.join(", ")
                ),
            ))
        }
    }
}

/// A ação foi registrada (a escrita só registra o que mudou alguma coisa).
pub(super) async fn recorded(ctx: &Ctx<'_>, change: Uuid) -> Result<bool, Refusal> {
    Ok(ctx
        .store
        .assistant_change(ctx.user, change)
        .await?
        .is_some())
}

// ---------------------------------------------------------------- caixa --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CashArgs {
    portfolio: Option<String>,
}

pub(super) async fn get_cash(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: CashArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let names: HashMap<Uuid, &str> = active
        .iter()
        .map(|p| (p.id.as_uuid(), p.name.as_str()))
        .collect();
    let report = ctx
        .store
        .cash(&scope, today_in_brazil(ctx.now))
        .await
        .map_err(ApiError::from)?;
    let mut cash = serde_json::to_value(CashDto::newest_first(report))
        .map_err(|_| Refusal::invalid("O caixa não pôde ser lido."))?;
    if let Some(recent) = cash.get_mut("recent").and_then(Value::as_array_mut) {
        for movement in recent {
            let name = movement["portfolio_id"]
                .as_str()
                .and_then(|id| id.parse::<Uuid>().ok())
                .and_then(|id| names.get(&id).copied());
            movement["portfolio"] = json!(name);
        }
    }
    cash["portfolio"] = chosen.as_ref().map_or(Value::Null, PortfolioRef::json);
    cash["how"] = json!(
        "Calculado: proventos recebidos e vendas/resgates entram, o caixa usado em aportes \
         sai. Não há lançamento de caixa: o que muda o caixa é provento, venda, resgate e \
         aporte com caixa usado."
    );
    Ok(Outcome::ok(cash))
}

// --------------------------------------------------------- criar carteira --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    name: String,
    taxpayer: Option<String>,
}

pub(super) async fn create(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: CreateArgs = args(arguments)?;
    let all = taxpayers(ctx).await?;
    let taxpayer = taxpayer_choice(&all, a.taxpayer.as_deref())?;
    let change = action_change(ctx, ChangeAction::CreatePortfolio);
    let created = create_in(ctx.store, ctx.user, &a.name, taxpayer, Some(&change)).await?;
    let mut outcome = Outcome::ok(json!({
        "portfolio": portfolio_json(&created, &all),
        "changed": true,
        "change_id": change.id,
        "message": format!(
            "A carteira {} foi criada, vazia. Ativos entram com add_to_portfolio. {UNDO_HINT}",
            created.name
        ),
    }));
    outcome.count = Some(1);
    Ok(outcome)
}

// -------------------------------------------------------- editar carteira --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    portfolio: String,
    name: Option<String>,
    position: Option<i16>,
    taxpayer: Option<String>,
    archived: Option<bool>,
}

/// Todas as carteiras da pessoa, arquivadas inclusive (desarquivar pede a
/// arquivada).
async fn every_portfolio(ctx: &Ctx<'_>) -> Result<Vec<PortfolioRef>, Refusal> {
    Ok(ctx
        .store
        .portfolios(ctx.user)
        .await?
        .into_iter()
        .map(|p| PortfolioRef {
            id: p.id,
            name: p.name,
        })
        .collect())
}

pub(super) async fn update(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: UpdateArgs = args(arguments)?;
    let every = every_portfolio(ctx).await?;
    let chosen = inputs::pick_portfolio(&every, Some(&a.portfolio))?
        .ok_or_else(|| Refusal::invalid("Diga a carteira (portfolio)."))?;
    let all = taxpayers(ctx).await?;
    let body = UpdatePortfolioRequest {
        name: a.name,
        position: a.position,
        taxpayer_id: taxpayer_choice(&all, a.taxpayer.as_deref())?,
        archived: a.archived,
    };
    let asks_nothing = body.name.is_none()
        && body.position.is_none()
        && body.taxpayer_id.is_none()
        && body.archived.is_none();
    if asks_nothing {
        return Err(Refusal::invalid(
            "Nada a mudar: mande name, position, taxpayer ou archived.",
        ));
    }
    let change = action_change(ctx, ChangeAction::UpdatePortfolio);
    let updated = update_in(ctx.store, ctx.user, chosen.id, &body, Some(&change)).await?;
    let stored = ctx.store.assistant_change(ctx.user, change.id).await?;
    let changed = stored.is_some();
    let message = if changed {
        format!("A carteira {} mudou. {UNDO_HINT}", updated.name)
    } else {
        format!("Nada mudou: a carteira {} já estava assim.", updated.name)
    };
    let mut outcome = Outcome::ok(json!({
        "portfolio": portfolio_json(&updated, &all),
        "before": stored.as_ref().and_then(|c| c.before.clone()),
        "after": stored.as_ref().and_then(|c| c.after.clone()),
        "changed": changed,
        "change_id": changed.then_some(change.id),
        "message": message,
    }));
    outcome.count = Some(u32::from(changed));
    Ok(outcome)
}

// ------------------------------------------------------------------ metas --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetsArgs {
    portfolio: Option<String>,
    targets: serde_json::Map<String, Value>,
}

pub(super) async fn set_class_targets(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: TargetsArgs = args(arguments)?;
    let mut raw = Vec::with_capacity(a.targets.len());
    for (key, value) in a.targets {
        let class = AssetClass::parse(key.trim())
            .ok_or_else(|| Refusal::invalid(format!("Classe desconhecida: {key}.")))?;
        raw.push((class, value));
    }
    let targets = goal_targets(raw)?;
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = inputs::writable(&active, a.portfolio.as_deref())?;
    let change = action_change(ctx, ChangeAction::SetClassTargets);
    let today = today_in_brazil(ctx.now);
    let before = ctx
        .store
        .set_goals(ctx.user, portfolio.id, targets, today, Some(&change))
        .await
        .map_err(ApiError::from)?;
    let changed = before != targets;
    let message = if changed {
        format!(
            "As metas por classe da carteira {} mudaram. {UNDO_HINT}",
            portfolio.name
        )
    } else {
        format!(
            "Nada mudou: as metas da carteira {} já eram essas.",
            portfolio.name
        )
    };
    let mut outcome = Outcome::ok(json!({
        "portfolio": portfolio.json(),
        "before": targets_value(before),
        "after": targets_value(targets),
        "changed": changed,
        "change_id": changed.then_some(change.id),
        "message": message,
    }));
    outcome.count = Some(u32::from(changed));
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taxpayer(n: u128, name: &str) -> Taxpayer {
        Taxpayer {
            id: Uuid::from_u128(n),
            name: name.to_owned(),
            is_self: n == 1,
        }
    }

    #[test]
    fn the_taxpayer_comes_by_name_id_or_none() {
        let all = [taxpayer(1, "Eu"), taxpayer(2, "Da Ana")];
        assert_eq!(taxpayer_choice(&all, None).unwrap(), None);
        assert_eq!(taxpayer_choice(&all, Some("  ")).unwrap(), None);
        assert_eq!(taxpayer_choice(&all, Some("none")).unwrap(), Some(None));
        assert_eq!(
            taxpayer_choice(&all, Some("da ana")).unwrap(),
            Some(Some(Uuid::from_u128(2)))
        );
        let id = Uuid::from_u128(1).to_string();
        assert_eq!(
            taxpayer_choice(&all, Some(&id)).unwrap(),
            Some(Some(Uuid::from_u128(1)))
        );
        let missing = taxpayer_choice(&all, Some("Bia")).unwrap_err();
        assert_eq!(missing.outcome, "refused_not_found");
        assert!(
            missing.message.contains("Eu, Da Ana"),
            "{}",
            missing.message
        );
    }
}
