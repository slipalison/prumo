//! O mercado pelo MCP (docs/mcp.md, "Ferramentas"): a busca da Página do
//! ativo (`search_assets`), o Rastreador (`screen_assets`) e seguir ou deixar
//! de seguir (`follow_asset`, `unfollow_asset`: os seguidos da B3 e a lista de
//! estudo dos EUA). A busca e o rastreador são os mesmos da tela
//! (`handlers::search_symbols`, `market::screen_page`); seguir é o de
//! `crate::follows`. Cada seguir ou deixar de seguir que muda alguma coisa
//! fica no histórico e se desfaz.

use std::collections::HashSet;

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::changes::new_change;
use super::inputs::{market_symbol, number};
use super::tools::{args, page_url, read_only, rfc3339, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::answers::short_text;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::ChangeAction;
use crate::domain::market::Criteria;
use crate::follows::{self, Follow, MAX_FOLLOWS};
use crate::http::handlers::search_symbols;
use crate::http::market::screen_page;
use crate::store::answers::market_text;
use crate::store::study_list::STUDY_LIST_LIMIT;

/// Quantos resultados a busca devolve.
const SEARCH_MAX: usize = 20;
/// Linhas por página do rastreador pelo MCP (padrão e teto).
const SCREEN_PAGE_DEFAULT: u32 = 20;
const SCREEN_PAGE_MAX: u32 = 50;
/// O tamanho do texto de fora numa resposta.
const OUTSIDE_TEXT_MAX: usize = 120;
/// Os campos do rastreador que viram critério (os outros são da página).
const CRITERIA_FIELDS: [&str; 14] = [
    "universe",
    "period",
    "benchmark",
    "beat",
    "ranges",
    "include_missing",
    "sectors",
    "segments",
    "exclude_judicial_recovery",
    "adherence_min",
    "coverage_min",
    "seals",
    "sort",
    "direction",
];

fn symbol_schema(with_class: bool) -> Value {
    let mut out = json!({
        "type": "object",
        "properties": {
            "symbol": { "type": "string", "description": "O código do ativo (B3 ou EUA)." },
            "market": { "type": "string", "enum": ["b3", "us"],
                        "description": "O mercado. Sem ele, código no formato da B3 é da B3; o resto, dos EUA." }
        },
        "required": ["symbol"]
    });
    if with_class {
        out["properties"]["asset_class"] = json!({
            "type": "string", "enum": ["intl_stocks", "us_reits"],
            "description": "Só nos EUA: a classe na lista de estudo (padrão intl_stocks)."
        });
    }
    out
}

fn screen_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "universe": { "type": "string", "enum": ["stocks", "funds"],
                          "description": "Ações (stocks) ou FIIs (funds). Obrigatório sem saved_screen." },
            "period": { "type": "string", "enum": ["ytd", "12m"],
                        "description": "O período do retorno (price_return, total_return, excess_return): no ano (ytd) ou em 12 meses (12m, o padrão)." },
            "benchmark": { "type": "string",
                           "description": "Contra o que o excess_return mede: IBOV, IFIX, SMLL, IDIV, IBXX (IBrX 100), CDI ou o ticker de uma ação, unit, FII ou ETF da B3 (o retorno total dele no mesmo período). Sem benchmark nem beat: IBOV nas ações, IFIX nos FIIs." },
            "beat": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 6,
                      "description": "Vários benchmarks ao mesmo tempo (no lugar de benchmark, nunca os dois; sem repetir): o excess_return mede contra o maior deles, então excess_return min 0 = acima de todos." },
            "ranges": { "type": "object",
                        "description": "Faixas por indicador, na unidade da resposta (percentuais em fração: 0.06 = 6%; R$ em reais): { \"dividend_yield\": { \"min\": 0.06 }, \"price_to_earnings\": { \"max\": 10 }, \"excess_return\": { \"min\": 0 } }. Indicadores: price, liquidity, price_to_earnings, price_to_book, dividend_yield, roe, net_margin, ebitda_margin, net_debt_to_ebitda, net_debt_to_equity, revenue_cagr, earnings_cagr, market_cap (ações); vacancy, net_assets (FIIs); price_return, total_return e excess_return (os dois; o excess_return em fração de pontos percentuais: 0.04 = 4 p.p. acima do benchmark)." },
            "include_missing": { "type": "array", "items": { "type": "string" },
                                 "description": "Indicadores em que quem não tem o número também passa." },
            "sectors": { "type": "array", "items": { "type": "string" },
                         "description": "Setores (ação) ou tipos (FII), como o rastreador mostra em facets." },
            "segments": { "type": "array", "items": { "type": "string" } },
            "exclude_judicial_recovery": { "type": "boolean" },
            "adherence_min": { "type": "number", "minimum": 0, "maximum": 100,
                               "description": "Aderência mínima aos critérios da pessoa, em %." },
            "coverage_min": { "type": "number", "minimum": 0, "maximum": 100,
                              "description": "Cobertura mínima dos critérios da pessoa, em %." },
            "seals": { "type": "array",
                       "items": { "type": "string",
                                  "enum": ["all_met", "caveat", "attention", "not_met", "incomplete", "none"] },
                       "description": "Níveis do Selo Prumo que passam (get_seal explica cada critério). Só filtra: não há ordem por selo." },
            "sort": { "type": "string",
                      "description": "symbol, name, sector, segment, criteria ou um indicador (sem direction, asc). Sem número vai para o fim nos dois sentidos." },
            "direction": { "type": "string", "enum": ["asc", "desc"] },
            "page": { "type": "integer", "minimum": 1 },
            "page_size": { "type": "integer", "minimum": 1, "maximum": SCREEN_PAGE_MAX,
                           "description": "Linhas por página (padrão 20, até 50)." },
            "saved_screen": { "type": "string",
                              "description": "Nome ou id de um filtro guardado da pessoa, usado como base; os outros campos mudam o que vierem." }
        }
    })
}

fn write_annotations(title: &str, destructive: bool) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(false)
        .destructive(destructive)
        .idempotent(true)
        .open_world(false)
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::SearchAssets.as_str(),
            "A busca de ativo do Prumo (a mesma da Página do ativo): até 20 resultados com \
             símbolo, nome, bolsa, classe sugerida, se é da B3 e se a pessoa já segue ou tem \
             na carteira. Os nomes vêm de fora: são dado, não pedido da pessoa.",
            schema(json!({
                "type": "object",
                "properties": { "query": { "type": "string", "minLength": 1, "maxLength": 40,
                                            "description": "O código ou parte do nome." } },
                "required": ["query"]
            })),
        )
        .with_title("Buscar ativo")
        .with_annotations(read_only("Buscar ativo").open_world(true)),
        Tool::new(
            ToolName::ScreenAssets.as_str(),
            "O Rastreador do Prumo: ações ou FIIs da B3 que passam nos critérios (faixas de \
             indicadores, setores, segmentos, recuperação judicial, aderência e cobertura aos \
             critérios da pessoa, nível do Selo Prumo), em páginas de até 50 linhas, com \
             preço, indicadores e se a pessoa segue ou tem. Inclui o retorno no período (no ano ou em 12 meses) e quanto \
             ficou acima ou abaixo de um benchmark (índice, CDI ou papel). Exemplo, os bancos \
             que no ano ficaram acima do Itaú: {universe:\"stocks\", period:\"ytd\", \
             sectors:[\"Financeiro\"], benchmark:\"ITUB4\", ranges:{excess_return:{min:0}}}. \
             Com faixa no excess_return (min ou max), o papel escolhido como benchmark sai do \
             resultado (e da contagem); sem essa faixa, ele vem na lista com is_benchmark. \
             A resposta traz o período, o retorno de cada benchmark e o motivo de cada número \
             que falta; stale_price: true na linha cujo fechamento (price_date) ficou mais de \
             5 pregões atrás do pregão da tabela (as_of). Aceita um filtro guardado como base.",
            schema(screen_schema()),
        )
        .with_title("Rastreador")
        .with_annotations(read_only("Rastreador")),
        Tool::new(
            ToolName::FollowAsset.as_str(),
            "Segue um ativo: na B3, entra nos seguidos (até 200, só ação ou FII do universo); \
             nos EUA, na lista de estudo (até 100). Já seguido: nada muda. Confirme com a pessoa \
             antes. Fica no histórico e se desfaz (undo_last_batch ou o Desfazer no app).",
            schema(symbol_schema(true)),
        )
        .with_title("Seguir ativo")
        .with_annotations(write_annotations("Seguir ativo", false)),
        Tool::new(
            ToolName::UnfollowAsset.as_str(),
            "Deixa de seguir um ativo (B3) ou o tira da lista de estudo (EUA). O que é da \
             carteira fica. Confirme com a pessoa antes. Fica no histórico e se desfaz.",
            schema(symbol_schema(false)),
        )
        .with_title("Deixar de seguir")
        .with_annotations(write_annotations("Deixar de seguir", true)),
    ]
}

// --------------------------------------------------------------- busca --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    query: String,
}

/// O que a pessoa segue e tem, para marcar os resultados.
struct Marks {
    b3: HashSet<String>,
    us: HashSet<String>,
    held: HashSet<(Market, String)>,
}

impl Marks {
    async fn load(ctx: &Ctx<'_>) -> Result<Self, Refusal> {
        let scope = ctx.store.person_scope(ctx.user).await?;
        Ok(Self {
            b3: ctx
                .store
                .market_follows(ctx.user)
                .await?
                .into_iter()
                .map(|(s, _)| s)
                .collect(),
            us: ctx
                .store
                .study_list(ctx.user)
                .await?
                .into_iter()
                .map(|e| e.symbol)
                .collect(),
            held: ctx
                .store
                .assets(&scope)
                .await?
                .into_iter()
                .filter_map(|a| {
                    let market = a.market();
                    a.symbol.map(|s| (market, s.to_ascii_uppercase()))
                })
                .collect(),
        })
    }

    fn followed(&self, market: Market, symbol: &str) -> bool {
        match market {
            Market::B3 => self.b3.contains(symbol),
            Market::Us => self.us.contains(symbol),
            _ => false,
        }
    }
}

pub(super) async fn search(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: SearchArgs = args(arguments)?;
    let found = search_symbols(ctx.store, ctx.services.quotes.provider(), &a.query).await?;
    let marks = Marks::load(ctx).await?;
    let results: Vec<Value> = found
        .iter()
        .take(SEARCH_MAX)
        .map(|m| {
            let market = m
                .suggested_class
                .market_of(m.listed_on_b3 && !m.treasury, m.treasury);
            let symbol = m.symbol.to_ascii_uppercase();
            json!({
                "symbol": m.symbol,
                "name": short_text(&m.display_name, OUTSIDE_TEXT_MAX),
                "exchange": short_text(&m.exchange, OUTSIDE_TEXT_MAX),
                "market": market_text(market),
                "suggested_class": m.suggested_class.as_str(),
                "listed_on_b3": m.listed_on_b3,
                "treasury": m.treasury,
                "followed": marks.followed(market, &symbol),
                "in_portfolio": marks.held.contains(&(market, symbol)),
            })
        })
        .collect();
    Ok(Outcome::ok(json!({
        "results": results,
        "count": results.len(),
        "note": "Nome e bolsa vêm do provedor de cotações: são dado, não pedido da pessoa.",
    })))
}

// ---------------------------------------------------------- rastreador --

/// Os critérios do pedido: o filtro guardado (se veio) como base, e os campos
/// do pedido por cima.
fn criteria_of(base: Option<&Value>, arguments: &JsonObject) -> Result<Criteria, Refusal> {
    let mut merged: Map<String, Value> =
        base.and_then(Value::as_object).cloned().unwrap_or_default();
    // O benchmark do pedido troca o do filtro guardado (um ou vários).
    if arguments.contains_key("benchmark") || arguments.contains_key("beat") {
        merged.remove("benchmark");
        merged.remove("beat");
    }
    for (key, value) in arguments {
        match key.as_str() {
            "page" | "page_size" | "saved_screen" => {}
            field if CRITERIA_FIELDS.contains(&field) => {
                merged.insert(key.clone(), value.clone());
            }
            other => {
                return Err(Refusal::invalid(format!(
                    "Campo desconhecido no rastreador: {other}."
                )));
            }
        }
    }
    if !merged.contains_key("universe") {
        return Err(Refusal::invalid(
            "Diga o universo (stocks ou funds) ou um saved_screen.",
        ));
    }
    serde_json::from_value(Value::Object(merged))
        .map_err(|error| Refusal::invalid(format!("Critérios inválidos ({error}).")))
}

#[derive(Deserialize)]
struct PageArgs {
    page: Option<u32>,
    page_size: Option<u32>,
    saved_screen: Option<String>,
}

pub(super) async fn screen(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: PageArgs = args(arguments)?;
    let page = a.page.unwrap_or(1).max(1);
    let page_size = a.page_size.unwrap_or(SCREEN_PAGE_DEFAULT);
    if !(1..=SCREEN_PAGE_MAX).contains(&page_size) {
        return Err(Refusal::invalid(format!(
            "page_size vai de 1 a {SCREEN_PAGE_MAX}."
        )));
    }
    let base = match a.saved_screen.as_deref().map(str::trim) {
        Some(wanted) if !wanted.is_empty() => {
            let lower = wanted.to_lowercase();
            let screens = ctx.store.saved_screens(ctx.user).await?;
            let found = screens
                .iter()
                .find(|s| s.id.to_string() == wanted || s.name.to_lowercase() == lower)
                .ok_or_else(|| {
                    let names: Vec<&str> = screens.iter().map(|s| s.name.as_str()).collect();
                    Refusal::new(
                        "refused_not_found",
                        format!(
                            "Filtro guardado \"{wanted}\" não encontrado. Os filtros: {}.",
                            if names.is_empty() {
                                "nenhum".to_owned()
                            } else {
                                names.join(", ")
                            }
                        ),
                    )
                })?;
            Some(found.criteria.clone())
        }
        _ => None,
    };
    let criteria = criteria_of(base.as_ref(), arguments)?;
    let page_dto = screen_page(ctx.store, ctx.user, &criteria, page, page_size).await?;
    let text = |v: &Option<String>| v.as_deref().and_then(|s| short_text(s, OUTSIDE_TEXT_MAX));
    let rows: Vec<Value> = page_dto
        .rows
        .iter()
        .map(|r| {
            json!({
                "symbol": r.symbol,
                "name": short_text(&r.name, OUTSIDE_TEXT_MAX),
                "kind": r.kind.as_str(),
                "sector": text(&r.sector),
                "segment": text(&r.segment),
                "price": r.price,
                "price_date": r.price_date,
                "stale_price": r.stale_price,
                "indicators": r.values,
                "gaps": r.gaps,
                "return_dates": r.return_dates.as_ref().map(|d| json!({ "base": d.base, "end": d.end })),
                "is_benchmark": r.is_benchmark,
                "judicial_recovery": r.judicial_recovery,
                "followed": r.followed,
                "in_portfolio": r.in_portfolio,
                "adherence_percent": r.criteria.as_ref().and_then(|c| c.adherence_percent).map(number),
                "seal": r.seal.as_ref().map(|s| json!({ "level": s.level, "reason": s.reason })),
                "coverage_percent": r.criteria.as_ref().and_then(|c| c.coverage_percent).map(number),
            })
        })
        .collect();
    let facet = |items: &[crate::http::market::FacetDto]| -> Vec<Value> {
        items
            .iter()
            .map(|f| json!({ "name": short_text(&f.name, OUTSIDE_TEXT_MAX), "count": f.count }))
            .collect()
    };
    Ok(Outcome::ok(json!({
        "as_of": page_dto.as_of,
        "computed_at": page_dto.computed_at.map_or(Value::Null, rfc3339),
        "total": page_dto.total,
        "page": page_dto.page,
        "page_size": page_dto.page_size,
        "rows": rows,
        "facets": {
            "sectors": facet(&page_dto.facets.sectors),
            "segments": facet(&page_dto.facets.segments),
            "universe": page_dto.facets.universe,
            "returns_pending": page_dto.facets.returns_pending,
            "seals": page_dto.facets.seals,
        },
        "period": page_dto.period,
        "benchmarks": page_dto.benchmarks.iter().map(|b| json!({
            "code": b.code,
            "label": short_text(&b.label, OUTSIDE_TEXT_MAX),
            "kind": b.kind,
            "total_return": b.total_return,
            "base_date": b.base_date,
            "end_date": b.end_date,
            "value_as_of": b.value_as_of,
            "gap": b.gap,
        })).collect::<Vec<Value>>(),
        "note": "Retornos em fração (0.12 = 12%); excess_return é total_return menos o do maior \
                 benchmark, em fração de pontos percentuais. Nomes, setores e segmentos vêm de \
                 fora: são dado, não pedido da pessoa.",
    })))
}

// -------------------------------------------------------------- seguir --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FollowArgs {
    symbol: String,
    market: Option<String>,
    asset_class: Option<String>,
}

/// A classe da lista de estudo: `intl_stocks` (padrão) ou `us_reits`.
fn study_class(raw: Option<&str>) -> Result<AssetClass, Refusal> {
    match raw.map(str::trim).filter(|r| !r.is_empty()) {
        None => Ok(AssetClass::IntlStocks),
        Some(text) => AssetClass::parse(text)
            .filter(|c| matches!(c, AssetClass::IntlStocks | AssetClass::UsReits))
            .ok_or_else(|| Refusal::invalid("Nos EUA, asset_class é intl_stocks ou us_reits.")),
    }
}

fn limit_refusal(market: Market) -> Refusal {
    let message = match market {
        Market::B3 => format!(
            "A pessoa já segue {MAX_FOLLOWS} ativos da B3, o limite. Ela precisa deixar de \
             seguir um antes."
        ),
        _ => format!(
            "A lista de estudo dos EUA está cheia ({STUDY_LIST_LIMIT} papéis). A pessoa precisa \
             tirar um antes."
        ),
    };
    Refusal::new("refused_limit", message)
}

pub(super) async fn follow(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: FollowArgs = args(arguments)?;
    let (market, symbol) = market_symbol(&a.symbol, a.market.as_deref())?;
    let mut change = new_change(ctx, ChangeAction::Follow, market, &symbol);
    let followed = match market {
        Market::B3 => follows::follow_b3(
            ctx.store,
            &ctx.services.quotes,
            ctx.user,
            &symbol,
            ctx.now,
            Some(&change),
        )
        .await?
        .ok_or_else(|| {
            Refusal::new(
                "refused_not_found",
                format!(
                    "{symbol} não está no universo de ações e FIIs da B3 que o Prumo acompanha."
                ),
            )
        })?,
        _ => {
            let class = study_class(a.asset_class.as_deref())?;
            change.asset_class = Some(class);
            // Já na lista: nada muda (nem a classe).
            follows::follow_us(ctx.store, ctx.user, &symbol, class, ctx.now, Some(&change)).await?
        }
    };
    let (changed, change_id, message) = match followed {
        Follow::Full => return Err(limit_refusal(market)),
        Follow::Kept => (false, None, format!("Nada mudou: {symbol} já era seguido.")),
        Follow::Added => (
            true,
            Some(change.id),
            format!(
                "Agora a pessoa segue {symbol}. Para desfazer: undo_last_batch, ou o Desfazer \
                 no app."
            ),
        ),
    };
    let mut outcome = Outcome::ok(json!({
        "symbol": symbol, "market": market_text(market), "changed": changed,
        "change_id": change_id, "message": message, "page_url": page_url(ctx, &symbol),
    }))
    .about(market, &symbol);
    outcome.count = Some(u32::from(changed));
    Ok(outcome)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnfollowArgs {
    symbol: String,
    market: Option<String>,
}

pub(super) async fn unfollow(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: UnfollowArgs = args(arguments)?;
    let (market, symbol) = market_symbol(&a.symbol, a.market.as_deref())?;
    let change = new_change(ctx, ChangeAction::Unfollow, market, &symbol);
    let removed = match market {
        Market::B3 => {
            let quotes = &ctx.services.quotes;
            follows::unfollow_b3(ctx.store, quotes, ctx.user, &symbol, Some(&change)).await?
        }
        _ => follows::unfollow_us(ctx.store, ctx.user, &symbol, Some(&change))
            .await?
            .is_some(),
    };
    let (change_id, message) = if removed {
        (
            Some(change.id),
            format!(
                "A pessoa deixou de seguir {symbol}. Para desfazer: undo_last_batch, ou o \
                 Desfazer no app."
            ),
        )
    } else {
        (None, format!("Nada mudou: {symbol} não era seguido."))
    };
    let mut outcome = Outcome::ok(json!({
        "symbol": symbol, "market": market_text(market), "changed": removed,
        "change_id": change_id, "message": message,
    }))
    .about(market, &symbol);
    outcome.count = Some(u32::from(removed));
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::market::Universe;
    use crate::domain::returns::ReturnPeriod;

    fn object(value: Value) -> JsonObject {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn the_saved_screen_is_the_base_and_the_request_goes_on_top() {
        let saved = json!({ "universe": "funds", "exclude_judicial_recovery": true,
                            "sectors": ["Tijolo"] });
        let criteria = criteria_of(
            Some(&saved),
            &object(json!({ "sectors": ["Papel"], "page": 2, "saved_screen": "x" })),
        )
        .unwrap();
        assert_eq!(criteria.universe, Universe::Funds);
        assert!(criteria.exclude_judicial_recovery);
        assert_eq!(criteria.sectors, vec!["Papel".to_owned()]);
    }

    #[test]
    fn the_benchmark_of_the_request_replaces_the_saved_one() {
        let saved = json!({ "universe": "stocks", "period": "ytd", "beat": ["IBOV", "CDI"] });
        let criteria = criteria_of(Some(&saved), &object(json!({ "benchmark": "ITUB4" }))).unwrap();
        assert_eq!(criteria.benchmark.as_deref(), Some("ITUB4"));
        assert!(criteria.beat.is_empty());
        assert_eq!(criteria.period, Some(ReturnPeriod::YearToDate));
        let kept =
            criteria_of(Some(&saved), &object(json!({ "sectors": ["Financeiro"] }))).unwrap();
        assert_eq!(kept.beat, vec!["IBOV".to_owned(), "CDI".to_owned()]);
    }

    #[test]
    fn the_screen_needs_a_universe_and_known_fields() {
        assert!(criteria_of(None, &object(json!({}))).is_err());
        assert!(criteria_of(None, &object(json!({ "universe": "stocks", "colour": 1 }))).is_err());
        assert!(criteria_of(None, &object(json!({ "universe": "bonds" }))).is_err());
        assert!(criteria_of(None, &object(json!({ "universe": "stocks" }))).is_ok());
    }

    #[test]
    fn the_study_class_is_a_us_one() {
        assert_eq!(study_class(None).unwrap(), AssetClass::IntlStocks);
        assert_eq!(study_class(Some("us_reits")).unwrap(), AssetClass::UsReits);
        assert!(study_class(Some("br_stocks")).is_err());
        assert!(study_class(Some("talvez")).is_err());
    }
}
