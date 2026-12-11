//! As leituras da carteira pelo MCP (docs/mcp.md, "Ferramentas"): posições
//! (`get_portfolio`), aportes (`list_contributions`), proventos
//! (`get_income`) e IR (`get_taxes`). Cada uma lê o mesmo que a tela —
//! `service::portfolio`, o resumo da Renda, a apuração do IR — e devolve um
//! resumo compacto. Nada de documento: nem CPF, nem CNPJ, nem conta de
//! corretora; o titular do IR aparece só pelo nome que a pessoa deu.

use std::collections::HashMap;

use rmcp::model::Tool;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use time::{Date, Duration};

use super::inputs::{self, number, optional_number, PortfolioRef};
use super::tools::{args, read_only, rfc3339, schema, Ctx, Outcome, Refusal, ToolName};
use crate::ceiling;
use crate::domain::answers::short_text;
use crate::domain::income::today_in_brazil;
use crate::domain::portfolio::PortfolioId;
use crate::http::dto::{AssetDto, ContributionDto};
use crate::http::references::CeilingDto;
use crate::http::taxpayers::TaxScope;
use crate::http::{income as income_http, tax, tax_abroad};
use crate::service;
use crate::store::{IncomeEvent, IncomeFilter};

/// Quantos aportes `list_contributions` devolve sem pedido, e no máximo.
const CONTRIBUTIONS_DEFAULT: usize = 30;
const CONTRIBUTIONS_MAX: usize = 200;
/// O teto de proventos de `get_income`.
const INCOME_MAX: i64 = 500;
/// O tamanho do texto de fora (nome de ativo) numa resposta.
const NAME_MAX: usize = 120;

fn portfolio_property() -> Value {
    json!({
        "type": "string",
        "description": "Opcional: o nome (ou o id) de uma carteira. Sem ele, todas as carteiras ativas juntas, como \"Todas\" no app."
    })
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    let scope_only =
        json!({ "type": "object", "properties": { "portfolio": portfolio_property() } });
    vec![
        Tool::new(
            ToolName::GetPortfolio.as_str(),
            "As posições da pessoa: quantidade, preço médio, custo, preço, valor, peso na \
             carteira, peso da classe contra a meta, ganho não realizado, rentabilidade, nota \
             e teto (a escolha e o valor de hoje). Sem carteira, todas as ativas juntas, com a \
             parte de cada carteira. Valores em reais.",
            schema(scope_only.clone()),
        )
        .with_title("Carteira")
        .with_annotations(read_only("Carteira")),
        Tool::new(
            ToolName::ListContributions.as_str(),
            "Os aportes registrados, do mais novo: data, carteira, valor, quanto foi investido, \
             quanto saiu do caixa e os itens (símbolo, quantidade, preço, valor).",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": portfolio_property(),
                    "limit": { "type": "integer", "minimum": 1, "maximum": CONTRIBUTIONS_MAX,
                               "description": "Quantos aportes (padrão 30, até 200)." }
                }
            })),
        )
        .with_title("Aportes")
        .with_annotations(read_only("Aportes")),
        Tool::new(
            ToolName::GetIncome.as_str(),
            "Os proventos da janela (padrão: os últimos 12 meses; até 500): pagamento, data ex, \
             símbolo, tipo, valor por cota, quantidade, bruto, IR retido, líquido e situação; e \
             os totais (da janela, de 12 meses, média mensal, por pagador e a receber).",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": portfolio_property(),
                    "from": { "type": "string", "format": "date",
                              "description": "Opcional: o primeiro dia de pagamento (AAAA-MM-DD)." },
                    "to": { "type": "string", "format": "date",
                            "description": "Opcional: o último dia de pagamento (AAAA-MM-DD)." },
                    "symbol": { "type": "string", "description": "Opcional: só os proventos deste ativo." }
                }
            })),
        )
        .with_title("Proventos")
        .with_annotations(read_only("Proventos")),
        Tool::new(
            ToolName::GetTaxes.as_str(),
            "O IR do ano (padrão: o de hoje) do titular: por mês, vendas, isenção, ganho ou \
             prejuízo por tipo, imposto e DARFs (código, valor, vencimento, pago); o prejuízo a \
             compensar, os DARFs pendentes e o resumo do exterior. O titular aparece só pelo \
             nome que a pessoa deu; nenhum documento sai daqui.",
            schema(json!({
                "type": "object",
                "properties": {
                    "year": { "type": "integer", "description": "Opcional: o ano-calendário." },
                    "portfolio": { "type": "string",
                                   "description": "Opcional: uma carteira; o IR é o do titular dela. Sem ela, o da própria pessoa." }
                }
            })),
        )
        .with_title("Impostos")
        .with_annotations(read_only("Impostos")),
    ]
}

/// O dia de hoje em Brasília.
fn today(ctx: &Ctx<'_>) -> Date {
    today_in_brazil(ctx.now)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeArgs {
    portfolio: Option<String>,
}

// ----------------------------------------------------------- carteira --

/// A parte de uma carteira numa posição de "Todas".
fn part_json(part: &crate::http::dto::AssetPartDto, names: &HashMap<PortfolioId, String>) -> Value {
    json!({
        "portfolio_id": part.portfolio_id,
        "portfolio": names.get(&part.portfolio_id),
        "quantity": number(part.quantity),
        "average_price": optional_number(part.average_price),
        "cost_basis": optional_number(part.cost_basis),
        "current_value": number(part.current_value),
    })
}

fn weight(value: Decimal, total: Decimal) -> Value {
    if total.is_zero() {
        return Value::Null;
    }
    number((value / total * Decimal::ONE_HUNDRED).round_dp(2))
}

fn position_json(
    dto: &AssetDto,
    market: &str,
    total: Decimal,
    names: Option<&HashMap<PortfolioId, String>>,
) -> Value {
    let mut out = json!({
        "symbol": dto.symbol,
        "market": market,
        "name": short_text(&dto.display_name, NAME_MAX),
        "asset_class": dto.asset_class.as_str(),
        "quantity": number(dto.quantity),
        "average_price": optional_number(dto.average_price),
        "cost_basis": optional_number(dto.cost_basis),
        "price": optional_number(dto.unit_price),
        "quote_currency": dto.currency,
        "current_value": number(dto.current_value),
        "weight_percent": weight(dto.current_value, total),
        "class_percent": number(dto.class_percent),
        "ideal_class_percent": number(dto.ideal_class_percent),
        "unrealized_gain": optional_number(dto.unrealized_gain),
        "return_percent": optional_number(dto.return_percent),
        "score": dto.score,
        "ceiling": dto.ceiling.as_ref().map(ceiling_json),
    });
    if let Some(names) = names {
        out["portfolios"] = dto.portfolios.iter().map(|p| part_json(p, names)).collect();
    }
    out
}

pub(super) fn ceiling_json(ceiling: &CeilingDto) -> Value {
    json!({
        "method": ceiling.method,
        "value": optional_number(ceiling.value),
        "unavailable_reason": ceiling.unavailable_reason,
    })
}

pub(super) async fn get_portfolio(
    arguments: &rmcp::model::JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: ScopeArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let view = service::portfolio(ctx.store, ctx.user, &scope).await?;
    let ceilings = ceiling::resolve_ceilings(ctx.store, ctx.user, &view, today(ctx)).await?;
    let names: HashMap<PortfolioId, String> =
        active.iter().map(|p| (p.id, p.name.clone())).collect();
    let split = chosen.is_none().then_some(&names);
    let mut cost_basis = Decimal::ZERO;
    let positions: Vec<Value> = view
        .assets
        .iter()
        .map(|a| {
            let dto = AssetDto::new(a, ceilings.get(&a.asset.id).copied().unwrap_or_default());
            cost_basis += dto.cost_basis.unwrap_or_default();
            let market = crate::store::answers::market_text(a.asset.market());
            position_json(&dto, market, view.total_value, split)
        })
        .collect();
    let classes: Vec<Value> = view
        .classes
        .iter()
        .filter(|c| c.asset_count > 0 || !c.target_percent.is_zero())
        .map(|c| {
            json!({
                "asset_class": c.asset_class.as_str(),
                "current_value": number(c.current_value),
                "current_percent": number(c.current_percent),
                "target_percent": number(c.target_percent),
                "gap_percent": number(c.current_percent - c.target_percent),
                "asset_count": c.asset_count,
            })
        })
        .collect();
    let profit = &view.profit;
    let out = json!({
        "scope": chosen.as_ref().map_or_else(|| json!("all"), PortfolioRef::json),
        "portfolios": active.iter().map(PortfolioRef::json).collect::<Vec<_>>(),
        "currency": "BRL",
        "quotes_updated_at": view.quotes_updated_at.map_or(Value::Null, rfc3339),
        "classes": classes,
        "positions": positions,
        "totals": {
            "current_value": number(view.total_value),
            "cost_basis_known": number(cost_basis),
            "unrealized_gain": number(profit.unrealized),
            "realized_gain": number(profit.realized),
            "income_received": number(profit.income_received),
            "total_profit": number(profit.total),
            "partial": profit.partial,
        },
        "note": "Valores em reais (o preço de ativo de fora já convertido; quote_currency é a \
                 moeda da cotação). Sem carteira pedida, a meta por classe é zero (como em \
                 \"Todas\" no app), a não ser com uma carteira só.",
    });
    Ok(Outcome::ok(out))
}

// ------------------------------------------------------------- aportes --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContributionArgs {
    portfolio: Option<String>,
    limit: Option<usize>,
}

pub(super) async fn list_contributions(
    arguments: &rmcp::model::JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: ContributionArgs = args(arguments)?;
    let limit = a.limit.unwrap_or(CONTRIBUTIONS_DEFAULT);
    if !(1..=CONTRIBUTIONS_MAX).contains(&limit) {
        return Err(Refusal::invalid(format!(
            "O limite vai de 1 a {CONTRIBUTIONS_MAX}."
        )));
    }
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let names: HashMap<PortfolioId, String> =
        active.iter().map(|p| (p.id, p.name.clone())).collect();
    let list = ctx
        .store
        .contributions(&scope, Some(crate::store::CONTRIBUTIONS_SHOWN))
        .await?;
    let contributions: Vec<Value> = list
        .iter()
        .take(limit)
        .map(|c| {
            let dto = ContributionDto::from(c);
            json!({
                "id": dto.id,
                "at": rfc3339(dto.created_at),
                "portfolio": names.get(&dto.portfolio_id),
                "amount": number(dto.amount),
                "invested": number(dto.invested),
                "cash_used": number(dto.cash_used),
                "items": dto.items.iter().map(|i| json!({
                    "symbol": i.symbol,
                    "name": short_text(&i.display_name, NAME_MAX),
                    "quantity": number(i.quantity),
                    "unit_price": number(i.unit_price),
                    "value": number(i.value),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(Outcome::ok(json!({
        "scope": chosen.as_ref().map_or_else(|| json!("all"), PortfolioRef::json),
        "contributions": contributions,
        "count": contributions.len(),
        "more": list.len() > limit,
    })))
}

// ----------------------------------------------------------- proventos --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IncomeArgs {
    portfolio: Option<String>,
    from: Option<String>,
    to: Option<String>,
    symbol: Option<String>,
}

fn date_arg(name: &str, raw: Option<&str>) -> Result<Option<Date>, Refusal> {
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    let format = time::macros::format_description!("[year]-[month]-[day]");
    Date::parse(raw, format)
        .map(Some)
        .map_err(|_| Refusal::invalid(format!("{name} vai como AAAA-MM-DD.")))
}

/// A janela de `get_income`: a pedida ou os últimos 12 meses até hoje.
fn window(from: Option<Date>, to: Option<Date>, today: Date) -> Result<(Date, Date), Refusal> {
    let to = to.unwrap_or(today);
    let from = from.unwrap_or_else(|| to.saturating_sub(Duration::days(365)));
    if from > to {
        return Err(Refusal::invalid(
            "A data inicial não pode ser depois da final.",
        ));
    }
    Ok((from, to))
}

fn event_json(e: &IncomeEvent, today: Date, names: Option<&HashMap<PortfolioId, String>>) -> Value {
    let mut out = json!({
        "pay_date": e.pay_date.to_string(),
        "ex_date": e.ex_date.map(|d| d.to_string()),
        "symbol": e.symbol,
        "name": short_text(&e.display_name, NAME_MAX),
        "kind": e.kind,
        "amount_per_unit": number(e.amount_per_unit),
        "quantity": number(e.quantity),
        "gross": number(e.gross),
        "withholding": number(e.withholding),
        "net": number(e.net),
        "status": e.status(today),
    });
    if let Some(names) = names {
        out["portfolio"] = json!(names.get(&e.portfolio_id));
    }
    out
}

pub(super) async fn get_income(
    arguments: &rmcp::model::JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: IncomeArgs = args(arguments)?;
    let today = today(ctx);
    let (from, to) = window(
        date_arg("from", a.from.as_deref())?,
        date_arg("to", a.to.as_deref())?,
        today,
    )?;
    let symbol = a
        .symbol
        .as_deref()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let names: HashMap<PortfolioId, String> =
        active.iter().map(|p| (p.id, p.name.clone())).collect();
    let filter = IncomeFilter {
        from: Some(from),
        to: Some(to),
        asset: None,
        symbol: symbol.clone(),
        status: None,
        today,
        limit: Some(INCOME_MAX + 1),
        oldest_first: false,
    };
    let mut events = ctx.store.income_events(&scope, &filter).await?;
    let truncated = events.len() > INCOME_MAX as usize;
    events.truncate(INCOME_MAX as usize);
    let window_net: Decimal = events
        .iter()
        .filter(|e| e.kind.is_income())
        .map(|e| e.net)
        .sum();
    let window_gross: Decimal = events
        .iter()
        .filter(|e| e.kind.is_income())
        .map(|e| e.gross)
        .sum();
    let summary =
        income_http::summary_dto(ctx.store, &ctx.services.income, ctx.user, &scope).await?;
    let split = chosen.is_none().then_some(&names);
    let out = json!({
        "scope": chosen.as_ref().map_or_else(|| json!("all"), PortfolioRef::json),
        "window": { "from": from.to_string(), "to": to.to_string(), "symbol": symbol },
        "events": events.iter().map(|e| event_json(e, today, split)).collect::<Vec<_>>(),
        "count": events.len(),
        "truncated": truncated,
        "window_total_net": number(window_net),
        "window_total_gross": number(window_gross),
        "total_12m": number(summary.total_12m),
        "total_prev_12m": optional_number(summary.total_prev_12m),
        "monthly_average": number(summary.monthly_average),
        "upcoming_total": number(summary.upcoming_total),
        "by_payer": summary.by_payer.iter().map(|p| json!({
            "payer": short_text(&p.label, NAME_MAX),
            "total": number(p.total),
            "percent": number(p.percent),
        })).collect::<Vec<_>>(),
        "upcoming": summary.upcoming.iter().map(|e| json!({
            "pay_date": e.pay_date.to_string(),
            "symbol": e.symbol,
            "kind": e.kind,
            "net": number(e.net),
        })).collect::<Vec<_>>(),
        "estimated_monthly": number(summary.estimate.monthly),
        "note": "Líquido = bruto − IR retido. Os totais de 12 meses, a média e os pagadores são \
                 da Renda do app (independem da janela); amortização não é renda.",
    });
    Ok(Outcome::ok(out))
}

// ----------------------------------------------------------- impostos --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxArgs {
    year: Option<i32>,
    portfolio: Option<String>,
}

pub(super) async fn get_taxes(
    arguments: &rmcp::model::JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: TaxArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, _) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let taxed = TaxScope::resolve(ctx.store, ctx.user, &scope).await?;
    let months = tax::months_dto(ctx.store, &taxed, a.year).await?;
    let unpaid: Vec<Value> = months
        .months
        .iter()
        .flat_map(|m| {
            m.darfs
                .iter()
                .filter(|d| d.payable && d.paid.is_none())
                .map(move |d| {
                    json!({
                        "year": m.year, "month": m.month, "code": d.code,
                        "amount": number(d.amount), "due_date": d.due_date.to_string(),
                    })
                })
        })
        .collect();
    let abroad = match tax_abroad::abroad_dto(ctx.store, &taxed, months.year).await {
        Ok(abroad) => json!({
            "summary": abroad.summary,
            "notices": abroad.notices,
            "realizations": abroad.realizations.len(),
            "incomes": abroad.incomes.len(),
        }),
        // Ano fora da regra do exterior (antes de 2024, ou ainda sem revisão).
        Err(error) if error.status.is_client_error() => json!({ "unavailable": error.detail }),
        Err(error) => return Err(error.into()),
    };
    let out = json!({
        "taxpayer": short_text(&months.taxpayer.name, NAME_MAX),
        "year": months.year,
        "covered_years": months.covered_years,
        "months": months.months,
        "losses_carried_forward": months.closing.losses,
        "pending_darf_below_minimum": months.closing.pending_darf,
        "unpaid_darfs": unpaid,
        "skipped": months.skipped,
        "pending_transfers": months.pending_transfers.len(),
        "abroad": abroad,
        "note": "Valores em reais. DARF abaixo do mínimo acumula para o mês seguinte.",
    });
    Ok(Outcome::ok(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn the_income_window_defaults_to_twelve_months() {
        let today = date!(2026 - 06 - 15);
        assert_eq!(
            window(None, None, today).unwrap(),
            (date!(2025 - 06 - 15), today)
        );
        assert_eq!(
            window(Some(date!(2026 - 01 - 01)), None, today).unwrap(),
            (date!(2026 - 01 - 01), today)
        );
        assert!(window(Some(date!(2026 - 07 - 01)), None, today).is_err());
        assert!(date_arg("from", Some("15/06/2026")).is_err());
        assert_eq!(date_arg("from", Some(" 2026-06-15 ")).unwrap(), Some(today));
        assert_eq!(date_arg("from", None).unwrap(), None);
    }

    #[test]
    fn weights_need_a_total() {
        assert_eq!(weight(Decimal::from(25), Decimal::from(200)), json!(12.5));
        assert_eq!(weight(Decimal::from(25), Decimal::ZERO), Value::Null);
    }
}
