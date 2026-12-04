//! Os pedidos à SEC: o `User-Agent` que a política de acesso justo exige
//! (nome e contato, da variável `SEC_USER_AGENT`, nunca do repositório), no
//! máximo um pedido a cada [`MIN_INTERVAL`] por réplica (a SEC aceita até 10
//! por segundo; duas réplicas ficam em 8) e o GET condicional (a SEC responde
//! 304 quando nada mudou).

use std::time::Duration;

use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, USER_AGENT};
use reqwest::StatusCode;
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::config::Secret;
use crate::fundamentals::download::{open_request, FetchError, Opened, Validators};

/// O espaço mínimo entre dois pedidos da mesma réplica (4 por segundo).
pub const MIN_INTERVAL: Duration = Duration::from_millis(250);
/// O maior corpo aceito: a `companyfacts` das maiores empresas tem ~20 MB.
pub const MAX_BODY: usize = 64 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);

/// Os endereços da SEC (trocados nos testes por um servidor falso).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bases {
    /// `https://www.sec.gov` (a lista de tickers).
    pub www: String,
    /// `https://data.sec.gov` (`submissions` e `companyfacts`).
    pub data: String,
}

impl Default for Bases {
    fn default() -> Self {
        Self {
            www: "https://www.sec.gov".to_owned(),
            data: "https://data.sec.gov".to_owned(),
        }
    }
}

impl Bases {
    pub fn tickers(&self) -> String {
        format!("{}/files/company_tickers.json", self.www)
    }

    pub fn submissions(&self, cik: i32) -> String {
        format!("{}/submissions/CIK{cik:010}.json", self.data)
    }

    pub fn company_facts(&self, cik: i32) -> String {
        format!("{}/api/xbrl/companyfacts/CIK{cik:010}.json", self.data)
    }
}

/// O que a SEC respondeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    NotModified,
    NotFound,
    Body {
        body: Vec<u8>,
        validators: Validators,
    },
}

/// O cliente da SEC: o HTTP do app com o `User-Agent` da pessoa responsável.
pub struct SecClient {
    http: reqwest::Client,
    user_agent: Secret,
    pub bases: Bases,
    last: Mutex<Option<Instant>>,
}

impl SecClient {
    pub fn new(http: reqwest::Client, user_agent: Secret, bases: Bases) -> Self {
        Self {
            http,
            user_agent,
            bases,
            last: Mutex::new(None),
        }
    }

    /// Espera a vez (no máximo um pedido a cada [`MIN_INTERVAL`]).
    async fn throttle(&self) {
        let mut last = self.last.lock().await;
        if let Some(at) = *last {
            let next = at + MIN_INTERVAL;
            if next > Instant::now() {
                tokio::time::sleep_until(next).await;
            }
        }
        *last = Some(Instant::now());
    }

    /// Abre `url` para baixar o corpo (os arquivos trimestrais grandes),
    /// condicional quando há `known`, na mesma vez e com o mesmo `User-Agent`.
    pub async fn open(&self, url: &str, known: Option<&Validators>) -> Result<Opened, FetchError> {
        self.throttle().await;
        open_request(
            self.http
                .get(url)
                .header(USER_AGENT, self.user_agent.expose()),
            known,
        )
        .await
    }

    /// GET de `url`, condicional quando há `known`.
    pub async fn get(&self, url: &str, known: Option<&Validators>) -> Result<Fetched, String> {
        self.throttle().await;
        let mut request = self
            .http
            .get(url)
            .timeout(TIMEOUT)
            .header(USER_AGENT, self.user_agent.expose());
        if let Some(known) = known {
            if let Some(etag) = &known.etag {
                request = request.header(IF_NONE_MATCH, etag);
            }
            if let Some(at) = &known.last_modified {
                request = request.header(IF_MODIFIED_SINCE, at);
            }
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("SEC indisponivel: {}", e.without_url()))?;
        match response.status() {
            StatusCode::NOT_MODIFIED => return Ok(Fetched::NotModified),
            StatusCode::NOT_FOUND => return Ok(Fetched::NotFound),
            status if !status.is_success() => return Err(format!("SEC respondeu {status}")),
            _ => {}
        }
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.chars().take(200).collect::<String>())
        };
        let validators = Validators {
            etag: header(ETAG),
            last_modified: header(LAST_MODIFIED),
        };
        if response
            .content_length()
            .is_some_and(|n| n > MAX_BODY as u64)
        {
            return Err("resposta da SEC grande demais".to_owned());
        }
        let mut body = Vec::new();
        let mut response = response;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| format!("SEC cortou a resposta: {}", e.without_url()))?
        {
            if body.len() + chunk.len() > MAX_BODY {
                return Err("resposta da SEC grande demais".to_owned());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Fetched::Body { body, validators })
    }
}
