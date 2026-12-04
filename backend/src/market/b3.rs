//! As fontes públicas da B3 do universo (docs/mercado.md § Fontes).
//!
//! - **A série diária (COTAHIST)**: `bvmf.bmfbovespa.com.br/InstDados/SerHist/
//!   COTAHIST_D<DDMMAAAA>.ZIP`, sem login nem chave. Um zip de ~600 KB com um
//!   `.TXT` de ~4 MB (medido em 30/11/2026, o pregão de 27/11). Sai no começo
//!   da noite do próprio pregão; antes disso, 404.
//! - **A página do emissor** (`sistemaswebb3-listados`), a mesma dos proventos
//!   automáticos e dos fundamentos: na companhia, o código CVM, o total de
//!   ações, o nome de pregão, os proventos em dinheiro de ~12 meses e os
//!   eventos em ações (bonificação, desdobramento, grupamento); no fundo, o
//!   número de cotas, o nome, os proventos e os eventos em ações.

use std::io::{Cursor, Read};
use std::time::Duration;

use async_trait::async_trait;
use time::Date;

use crate::domain::income_auto::{parse_br_decimal, Venue};
use crate::domain::market::session_file;
use crate::fundamentals::b3::parse_issuer;
use crate::income_auto::{encoded, parse_supplement, supplement_query};
use crate::store::market::IssuerFacts;

const SERIES_BASE: &str = "https://bvmf.bmfbovespa.com.br/InstDados/SerHist";
const LISTED_BASE: &str = "https://sistemaswebb3-listados.b3.com.br";
/// O maior zip aceito (o de um pregão tem ~600 KB).
const MAX_ZIP: usize = 16 * 1024 * 1024;
/// O maior texto aceito, aberto (o de um pregão tem ~4 MB).
const MAX_TEXT: u64 = 64 * 1024 * 1024;

/// O arquivo de um pregão.
#[async_trait]
pub trait SessionSource: Send + Sync {
    /// O texto do pregão. `Ok(None)`: a B3 ainda não publicou (ou não houve
    /// pregão).
    async fn session(&self, date: Date) -> Result<Option<Vec<u8>>, String>;
}

/// O que a B3 diz de um emissor do universo.
#[async_trait]
pub trait IssuerSource: Send + Sync {
    async fn issuer(&self, issuer: &str, venue: &'static str) -> Result<IssuerFacts, String>;
}

pub struct B3Series {
    http: reqwest::Client,
    base: String,
}

impl B3Series {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, SERIES_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }
}

/// O `.TXT` de dentro do zip do pregão, com teto do tamanho aberto.
pub fn unzip_session(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if archive.is_empty() {
        return Err("zip vazio".to_owned());
    }
    let entry = archive.by_index(0).map_err(|e| e.to_string())?;
    let mut text = Vec::new();
    entry
        .take(MAX_TEXT)
        .read_to_end(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(text)
}

#[async_trait]
impl SessionSource for B3Series {
    async fn session(&self, date: Date) -> Result<Option<Vec<u8>>, String> {
        let url = format!("{}/{}", self.base, session_file(date));
        let response = self
            .http
            .get(url)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = response
            .error_for_status()
            .map_err(|e| e.without_url().to_string())?;
        if response
            .content_length()
            .is_some_and(|len| len > MAX_ZIP as u64)
        {
            return Err("arquivo grande demais".to_owned());
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if bytes.len() > MAX_ZIP {
            return Err("arquivo grande demais".to_owned());
        }
        unzip_session(&bytes).map(Some)
    }
}

pub struct B3Supplements {
    http: reqwest::Client,
    base: String,
}

impl B3Supplements {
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

fn single(value: &serde_json::Value) -> Option<&serde_json::Value> {
    match value {
        serde_json::Value::Array(items) => items.first(),
        serde_json::Value::Object(_) => Some(value),
        _ => None,
    }
}

fn text<'a>(value: Option<&'a serde_json::Value>, name: &str) -> Option<&'a str> {
    value
        .and_then(|v| v.get(name))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Lê a página do emissor (companhia ou fundo).
pub fn parse_facts(issuer: &str, venue: &'static str, value: &serde_json::Value) -> IssuerFacts {
    let item = single(value);
    let supplement = parse_supplement(issuer, value);
    let (cash, stock) = (supplement.cash, supplement.stock);
    let name = |field: &str| text(item, field).map(|n| n.chars().take(80).collect::<String>());
    if venue == "fund" {
        IssuerFacts {
            venue,
            trading_name: name("fund"),
            total_shares: text(item, "quantity")
                .and_then(parse_br_decimal)
                .filter(|q| q.is_sign_positive() && !q.is_zero()),
            cvm_code: None,
            cash,
            stock,
        }
    } else {
        let info = parse_issuer(value);
        IssuerFacts {
            venue,
            trading_name: name("tradingName"),
            total_shares: info.total_shares,
            cvm_code: info.cvm_code,
            cash,
            stock,
        }
    }
}

#[async_trait]
impl IssuerSource for B3Supplements {
    async fn issuer(&self, issuer: &str, venue: &'static str) -> Result<IssuerFacts, String> {
        let (path, kind) = if venue == "fund" {
            ("fundsProxy/fundsCall/GetListedSupplementFunds", Venue::Fund)
        } else {
            (
                "listedCompaniesProxy/CompanyCall/GetListedSupplementCompany",
                Venue::Company,
            )
        };
        let url = format!(
            "{}/{path}/{}",
            self.base,
            encoded(&supplement_query(issuer, kind))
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
        let value: serde_json::Value = if body.trim().is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_str(&body).map_err(|e| e.to_string())?
        };
        Ok(parse_facts(issuer, venue, &value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn the_company_page_gives_code_shares_name_and_dividends() {
        let page = json!([{
            "tradingName": "FICTICIA   ",
            "code": "FICT",
            "codeCVM": "99901",
            "totalNumberShares": "1.000.000",
            "cashDividends": [{
                "assetIssued": "BRFICTACNOR1", "isinCode": "BRFICTACNOR1", "label": "DIVIDENDO",
                "rate": "0,50000000000", "lastDatePrior": "16/11/2026", "paymentDate": "27/01/2027",
                "approvedOn": "11/11/2026", "relatedTo": "3º Trimestre/2026"
            }]
        }]);
        let facts = parse_facts("FICT", "company", &page);
        assert_eq!(facts.trading_name.as_deref(), Some("FICTICIA"));
        assert_eq!(facts.cvm_code, Some(99901));
        assert_eq!(facts.total_shares, Some(dec!(1000000)));
        assert_eq!(facts.cash.len(), 1);
        assert_eq!(facts.cash[0].rate, dec!(0.5));
        assert!(facts.stock.is_empty());
    }

    #[test]
    fn the_stock_events_are_kept_for_the_yield() {
        let page = json!({
            "fund": "FII FICTICIO",
            "quantity": "20.000",
            "cashDividends": [],
            "stockDividends": [{
                "isinCode": "BRFAKECTF007", "label": "DESDOBRAMENTO", "factor": "900,00000000000",
                "lastDatePrior": "10/06/2026", "approvedOn": "01/06/2026"
            }]
        });
        let facts = parse_facts("FAKE", "fund", &page);
        assert_eq!(facts.stock.len(), 1);
        assert_eq!(facts.stock[0].label, "DESDOBRAMENTO");
        assert_eq!(facts.stock[0].factor, dec!(900));
    }

    #[test]
    fn the_fund_page_gives_shares_and_dividends() {
        let page = json!({
            "fund": "FII FICTICIO ",
            "quantity": "2.000",
            "codeCVM": null,
            "cashDividends": [{
                "isinCode": "BRFAKECTF007", "label": "RENDIMENTO", "rate": "1,10",
                "lastDatePrior": "30/10/2026", "paymentDate": "14/11/2026"
            }]
        });
        let facts = parse_facts("FAKE", "fund", &page);
        assert!(facts.stock.is_empty());
        assert_eq!(facts.trading_name.as_deref(), Some("FII FICTICIO"));
        assert_eq!(facts.total_shares, Some(dec!(2000)));
        assert_eq!(facts.cvm_code, None);
        assert_eq!(facts.cash.len(), 1);
        // Página vazia: nada, sem erro.
        let empty = parse_facts("NADA", "company", &serde_json::Value::Null);
        assert_eq!(empty.cvm_code, None);
        assert!(empty.cash.is_empty());
    }

    #[test]
    fn the_session_zip_is_opened_with_a_ceiling() {
        let mut out = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut out);
            writer
                .start_file(
                    "COTAHIST_D27112026.TXT",
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
            writer.write_all(b"00COTAHIST").unwrap();
            writer.finish().unwrap();
        }
        assert_eq!(unzip_session(out.get_ref()).unwrap(), b"00COTAHIST");
        assert!(unzip_session(b"nao e zip").is_err());
    }
}
