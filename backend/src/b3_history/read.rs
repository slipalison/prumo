//! A leitura do histórico: a série diária de um papel (pelo ISIN ou pelo
//! ticker) no ajuste pedido, com a cobertura (docs/mercado.md § Histórico
//! desde 1995). É a porta para a simulação e para o MCP.
//!
//! Os eventos de cada papel:
//!
//! - **Companhia** (ação e unit): os eventos em ações da página do emissor e
//!   os proventos do histórico da B3 (`b3_history::events`), pela espécie do
//!   ISIN; depois do dia da leitura, os que o mercado acumula da página
//!   (`market_dividends`, `market_stock_events`).
//! - **Fundo e BDR** (FII, Fiagro, fundo de índice, BDR): a B3 não tem o
//!   histórico. Os ~12 meses por leitura que o mercado acumula desde a
//!   primeira leitura e, antes disso, o histórico do Yahoo guardado
//!   (`dividend_cache`, 10 anos), quando o papel tem.

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use time::{Date, Duration};

use crate::domain::b3_history::{
    adjust_series, stock_event, type_stock_of, yahoo_event, Adjust, Bar, Coverage, EventSource,
    HistoryKind, PriceEvent, PriceEventKind, SeriesInput, StockSource, YahooSplit, FIRST_YEAR,
};
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::StockAnnouncement;
use crate::domain::market::distinct_dividends;
use crate::store::b3_history::HistoryAsset;
use crate::store::{Store, StoreError};

/// Os anos de proventos que o Yahoo guarda (`dividends::HISTORY_RANGE`).
const YAHOO_YEARS: i64 = 10;

/// Como achar o papel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryKey {
    /// O ISIN (`BRPETRACNPR6`).
    Isin(String),
    /// O ticker (`PETR4`, com ou sem `.SA`). O ticker reutilizado por outro
    /// papel vale o que negociava com ele em `to` (ou o uso mais novo).
    Symbol(String),
}

/// O pedido da série.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryQuery {
    pub key: HistoryKey,
    /// Desde (inclusive); sem data, desde o primeiro pregão.
    pub from: Option<Date>,
    /// Até (inclusive); sem data, até o último pregão.
    pub to: Option<Date>,
    pub adjust: Adjust,
}

/// A série de um papel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceHistory {
    pub isin: String,
    pub issuer: String,
    pub kind: HistoryKind,
    /// O último ticker do papel.
    pub symbol: String,
    pub short_name: String,
    pub adjust: Adjust,
    /// Os pregões da janela, em ordem; com ajuste, sem os fechamentos
    /// suspeitos (listados na cobertura).
    pub bars: Vec<Bar>,
    /// A cobertura do papel na janela.
    pub coverage: Coverage,
    /// Se o ajuste pedido vale na janela inteira devolvida.
    pub reliable: bool,
    /// O primeiro pregão a partir do qual o ajuste vale até o fim da janela.
    pub reliable_from: Option<Date>,
}

/// O ticker como a B3 escreve (`petr4.sa` → `PETR4`).
pub fn normalize_symbol(symbol: &str) -> String {
    let upper = symbol.trim().to_ascii_uppercase();
    upper.strip_suffix(".SA").unwrap_or(&upper).to_owned()
}

/// O ISIN do papel pedido; `None`: o histórico não tem.
pub async fn resolve(
    store: &Store,
    key: &HistoryKey,
    on: Option<Date>,
) -> Result<Option<String>, StoreError> {
    match key {
        HistoryKey::Isin(isin) => {
            let isin = isin.trim().to_ascii_uppercase();
            Ok(store.b3_history_asset(&isin).await?.map(|a| a.isin))
        }
        HistoryKey::Symbol(symbol) => {
            let uses = store
                .b3_history_symbol_uses(&normalize_symbol(symbol))
                .await?;
            let chosen = on
                .and_then(|day| {
                    uses.iter()
                        .find(|u| u.first_date <= day && day <= u.last_date)
                })
                .or_else(|| uses.first());
            Ok(chosen.map(|u| u.isin.clone()))
        }
    }
}

/// A série do papel pedido no ajuste pedido, com a cobertura; `None`: o
/// histórico não tem o papel.
pub async fn price_history(
    store: &Store,
    query: &HistoryQuery,
) -> Result<Option<PriceHistory>, StoreError> {
    let Some(isin) = resolve(store, &query.key, query.to.or(query.from)).await? else {
        return Ok(None);
    };
    let Some(asset) = store.b3_history_asset(&isin).await? else {
        return Ok(None);
    };
    let from = query.from.unwrap_or(asset.first_date).max(asset.first_date);
    let to = query.to.unwrap_or(asset.last_date).min(asset.last_date);
    let bars = if from <= to {
        store.b3_history_bars(&isin, from, to).await?
    } else {
        Vec::new()
    };
    let yahoo = store.b3_history_yahoo_splits(&isin).await?;
    let yahoo_splits: &[YahooSplit] = yahoo.as_ref().map_or(&[], |(_, s)| s.as_slice());
    let known = known_events(store, &asset, yahoo.as_ref().map(|(_, s)| s.as_slice())).await?;
    let adjusted = adjust_series(
        &SeriesInput {
            bars: &bars,
            events: &known.events,
            splits_from: known.splits_from,
            dividends_from: known.dividends_from,
            dividends_until: known.dividends_until,
            yahoo_splits,
            yahoo_checked_on: yahoo
                .as_ref()
                .and_then(|(check, _)| check.checked_at)
                .map(today_in_brazil),
        },
        query.adjust,
    );
    let reliable = match (adjusted.coverage.first_date, adjusted.coverage.last_date) {
        (Some(first), Some(last)) => adjusted.coverage.reliable(query.adjust, first, last),
        _ => false,
    };
    let reliable_from = adjusted.coverage.reliable_from(query.adjust);
    Ok(Some(PriceHistory {
        isin: asset.isin,
        issuer: asset.issuer,
        kind: asset.kind,
        symbol: asset.symbol,
        short_name: asset.short_name,
        adjust: query.adjust,
        bars: adjusted.bars,
        coverage: adjusted.coverage,
        reliable,
        reliable_from,
    }))
}

/// Os eventos conhecidos de um papel e desde quando cada lista é completa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownEvents {
    pub events: Vec<PriceEvent>,
    pub splits_from: Option<Date>,
    pub dividends_from: Option<Date>,
    pub dividends_until: Option<Date>,
}

/// Junta os eventos em ações sem repetir o mesmo (data com, rótulo, fator)
/// de duas fontes.
fn merge_stock(lists: [&[StockAnnouncement]; 2]) -> Vec<PriceEvent> {
    let mut seen = BTreeSet::new();
    lists
        .into_iter()
        .flatten()
        .filter(|e| seen.insert((e.record_date, e.label.clone(), e.factor.normalize())))
        .map(stock_event)
        .collect()
}

fn cash_event(record_date: Date, label: &str, amount: Decimal, source: EventSource) -> PriceEvent {
    PriceEvent {
        record_date,
        label: label.to_owned(),
        kind: PriceEventKind::Cash { amount, source },
    }
}

/// Os eventos de um papel, pela fonte do tipo dele. `yahoo_splits`: a lista
/// de desdobramentos do Yahoo do papel, quando lida (os proventos do Yahoo
/// vêm na base de cotas dela). Os desdobramentos do Yahoo que entram no
/// ajuste são decididos depois, com o preço (`adjust_series`).
pub async fn known_events(
    store: &Store,
    asset: &HistoryAsset,
    yahoo_splits: Option<&[YahooSplit]>,
) -> Result<KnownEvents, StoreError> {
    let isins = vec![asset.isin.clone()];
    let recent_stock = store
        .market_stock_events(&isins)
        .await?
        .remove(&asset.isin)
        .unwrap_or_default();
    let recent_cash = store
        .market_dividends(&isins)
        .await?
        .remove(&asset.isin)
        .unwrap_or_default();
    let market_since = store
        .market_dividend_coverage(std::slice::from_ref(&asset.issuer))
        .await?
        .remove(&asset.issuer);
    if asset.kind.is_company() {
        company_events(store, asset, &recent_stock, &recent_cash, market_since).await
    } else {
        let recent = Recent {
            stock: &recent_stock,
            cash: &recent_cash,
            since: market_since,
        };
        fund_events(store, asset, recent, yahoo_splits).await
    }
}

/// O que o mercado acumula da página do emissor desde a primeira leitura.
#[derive(Clone, Copy)]
struct Recent<'a> {
    stock: &'a [StockAnnouncement],
    cash: &'a [crate::domain::market::CashDividend],
    since: Option<Date>,
}

/// Os desdobramentos com que o Yahoo ajustou os proventos dele: a lista do
/// próprio Yahoo, quando lida (o Yahoo divide os proventos pelos eventos
/// dele, confirmados ou não); sem ela, os da B3.
fn yahoo_base(yahoo_splits: Option<&[YahooSplit]>, b3: &[PriceEvent]) -> Vec<PriceEvent> {
    let Some(splits) = yahoo_splits else {
        return b3.to_vec();
    };
    splits
        .iter()
        .filter_map(|s| {
            Some(PriceEvent {
                record_date: s.ex_date.previous_day()?,
                label: "YAHOO".to_owned(),
                kind: PriceEventKind::Split {
                    multiplier: s.factor,
                    source: StockSource::Yahoo,
                },
            })
        })
        .collect()
}

async fn company_events(
    store: &Store,
    asset: &HistoryAsset,
    recent_stock: &[StockAnnouncement],
    recent_cash: &[crate::domain::market::CashDividend],
    market_since: Option<Date>,
) -> Result<KnownEvents, StoreError> {
    let issuer = store
        .b3_history_issuer(&asset.issuer)
        .await?
        .filter(|i| i.fetched_at.is_some());
    let Some(issuer) = issuer else {
        // Sem a leitura do histórico: só o que o mercado acumula.
        let mut events = merge_stock([recent_stock, &[]]);
        events.extend(
            distinct_dividends(recent_cash)
                .into_iter()
                .map(|d| cash_event(d.record_date, &d.label, d.rate, EventSource::B3Recent)),
        );
        return Ok(KnownEvents {
            events,
            splits_from: market_since,
            dividends_from: market_since,
            dividends_until: None,
        });
    };
    let read_on = issuer.fetched_at.map(today_in_brazil);
    let history_stock = store.b3_history_stock_events(&asset.isin).await?;
    let mut events = merge_stock([&history_stock, recent_stock]);
    let history_cash = match type_stock_of(&asset.isin) {
        Some(type_stock) => store.b3_history_cash(&asset.issuer, &type_stock).await?,
        None => Vec::new(),
    };
    events.extend(
        history_cash
            .iter()
            .filter(|c| read_on.is_none_or(|day| c.record_date <= day))
            .map(|c| cash_event(c.record_date, &c.label, c.rate, EventSource::B3History)),
    );
    events.extend(
        distinct_dividends(recent_cash)
            .into_iter()
            .filter(|d| read_on.is_some_and(|day| d.record_date > day))
            .map(|d| cash_event(d.record_date, &d.label, d.rate, EventSource::B3Recent)),
    );
    let first_day = Date::from_calendar_date(FIRST_YEAR, time::Month::January, 1).ok();
    let dividends_from = if issuer.cash_rows.unwrap_or(0) > 0 {
        issuer.cash_since
    } else {
        None
    };
    Ok(KnownEvents {
        events,
        splits_from: first_day,
        dividends_from,
        dividends_until: None,
    })
}

async fn fund_events(
    store: &Store,
    asset: &HistoryAsset,
    recent: Recent<'_>,
    yahoo_splits: Option<&[YahooSplit]>,
) -> Result<KnownEvents, StoreError> {
    let market_since = recent.since;
    let mut events = merge_stock([recent.stock, &[]]);
    let splits = yahoo_base(yahoo_splits, &events);
    events.extend(
        distinct_dividends(recent.cash)
            .into_iter()
            .filter(|d| market_since.is_some_and(|since| d.record_date >= since))
            .map(|d| cash_event(d.record_date, &d.label, d.rate, EventSource::B3Recent)),
    );
    let ticker = format!("{}.SA", asset.symbol);
    let yahoo: HashMap<_, _> = store.dividend_cache(std::slice::from_ref(&ticker)).await?;
    let mut known = KnownEvents {
        events,
        splits_from: market_since,
        dividends_from: market_since,
        dividends_until: None,
    };
    if let Some(cached) = yahoo.get(&ticker).filter(|c| c.currency == "BRL") {
        let fetched_on = today_in_brazil(cached.fetched_at);
        let yahoo_from = fetched_on - Duration::days(YAHOO_YEARS * 365);
        known.events.extend(
            cached
                .events
                .iter()
                .filter_map(|e| yahoo_event(e.ex_date, e.amount, fetched_on, &splits))
                // Da cobertura da B3 em diante, vale a B3.
                .filter(|e| market_since.is_none_or(|since| e.record_date < since)),
        );
        // O Yahoo cobre os 10 anos antes de baixado; a B3 (lida de 3 em 3
        // dias), da cobertura até hoje. Sem a B3, a lista para no dia baixado.
        (known.dividends_from, known.dividends_until) = match market_since {
            Some(since) if since <= fetched_on => (Some(since.min(yahoo_from)), None),
            Some(since) => (Some(since), None),
            None => (Some(yahoo_from), Some(fetched_on)),
        };
    }
    Ok(known)
}
