//! A leitura dos três arquivos da SEC que o Prumo usa: a lista de tickers
//! (`company_tickers.json`), o cadastro da empresa (`submissions`) e os fatos
//! XBRL (`companyfacts`). Da `companyfacts` (alguns MB por empresa) só ficam
//! os conceitos que a conta usa: o resto é pulado na leitura, sem montar a
//! árvore inteira na memória.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use time::Date;

use crate::domain::fundamentals::us::{concepts, UsFact, UsFiler};

time::serde::format_description!(iso_day, Date, "[year]-[month]-[day]");

/// Uma linha da lista de tickers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickerEntry {
    pub ticker: String,
    pub cik: i32,
    pub title: String,
}

#[derive(Deserialize)]
struct RawTicker {
    cik_str: i64,
    ticker: String,
    title: String,
}

/// `company_tickers.json`: `{"0": {"cik_str": 320193, "ticker": "AAPL", "title": "..."}, ...}`.
pub fn tickers(body: &[u8]) -> Result<Vec<TickerEntry>, String> {
    let raw: HashMap<String, RawTicker> =
        serde_json::from_slice(body).map_err(|e| format!("lista de tickers: {e}"))?;
    let mut out: Vec<TickerEntry> = raw
        .into_values()
        .filter_map(|r| {
            let cik = i32::try_from(r.cik_str).ok().filter(|c| *c > 0)?;
            let ticker = r.ticker.trim().to_ascii_uppercase();
            let valid = !ticker.is_empty()
                && ticker.len() <= 16
                && ticker
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
            valid.then(|| TickerEntry {
                ticker,
                cik,
                title: r.title.chars().take(300).collect(),
            })
        })
        .collect();
    if out.is_empty() {
        return Err("lista de tickers vazia".to_owned());
    }
    out.sort_by(|a, b| a.ticker.cmp(&b.ticker));
    out.dedup_by(|a, b| a.ticker == b.ticker);
    Ok(out)
}

#[derive(Deserialize)]
struct RawSubmissions {
    #[serde(default)]
    name: String,
    #[serde(default)]
    sic: Option<String>,
    #[serde(rename = "sicDescription", default)]
    sic_description: Option<String>,
    #[serde(rename = "fiscalYearEnd", default)]
    fiscal_year_end: Option<String>,
    #[serde(default)]
    tickers: Vec<String>,
    #[serde(default)]
    filings: Option<RawFilings>,
}

#[derive(Deserialize)]
struct RawFilings {
    recent: RawRecent,
}

#[derive(Deserialize)]
struct RawRecent {
    #[serde(default)]
    form: Vec<String>,
}

fn non_empty(value: Option<String>, max: usize) -> Option<String> {
    value
        .map(|v| v.trim().chars().take(max).collect::<String>())
        .filter(|v| !v.is_empty())
}

/// `submissions/CIK##########.json`: o nome, o SIC, o fim do exercício, os
/// tickers e o formulário anual mais novo (a lista `recent` vem do mais novo
/// para o mais velho).
pub fn submissions(cik: i32, body: &[u8]) -> Result<UsFiler, String> {
    let raw: RawSubmissions =
        serde_json::from_slice(body).map_err(|e| format!("submissions: {e}"))?;
    let annual_form = raw.filings.and_then(|f| {
        f.recent
            .form
            .into_iter()
            .find(|form| ["10-K", "20-F", "40-F"].iter().any(|a| form.starts_with(a)))
    });
    Ok(UsFiler {
        cik,
        name: raw.name.chars().take(300).collect(),
        sic: non_empty(raw.sic, 10),
        sic_description: non_empty(raw.sic_description, 200),
        fiscal_year_end: non_empty(raw.fiscal_year_end, 4),
        tickers: raw
            .tickers
            .into_iter()
            .map(|t| t.trim().to_ascii_uppercase())
            .filter(|t| !t.is_empty() && t.len() <= 16)
            .collect(),
        annual_form: annual_form.map(|f| f.chars().take(20).collect()),
    })
}

#[derive(Deserialize)]
struct RawFact {
    #[serde(default, with = "iso_day::option")]
    start: Option<Date>,
    #[serde(with = "iso_day")]
    end: Date,
    val: serde_json::Number,
    #[serde(default)]
    accn: String,
    #[serde(default)]
    form: String,
    #[serde(with = "iso_day")]
    filed: Date,
}

#[derive(Deserialize)]
struct RawConcept {
    #[serde(default)]
    units: HashMap<String, Vec<RawFact>>,
}

/// Os formulários de onde vêm os balanços (com as emendas e os de transição).
fn kept_form(form: &str) -> bool {
    ["10-K", "10-Q", "20-F", "40-F"]
        .iter()
        .any(|f| form.starts_with(f))
}

struct ConceptsSeed<'a> {
    taxonomy: &'a str,
    out: &'a mut Vec<UsFact>,
}

impl<'de> DeserializeSeed<'de> for ConceptsSeed<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for ConceptsSeed<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("os conceitos de uma taxonomia")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key::<String>()? {
            if !concepts::wanted(self.taxonomy, &name) {
                map.next_value::<IgnoredAny>()?;
                continue;
            }
            let concept: RawConcept = map.next_value()?;
            let full = format!("{}:{name}", self.taxonomy);
            for (unit, facts) in concept.units {
                for fact in facts.into_iter().filter(|f| kept_form(&f.form)) {
                    let Ok(value) = Decimal::from_str(&fact.val.to_string())
                        .or_else(|_| Decimal::from_scientific(&fact.val.to_string()))
                    else {
                        continue;
                    };
                    self.out.push(UsFact {
                        concept: full.clone(),
                        unit: unit.chars().take(40).collect(),
                        start: fact.start,
                        end: fact.end,
                        value: value.normalize(),
                        form: fact.form.chars().take(20).collect(),
                        filed: fact.filed,
                        accession: fact.accn.chars().take(30).collect(),
                    });
                }
            }
        }
        Ok(())
    }
}

struct TaxonomiesSeed<'a> {
    out: &'a mut Vec<UsFact>,
}

impl<'de> DeserializeSeed<'de> for TaxonomiesSeed<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for TaxonomiesSeed<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("as taxonomias dos fatos")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(taxonomy) = map.next_key::<String>()? {
            map.next_value_seed(ConceptsSeed {
                taxonomy: &taxonomy,
                out: self.out,
            })?;
        }
        Ok(())
    }
}

struct RootVisitor;

impl<'de> Visitor<'de> for RootVisitor {
    type Value = Vec<UsFact>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a companyfacts da SEC")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<UsFact>, A::Error> {
        let mut out = Vec::new();
        let mut seen = false;
        while let Some(key) = map.next_key::<String>()? {
            if key == "facts" {
                map.next_value_seed(TaxonomiesSeed { out: &mut out })?;
                seen = true;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        if !seen {
            return Err(serde::de::Error::missing_field("facts"));
        }
        Ok(out)
    }
}

/// `api/xbrl/companyfacts/CIK##########.json`: os fatos dos conceitos que a
/// conta usa, dos formulários 10-K, 10-Q, 20-F e 40-F.
pub fn company_facts(body: &[u8]) -> Result<Vec<UsFact>, String> {
    let mut deserializer = serde_json::Deserializer::from_slice(body);
    deserializer
        .deserialize_map(RootVisitor)
        .map_err(|e| format!("companyfacts: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    #[test]
    fn the_ticker_list_maps_tickers_to_ciks() {
        let body = br#"{"0":{"cik_str":1,"ticker":"XMPL","title":"Exemplo Corp"},
            "1":{"cik_str":2,"ticker":"brk-b","title":"Outra"},
            "2":{"cik_str":0,"ticker":"ZERO","title":"Sem CIK"}}"#;
        let list = tickers(body).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].ticker, "BRK-B");
        assert_eq!(list[1].cik, 1);
        assert!(tickers(b"{}").is_err());
        assert!(tickers(b"<html>").is_err());
    }

    #[test]
    fn submissions_give_the_filer() {
        let body = br#"{"cik":"0000000001","name":"Exemplo Corp","sic":"6798",
            "sicDescription":"Real Estate Investment Trusts","fiscalYearEnd":"1231",
            "tickers":["XMPL","XMPL-PA"],"exchanges":["NYSE","NYSE"],
            "filings":{"recent":{"form":["8-K","10-Q","10-K","10-K"]}}}"#;
        let filer = submissions(1, body).unwrap();
        assert_eq!(filer.name, "Exemplo Corp");
        assert!(filer.reit());
        assert_eq!(filer.annual_form.as_deref(), Some("10-K"));
        assert_eq!(filer.tickers, vec!["XMPL", "XMPL-PA"]);
        let foreign =
            br#"{"name":"Estrangeira","sic":"","filings":{"recent":{"form":["6-K","20-F"]}}}"#;
        let filer = submissions(2, foreign).unwrap();
        assert!(filer.foreign());
        assert_eq!(filer.sic, None);
    }

    #[test]
    fn company_facts_keep_only_the_concepts_and_forms_the_math_uses() {
        let body = br#"{"cik":1,"entityName":"Exemplo Corp","facts":{
            "dei":{"EntityCommonStockSharesOutstanding":{"label":"x","units":{"shares":[
                {"end":"2026-02-10","val":1000,"accn":"0000000001-26-000001","fy":2025,"fp":"FY","form":"10-K","filed":"2026-02-20"}]}},
                "EntityPublicFloat":{"units":{"USD":[{"end":"2025-06-30","val":5,"accn":"a","form":"10-K","filed":"2026-02-20"}]}}},
            "us-gaap":{"NetIncomeLoss":{"label":"Net Income","description":"...","units":{"USD":[
                {"start":"2025-01-01","end":"2025-12-31","val":150.5,"accn":"0000000001-26-000001","fy":2025,"fp":"FY","form":"10-K","filed":"2026-02-20","frame":"CY2025"},
                {"start":"2025-01-01","end":"2025-03-31","val":30,"accn":"x","form":"8-K","filed":"2025-04-20"}]}},
                "EarningsPerShareDiluted":{"units":{"USD/shares":[
                {"start":"2025-01-01","end":"2025-12-31","val":1.5E0,"accn":"y","form":"10-K/A","filed":"2026-03-01"}]}},
                "AccountsPayableCurrent":{"units":{"USD":[{"end":"2025-12-31","val":9,"accn":"z","form":"10-K","filed":"2026-02-20"}]}}},
            "ifrs-full":{"Revenue":{"units":{"EUR":[
                {"start":"2025-01-01","end":"2025-12-31","val":800,"accn":"w","form":"20-F","filed":"2026-04-01"}]}}},
            "xmpl":{"FundsFromOperations":{"units":{"USD":[
                {"start":"2025-01-01","end":"2025-12-31","val":355,"accn":"v","form":"10-K","filed":"2026-02-20"}]}}}
        }}"#;
        let facts = company_facts(body).unwrap();
        let concepts: Vec<&str> = facts.iter().map(|f| f.concept.as_str()).collect();
        assert_eq!(facts.len(), 5, "{concepts:?}");
        let net = facts
            .iter()
            .find(|f| f.concept == "us-gaap:NetIncomeLoss")
            .unwrap();
        assert_eq!(net.value, dec!(150.5));
        assert_eq!(net.start, Some(date!(2025 - 01 - 01)));
        assert_eq!(net.form, "10-K");
        let eps = facts
            .iter()
            .find(|f| f.concept == "us-gaap:EarningsPerShareDiluted")
            .unwrap();
        assert_eq!(eps.value, dec!(1.5));
        assert_eq!(eps.unit, "USD/shares");
        assert!(concepts.contains(&"xmpl:FundsFromOperations"));
        assert!(concepts.contains(&"ifrs-full:Revenue"));
        assert!(!concepts.contains(&"dei:EntityPublicFloat"));
        assert!(company_facts(br#"{"cik":1}"#).is_err());
        assert!(company_facts(b"<html>maintenance</html>").is_err());
    }
}
