//! O retorno no período no refazer da tabela do Rastreador: lê do banco o que
//! a regra pura (`domain::returns`) precisa e devolve o que a troca grava na
//! mesma transação da tabela (`Store::replace_market_screen_and_returns`).
//! Nada vai à rede: a COTAHIST, os proventos da B3, o histórico do Yahoo e os
//! índices já estão guardados.
//!
//! Os papéis vão em lotes de [`BATCH`] ISINs (a série de 420 dias de cada lote
//! é lida e solta), como os fundamentos da tabela. Os ETFs da B3 (fora da
//! tabela, só para o benchmark por ticker) vêm depois, em lotes de
//! [`BATCH`] tickers, pela série de `etf_sessions` ([`etf_return`]).
//!
//! Um papel por ticker: o ticker que negociou como ETF (BDI 14) e como ação,
//! unit ou FII dentro da janela fica com a linha da tabela (a classe de agora
//! vence). Duas linhas do mesmo ticker violariam a chave de `market_returns`
//! e derrubariam a troca inteira.

use std::collections::{BTreeSet, HashMap, HashSet};

use rust_decimal::Decimal;
use time::{Date, Duration};

use super::{HISTORY_DAYS, RETURN_INDEXES};
use crate::domain::income::today_in_brazil;
use crate::domain::market::{universe_version_of, CashDividend, ScreenRow};
use crate::domain::returns::{
    asset_return, etf_return, level_return, rate_return, AssetInput, ReturnPeriod, Sessions,
    Window, YahooDividends,
};
use crate::history::IndexCode;
use crate::store::market_returns::{MarketBenchmarkReturn, MarketReturn, ReturnsSnapshot};
use crate::store::{Store, StoreError};

/// ISINs por lote.
const BATCH: usize = 100;

/// O histórico de proventos do Yahoo de cada ticker (`XXXX11.SA`) em reais:
/// o dia em que foi baixado e os eventos.
async fn yahoo_dividends(
    store: &Store,
    symbols: &[String],
) -> Result<HashMap<String, (Date, Vec<(Date, Decimal)>)>, StoreError> {
    Ok(store
        .dividend_cache(symbols)
        .await?
        .into_iter()
        .filter(|(_, cached)| cached.currency == "BRL")
        .map(|(symbol, cached)| {
            let events = cached
                .events
                .iter()
                .map(|e| (e.ex_date, e.amount))
                .collect();
            (symbol, (today_in_brazil(cached.fetched_at), events))
        })
        .collect())
}

/// Os retornos dos ETFs da B3 com fechamento desde `from`, pelo ticker, sem
/// ISIN: só o benchmark do Rastreador lê. O ticker que está na tabela
/// (`in_table`: já é ação, unit ou FII) fica de fora: vale a linha dele.
async fn etf_returns(
    store: &Store,
    from: Date,
    windows: &[Window],
    sessions: &Sessions,
    in_table: &HashSet<&str>,
) -> Result<Vec<MarketReturn>, StoreError> {
    let symbols: Vec<String> = store
        .etf_symbols_since(from)
        .await?
        .into_iter()
        .filter(|symbol| !in_table.contains(symbol.as_str()))
        .collect();
    let mut out = Vec::with_capacity(symbols.len() * windows.len());
    for batch in symbols.chunks(BATCH) {
        let closes = store.etf_closes(batch, from).await?;
        let tickers: Vec<String> = batch.iter().map(|s| format!("{s}.SA")).collect();
        let yahoo = yahoo_dividends(store, &tickers).await?;
        for symbol in batch {
            let input = AssetInput {
                trades: closes.get(symbol).map_or(&[], Vec::as_slice),
                stock: &[],
                dividends: Some(&[]),
                b3_since: None,
                yahoo: yahoo
                    .get(&format!("{symbol}.SA"))
                    .map(|(fetched_on, events)| YahooDividends {
                        fetched_on: *fetched_on,
                        events,
                    }),
            };
            for window in windows {
                out.push(MarketReturn {
                    symbol: symbol.clone(),
                    isin: None,
                    value: etf_return(&input, *window, sessions),
                });
            }
        }
    }
    Ok(out)
}

/// Os retornos dos papéis da tabela (`rows`), dos ETFs da B3 e dos índices
/// de referência nos períodos calculados, todos terminando no pregão `end`.
pub async fn build_returns(
    store: &Store,
    rows: &[ScreenRow],
    end: Date,
) -> Result<ReturnsSnapshot, StoreError> {
    let from = end - Duration::days(HISTORY_DAYS);
    let windows = ReturnPeriod::ALL.map(|p| p.window(end));
    let mut benchmarks = Vec::with_capacity(RETURN_INDEXES.len() * windows.len());
    for code in RETURN_INDEXES {
        let series = store.index_series(code, from, end).await?;
        for window in windows {
            let value = match code {
                IndexCode::Cdi => rate_return(&series, window),
                _ => level_return(&series, window),
            };
            benchmarks.push(MarketBenchmarkReturn {
                benchmark: code,
                value,
            });
        }
    }
    // Os pregões de cada versão do universo que os papéis pedem: o lido com
    // uma versão anterior à do papel (a unit UNT, antes da releitura) não tem
    // o papel e conta, para ele, como ainda não lido.
    let versions: BTreeSet<i16> = rows.iter().map(|r| universe_version_of(&r.isin)).collect();
    let mut sessions_of: HashMap<i16, Sessions> = HashMap::with_capacity(versions.len());
    for version in versions {
        let sessions = store
            .market_session_statuses(from, end, false, version)
            .await?;
        sessions_of.insert(version, sessions);
    }
    let no_sessions = Sessions::default();
    let issuers: Vec<String> = rows.iter().map(|r| r.issuer.clone()).collect();
    let coverage = store.market_dividend_coverage(&issuers).await?;
    let mut assets = Vec::with_capacity(rows.len() * windows.len());
    let no_dividends: Vec<CashDividend> = Vec::new();
    for batch in rows.chunks(BATCH) {
        let isins: Vec<String> = batch.iter().map(|r| r.isin.clone()).collect();
        let trades = store.market_closes_by_isin(&isins, from).await?;
        let stock = store.market_stock_events(&isins).await?;
        let dividends = store.market_dividends(&isins).await?;
        let symbols: Vec<String> = batch.iter().map(|r| format!("{}.SA", r.symbol)).collect();
        let yahoo = yahoo_dividends(store, &symbols).await?;
        for row in batch {
            let sessions = sessions_of
                .get(&universe_version_of(&row.isin))
                .unwrap_or(&no_sessions);
            let read = coverage.get(&row.issuer);
            let input = AssetInput {
                trades: trades.get(&row.isin).map_or(&[], Vec::as_slice),
                stock: stock.get(&row.isin).map_or(&[], Vec::as_slice),
                dividends: read.map(|_| {
                    dividends
                        .get(&row.isin)
                        .map_or(no_dividends.as_slice(), Vec::as_slice)
                }),
                b3_since: read.copied(),
                yahoo: yahoo
                    .get(&format!("{}.SA", row.symbol))
                    .map(|(fetched_on, events)| YahooDividends {
                        fetched_on: *fetched_on,
                        events,
                    }),
            };
            for window in windows {
                assets.push(MarketReturn {
                    symbol: row.symbol.clone(),
                    isin: Some(row.isin.clone()),
                    value: asset_return(&input, window, sessions),
                });
            }
        }
    }
    let etf_sessions = store.market_session_statuses(from, end, true, 1).await?;
    let in_table: HashSet<&str> = rows.iter().map(|r| r.symbol.as_str()).collect();
    assets.extend(etf_returns(store, from, &windows, &etf_sessions, &in_table).await?);
    Ok(ReturnsSnapshot { assets, benchmarks })
}
