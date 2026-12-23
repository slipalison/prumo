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

use super::events::CashRecord;
use crate::domain::b3_history::{
    adjust_series, stock_event, type_stock_of, yahoo_event, Adjust, Bar, Coverage, EventSource,
    HistoryKind, PriceEvent, PriceEventKind, SeriesInput, StockSource, YahooSplit, FIRST_YEAR,
};
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::StockAnnouncement;
use crate::domain::market::{distinct_dividends, CashDividend};
use crate::store::b3_history::{HistoryAsset, HistoryIssuer};
use crate::store::b3_history_yahoo::yahoo_symbol;
use crate::store::{CachedDividends, Store, StoreError};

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
    let lists: HashMap<&str, &[YahooSplit]> = yahoo_splits
        .map(|splits| (asset.isin.as_str(), splits))
        .into_iter()
        .collect();
    Ok(events_of(store, std::slice::from_ref(asset), &lists)
        .await?
        .remove(&asset.isin)
        .unwrap_or_default())
}

/// Os eventos de vários papéis, pelo ISIN, numa volta só ao banco por fonte.
/// `yahoo_splits`: as listas lidas do Yahoo, pelo ISIN ([`known_events`]).
pub async fn events_of(
    store: &Store,
    assets: &[HistoryAsset],
    yahoo_splits: &HashMap<&str, &[YahooSplit]>,
) -> Result<HashMap<String, KnownEvents>, StoreError> {
    let isins: Vec<String> = assets.iter().map(|a| a.isin.clone()).collect();
    let issuers: Vec<String> = distinct(assets.iter().map(|a| &a.issuer));
    let stock = store.market_stock_events(&isins).await?;
    let cash = store.market_dividends(&isins).await?;
    let since = store.market_dividend_coverage(&issuers).await?;
    let (companies, funds): (Vec<&HistoryAsset>, Vec<&HistoryAsset>) =
        assets.iter().partition(|a| a.kind.is_company());
    let history = CompanyHistory::read(store, &companies).await?;
    let cache = store
        .dividend_cache(&distinct(funds.iter().map(|a| yahoo_symbol(&a.symbol))))
        .await?;
    let recent = |asset: &HistoryAsset| Recent {
        stock: stock.get(&asset.isin).map_or(&[], Vec::as_slice),
        cash: cash.get(&asset.isin).map_or(&[], Vec::as_slice),
        since: since.get(&asset.issuer).copied(),
    };
    let mut out = HashMap::with_capacity(assets.len());
    for asset in companies {
        let events = company_events(asset, recent(asset), &history);
        out.insert(asset.isin.clone(), events);
    }
    for asset in funds {
        let splits = yahoo_splits.get(asset.isin.as_str()).copied();
        let cached = cache.get(&yahoo_symbol(&asset.symbol));
        let events = fund_events(recent(asset), splits, cached);
        out.insert(asset.isin.clone(), events);
    }
    Ok(out)
}

fn distinct<T: Into<String>>(items: impl Iterator<Item = T>) -> Vec<String> {
    items
        .map(Into::into)
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect()
}

/// O que o mercado acumula da página do emissor desde a primeira leitura.
#[derive(Clone, Copy)]
struct Recent<'a> {
    stock: &'a [StockAnnouncement],
    cash: &'a [CashDividend],
    since: Option<Date>,
}

/// O histórico da B3 dos emissores de um lote de companhias.
struct CompanyHistory {
    issuers: HashMap<String, HistoryIssuer>,
    stock: HashMap<String, Vec<StockAnnouncement>>,
    cash: HashMap<String, Vec<CashRecord>>,
}

impl CompanyHistory {
    async fn read(store: &Store, companies: &[&HistoryAsset]) -> Result<Self, StoreError> {
        let isins: Vec<String> = companies.iter().map(|a| a.isin.clone()).collect();
        let issuers = distinct(companies.iter().map(|a| &a.issuer));
        Ok(Self {
            issuers: store.b3_history_issuers(&issuers).await?,
            stock: store.b3_history_stock_events(&isins).await?,
            cash: store.b3_history_cash(&issuers).await?,
        })
    }

    /// Os proventos do papel: os da espécie dele, no emissor.
    fn cash_of(&self, asset: &HistoryAsset) -> impl Iterator<Item = &CashRecord> {
        let type_stock = type_stock_of(&asset.isin);
        self.cash
            .get(&asset.issuer)
            .into_iter()
            .flatten()
            .filter(move |c| type_stock.as_ref() == Some(&c.type_stock))
    }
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

fn company_events(
    asset: &HistoryAsset,
    recent: Recent<'_>,
    history: &CompanyHistory,
) -> KnownEvents {
    let issuer = history
        .issuers
        .get(&asset.issuer)
        .filter(|i| i.fetched_at.is_some());
    let Some(issuer) = issuer else {
        // Sem a leitura do histórico: só o que o mercado acumula.
        let mut events = merge_stock([recent.stock, &[]]);
        events.extend(
            distinct_dividends(recent.cash)
                .into_iter()
                .map(|d| cash_event(d.record_date, &d.label, d.rate, EventSource::B3Recent)),
        );
        return KnownEvents {
            events,
            splits_from: recent.since,
            dividends_from: recent.since,
            dividends_until: None,
        };
    };
    let read_on = issuer.fetched_at.map(today_in_brazil);
    let history_stock = history
        .stock
        .get(&asset.isin)
        .map_or(&[][..], Vec::as_slice);
    let mut events = merge_stock([history_stock, recent.stock]);
    events.extend(
        history
            .cash_of(asset)
            .filter(|c| read_on.is_none_or(|day| c.record_date <= day))
            .map(|c| cash_event(c.record_date, &c.label, c.rate, EventSource::B3History)),
    );
    events.extend(
        distinct_dividends(recent.cash)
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
    KnownEvents {
        events,
        splits_from: first_day,
        dividends_from,
        dividends_until: None,
    }
}

fn fund_events(
    recent: Recent<'_>,
    yahoo_splits: Option<&[YahooSplit]>,
    cached: Option<&CachedDividends>,
) -> KnownEvents {
    let market_since = recent.since;
    let mut events = merge_stock([recent.stock, &[]]);
    let splits = yahoo_base(yahoo_splits, &events);
    events.extend(
        distinct_dividends(recent.cash)
            .into_iter()
            .filter(|d| market_since.is_some_and(|since| d.record_date >= since))
            .map(|d| cash_event(d.record_date, &d.label, d.rate, EventSource::B3Recent)),
    );
    let mut known = KnownEvents {
        events,
        splits_from: market_since,
        dividends_from: market_since,
        dividends_until: None,
    };
    if let Some(cached) = cached.filter(|c| c.currency == "BRL") {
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
    known
}
