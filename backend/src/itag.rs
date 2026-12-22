//! A carteira do dia do ITAG, o índice da B3 das ações com tag along melhor que
//! o da lei (docs/selo.md): confirma o percentual que a companhia declarou.
//!
//! `GET /indexProxy/indexCall/GetPortfolioDay/{base64}` no site de listados da
//! B3, sem login nem chave, com o JSON da consulta em base64 no caminho:
//! `header.date` é a data da carteira (`dd/mm/aa`), `results[].cod` o código de
//! cada papel e `page.totalRecords` quantos há.
//!
//! **Lista pela metade não serve.** "Fora da lista" muda a resposta, então a que
//! vem vazia, truncada ou sem a contagem é falha, nunca "ninguém está".
//!
//! **Quando roda.** Uma leitura por dia ([`REVALIDATE_AFTER`]), uma réplica por
//! vez (reserva por linha). A fonte anda lenta: até 90 s por leitura e nova
//! tentativa em 1 h. A falha não apaga a lista boa; quem lê os fatos do selo
//! deixa de usá-la quando passa de uma semana (`INDEX_VALID_FOR`).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use time::{Date, Month, OffsetDateTime};

use crate::domain::income::today_in_brazil;
use crate::income_auto::{encoded, listed_body, listed_json};
use crate::store::tag_along::IndexPortfolioState;
use crate::store::{Store, StoreError};

/// O código do índice na B3 e em `b3_index_portfolios`.
pub const INDEX: &str = "ITAG";
/// De quanto em quanto tempo a tarefa confere se venceu.
pub const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// Uma leitura por dia.
pub const REVALIDATE_AFTER: time::Duration = time::Duration::hours(20);
/// Depois de uma falha, espera isto antes de tentar de novo.
pub const RETRY_AFTER: time::Duration = time::Duration::hours(1);
/// A vez de uma réplica; passou disso, a reserva é de um processo que caiu.
pub const CLAIM_FOR: time::Duration = time::Duration::minutes(10);

const LISTED_BASE: &str = "https://sistemaswebb3-listados.b3.com.br";
/// Em dia lento a B3 leva de 23 a 46 s para responder, às vezes mais de 60
/// (medido em 22/12/2026).
const TIMEOUT: Duration = Duration::from_secs(90);
/// Teto do corpo da resposta (a carteira tem ~200 papéis, dezenas de KB).
const MAX_BODY: usize = 1024 * 1024;
/// A consulta, na ordem de campos que o site da B3 usa. A página de 400 cabe
/// todos: a contagem confere.
const QUERY: &str =
    r#"{"language":"pt-br","pageNumber":1,"pageSize":400,"index":"ITAG","segment":"1"}"#;
/// A carteira pode ser a do próximo pregão, nunca de muito depois: data adiante
/// disso é erro de leitura, e a lista não venceria nunca.
const AHEAD: time::Duration = time::Duration::days(7);

/// A carteira do dia de um índice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexPortfolio {
    pub date: Date,
    pub symbols: BTreeSet<String>,
}

/// `22/12/26` → 2026-12-22.
fn short_date(text: &str) -> Option<Date> {
    let mut parts = text.trim().split('/');
    let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 2 {
        return None;
    }
    let month = Month::try_from(month.parse::<u8>().ok()?).ok()?;
    let year = 2000 + year.parse::<i32>().ok()?;
    Date::from_calendar_date(year, month, day.parse().ok()?).ok()
}

/// Lê a resposta da B3. Vazia, truncada, sem a contagem, com papel sem código ou
/// sem a data: erro.
pub fn parse_portfolio(body: &str) -> Result<IndexPortfolio, String> {
    let value = listed_json(body)?;
    let date = value
        .pointer("/header/date")
        .and_then(serde_json::Value::as_str)
        .and_then(short_date)
        .ok_or("carteira sem a data")?;
    let results = value
        .get("results")
        .and_then(serde_json::Value::as_array)
        .filter(|r| !r.is_empty())
        .ok_or("carteira vazia")?;
    let total = value
        .pointer("/page/totalRecords")
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("carteira sem a contagem")?;
    if total != results.len() {
        return Err(format!(
            "carteira truncada: {} de {total} papeis",
            results.len()
        ));
    }
    let symbols = results
        .iter()
        .map(|item| {
            item.get("cod")
                .and_then(serde_json::Value::as_str)
                .map(|cod| cod.trim().to_ascii_uppercase())
                .filter(|cod| !cod.is_empty())
        })
        .collect::<Option<BTreeSet<String>>>()
        .ok_or("carteira com papel sem codigo")?;
    Ok(IndexPortfolio { date, symbols })
}

/// De onde vem a carteira (o falso dos testes implementa).
#[async_trait]
pub trait PortfolioSource: Send + Sync {
    async fn portfolio(&self) -> Result<IndexPortfolio, String>;
}

/// A página pública da B3.
pub struct B3Portfolio {
    http: reqwest::Client,
    base: String,
}

impl B3Portfolio {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, LISTED_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }
}

#[async_trait]
impl PortfolioSource for B3Portfolio {
    async fn portfolio(&self) -> Result<IndexPortfolio, String> {
        let url = format!(
            "{}/indexProxy/indexCall/GetPortfolioDay/{}",
            self.base,
            encoded(QUERY)
        );
        let response = self
            .http
            .get(url)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if !response.status().is_success() {
            return Err(format!("status {}", response.status().as_u16()));
        }
        let body = listed_body(response, MAX_BODY).await?;
        parse_portfolio(&String::from_utf8_lossy(&body))
    }
}

/// Se a carteira precisa ser lida agora.
pub fn due(state: &IndexPortfolioState, now: OffsetDateTime) -> bool {
    let failed_recently =
        state.last_error.is_some() && state.attempted_at.is_some_and(|at| now - at < RETRY_AFTER);
    !failed_recently
        && state
            .fetched_at
            .is_none_or(|at| now - at >= REVALIDATE_AFTER)
}

/// O que uma volta fez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Round {
    /// Em dia, à espera depois de uma falha, ou com outra réplica.
    Skipped,
    /// Lida, com tantos papéis.
    Read(usize),
    /// A fonte falhou; a carteira de antes fica.
    Failed(String),
}

/// A tarefa da carteira do ITAG.
pub struct ItagService {
    store: Store,
    source: Arc<dyn PortfolioSource>,
}

impl ItagService {
    pub fn new(store: Store, source: Arc<dyn PortfolioSource>) -> Self {
        Self { store, source }
    }

    /// Lê a carteira se venceu e se a vez for desta réplica.
    pub async fn refresh(&self, now: OffsetDateTime) -> Result<Round, StoreError> {
        if !due(&self.store.index_portfolio(INDEX).await?, now) {
            return Ok(Round::Skipped);
        }
        let claimed = self
            .store
            .claim_index_portfolio(INDEX, now, CLAIM_FOR)
            .await?;
        let Some(claimed) = claimed else {
            return Ok(Round::Skipped);
        };
        // A lida antes pode estar velha: outra réplica pode ter terminado.
        if !due(&claimed, now) {
            self.store.release_index_portfolio(INDEX).await?;
            return Ok(Round::Skipped);
        }
        let latest = today_in_brazil(now) + AHEAD;
        let read = self.source.portfolio().await.and_then(|found| {
            if found.date > latest {
                Err(format!("carteira com data adiante: {}", found.date))
            } else {
                Ok(found)
            }
        });
        match read {
            Ok(found) => {
                self.store
                    .save_index_portfolio(INDEX, found.date, &found.symbols, now)
                    .await?;
                Ok(Round::Read(found.symbols.len()))
            }
            Err(reason) => {
                self.store
                    .record_index_portfolio_failure(INDEX, &reason, now)
                    .await?;
                Ok(Round::Failed(reason))
            }
        }
    }

    /// A volta periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.refresh(OffsetDateTime::now_utc()).await {
                    Ok(Round::Skipped) => {}
                    Ok(Round::Read(papers)) => tracing::info!(papers, "carteira do ITAG lida"),
                    Ok(Round::Failed(reason)) => {
                        tracing::warn!(reason = %reason, "carteira do ITAG nao lida");
                    }
                    Err(error) => {
                        tracing::error!(error = %error, "carteira do ITAG: volta falhou");
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use time::macros::{date, datetime};

    fn answer(codes: &[&str], total: Value) -> String {
        let results: Vec<Value> = codes
            .iter()
            .map(|cod| json!({ "cod": cod, "asset": "FICTICIA", "type": "PN      N1", "part": "0,500" }))
            .collect();
        json!({
            "page": { "pageNumber": 1, "pageSize": 400, "totalRecords": total, "totalPages": 1 },
            "header": { "date": "22/12/26", "text": "Quantidade Teórica Total", "part": "100,000" },
            "results": results
        })
        .to_string()
    }

    #[test]
    fn the_portfolio_has_a_date_and_every_paper() {
        assert_eq!(
            parse_portfolio(&answer(&["HOLD4 ", "bbbb11"], json!(2))),
            Ok(IndexPortfolio {
                date: date!(2026 - 12 - 22),
                symbols: BTreeSet::from(["BBBB11".to_owned(), "HOLD4".to_owned()]),
            })
        );
    }

    #[test]
    fn a_partial_list_is_a_failure_and_not_an_absence() {
        let error = |body: &str| parse_portfolio(body).unwrap_err();
        assert_eq!(
            error(&answer(&["HOLD4"], json!(2))),
            "carteira truncada: 1 de 2 papeis"
        );
        assert_eq!(error(&answer(&[], json!(0))), "carteira vazia");
        assert_eq!(
            error(&answer(&["HOLD4"], Value::Null)),
            "carteira sem a contagem"
        );
        assert_eq!(
            error(&answer(&["HOLD4", " "], json!(2))),
            "carteira com papel sem codigo"
        );
        assert_eq!(
            error(&answer(&["HOLD4"], json!(1)).replace("22/12/26", "2026-12-22")),
            "carteira sem a data"
        );
        assert_eq!(error("  "), crate::income_auto::EMPTY_ANSWER);
        assert!(parse_portfolio("<html>").is_err());
    }

    #[test]
    fn the_short_date_is_of_this_century() {
        assert_eq!(short_date("05/01/27"), Some(date!(2027 - 01 - 05)));
        for wrong in ["31/02/26", "22/12/2026", "22/12", "22/12/26/1", "a/b/cc"] {
            assert_eq!(short_date(wrong), None, "{wrong}");
        }
    }

    /// O base64 vai no caminho: `/` e `+` o quebrariam.
    #[test]
    fn the_query_fits_in_the_path() {
        let query = encoded(QUERY);
        assert!(!query.contains('/') && !query.contains('+'), "{query}");
    }

    #[test]
    fn it_is_read_once_a_day_and_an_hour_after_a_failure() {
        let now = datetime!(2026-12-22 15:00 UTC);
        let ago = |hours: i64| Some(now - time::Duration::hours(hours));
        let read = |at, attempted_at, error: Option<&str>| IndexPortfolioState {
            fetched_at: at,
            attempted_at,
            last_error: error.map(str::to_owned),
            ..IndexPortfolioState::default()
        };
        assert!(due(&IndexPortfolioState::default(), now));
        assert!(!due(&read(ago(2), ago(2), None), now));
        assert!(due(&read(ago(20), ago(20), None), now));
        assert!(!due(&read(ago(30), ago(0), Some("fora")), now));
        assert!(due(&read(ago(30), ago(1), Some("fora")), now));
        assert!(due(&read(None, ago(1), Some("fora")), now));
    }
}
