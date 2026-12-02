//! A leitura dos fundamentos dos EUA para as telas: o que a tarefa gravou da
//! SEC, a conta da regra pura e os indicadores de mercado com o preço do
//! Yahoo que o app já tem (e o câmbio do dia para mostrar em reais). Nada aqui
//! chama a SEC: o papel que ninguém tem nem abriu fica `pending` até a tarefa
//! ler (abrir a página do ativo já pede a leitura).

use std::collections::HashMap;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use crate::compare::{ensure_prices, Sources};
use crate::domain::asset_class::Market;
use crate::domain::fundamentals::us::{
    shares_at_year_end, us_company, us_market, Facts, UsCompany, UsMarket, UsMarketInputs, UsPeriod,
};
use crate::domain::fundamentals::{
    close_on_or_before, dividends_in, market_year, AnnualRow, Figure, Gap, MarketInputs,
    MarketYear, Unsupported,
};
use crate::income::payer_symbol;
use crate::performance::local_date;
use crate::service::QuoteService;
use crate::store::us_fundamentals::UsStored;
use crate::store::{Store, StoreError};

/// O símbolo do câmbio que o app já cota.
pub const USD_BRL: &str = "USDBRL=X";

/// Os fundamentos de um papel dos EUA, prontos para a tela.
#[derive(Debug, Clone)]
pub struct UsSnapshot {
    pub company: UsCompany,
    pub market: UsMarket,
    /// Reais por dólar e de quando.
    pub usd_brl: Option<(Decimal, OffsetDateTime)>,
    /// A cotação usada (na moeda dela).
    pub price: Option<Decimal>,
    pub price_currency: Option<String>,
    /// A última leitura da SEC que deu certo.
    pub synced_at: Option<OffsetDateTime>,
    /// A falha da última tentativa (o dado é o da leitura anterior).
    pub last_error: Option<String>,
    /// A leitura está desligada agora (o dado é o da última leitura).
    pub disabled_reason: Option<String>,
    pub facts: Facts,
}

#[derive(Debug, Clone)]
pub enum UsEntry {
    Ready(Box<UsSnapshot>),
    Unsupported(Unsupported),
}

/// O preço e a moeda de cada símbolo: a cotação guardada; sem ela (papel fora
/// da carteira), a do provedor agora, sem gravar (como o comparador).
async fn prices(
    store: &Store,
    quotes: Option<&QuoteService>,
    symbols: &[String],
) -> Result<HashMap<String, (Decimal, String, OffsetDateTime)>, StoreError> {
    let mut wanted: Vec<String> = symbols
        .iter()
        .filter_map(|s| Market::Us.quote_symbol(s))
        .collect();
    wanted.push(USD_BRL.to_owned());
    let stored = store.quotes(&wanted).await?;
    let mut out: HashMap<String, (Decimal, String, OffsetDateTime)> = stored
        .into_iter()
        .filter(|(_, q)| q.price > Decimal::ZERO)
        .map(|(s, q)| {
            let at = q.as_of();
            (s, (q.price, q.currency, at))
        })
        .collect();
    if let Some(quotes) = quotes {
        let missing: Vec<String> = wanted
            .iter()
            .filter(|s| !out.contains_key(*s))
            .cloned()
            .collect();
        for symbol in &missing {
            if let Ok(q) = quotes.provider().quote(symbol).await {
                if q.price > Decimal::ZERO {
                    out.insert(
                        symbol.clone(),
                        (q.price, q.currency, OffsetDateTime::now_utc()),
                    );
                }
            }
        }
    }
    Ok(out)
}

/// Os fundamentos de cada símbolo dos EUA. `quotes`: cota na hora o papel sem
/// cotação guardada (a página do ativo); `None` nas tarefas.
pub async fn snapshots(
    store: &Store,
    quotes: Option<&QuoteService>,
    symbols: &[String],
    today: Date,
) -> Result<HashMap<String, UsEntry>, StoreError> {
    let stored = store.us_stored(symbols).await?;
    let ready: Vec<String> = stored
        .iter()
        .filter(|(_, s)| matches!(s, UsStored::Ready(_)))
        .map(|(symbol, _)| symbol.clone())
        .collect();
    let quote_symbols: Vec<String> = ready
        .iter()
        .filter_map(|s| Market::Us.quote_symbol(s))
        .collect();
    let splits = store.price_splits(&quote_symbols).await?;
    let payers: Vec<String> = ready
        .iter()
        .filter_map(|s| payer_symbol(Market::Us, Some(s)))
        .collect();
    let dividends = store.dividend_cache(&payers).await?;
    let priced = if ready.is_empty() {
        HashMap::new()
    } else {
        prices(store, quotes, &ready).await?
    };
    let usd_brl = priced.get(USD_BRL).map(|(p, _, at)| (*p, *at));
    let mut out = HashMap::new();
    for (symbol, found) in stored {
        let entry = match found {
            UsStored::Disabled(_) => UsEntry::Unsupported(Unsupported::SecDisabled),
            UsStored::NotInSec | UsStored::NoFacts => UsEntry::Unsupported(Unsupported::NotInSec),
            UsStored::Pending => UsEntry::Unsupported(Unsupported::Pending),
            UsStored::Ready(record) => {
                let quote = Market::Us.quote_symbol(&symbol).unwrap_or_default();
                let split_list = splits.get(&quote).cloned().unwrap_or_default();
                let facts = Facts::new(record.facts);
                match us_company(
                    &record.filer,
                    &facts,
                    &symbol,
                    &split_list,
                    record.checked_at,
                ) {
                    None => UsEntry::Unsupported(Unsupported::NotInSec),
                    Some(company) => {
                        let price = priced.get(&quote);
                        let events: Option<Vec<(Date, Decimal)>> =
                            payer_symbol(Market::Us, Some(&symbol))
                                .and_then(|p| dividends.get(&p))
                                .map(|cache| {
                                    cache.events.iter().map(|e| (e.ex_date, e.amount)).collect()
                                });
                        let market = us_market(
                            &company,
                            &UsMarketInputs {
                                price: price.map(|(p, _, _)| *p),
                                price_currency: price.map(|(_, c, _)| c.as_str()),
                                usd_brl: usd_brl.map(|(p, _)| p),
                                dividends: events.as_deref(),
                                today,
                            },
                        );
                        UsEntry::Ready(Box::new(UsSnapshot {
                            company,
                            market,
                            usd_brl,
                            price: price.map(|(p, _, _)| *p),
                            price_currency: price.map(|(_, c, _)| c.clone()),
                            synced_at: record.checked_at,
                            last_error: record.last_error,
                            disabled_reason: record.disabled_reason,
                            facts,
                        }))
                    }
                }
            }
        };
        out.insert(symbol, entry);
    }
    Ok(out)
}

/// Um exercício do histórico: o balanço, o extra dos EUA e o mercado do fim
/// do exercício.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsYear {
    pub row: AnnualRow,
    pub extra: Option<UsPeriod>,
    pub market: Option<MarketYear>,
    /// REIT: valor de mercado do fim do exercício ÷ FFO.
    pub price_to_ffo: Figure,
}

/// Folga antes do primeiro fim de exercício no pedido de preço histórico.
const PRICE_SLACK_DAYS: i64 = 15;

/// O histórico ano a ano de um papel dos EUA: o balanço de cada exercício com
/// o fechamento real do fim dele e a contagem de ações da capa do 10-K daquele
/// ano (que casam: nem um nem outro é reapresentado depois de um desdobramento).
pub async fn history(
    sources: &Sources<'_>,
    snapshot: &UsSnapshot,
    symbol: &str,
    now: OffsetDateTime,
) -> Result<Vec<UsYear>, StoreError> {
    let company = &snapshot.company;
    let first_end = company
        .history
        .iter()
        .filter_map(|(row, _)| row.figures.as_ref().map(|f| f.period_end))
        .min();
    let Some(quote) = Market::Us.quote_symbol(symbol) else {
        return Ok(Vec::new());
    };
    let store = sources.store;
    let (closes, splits, dividends) = match first_end {
        Some(end) => {
            let from = end - time::Duration::days(PRICE_SLACK_DAYS);
            ensure_prices(sources, &quote, from, now).await;
            let payer = payer_symbol(Market::Us, Some(symbol));
            if let Some(payer) = &payer {
                sources.income.fill(std::slice::from_ref(payer), now).await;
            }
            let closes = store
                .price_series(std::slice::from_ref(&quote), from, local_date(now))
                .await?
                .remove(&quote)
                .unwrap_or_default();
            let splits = store
                .price_splits(std::slice::from_ref(&quote))
                .await?
                .remove(&quote)
                .unwrap_or_default();
            let dividends: Vec<(Date, Decimal)> = match payer {
                Some(payer) => store
                    .dividend_cache(std::slice::from_ref(&payer))
                    .await?
                    .remove(&payer)
                    .map(|c| {
                        c.events
                            .into_iter()
                            .map(|e| (e.ex_date, e.amount))
                            .collect()
                    })
                    .unwrap_or_default(),
                None => Vec::new(),
            };
            (closes, splits, dividends)
        }
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    let usd = snapshot
        .price_currency
        .as_deref()
        .is_none_or(|c| c == "USD");
    Ok(company
        .history
        .iter()
        .map(|(row, extra)| {
            let market = row.figures.as_ref().map(|f| {
                let mut year = market_year(
                    f,
                    false,
                    &MarketInputs {
                        close: close_on_or_before(&closes, f.period_end),
                        shares: shares_at_year_end(&snapshot.facts, f.period_end, &splits),
                        dividends_per_share: dividends_in(
                            &dividends,
                            &splits,
                            f.period_start,
                            f.period_end,
                        ),
                    },
                );
                if let Some(gap) = company.shares.gap.filter(|g| *g != Gap::NoShares) {
                    blank_market(&mut year, gap);
                } else if !usd {
                    blank_market(&mut year, Gap::ForeignIssuer);
                }
                year
            });
            let ffo = extra
                .as_ref()
                .and_then(|e| e.ffo.as_ref())
                .map_or(Figure::missing(Gap::NotReported), |f| f.value);
            let price_to_ffo = match (&market, company.reit) {
                (Some(m), true) => ratio(m.market_cap, ffo),
                _ => Figure::missing(Gap::NotReported),
            };
            UsYear {
                row: row.clone(),
                extra: extra.clone(),
                market,
                price_to_ffo,
            }
        })
        .collect())
}

fn ratio(numerator: Figure, base: Figure) -> Figure {
    match (numerator.value(), base.value()) {
        (Some(n), Some(b)) if b > Decimal::ZERO => Figure::known((n / b).round_dp(6).normalize()),
        (Some(_), Some(_)) => Figure::missing(Gap::NonPositiveBase),
        (None, _) => numerator,
        (_, None) => base,
    }
}

/// O mercado de um ano em que a contagem não serve (classes, ADR): só o preço
/// e o DY ficam (o DY é por ação do próprio papel).
fn blank_market(year: &mut MarketYear, gap: Gap) {
    let missing = Figure::missing(gap);
    year.shares = missing;
    year.market_cap = missing;
    year.price_to_earnings = missing;
    year.price_to_book = missing;
    year.ev_to_ebit = missing;
}
