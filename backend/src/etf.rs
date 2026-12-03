//! O que diz se um ativo dos EUA é ETF (`docs/questionario-etf.md` § "Qual
//! questionário"): a tarefa que mantém o tipo e o primeiro pregão dos papéis
//! dos EUA no Yahoo. A lista de ETFs da B3 é a dos dados de ETF
//! (`crate::etf_data`, tabela `etf_b3_listing`, lida 1× por dia com as
//! guardas de lista vazia e incompleta).
//!
//! - **Yahoo** (`v8/finance/chart`, já usado para as cotações): o
//!   `instrumentType` (`ETF` nos ETFs dos EUA; o ETF da B3 aparece como
//!   `EQUITY`, por isso a lista da B3) e o `firstTradeDate` (a idade do ETF), dos
//!   papéis dos EUA de alguma carteira, a cada [`INSTRUMENT_TTL`].
//!
//! Uma rodada por hora, só uma réplica (advisory lock [`LOCK_KEY`]); falha não
//! derruba nada (o dado de antes continua valendo).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use time::OffsetDateTime;

use crate::store::etf::{ReadState, UsInstrument};
use crate::store::{Store, StoreError};

/// O advisory lock da tarefa (`PRUMO` + 0x45).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_45;
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// O tipo e o primeiro pregão no Yahoo são lidos de novo depois disto.
pub const INSTRUMENT_TTL: time::Duration = time::Duration::days(30);
/// Depois de uma falha, espera isto para tentar de novo.
pub const RETRY: time::Duration = time::Duration::hours(6);
/// Teto de papéis lidos no Yahoo por rodada.
pub const MAX_INSTRUMENTS_PER_ROUND: usize = 50;
/// Pausa entre dois pedidos à mesma fonte.
pub const PAUSE: Duration = Duration::from_millis(800);

const YAHOO_BASE: &str = "https://query1.finance.yahoo.com";
/// O tipo e o primeiro pregão de um papel dos EUA. `Ok(None)`: a fonte não
/// conhece o papel.
#[async_trait]
pub trait InstrumentSource: Send + Sync {
    async fn instrument(&self, symbol: &str) -> Result<Option<UsInstrument>, String>;
}

#[derive(Deserialize)]
struct ChartEnvelope {
    chart: ChartBody,
}

#[derive(Deserialize)]
struct ChartBody {
    result: Option<Vec<ChartResult>>,
}

#[derive(Deserialize)]
struct ChartResult {
    meta: ChartMeta,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChartMeta {
    instrument_type: Option<String>,
    first_trade_date: Option<i64>,
}

/// Lê o tipo e o primeiro pregão do `chart` do Yahoo.
pub fn parse_chart_meta(body: &str) -> Result<Option<UsInstrument>, String> {
    let envelope: ChartEnvelope = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let Some(meta) = envelope
        .chart
        .result
        .and_then(|r| r.into_iter().next())
        .map(|r| r.meta)
    else {
        return Ok(None);
    };
    Ok(Some(UsInstrument {
        instrument_type: meta.instrument_type,
        first_trade_date: meta
            .first_trade_date
            .and_then(|at| OffsetDateTime::from_unix_timestamp(at).ok())
            .map(OffsetDateTime::date),
    }))
}

/// O `chart` do Yahoo (cinco dias, só para o `meta`).
pub struct YahooInstruments {
    http: reqwest::Client,
    base: String,
}

impl YahooInstruments {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, YAHOO_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }
}

#[async_trait]
impl InstrumentSource for YahooInstruments {
    async fn instrument(&self, symbol: &str) -> Result<Option<UsInstrument>, String> {
        let url = format!("{}/v8/finance/chart/{}", self.base, symbol);
        let response = self
            .http
            .get(url)
            .query(&[("range", "5d"), ("interval", "1d")])
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let body = response
            .error_for_status()
            .map_err(|e| e.without_url().to_string())?
            .text()
            .await
            .map_err(|e| e.without_url().to_string())?;
        parse_chart_meta(&body)
    }
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub instruments_read: usize,
    pub instruments_failed: usize,
}

/// Se uma fonte deve ser lida agora.
pub fn due(state: ReadState, ttl: time::Duration, now: OffsetDateTime) -> bool {
    let fresh = state.fetched_at.is_some_and(|at| now - at < ttl);
    let waiting = state.attempted_at.is_some_and(|at| now - at < RETRY)
        && state.attempted_at != state.fetched_at;
    !fresh && !waiting
}

pub struct EtfService {
    store: Store,
    instruments: Option<Arc<dyn InstrumentSource>>,
    pause: Duration,
}

impl EtfService {
    pub fn new(store: Store, instruments: Option<Arc<dyn InstrumentSource>>) -> Self {
        Self {
            store,
            instruments,
            pause: PAUSE,
        }
    }

    /// Pausa entre pedidos ao Yahoo (os testes usam zero).
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// Uma rodada sob o advisory lock. `None`: outra réplica está nela.
    pub async fn refresh(&self, now: OffsetDateTime) -> Result<Option<RoundReport>, StoreError> {
        let Some(lock) = self.store.try_job_lock(LOCK_KEY).await? else {
            return Ok(None);
        };
        let result = self.refresh_locked(now).await;
        lock.release().await;
        result.map(Some)
    }

    async fn refresh_locked(&self, now: OffsetDateTime) -> Result<RoundReport, StoreError> {
        let mut report = RoundReport::default();
        if let Some(source) = &self.instruments {
            let due_now: Vec<String> = self
                .store
                .us_instrument_candidates()
                .await?
                .into_iter()
                .filter(|(_, state)| due(*state, INSTRUMENT_TTL, now))
                .map(|(symbol, _)| symbol)
                .take(MAX_INSTRUMENTS_PER_ROUND)
                .collect();
            for (index, symbol) in due_now.iter().enumerate() {
                if index > 0 {
                    tokio::time::sleep(self.pause).await;
                }
                match source.instrument(symbol).await {
                    Ok(found) => {
                        let instrument = found.unwrap_or_default();
                        self.store
                            .save_us_instrument(symbol, Ok(&instrument), now)
                            .await?;
                        report.instruments_read += 1;
                    }
                    Err(error) => {
                        tracing::warn!(symbol = %symbol, error = %error, "tipo do papel no yahoo nao lido");
                        self.store
                            .save_us_instrument(symbol, Err(&error), now)
                            .await?;
                        report.instruments_failed += 1;
                    }
                }
            }
        }
        Ok(report)
    }

    /// A rodada periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.refresh(OffsetDateTime::now_utc()).await {
                    Ok(Some(report)) if report.instruments_read > 0 => {
                        tracing::info!(
                            instruments = report.instruments_read,
                            failed = report.instruments_failed,
                            "identidade dos ETFs atualizada"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::error!(error = %error, "identidade dos ETFs nao atualizada")
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chart_meta_gives_the_type_and_the_first_session() {
        let body = r#"{"chart":{"result":[{"meta":{"symbol":"FICV","instrumentType":"ETF",
            "firstTradeDate":958743000,"gmtoffset":-14400}}],"error":null}}"#;
        let found = parse_chart_meta(body).unwrap().unwrap();
        assert_eq!(found.instrument_type.as_deref(), Some("ETF"));
        assert_eq!(
            found.first_trade_date,
            Some(time::macros::date!(2000 - 05 - 19))
        );
        assert_eq!(
            parse_chart_meta(r#"{"chart":{"result":null,"error":{"code":"Not Found"}}}"#).unwrap(),
            None
        );
    }

    #[test]
    fn a_source_is_read_when_stale_and_waits_after_a_failure() {
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(100);
        assert!(due(ReadState::default(), INSTRUMENT_TTL, now));
        let fresh = ReadState {
            fetched_at: Some(now - time::Duration::days(1)),
            attempted_at: Some(now - time::Duration::days(1)),
        };
        assert!(!due(fresh, INSTRUMENT_TTL, now));
        let stale = ReadState {
            fetched_at: Some(now - time::Duration::days(31)),
            attempted_at: Some(now - time::Duration::days(31)),
        };
        assert!(due(stale, INSTRUMENT_TTL, now));
        let failed = ReadState {
            fetched_at: Some(now - time::Duration::days(31)),
            attempted_at: Some(now - time::Duration::hours(1)),
        };
        assert!(!due(failed, INSTRUMENT_TTL, now));
    }
}
