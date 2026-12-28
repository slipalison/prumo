//! As leituras da carteira pelo MCP (docs/mcp.md, "Ferramentas"): posições
//! (`get_portfolio`, com o resumo do dia e do mês do painel), aportes
//! (`list_contributions`), proventos (`get_income`) e IR (`get_taxes`, com a
//! multa e os juros do DARF em atraso). Cada uma lê o mesmo que a tela —
//! `service::portfolio`, o painel, o resumo da Renda, a apuração do IR — e
//! devolve um resumo compacto. Nada de documento: nem CPF, nem CNPJ, nem
//! conta de corretora; o titular do IR aparece só pelo nome que a pessoa deu.

use std::collections::{BTreeMap, HashMap};

use rmcp::model::Tool;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use time::{Date, Duration};
use uuid::Uuid;

use super::inputs::{self, number, optional_number, PortfolioRef};
use super::tools::{args, read_only, rfc3339, schema, Ctx, Outcome, Refusal, ToolName};
use crate::ceiling;
use crate::domain::allocation::round_cents;
use crate::domain::answers::short_text;
use crate::domain::asset_class::AssetClass;
use crate::domain::contribution_days::{
    listing, month_start, Block, Filters, Period, Point, Shown, Window,
};
use crate::domain::income::{today_in_brazil, YearMonth};
use crate::domain::panel::{
    day_move, day_total, shown_day, top_moves, DayMove, DayReference, QuoteDay, ShownDay, Timing,
};
use crate::domain::performance::to_percent;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::tax::YearMonth as TaxMonth;
use crate::http::contribution_days::{self, day_text, Recorte, Summary};
use crate::http::dto::AssetDto;
use crate::http::panel::{self as panel_http, MonthDto};
use crate::http::references::CeilingDto;
use crate::http::tax::{DarfDto, LateDto, MonthDto as TaxMonthDto, MonthsDto};
use crate::http::taxpayers::TaxScope;
use crate::http::{income as income_http, tax, tax_abroad};
use crate::performance::local_date;
use crate::service::{self, AssetView, PortfolioView, PriceSource};
use crate::store::{IncomeEvent, IncomeFilter};

/// Quantos aportes `list_contributions` devolve sem pedido, e no máximo.
const CONTRIBUTIONS_DEFAULT: usize = 20;
const CONTRIBUTIONS_MAX: usize = 100;
/// O teto de proventos de `get_income`.
const INCOME_MAX: i64 = 500;
/// O tamanho do texto de fora (nome de ativo) numa resposta.
const NAME_MAX: usize = 120;
/// Quantas maiores altas e quantas maiores baixas do dia `get_portfolio`
/// mostra (as mesmas cinco do painel "Altas e baixas").
const DAY_MOVERS: usize = 5;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    let scope_only = json!({ "type": "object", "properties": { "portfolio": inputs::reading_portfolio_property() } });
    vec![
        Tool::new(
            ToolName::GetPortfolio.as_str(),
            "As posições da pessoa: quantidade, preço médio, custo, preço, valor, peso na \
             carteira, peso da classe contra a meta, ganho não realizado, rentabilidade, nota \
             e teto (a escolha e o valor de hoje). Sem carteira, todas as ativas juntas, com a \
             parte de cada carteira. E o painel da página Carteira › Posições: o resultado do \
             dia desde o fechamento anterior (em reais e em %, por classe, e as 5 maiores \
             altas e baixas pelo preço) e o mês (patrimônio contra o fim do mês anterior, \
             rentabilidade pela cota contra o CDI, proventos e aportes). Valores em reais; \
             percentuais em % (5 = 5%). É o retrato do que aconteceu, não sinal de compra ou \
             venda.",
            schema(scope_only.clone()),
        )
        .with_title("Carteira")
        .with_annotations(read_only("Carteira")),
        Tool::new(
            ToolName::ListContributions.as_str(),
            "Os aportes lidos do livro de lançamentos, como na página Carteira › Aportes: o \
             resumo do período (aportes, aportado, retirado, líquido, média e mediana por \
             aporte, média mensal, meses com aporte, sequência, maior aporte, período anterior \
             e aportado por classe) e os aportes e retiradas do mais novo, com os itens \
             (símbolo, tipo, quantidade, preço, valor, origem). Aporte = as compras de um dia \
             numa carteira; o saldo inicial fica à parte. Valores em reais.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": inputs::reading_portfolio_property(),
                    "from": { "type": "string", "format": "date",
                              "description": "Opcional: o primeiro dia (AAAA-MM-DD). Padrão: 12 meses até o mês de to." },
                    "to": { "type": "string", "format": "date",
                            "description": "Opcional: o último dia (AAAA-MM-DD, até hoje). Padrão: hoje." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": CONTRIBUTIONS_MAX,
                               "description": "Quantos aportes e retiradas na lista (padrão 20, até 100); o resumo conta o período inteiro." }
                }
            })),
        )
        .with_title("Aportes")
        .with_annotations(read_only("Aportes")),
        Tool::new(
            ToolName::GetIncome.as_str(),
            "Os proventos da janela (padrão: os últimos 12 meses; até 500): o id, pagamento, \
             data ex, símbolo, tipo, valor por cota, quantidade, bruto, IR retido, líquido, \
             situação e a origem (source: manual, o lançado à mão, que manage_income edita e \
             apaga pelo id; b3_import, b3_announcement ou us_treasury, que só se mexem no \
             app); e os totais (da janela, de 12 meses, média mensal, por pagador e a \
             receber), em R$.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": inputs::reading_portfolio_property(),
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
             compensar, os DARFs a pagar (o em atraso com a multa e os juros se pago hoje, \
             como a página Imposto do mês: taxas em fração, Selic do mês em %; estimativa, a \
             conferir no Sicalc) e o resumo do exterior. O titular aparece só pelo nome que a \
             pessoa deu; nenhum documento sai daqui (nem CPF, nem CNPJ, nem conta de \
             corretora): o CNPJ da empresa ou do fundo para a declaração sai só em \
             get_tax_return.",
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
        "scope": inputs::scope_json(chosen.as_ref()),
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
        "day": day_summary(ctx, &scope, &view).await?,
        "month": month_summary(ctx, &scope, view.total_value).await?,
        "note": "Valores em reais (o preço de ativo de fora já convertido; quote_currency é a \
                 moeda da cotação). Sem carteira pedida, a meta por classe é zero (como em \
                 \"Todas\" no app), a não ser com uma carteira só. day: o resultado do dia \
                 date, o do preço mais novo dos papéis da B3 (own_hours: nenhum deles tem \
                 cotação, e o dia é o da cotação mais nova), desde o fechamento de since: só \
                 é o de hoje se date for hoje (a compra depois do fechamento conta a partir \
                 do preço pago, com as taxas; a venda, até o preço de venda; preço manual e \
                 renda fixa por valor ficam fora; null sem fechamento anterior). other_days: \
                 os que entram na soma com preço de outro dia (cripto, papel dos EUA e título \
                 público), fora das altas e baixas. without_trade: os sem negócio nesse dia, \
                 que contam como parados. month: o painel do mês (return_percent pela cota, sem \
                 o aporte; cdi_percent na mesma janela). Retrato do que aconteceu, não \
                 sinal.",
    });
    Ok(Outcome::ok(out))
}

// ------------------------------------------------------- dia e mês --

/// O resumo do dia da página Carteira › Posições: as referências de
/// `GET /portfolio/day-reference` e a conta da tela (`domain::panel`), com o
/// preço guardado agora.
async fn day_summary(ctx: &Ctx<'_>, scope: &Scope, view: &PortfolioView) -> Result<Value, Refusal> {
    let today = local_date(ctx.now);
    let references: HashMap<Uuid, DayReference> =
        panel_http::day_references(ctx.store, scope, view, today)
            .await?
            .into_iter()
            .collect();
    let quotes: Vec<QuoteDay> = view.assets.iter().filter_map(quote_day).collect();
    let Some(shown) = shown_day(&quotes) else {
        return Ok(Value::Null);
    };
    let moves: Vec<(&AssetView, DayMove)> = view
        .assets
        .iter()
        .filter_map(|asset| {
            let reference = references.get(&asset.asset.id);
            let quantity = asset.asset.quantity;
            day_move(
                quote_day(asset)?,
                shown,
                quantity,
                asset.unit_price?,
                reference,
            )
            .map(|m| (asset, m))
        })
        .collect();
    Ok(day_json(shown, &moves))
}

/// De quando é a cotação de uma linha; `None` sem cotação (preço manual, renda
/// fixa por valor, papel ainda sem preço).
fn quote_day(asset: &AssetView) -> Option<QuoteDay> {
    if !matches!(asset.price_source, PriceSource::Quote) || asset.unit_price.is_none() {
        return None;
    }
    Some(QuoteDay {
        day: local_date(asset.quote_updated_at?),
        market: asset.asset.market(),
        held: asset.asset.quantity > Decimal::ZERO,
    })
}

/// Os que entram na soma com preço de outro dia, do mais novo para o mais
/// antigo: fora das altas e baixas, com o dia deles.
fn other_days_json(moves: &[(&AssetView, DayMove)]) -> Vec<Value> {
    let mut own: Vec<(Date, &(&AssetView, DayMove))> = moves
        .iter()
        .filter(|(_, m)| m.timing == Timing::Own && m.change.is_some())
        .filter_map(|row| quote_day(row.0).map(|quote| (quote.day, row)))
        .collect();
    own.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    own.into_iter()
        .map(|(day, row)| {
            let mut out = mover_json(row);
            out["price_date"] = json!(day.to_string());
            out
        })
        .collect()
}

fn day_json(shown: ShownDay, moves: &[(&AssetView, DayMove)]) -> Value {
    let Some(total) = day_total(moves.iter().map(|(_, m)| m)) else {
        return Value::Null;
    };
    let without_trade: Vec<Option<String>> = moves
        .iter()
        .filter(|(_, m)| m.timing == Timing::Stale)
        .map(|(a, _)| match &a.asset.symbol {
            Some(symbol) if !a.asset.treasury => Some(symbol.clone()),
            _ => short_text(&a.asset.display_name, NAME_MAX),
        })
        .collect();
    let by_class: Vec<Value> = AssetClass::ALL
        .iter()
        .filter_map(|class| {
            let own = moves
                .iter()
                .filter(|(a, _)| a.asset.asset_class == *class)
                .map(|(_, m)| m);
            day_total(own).map(|t| {
                json!({
                    "asset_class": class.as_str(),
                    "result": number(round_cents(t.delta)),
                    "change_percent": number(to_percent(t.change(), 2)),
                    "assets": t.count,
                })
            })
        })
        .collect();
    let top = top_moves(moves, DAY_MOVERS);
    json!({
        "date": shown.day.to_string(),
        "own_hours": shown.own_hours,
        "since": total.since.to_string(),
        "result": number(round_cents(total.delta)),
        "change_percent": number(to_percent(total.change(), 2)),
        "assets_measured": total.count,
        "by_class": by_class,
        "gainers": top.gainers.into_iter().map(mover_json).collect::<Vec<_>>(),
        "losers": top.losers.into_iter().map(mover_json).collect::<Vec<_>>(),
        "other_days": other_days_json(moves),
        "without_trade": without_trade,
    })
}

fn mover_json((asset, m): &(&AssetView, DayMove)) -> Value {
    json!({
        "symbol": asset.asset.symbol,
        "name": short_text(&asset.asset.display_name, NAME_MAX),
        "asset_class": asset.asset.asset_class.as_str(),
        "change_percent": optional_number(m.change.map(|c| to_percent(c, 2))),
        "result": number(round_cents(m.delta)),
    })
}

/// O mês do painel: o mesmo de `GET /portfolio/month`, e a variação do
/// patrimônio contra o fim do mês anterior (a linha sob o Patrimônio).
async fn month_summary(ctx: &Ctx<'_>, scope: &Scope, total: Decimal) -> Result<Value, Refusal> {
    let summary = panel_http::month_summary(ctx.store, scope, ctx.now).await?;
    let base = summary
        .and_then(|s| s.previous_month_end)
        .map(|end| end.value);
    let mut out = inputs::dto_json(&MonthDto::build(summary, local_date(ctx.now)))?;
    out["patrimony_change"] = patrimony_change(total, base);
    Ok(out)
}

/// Quanto o patrimônio andou desde `base` (o fim do mês anterior): em reais e
/// em %. `null` sem base positiva.
fn patrimony_change(total: Decimal, base: Option<Decimal>) -> Value {
    let Some(base) = base.filter(|b| *b > Decimal::ZERO) else {
        return Value::Null;
    };
    let delta = round_cents(total - base);
    json!({
        "delta": number(delta),
        "percent": optional_number(delta.checked_div(base).map(|f| to_percent(f, 2))),
    })
}

// ------------------------------------------------------------- aportes --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContributionArgs {
    portfolio: Option<String>,
    from: Option<String>,
    to: Option<String>,
    limit: Option<usize>,
}

/// O que separa o aporte das outras contas de dinheiro do Prumo, para o
/// assistente não trocar uma pela outra.
const CONTRIBUTIONS_NOTE: &str = "Aporte = as compras de um dia numa carteira, com taxas. \
    Vendas, resgates e amortizações são retiradas (entram no líquido, não na média). Saldo \
    inicial, transferências entre carteiras, desdobramentos, grupamentos, bonificações, ajustes \
    e ativos removidos ficam fora. O 'Aportes' do Desempenho soma também o saldo inicial e os \
    ajustes pelo preço do dia; o aporte médio dos Objetivos é o dinheiro novo por mês dos \
    últimos 12 meses (compras menos retiradas, sem contar de novo o provento reinvestido).";

/// O período pedido: sem datas, os últimos 12 meses do calendário (como a
/// página abre); com datas, de `from` (padrão: 12 meses até o mês de `to`) a
/// `to` (padrão: hoje).
fn contribution_recorte(a: &ContributionArgs, today: Date) -> Result<Recorte, Refusal> {
    let from = date_arg("from", a.from.as_deref())?;
    let to = date_arg("to", a.to.as_deref())?;
    let today_window = Window {
        from: today,
        to: today,
    };
    if from.is_none() && to.is_none() {
        return Ok(Recorte {
            period: Period::TwelveMonths,
            custom: today_window,
            filters: Filters::default(),
        });
    }
    let to = to.unwrap_or(today);
    let from = from.unwrap_or_else(|| month_start(YearMonth::of(to).shift(-11)));
    if to > today {
        return Err(Refusal::invalid("to não pode ser depois de hoje."));
    }
    if from > to {
        return Err(Refusal::invalid("from vem depois de to."));
    }
    Ok(Recorte {
        period: Period::Custom,
        custom: Window { from, to },
        filters: Filters::default(),
    })
}

fn contribution_point(point: &Point, names: &HashMap<PortfolioId, String>) -> Value {
    json!({
        "date": day_text(point.date),
        "portfolio": names.get(&point.portfolio_id),
        "value": number(point.value),
    })
}

/// O resumo do período: os números da página, a comparação com o período
/// anterior (quando o livro chega lá) e o aportado por classe.
fn contribution_summary(summary: &Summary, names: &HashMap<PortfolioId, String>) -> Value {
    let t = &summary.totals;
    let previous = summary
        .previous
        .zip(summary.previous_totals.as_ref())
        .map_or(Value::Null, |(window, p)| {
            json!({
                "from": day_text(window.from),
                "to": day_text(window.to),
                "contributions": p.contributions,
                "bought": number(p.bought),
                "mean_per_contribution": optional_number(p.mean),
            })
        });
    let by_class: Vec<Value> = summary
        .by_class
        .iter()
        .map(|(class, g)| {
            json!({
                "asset_class": class.as_str(),
                "bought": number(g.bought),
                "share": number(g.share(summary.explorer_total)),
            })
        })
        .collect();
    json!({
        "contributions": t.contributions,
        "bought": number(t.bought),
        "fees": number(t.fees),
        "withdrawn": number(t.withdrawn),
        "net": number(t.net),
        "mean_per_contribution": optional_number(t.mean),
        "median_per_contribution": optional_number(t.median),
        "monthly_mean": number(t.monthly_mean),
        "months_with_contributions": t.months_with,
        "months": t.months_total,
        "streak_months": summary.streak.months,
        "largest": t.largest.as_ref().map_or(Value::Null, |p| contribution_point(p, names)),
        "last": summary.last.as_ref().map_or(Value::Null, |p| contribution_point(p, names)),
        "previous_period": previous,
        "by_class": by_class,
    })
}

fn contribution_block(block: &Block<'_>, names: &HashMap<PortfolioId, String>) -> Value {
    let money = block.money;
    let items: Vec<Value> = block
        .items
        .iter()
        .map(|item| {
            let e = item.entry;
            json!({
                "symbol": e.symbol,
                "name": short_text(&e.display_name, NAME_MAX),
                "kind": e.kind.as_str(),
                "quantity": number(e.quantity),
                "unit_price": optional_number(e.unit_price),
                "currency": e.currency,
                "value": optional_number(item.value().map(round_cents)),
                "origin": e.origin.as_str(),
            })
        })
        .collect();
    json!({
        "date": day_text(block.date),
        "portfolio": block.portfolio_id.and_then(|p| names.get(&p)),
        "kind": block.kind.as_str(),
        "bought": optional_number(money.map(|m| m.bought)),
        "withdrawn": optional_number(money.map(|m| m.withdrawn)),
        "net": optional_number(money.map(|m| m.net)),
        "sold_same_day": money.is_some_and(|m| m.sold_same_day),
        "origins": block.origins().iter().map(|o| o.as_str()).collect::<Vec<_>>(),
        "items": items,
    })
}

/// Os aportes lidos do livro, com a mesma definição da página Carteira ›
/// Aportes: o resumo do período e os aportes e retiradas, do mais novo.
pub(super) async fn list_contributions(
    arguments: &rmcp::model::JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: ContributionArgs = args(arguments)?;
    let limit = inputs::bounded("limit", a.limit, CONTRIBUTIONS_DEFAULT, CONTRIBUTIONS_MAX)?;
    let today = today(ctx);
    let recorte = contribution_recorte(&a, today)?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let names: HashMap<PortfolioId, String> =
        active.iter().map(|p| (p.id, p.name.clone())).collect();
    let book = ctx.store.contribution_book(&scope).await?;
    let summary = Summary::of(&book, &recorte, today, scope.is_all());
    let order: Vec<PortfolioId> = scope.ids().into_iter().map(PortfolioId).collect();
    let list = listing(
        &book,
        &recorte.filters,
        summary.window,
        Shown::default(),
        scope.is_all(),
        &order,
    );
    let contributions: Vec<Value> = list
        .blocks
        .iter()
        .take(limit)
        .map(|b| contribution_block(b, &names))
        .collect();
    let opening = contribution_days::opening(ctx.store, &book, ctx.now)
        .await?
        .map_or(Value::Null, |o| {
            json!({
                "entries": o.summary.entries,
                "assets": o.summary.assets,
                "first": day_text(o.summary.first),
                "last": day_text(o.summary.last),
                "value_at_day_price": number(o.value),
                "unpriced_assets": o.unpriced_assets,
            })
        });
    Ok(Outcome::ok(json!({
        "scope": inputs::scope_json(chosen.as_ref()),
        "period": {
            "from": day_text(summary.window.from),
            "to": day_text(summary.window.to),
        },
        "summary": contribution_summary(&summary, &names),
        "contributions": contributions,
        "count": contributions.len(),
        "more": list.blocks.len() > limit,
        "opening": opening,
        "note": CONTRIBUTIONS_NOTE,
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

pub(super) fn date_arg(name: &str, raw: Option<&str>) -> Result<Option<Date>, Refusal> {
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
        "id": e.id,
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
        "source": e.source.as_str(),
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
        "scope": inputs::scope_json(chosen.as_ref()),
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
    let unpaid = unpaid_darfs(ctx, &months).await?;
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
        "note": "Valores em reais. DARF abaixo do mínimo acumula para o mês seguinte. O DARF \
                 em atraso (overdue) traz em late a multa e os juros se pago hoje, como a \
                 página Imposto do mês: penalty_rate e interest_rate em fração, a Selic de \
                 cada mês em % ao mês; sem a Selic de algum mês, interest e total ficam null \
                 (missing_selic). É estimativa: confira no Sicalc da Receita antes de pagar.",
    });
    Ok(Outcome::ok(out))
}

/// Os DARFs a pagar do ano, e no que venceu a multa e os juros se pago hoje:
/// a conta de `GET /tax/darfs/{year}/{month}/late` (`tax::late_dto`), com a
/// Selic lida uma vez.
async fn unpaid_darfs(ctx: &Ctx<'_>, months: &MonthsDto) -> Result<Vec<Value>, Refusal> {
    let today = months.today;
    let open: Vec<(&TaxMonthDto, &DarfDto)> = months
        .months
        .iter()
        .flat_map(|m| {
            m.darfs
                .iter()
                .filter(|d| d.payable && d.paid.is_none())
                .map(move |d| (m, d))
        })
        .collect();
    let selic = if open.iter().any(|(_, d)| d.due_date < today) {
        ctx.store.tax_selic().await?
    } else {
        BTreeMap::new()
    };
    open.into_iter()
        .map(|(m, d)| {
            let period = TaxMonth {
                year: m.year,
                month: m.month,
            };
            unpaid_json(period, d, today, &selic)
        })
        .collect()
}

/// Um DARF em aberto em `today`: vencido, com a multa e os juros de quem
/// paga hoje (a calculadora da página); ainda no prazo, `late: null`.
fn unpaid_json(
    period: TaxMonth,
    darf: &DarfDto,
    today: Date,
    selic: &BTreeMap<TaxMonth, Decimal>,
) -> Result<Value, Refusal> {
    let overdue = darf.due_date < today;
    let late = if overdue {
        late_json(&tax::late_dto(
            darf.code,
            period,
            darf.amount,
            darf.due_date,
            today,
            selic,
        )?)
    } else {
        Value::Null
    };
    Ok(json!({
        "year": period.year, "month": period.month, "code": darf.code,
        "amount": number(darf.amount), "due_date": darf.due_date.to_string(),
        "overdue": overdue, "late": late,
    }))
}

/// A multa e os juros, como a calculadora da página mostra.
fn late_json(late: &LateDto) -> Value {
    let selic = |months: &[tax::SelicMonthDto]| -> Vec<Value> {
        months
            .iter()
            .map(|m| json!({ "year": m.year, "month": m.month, "rate": optional_number(m.rate) }))
            .collect()
    };
    json!({
        "pay_on": late.pay_date.to_string(),
        "days_late": late.days_late,
        "principal": number(late.principal),
        "penalty_rate": number(late.penalty_rate),
        "penalty": number(late.penalty),
        "selic_months": selic(&late.selic_months),
        "payment_month_rate": number(late.payment_month_rate),
        "interest_rate": optional_number(late.interest_rate),
        "interest": optional_number(late.interest),
        "total": optional_number(late.total),
        "missing_selic": selic(&late.missing_selic),
    })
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

    /// O DARF de maio de 2025 (R$ 448,50, vence em 30/06/2025) visto em três
    /// dias: antes do vencimento, no dia e depois. Só o vencido leva a conta.
    #[test]
    fn an_open_darf_is_late_only_after_its_due_date() {
        let period = TaxMonth {
            year: 2025,
            month: 5,
        };
        let darf = DarfDto {
            code: "6015",
            regime: crate::domain::tax::rules::Regime::ExchangeNetGain,
            tax: Decimal::new(4485, 1),
            pending_before: Decimal::ZERO,
            total: Decimal::new(4485, 1),
            payable: true,
            amount: Decimal::new(4485, 1),
            due_date: date!(2025 - 06 - 30),
            pending_after: Decimal::ZERO,
            paid: None,
        };
        let selic = BTreeMap::new();
        for today in [date!(2025 - 06 - 15), date!(2025 - 06 - 30)] {
            let open = unpaid_json(period, &darf, today, &selic).unwrap();
            assert_eq!(open["overdue"], false, "{today}");
            assert_eq!(open["late"], Value::Null, "{today}");
            assert_eq!(open["due_date"], "2025-06-30");
            assert_eq!(open["amount"], 448.5);
        }
        let late = unpaid_json(period, &darf, date!(2025 - 07 - 10), &selic).unwrap();
        assert_eq!(late["overdue"], true);
        assert_eq!(late["month"], 5);
        assert_eq!(late["late"]["pay_on"], "2025-07-10");
        assert_eq!(late["late"]["days_late"], 10);
        assert_eq!(late["late"]["principal"], 448.5);
        // 0,33% ao dia por 10 dias.
        assert_eq!(late["late"]["penalty_rate"], 0.033);
        assert_eq!(late["late"]["penalty"], 14.8);
    }

    #[test]
    fn weights_need_a_total() {
        assert_eq!(weight(Decimal::from(25), Decimal::from(200)), json!(12.5));
        assert_eq!(weight(Decimal::from(25), Decimal::ZERO), Value::Null);
    }
}
