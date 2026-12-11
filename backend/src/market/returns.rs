//! O retorno no período no refazer da tabela do Rastreador: lê do banco o que
//! a regra pura (`domain::returns`) precisa e devolve o que a troca grava na
//! mesma transação da tabela (`Store::replace_market_screen_and_returns`).
//! Nada vai à rede: a COTAHIST, os proventos da B3, o histórico do Yahoo e os
//! índices já estão guardados.
//!
//! Os papéis vão em lotes de [`BATCH`] ISINs (a série de 420 dias de cada lote
//! é lida e solta), como os fundamentos da tabela.

use std::collections::HashMap;

use rust_decimal::Decimal;
use time::{Date, Duration};

use super::{HISTORY_DAYS, RETURN_INDEXES};
use crate::domain::income::today_in_brazil;
use crate::domain::market::ScreenRow;
use crate::domain::returns::{
    asset_return, b3_coverage, level_return, rate_return, AssetInput, ReturnPeriod, SessionStatus,
    Sessions, YahooDividends,
};
use crate::history::IndexCode;
use crate::store::market::SessionState;
use crate::store::market_returns::{MarketBenchmarkReturn, MarketReturn, ReturnsSnapshot};
use crate::store::{Store, StoreError};

/// ISINs por lote.
const BATCH: usize = 100;

fn status_of(state: &SessionState) -> SessionStatus {
    match state.status.as_str() {
        "read" => SessionStatus::Read,
        "absent" => SessionStatus::Absent,
        _ => SessionStatus::Pending,
    }
}

/// Os retornos dos papéis da tabela (`rows`) e dos índices de referência nos
/// períodos calculados, todos terminando no pregão `end`.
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
    let sessions = Sessions::new(
        store
            .market_sessions(from)
            .await?
            .iter()
            .map(|(date, state)| (*date, status_of(state))),
    );
    let issuers: Vec<String> = rows.iter().map(|r| r.issuer.clone()).collect();
    let coverage = store.market_dividend_coverage(&issuers).await?;
    let mut assets = Vec::with_capacity(rows.len() * windows.len());
    let no_dividends: Vec<(Date, Decimal)> = Vec::new();
    for batch in rows.chunks(BATCH) {
        let isins: Vec<String> = batch.iter().map(|r| r.isin.clone()).collect();
        let trades = store.market_closes_by_isin(&isins, from).await?;
        let stock = store.market_stock_events(&isins).await?;
        let dividends = store.market_dividends(&isins).await?;
        let symbols: Vec<String> = batch.iter().map(|r| format!("{}.SA", r.symbol)).collect();
        let yahoo: HashMap<String, (Date, Vec<(Date, Decimal)>)> = store
            .dividend_cache(&symbols)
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
            .collect();
        for row in batch {
            let read = coverage.get(&row.issuer);
            let input = AssetInput {
                trades: trades.get(&row.isin).map_or(&[], Vec::as_slice),
                stock: stock.get(&row.isin).map_or(&[], Vec::as_slice),
                dividends: read.map(|_| {
                    dividends
                        .get(&row.isin)
                        .map_or(no_dividends.as_slice(), Vec::as_slice)
                }),
                b3_since: read.map(|(oldest, last_read)| b3_coverage(*oldest, *last_read)),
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
                    isin: row.isin.clone(),
                    value: asset_return(&input, window, &sessions),
                });
            }
        }
    }
    Ok(ReturnsSnapshot { assets, benchmarks })
}
