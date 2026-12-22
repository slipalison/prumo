//! O cadastro de uma companhia na B3: `listedCompaniesProxy/CompanyCall/GetDetail`
//! com `{"codeCVM":"<código>","language":"pt-br"}` em base64 (o mesmo host da
//! página de eventos que a rodada do mercado já lê). A B3 troca a vírgula por
//! ponto na atividade e na classificação e às vezes manda o acento quebrado:
//! a limpeza é de `domain::profile`, aqui só se lê o JSON.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::domain::profile::{self, Classification};
use crate::income_auto::{detail_query, encoded};

const LISTED_BASE: &str = "https://sistemaswebb3-listados.b3.com.br";
/// Teto do corpo da resposta (a página tem poucos KB).
const MAX_BODY: usize = 256 * 1024;
/// Em dia lento a B3 leva de 23 a 46 s para responder (medido em 2026-12-22),
/// e cada falha custa uma hora de espera ([`super::RETRY_AFTER`]). Quem espera
/// é a tarefa, não a página.
const TIMEOUT: Duration = Duration::from_secs(90);

/// O cadastro de uma companhia como a B3 descreve, já limpo. Guardado como
/// JSON em `profile_fetches` (fonte `b3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct B3Company {
    pub legal_name: Option<String>,
    pub trading_name: Option<String>,
    pub cnpj: Option<String>,
    pub cvm_code: Option<i32>,
    pub activity: Option<String>,
    pub classification: Option<Classification>,
    /// O segmento de listagem como a B3 escreve (`NOVO MERCADO`).
    pub listing: Option<String>,
    pub registrar_common: Option<String>,
    pub registrar_preferred: Option<String>,
    pub trading_since: Option<Date>,
    pub website: Option<String>,
    /// (ticker, ISIN) dos códigos de ação e unit do emissor.
    pub other_codes: Vec<(String, String)>,
}

fn text(value: &serde_json::Value, name: &str) -> Option<String> {
    value
        .get(name)
        .and_then(serde_json::Value::as_str)
        .map(|s| profile::fix_mojibake(s.trim()))
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
}

/// Lê a resposta do `GetDetail`. `None` quando a B3 não tem a companhia
/// (resposta vazia, ou sem nome nem código).
pub fn parse_detail(value: &serde_json::Value) -> Option<B3Company> {
    let item = match value {
        serde_json::Value::Array(items) => items.first()?,
        serde_json::Value::Object(_) => value,
        _ => return None,
    };
    let legal_name = text(item, "companyName");
    let cvm_code = text(item, "codeCVM").and_then(|c| c.parse::<i32>().ok());
    if legal_name.is_none() && cvm_code.is_none() {
        return None;
    }
    let other_codes = item
        .get("otherCodes")
        .and_then(serde_json::Value::as_array)
        .map(|codes| {
            codes
                .iter()
                .filter_map(|c| {
                    let code = text(c, "code")?.to_ascii_uppercase();
                    let isin = text(c, "isin")?.to_ascii_uppercase();
                    // A espécie no ISIN: ação (ACN) ou certificado de
                    // ações, a unit (CDA, UNT); debênture (DBS) fica fora.
                    let share = matches!(isin.get(6..9), Some("ACN" | "CDA" | "UNT"));
                    (profile::share_ticker(&code) && share).then_some((code, isin))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(B3Company {
        legal_name,
        trading_name: text(item, "tradingName"),
        cnpj: text(item, "cnpj").and_then(|c| profile::cnpj(&c)),
        cvm_code,
        activity: text(item, "activity").and_then(|a| profile::b3_activity(&a)),
        classification: text(item, "industryClassification")
            .and_then(|c| profile::b3_classification(&c)),
        listing: text(item, "market"),
        registrar_common: text(item, "institutionCommon"),
        registrar_preferred: text(item, "institutionPreferred"),
        trading_since: text(item, "dateQuotation").and_then(|d| profile::date(&d)),
        website: text(item, "website").and_then(|w| profile::website(&w)),
        other_codes,
    })
}

/// De onde vem o cadastro da B3 (o falso dos testes implementa).
#[async_trait]
pub trait CompanyDetailSource: Send + Sync {
    /// `Ok(None)`: a B3 respondeu e não tem a companhia.
    async fn detail(&self, cvm_code: i32) -> Result<Option<B3Company>, String>;
}

pub struct B3Details {
    http: reqwest::Client,
    base: String,
}

impl B3Details {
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
impl CompanyDetailSource for B3Details {
    async fn detail(&self, cvm_code: i32) -> Result<Option<B3Company>, String> {
        let url = format!(
            "{}/listedCompaniesProxy/CompanyCall/GetDetail/{}",
            self.base,
            encoded(&detail_query(&cvm_code.to_string()))
        );
        let mut response = self
            .http
            .get(url)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(format!("status {}", response.status().as_u16()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| e.without_url().to_string())?
        {
            if body.len() + chunk.len() > MAX_BODY {
                return Err("resposta grande demais".to_owned());
            }
            body.extend_from_slice(&chunk);
        }
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        let value: serde_json::Value =
            serde_json::from_slice(&body).map_err(|e| format!("json: {e}"))?;
        Ok(parse_detail(&value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use time::macros::date;

    /// Uma companhia fictícia no formato da B3 (com a vírgula trocada por
    /// ponto e um acento quebrado, como a B3 manda às vezes).
    fn fictitious() -> serde_json::Value {
        json!({
            "issuingCompany": "FORT",
            "companyName": "FORTE INDÃšSTRIA S.A.",
            "tradingName": "FORTE IND",
            "cnpj": "12345678000190",
            "industryClassification": "Bens Industriais / Máquinas e Equipamentos / Motores . Compressores e Outros",
            "activity": "Fabricação de motores elétricos. compressores e equipamentos de transmissão.",
            "website": "www.forteindustria.test",
            "hasQuotation": true,
            "status": "A",
            "marketIndicator": "NM",
            "market": "NOVO MERCADO",
            "institutionCommon": "BANCO FICTÍCIO S.A.",
            "institutionPreferred": null,
            "code": "FORT3",
            "codeCVM": "99901",
            "otherCodes": [
                { "code": "FORT3", "isin": "BRFORTACNOR1" },
                { "code": "FORT4", "isin": "BRFORTACNPR1" },
                { "code": "FORT11", "isin": "BRFORTCDAM10" },
                { "code": "FORT13", "isin": "BRFORTDBS001" },
                { "code": "FORTA1", "isin": "BRFORTDBS002" }
            ],
            "hasEmissions": true,
            "hasBDR": false,
            "dateQuotation": "20/04/2006"
        })
    }

    #[test]
    fn the_detail_is_read_and_cleaned() {
        let company = parse_detail(&fictitious()).unwrap();
        assert_eq!(company.legal_name.as_deref(), Some("FORTE INDÚSTRIA S.A."));
        assert_eq!(company.cnpj.as_deref(), Some("12.345.678/0001-90"));
        assert_eq!(company.cvm_code, Some(99901));
        assert_eq!(
            company.activity.as_deref(),
            Some("Fabricação de motores elétricos, compressores e equipamentos de transmissão.")
        );
        assert_eq!(
            company.classification.unwrap().segment.as_deref(),
            Some("Motores, Compressores e Outros")
        );
        assert_eq!(company.listing.as_deref(), Some("NOVO MERCADO"));
        assert_eq!(company.registrar_preferred, None);
        assert_eq!(company.trading_since, Some(date!(2006 - 04 - 20)));
        assert_eq!(
            company.website.as_deref(),
            Some("https://www.forteindustria.test")
        );
        // Só códigos de ação e unit: a debênture (DBS no ISIN, mesmo com
        // código de ação) e o código fora do formato ficam de fora.
        let codes: Vec<&str> = company
            .other_codes
            .iter()
            .map(|(c, _)| c.as_str())
            .collect();
        assert_eq!(codes, vec!["FORT3", "FORT4", "FORT11"]);
    }

    #[test]
    fn an_empty_answer_is_no_company() {
        assert_eq!(parse_detail(&json!([])), None);
        assert_eq!(parse_detail(&json!({})), None);
        assert_eq!(parse_detail(&serde_json::Value::Null), None);
    }
}
