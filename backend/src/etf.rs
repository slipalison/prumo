//! O que diz se um ativo é ETF (`docs/questionario-etf.md` § "Qual
//! questionário"): a tarefa que mantém a lista de ETFs da B3 e o tipo e o
//! primeiro pregão dos papéis dos EUA no Yahoo.
//!
//! - **Lista da B3** (`fundsListedProxy/Search/GetListFunds`, `typeFund` ETF e
//!   ETF-RF, o mesmo serviço público que o Prumo já usa para FII): a sigla do
//!   emissor e o nome do fundo, lida inteira a cada [`LIST_TTL`]. Mais segura
//!   que o nome do papel.
//! - **Yahoo** (`v8/finance/chart`, já usado para as cotações): o
//!   `instrumentType` (`ETF` nos ETFs dos EUA; o ETF da B3 aparece como
//!   `EQUITY`, por isso a lista) e o `firstTradeDate` (a idade do ETF), dos
//!   papéis dos EUA de alguma carteira, a cada [`INSTRUMENT_TTL`].
//!
//! Uma rodada por hora, só uma réplica (advisory lock [`LOCK_KEY`]); falha não
//! derruba nada (o dado de antes continua valendo).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use time::OffsetDateTime;

use crate::domain::questionnaire::B3EtfListing;
use crate::income_auto::encoded;
use crate::store::etf::{ReadState, UsInstrument};
use crate::store::{Store, StoreError};

/// O advisory lock da tarefa (`PRUMO` + 0x45).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_45;
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// A lista da B3 é lida de novo depois disto.
pub const LIST_TTL: time::Duration = time::Duration::days(7);
/// O tipo e o primeiro pregão no Yahoo são lidos de novo depois disto.
pub const INSTRUMENT_TTL: time::Duration = time::Duration::days(30);
/// Depois de uma falha, espera isto para tentar de novo.
pub const RETRY: time::Duration = time::Duration::hours(6);
/// Teto de papéis lidos no Yahoo por rodada.
pub const MAX_INSTRUMENTS_PER_ROUND: usize = 50;
/// Pausa entre dois pedidos à mesma fonte.
pub const PAUSE: Duration = Duration::from_millis(800);

const B3_BASE: &str = "https://sistemaswebb3-listados.b3.com.br";
const YAHOO_BASE: &str = "https://query1.finance.yahoo.com";
/// Tamanho da página da lista da B3 (a B3 aceita 120).
const PAGE_SIZE: u32 = 120;
/// Teto de páginas (a lista tem ~140 de renda variável e ~80 de renda fixa).
const MAX_PAGES: u32 = 10;

/// Um ETF da lista da B3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEtf {
    pub issuer: String,
    pub fund_name: String,
}

/// A lista de ETFs da B3 (renda variável ou renda fixa).
#[async_trait]
pub trait EtfListSource: Send + Sync {
    async fn list(&self, fixed_income: bool) -> Result<Vec<ListedEtf>, String>;
}

/// O tipo e o primeiro pregão de um papel dos EUA. `Ok(None)`: a fonte não
/// conhece o papel.
#[async_trait]
pub trait InstrumentSource: Send + Sync {
    async fn instrument(&self, symbol: &str) -> Result<Option<UsInstrument>, String>;
}

#[derive(Deserialize)]
struct ListPage {
    page: Option<PageInfo>,
    #[serde(default)]
    results: Vec<ListItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    total_pages: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListItem {
    acronym: Option<String>,
    fund_name: Option<String>,
}

/// Lê uma página da lista: os ETFs com sigla de 4 caracteres e o total de
/// páginas.
pub fn parse_list_page(body: &str) -> Result<(Vec<ListedEtf>, u32), String> {
    let page: ListPage = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let etfs = page
        .results
        .into_iter()
        .filter_map(|item| {
            let issuer = item.acronym?.trim().to_uppercase();
            let valid = issuer.len() == 4 && issuer.chars().all(|c| c.is_ascii_alphanumeric());
            valid.then(|| ListedEtf {
                issuer,
                fund_name: item
                    .fund_name
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .take(300)
                    .collect(),
            })
        })
        .collect();
    Ok((etfs, page.page.and_then(|p| p.total_pages).unwrap_or(1)))
}

/// A lista pública da B3.
pub struct B3EtfList {
    http: reqwest::Client,
    base: String,
    pause: Duration,
}

impl B3EtfList {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, B3_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
            pause: PAUSE,
        }
    }

    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }
}

#[async_trait]
impl EtfListSource for B3EtfList {
    async fn list(&self, fixed_income: bool) -> Result<Vec<ListedEtf>, String> {
        let kind = if fixed_income { "ETF-RF" } else { "ETF" };
        let mut out = Vec::new();
        let mut page = 1;
        loop {
            let url = format!(
                "{}/fundsListedProxy/Search/GetListFunds/{}",
                self.base,
                encoded(&format!(
                    r#"{{"language":"pt-br","typeFund":"{kind}","pageNumber":{page},"pageSize":{PAGE_SIZE},"keyword":""}}"#
                ))
            );
            let body = self
                .http
                .get(url)
                .timeout(Duration::from_secs(20))
                .send()
                .await
                .map_err(|e| e.without_url().to_string())?
                .error_for_status()
                .map_err(|e| e.without_url().to_string())?
                .text()
                .await
                .map_err(|e| e.without_url().to_string())?;
            let (etfs, pages) = parse_list_page(&body)?;
            out.extend(etfs);
            if page >= pages.min(MAX_PAGES) {
                break;
            }
            page += 1;
            tokio::time::sleep(self.pause).await;
        }
        Ok(out)
    }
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
    /// ETFs na lista nova da B3 (`None`: a lista não foi lida nesta rodada).
    pub listed: Option<usize>,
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
    list: Option<Arc<dyn EtfListSource>>,
    instruments: Option<Arc<dyn InstrumentSource>>,
    pause: Duration,
}

impl EtfService {
    pub fn new(
        store: Store,
        list: Option<Arc<dyn EtfListSource>>,
        instruments: Option<Arc<dyn InstrumentSource>>,
    ) -> Self {
        Self {
            store,
            list,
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
        if let Some(source) = &self.list {
            if due(self.store.etf_list_state().await?, LIST_TTL, now) {
                report.listed = self.read_list(source.as_ref(), now).await?;
            }
        }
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

    async fn read_list(
        &self,
        source: &dyn EtfListSource,
        now: OffsetDateTime,
    ) -> Result<Option<usize>, StoreError> {
        let mut all = Vec::new();
        for fixed_income in [false, true] {
            match source.list(fixed_income).await {
                Ok(list) => all.extend(list.into_iter().map(|etf| {
                    (
                        etf.issuer,
                        B3EtfListing {
                            fixed_income,
                            fund_name: etf.fund_name,
                        },
                    )
                })),
                Err(error) => {
                    tracing::warn!(error = %error, "lista de ETFs da B3 nao lida");
                    self.store.record_etf_list_failure(&error, now).await?;
                    return Ok(None);
                }
            }
        }
        // Lista vazia é falha da fonte, não "a B3 não tem ETF".
        if all.is_empty() {
            self.store
                .record_etf_list_failure("lista vazia", now)
                .await?;
            return Ok(None);
        }
        self.store.replace_b3_etfs(&all, now).await?;
        Ok(Some(all.len()))
    }

    /// A rodada periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.refresh(OffsetDateTime::now_utc()).await {
                    Ok(Some(report)) if report.listed.is_some() || report.instruments_read > 0 => {
                        tracing::info!(
                            listed = report.listed,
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
    fn the_list_page_keeps_four_character_issuers() {
        let body = r#"{"page":{"pageNumber":1,"pageSize":120,"totalRecords":3,"totalPages":2},
            "results":[{"id":1,"acronym":"FICB","fundName":"FICTICIO ETF IBOVESPA FUNDO DE INDICE"},
                       {"id":2,"acronym":"XX","fundName":"CURTO"},
                       {"id":3,"acronym":null,"fundName":"SEM SIGLA"}]}"#;
        let (etfs, pages) = parse_list_page(body).unwrap();
        assert_eq!(pages, 2);
        assert_eq!(
            etfs,
            vec![ListedEtf {
                issuer: "FICB".into(),
                fund_name: "FICTICIO ETF IBOVESPA FUNDO DE INDICE".into()
            }]
        );
        assert!(parse_list_page("<html>").is_err());
    }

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
        assert!(due(ReadState::default(), LIST_TTL, now));
        let fresh = ReadState {
            fetched_at: Some(now - time::Duration::days(1)),
            attempted_at: Some(now - time::Duration::days(1)),
        };
        assert!(!due(fresh, LIST_TTL, now));
        let stale = ReadState {
            fetched_at: Some(now - time::Duration::days(8)),
            attempted_at: Some(now - time::Duration::days(8)),
        };
        assert!(due(stale, LIST_TTL, now));
        let failed = ReadState {
            fetched_at: Some(now - time::Duration::days(8)),
            attempted_at: Some(now - time::Duration::hours(1)),
        };
        assert!(!due(failed, LIST_TTL, now));
    }
}
