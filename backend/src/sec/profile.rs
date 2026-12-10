//! A parte cadastral da `submissions` da SEC (a mesma resposta que a leitura
//! dos fundamentos já baixa): nome, SIC, bolsas, estado de incorporação,
//! cidade da sede, fim do exercício, categoria de registrante, nomes
//! anteriores, site, descrição e o último relatório anual. Guardada como JSON
//! em `profile_fetches` (fonte `sec`, chave o CIK) para a página do ativo.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::Date;

use crate::domain::profile;

/// A chave do cadastro da SEC em `profile_fetches`.
pub fn key(cik: i32) -> String {
    cik.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormerName {
    pub name: String,
    pub until: Option<Date>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnualFiling {
    pub form: String,
    pub filed: Date,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecProfile {
    /// Com os zeros à esquerda, como a SEC escreve (`0000999901`).
    pub cik: String,
    pub legal_name: Option<String>,
    pub sic: Option<String>,
    pub sic_description: Option<String>,
    pub exchanges: Vec<String>,
    /// O código como a SEC escreve (`CA`, `DE`); sem ele, a descrição.
    pub state_of_incorporation: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub fiscal_year_end: Option<String>,
    pub filer_category: Option<String>,
    pub former_names: Vec<FormerName>,
    pub website: Option<String>,
    pub description: Option<String>,
    pub latest_annual: Option<AnnualFiling>,
}

fn text(value: &Value, pointer: &str, max: usize) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(max).collect())
}

/// O relatório anual mais novo de `filings.recent` (10-K, 20-F ou 40-F, com a
/// emenda contando como o próprio formulário).
fn latest_annual(value: &Value) -> Option<AnnualFiling> {
    let forms = value.pointer("/filings/recent/form")?.as_array()?;
    let dates = value.pointer("/filings/recent/filingDate")?.as_array()?;
    forms
        .iter()
        .zip(dates)
        .filter_map(|(form, filed)| {
            let form = form.as_str()?.trim();
            let annual = ["10-K", "20-F", "40-F"].iter().any(|a| form.starts_with(a));
            let filed = profile::date(filed.as_str()?)?;
            annual.then(|| AnnualFiling {
                form: form.chars().take(20).collect(),
                filed,
            })
        })
        .max_by_key(|f| f.filed)
}

/// Lê a parte cadastral da `submissions`.
pub fn parse_profile(cik: i32, body: &[u8]) -> Result<SecProfile, String> {
    let value: Value = serde_json::from_slice(body).map_err(|e| format!("submissions: {e}"))?;
    let exchanges = value
        .get("exchanges")
        .and_then(Value::as_array)
        .map(|list| {
            let mut seen: Vec<String> = Vec::new();
            for e in list.iter().filter_map(Value::as_str).map(str::trim) {
                if !e.is_empty() && e.len() <= 30 && !seen.iter().any(|s| s == e) {
                    seen.push(e.to_owned());
                }
            }
            seen
        })
        .unwrap_or_default();
    let former_names = value
        .get("formerNames")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|f| {
                    Some(FormerName {
                        name: text(f, "/name", 300)?,
                        until: f.get("to").and_then(Value::as_str).and_then(profile::date),
                    })
                })
                .take(20)
                .collect()
        })
        .unwrap_or_default();
    Ok(SecProfile {
        cik: format!("{cik:010}"),
        legal_name: text(&value, "/name", 300),
        sic: text(&value, "/sic", 10),
        sic_description: text(&value, "/sicDescription", 200),
        exchanges,
        state_of_incorporation: text(&value, "/stateOfIncorporation", 10)
            .or_else(|| text(&value, "/stateOfIncorporationDescription", 60)),
        city: text(&value, "/addresses/business/city", 80),
        state: text(&value, "/addresses/business/stateOrCountry", 10),
        fiscal_year_end: text(&value, "/fiscalYearEnd", 4),
        filer_category: text(&value, "/category", 80),
        former_names,
        website: text(&value, "/website", 300)
            .and_then(|w| profile::website(&w))
            .or_else(|| text(&value, "/investorWebsite", 300).and_then(|w| profile::website(&w))),
        description: text(&value, "/description", 6000),
        latest_annual: latest_annual(&value),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use time::macros::date;

    #[test]
    fn the_submissions_give_the_registry_of_the_company() {
        let body = json!({
            "cik": "999901", "entityType": "operating", "sic": "3571",
            "sicDescription": "Electronic Computers", "name": "Exemplo Corp",
            "tickers": ["XMPL"], "exchanges": ["Nasdaq", "Nasdaq"], "ein": "000000000",
            "description": "", "website": "", "investorWebsite": "",
            "category": "Large accelerated filer", "fiscalYearEnd": "0928",
            "stateOfIncorporation": "CA", "stateOfIncorporationDescription": "CA",
            "addresses": { "business": { "city": "EXEMPLO CITY", "stateOrCountry": "CA" } },
            "formerNames": [{ "name": "Exemplo Computer, Inc.", "from": "1994-01-26T00:00:00.000Z",
                              "to": "2007-01-04T00:00:00.000Z" }],
            "filings": { "recent": {
                "form": ["8-K", "10-K", "10-Q", "10-K/A"],
                "filingDate": ["2026-11-20", "2025-11-01", "2026-08-01", "2024-12-01"]
            } }
        });
        let found = parse_profile(999_901, body.to_string().as_bytes()).unwrap();
        assert_eq!(found.cik, "0000999901");
        assert_eq!(found.legal_name.as_deref(), Some("Exemplo Corp"));
        assert_eq!(found.exchanges, vec!["Nasdaq".to_owned()]);
        assert_eq!(found.state_of_incorporation.as_deref(), Some("CA"));
        assert_eq!(found.city.as_deref(), Some("EXEMPLO CITY"));
        assert_eq!(
            found.filer_category.as_deref(),
            Some("Large accelerated filer")
        );
        assert_eq!(
            found.former_names,
            vec![FormerName {
                name: "Exemplo Computer, Inc.".into(),
                until: Some(date!(2007 - 01 - 04)),
            }]
        );
        // Vazio na SEC é "não tem": o Yahoo preenche.
        assert_eq!((found.website, found.description), (None, None));
        assert_eq!(
            found.latest_annual,
            Some(AnnualFiling {
                form: "10-K".into(),
                filed: date!(2025 - 11 - 01),
            })
        );
        assert!(parse_profile(1, b"nao e json").is_err());
    }
}
