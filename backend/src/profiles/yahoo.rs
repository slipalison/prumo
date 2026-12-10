//! O cadastro de reserva de um papel dos EUA: o `assetProfile` do
//! `quoteSummary` do Yahoo (descrição, site, funcionários), só para o que a SEC
//! não tem. O Yahoo pede um cookie e um "crumb": o cookie sai de
//! `fc.yahoo.com` (o corpo é um 404, o cookie vem no cabeçalho), o crumb de
//! `/v1/test/getcrumb` com o cookie, e os dois vão em todo pedido. Tudo no
//! servidor: o navegador nunca fala com o Yahoo. O par é guardado em memória e
//! refeito quando o Yahoo o recusa (401/403) ou passa de [`SESSION_TTL`].

use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::header::{COOKIE, SET_COOKIE};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::domain::profile;

const COOKIE_BASE: &str = "https://fc.yahoo.com";
const QUERY_BASE: &str = "https://query2.finance.yahoo.com";
/// Quanto o par cookie + crumb vale antes de ser refeito.
const SESSION_TTL: Duration = Duration::from_secs(6 * 3600);
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BODY: usize = 512 * 1024;
/// Teto da descrição guardada (o resumo do Yahoo tem poucos KB).
const MAX_DESCRIPTION: usize = 6000;

/// O que o Yahoo diz de um papel, já limpo. Guardado como JSON em
/// `profile_fetches` (fonte `yahoo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YahooProfile {
    pub website: Option<String>,
    pub employees: Option<i64>,
    pub description: Option<String>,
}

/// Lê a resposta do `quoteSummary`. `None` quando o Yahoo não tem o papel (ou
/// não tem nenhum dos três campos).
pub fn parse_summary(value: &serde_json::Value) -> Option<YahooProfile> {
    let profile = value
        .pointer("/quoteSummary/result/0/assetProfile")
        .filter(|p| p.is_object())?;
    let text = |name: &str| {
        profile
            .get(name)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let found = YahooProfile {
        website: text("website").and_then(profile::website),
        employees: profile
            .get("fullTimeEmployees")
            .and_then(serde_json::Value::as_i64)
            .filter(|n| *n > 0),
        description: text("longBusinessSummary")
            .map(|d| d.chars().take(MAX_DESCRIPTION).collect::<String>()),
    };
    (found.website.is_some() || found.employees.is_some() || found.description.is_some())
        .then_some(found)
}

/// De onde vem o cadastro de reserva (o falso dos testes implementa).
#[async_trait]
pub trait AssetProfileSource: Send + Sync {
    /// `Ok(None)`: o Yahoo respondeu e não tem o papel. `symbol` no formato
    /// do Yahoo (`BRK-B`).
    async fn profile(&self, symbol: &str) -> Result<Option<YahooProfile>, String>;
}

#[derive(Clone)]
struct Session {
    cookie: String,
    crumb: String,
    at: Instant,
}

pub struct YahooProfiles {
    /// Sem seguir redirecionamento: o cookie vem na primeira resposta, e nada
    /// sai para um host fora da lista de saída.
    http: reqwest::Client,
    cookie_base: String,
    query_base: String,
    session: Mutex<Option<Session>>,
}

enum Outcome {
    Done(Option<YahooProfile>),
    /// O Yahoo recusou o par: refazer e tentar de novo.
    Refused,
}

impl YahooProfiles {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_bases(http, COOKIE_BASE, QUERY_BASE)
    }

    pub fn with_bases(http: reqwest::Client, cookie_base: &str, query_base: &str) -> Self {
        Self {
            http,
            cookie_base: cookie_base.trim_end_matches('/').to_owned(),
            query_base: query_base.trim_end_matches('/').to_owned(),
            session: Mutex::new(None),
        }
    }

    async fn new_session(&self) -> Result<Session, String> {
        let response = self
            .http
            .get(format!("{}/", self.cookie_base))
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("yahoo cookie: {}", e.without_url()))?;
        let cookie = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .filter_map(|v| v.split(';').next())
            .map(str::trim)
            .filter(|pair| pair.contains('=') && pair.len() < 4096)
            .collect::<Vec<_>>()
            .join("; ");
        if cookie.is_empty() {
            return Err("yahoo cookie: sem cookie".to_owned());
        }
        let response = self
            .http
            .get(format!("{}/v1/test/getcrumb", self.query_base))
            .header(COOKIE, &cookie)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("yahoo crumb: {}", e.without_url()))?;
        if !response.status().is_success() {
            return Err(format!(
                "yahoo crumb: status {}",
                response.status().as_u16()
            ));
        }
        let crumb = response
            .text()
            .await
            .map_err(|e| format!("yahoo crumb: {}", e.without_url()))?
            .trim()
            .to_owned();
        let valid = !crumb.is_empty()
            && crumb.len() <= 64
            && !crumb.contains(char::is_whitespace)
            && !crumb.contains('<');
        if !valid {
            return Err("yahoo crumb: resposta invalida".to_owned());
        }
        Ok(Session {
            cookie,
            crumb,
            at: Instant::now(),
        })
    }

    async fn session(&self, renew: bool) -> Result<Session, String> {
        let mut guard = self.session.lock().await;
        if let Some(current) = guard.as_ref() {
            if !renew && current.at.elapsed() < SESSION_TTL {
                return Ok(current.clone());
            }
        }
        let fresh = self.new_session().await?;
        *guard = Some(fresh.clone());
        Ok(fresh)
    }

    async fn ask(&self, session: &Session, symbol: &str) -> Result<Outcome, String> {
        let mut response = self
            .http
            .get(format!(
                "{}/v10/finance/quoteSummary/{symbol}",
                self.query_base
            ))
            .query(&[
                ("modules", "assetProfile"),
                ("crumb", session.crumb.as_str()),
            ])
            .header(COOKIE, &session.cookie)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("yahoo: {}", e.without_url()))?;
        match response.status().as_u16() {
            401 | 403 => return Ok(Outcome::Refused),
            404 => return Ok(Outcome::Done(None)),
            200 => {}
            other => return Err(format!("yahoo: status {other}")),
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| format!("yahoo: {}", e.without_url()))?
        {
            if body.len() + chunk.len() > MAX_BODY {
                return Err("yahoo: resposta grande demais".to_owned());
            }
            body.extend_from_slice(&chunk);
        }
        let value: serde_json::Value =
            serde_json::from_slice(&body).map_err(|e| format!("yahoo json: {e}"))?;
        Ok(Outcome::Done(parse_summary(&value)))
    }
}

#[async_trait]
impl AssetProfileSource for YahooProfiles {
    async fn profile(&self, symbol: &str) -> Result<Option<YahooProfile>, String> {
        let valid = (1..=16).contains(&symbol.len())
            && symbol
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        if !valid {
            return Ok(None);
        }
        let session = self.session(false).await?;
        match self.ask(&session, symbol).await? {
            Outcome::Done(found) => Ok(found),
            Outcome::Refused => {
                let session = self.session(true).await?;
                match self.ask(&session, symbol).await? {
                    Outcome::Done(found) => Ok(found),
                    Outcome::Refused => Err("yahoo: cookie recusado".to_owned()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_summary_gives_site_employees_and_description() {
        let body = json!({ "quoteSummary": { "result": [{ "assetProfile": {
            "website": "https://www.exemplo.test",
            "fullTimeEmployees": 1200,
            "longBusinessSummary": "  Exemplo Corp makes fictitious things.  "
        } }], "error": null } });
        assert_eq!(
            parse_summary(&body),
            Some(YahooProfile {
                website: Some("https://www.exemplo.test".into()),
                employees: Some(1200),
                description: Some("Exemplo Corp makes fictitious things.".into()),
            })
        );
        let empty = json!({ "quoteSummary": { "result": [{ "assetProfile": {} }] } });
        assert_eq!(parse_summary(&empty), None);
        let unknown =
            json!({ "quoteSummary": { "result": null, "error": { "code": "Not Found" } } });
        assert_eq!(parse_summary(&unknown), None);
    }
}
