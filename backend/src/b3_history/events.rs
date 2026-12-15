//! Os eventos de cada companhia com o histórico inteiro, na mesma fonte da
//! página do emissor (`sistemaswebb3-listados`, docs/mercado.md § Fontes):
//!
//! - **A página do emissor** (`GetListedSupplementCompany`, a dos proventos
//!   automáticos e do mercado): o nome de pregão e os eventos em ações
//!   (`stockDividends`), que ela lista desde o começo (a da PETR traz a
//!   bonificação de 1994, o grupamento de 2000 e o desdobramento de 2008). Os
//!   proventos em dinheiro dela são só os de ~12 meses.
//! - **O histórico de proventos em dinheiro** (`GetListedCashDividends`,
//!   pelo nome de pregão, paginado): todos os que a B3 tem, por espécie (ON,
//!   PN, PNA, UNT...), com o valor por lote de cotação da época
//!   (`quotedPerShares`: 1000 nos anos 90). Responde também para companhia
//!   que saiu da bolsa (conferido em 14/12/2026 com a SOUZA CRUZ, fora desde
//!   2015). O começo varia por emissor: dezembro de 1995 no Bradesco, 1996 na
//!   Petrobras, agosto de 1998 na Vale.
//!
//! Para FII, Fiagro, fundo de índice e BDR a B3 não tem o histórico: ficam
//! os ~12 meses que o mercado acumula e o Yahoo (`b3_history::read`).

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use rust_decimal::Decimal;
use serde::Deserialize;
use time::Date;

use crate::domain::income_auto::{parse_br_date, parse_br_decimal, StockAnnouncement};
use crate::income_auto::{encoded, listed_json};

const LISTED_BASE: &str = "https://sistemaswebb3-listados.b3.com.br";
/// Linhas por página do histórico de proventos.
pub const CASH_PAGE_SIZE: u32 = 120;
/// O máximo de páginas lidas de um emissor (o Itaú tem ~1.000 linhas, 9
/// páginas).
pub const MAX_CASH_PAGES: u32 = 60;

/// A página do emissor: o nome de pregão e os eventos em ações.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyPage {
    pub trading_name: Option<String>,
    pub stock: Vec<StockAnnouncement>,
    /// Quantos proventos em dinheiro a página lista (os de ~12 meses): a
    /// contraprova do histórico, que a B3 às vezes devolve sem linha nenhuma
    /// para quem paga.
    pub recent_cash: usize,
}

/// Um provento do histórico, por ação da época.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashRecord {
    /// A espécie como a B3 escreve (ON, PN, PNA, UNT...).
    pub type_stock: String,
    pub label: String,
    /// A data com (`lastDatePriorEx`).
    pub record_date: Date,
    /// O valor bruto por ação (o publicado dividido pelo lote de cotação).
    pub rate: Decimal,
    pub approved_on: Option<Date>,
}

/// Uma página do histórico de proventos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashPage {
    pub total_records: u32,
    pub total_pages: u32,
    pub rows: Vec<CashRecord>,
    /// Linhas que a B3 mandou e não deu para ler (sem data, sem valor).
    pub skipped: u32,
}

#[async_trait]
pub trait EventSource: Send + Sync {
    /// A página do emissor; `Ok(None)`: a B3 respondeu e não conhece o
    /// emissor. A página que volta sem corpo é erro (a B3 sem responder).
    async fn company(&self, issuer: &str) -> Result<Option<CompanyPage>, String>;
    /// Uma página (a partir de 1) do histórico de proventos pelo nome de
    /// pregão.
    async fn cash_page(&self, trading_name: &str, page: u32) -> Result<CashPage, String>;
}

pub struct B3Events {
    http: reqwest::Client,
    base: String,
}

impl B3Events {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, LISTED_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    async fn get_json(&self, url: String) -> Result<serde_json::Value, String> {
        let body = self
            .http
            .get(url)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?
            .error_for_status()
            .map_err(|e| e.without_url().to_string())?
            .text()
            .await
            .map_err(|e| e.without_url().to_string())?;
        listed_json(&body)
    }
}

/// As grafias do nome de pregão com que o histórico de proventos é pedido,
/// na ordem: como a página do emissor escreve e, se for diferente, só com
/// letras e dígitos, a forma que o site da B3 pede. A B3 guarda cada
/// companhia numa delas (conferido em 15/12/2026): `KLABIN S/A` só acha os
/// 219 proventos como `KLABINSA`, `SADIA S/A` os 50 como `SADIASA`, e
/// `WEG (ANTIGA)` os 52 só como está.
pub fn history_names(trading_name: &str) -> Vec<String> {
    let compact: String = trading_name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let mut names = vec![trading_name.to_owned()];
    if !compact.is_empty() && compact != trading_name {
        names.push(compact);
    }
    names
}

/// A consulta do histórico de proventos, na ordem de campos da B3 (o nome
/// vai escapado como texto JSON).
pub fn cash_query(trading_name: &str, page: u32) -> String {
    let name = serde_json::Value::String(trading_name.to_owned()).to_string();
    format!(
        r#"{{"language":"pt-br","pageNumber":{page},"pageSize":{CASH_PAGE_SIZE},"tradingName":{name}}}"#
    )
}

#[async_trait]
impl EventSource for B3Events {
    async fn company(&self, issuer: &str) -> Result<Option<CompanyPage>, String> {
        let query = format!(r#"{{"issuingCompany":"{issuer}","language":"pt-br"}}"#);
        let url = format!(
            "{}/listedCompaniesProxy/CompanyCall/GetListedSupplementCompany/{}",
            self.base,
            encoded(&query)
        );
        Ok(parse_company(issuer, &self.get_json(url).await?))
    }

    async fn cash_page(&self, trading_name: &str, page: u32) -> Result<CashPage, String> {
        let url = format!(
            "{}/listedCompaniesProxy/CompanyCall/GetListedCashDividends/{}",
            self.base,
            encoded(&cash_query(trading_name, page))
        );
        parse_cash_page(&self.get_json(url).await?)
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawCompany {
    code: Option<String>,
    trading_name: Option<String>,
    cash_dividends: Option<Vec<serde_json::Value>>,
    stock_dividends: Option<Vec<RawStock>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStock {
    asset_issued: Option<String>,
    isin_code: Option<String>,
    label: Option<String>,
    factor: Option<String>,
    last_date_prior: Option<String>,
    approved_on: Option<String>,
}

fn clean(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase().chars().take(80).collect())
}

fn isin_of(stock: &RawStock) -> Option<String> {
    [stock.isin_code.as_deref(), stock.asset_issued.as_deref()]
        .into_iter()
        .flatten()
        .map(|s| s.trim().to_ascii_uppercase())
        .find(|s| crate::domain::b3_history::is_isin(s))
}

/// Lê a página do emissor. A resposta sem o código (a B3 não conhece o
/// emissor) é `None`. Todo evento em ações entra, com qualquer rótulo e fator (o de
/// fator zero também: a cisão às vezes vem assim, e ela tem de aparecer na
/// cobertura); a linha idêntica, uma vez.
pub fn parse_company(issuer: &str, value: &serde_json::Value) -> Option<CompanyPage> {
    let item = match value {
        serde_json::Value::Array(items) => items.first()?,
        serde_json::Value::Object(_) => value,
        _ => return None,
    };
    let raw: RawCompany = serde_json::from_value(item.clone()).unwrap_or_default();
    if raw.code.as_deref().map(str::trim).is_none_or(str::is_empty) {
        return None;
    }
    let mut stock: BTreeMap<(String, String, Date, String), StockAnnouncement> = BTreeMap::new();
    for line in raw.stock_dividends.unwrap_or_default() {
        let parsed = (|| {
            let isin = isin_of(&line)?;
            let label = clean(line.label.as_deref())?;
            let record_date = parse_br_date(line.last_date_prior.as_deref()?)?;
            let factor = parse_br_decimal(line.factor.as_deref()?)?;
            (factor >= Decimal::ZERO).then(|| StockAnnouncement {
                issuer: issuer.to_owned(),
                isin,
                label,
                record_date,
                factor: factor.normalize(),
                approved_on: line.approved_on.as_deref().and_then(parse_br_date),
            })
        })();
        if let Some(a) = parsed {
            stock
                .entry((
                    a.isin.clone(),
                    a.label.clone(),
                    a.record_date,
                    a.factor.to_string(),
                ))
                .or_insert(a);
        }
    }
    Some(CompanyPage {
        trading_name: raw
            .trading_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect()),
        stock: stock.into_values().collect(),
        recent_cash: raw.cash_dividends.map_or(0, |lines| lines.len()),
    })
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawCashPage {
    page: Option<RawPage>,
    results: Option<Vec<RawCash>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawPage {
    total_records: Option<u32>,
    total_pages: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCash {
    type_stock: Option<String>,
    corporate_action: Option<String>,
    value_cash: Option<String>,
    quoted_per_shares: Option<String>,
    ratio: Option<String>,
    last_date_prior_ex: Option<String>,
    date_approval: Option<String>,
}

fn cash_record(line: &RawCash) -> Option<CashRecord> {
    let type_stock = clean(line.type_stock.as_deref())?
        .split_whitespace()
        .next()?
        .to_owned();
    let label = clean(line.corporate_action.as_deref())?;
    let record_date = parse_br_date(line.last_date_prior_ex.as_deref()?)?;
    let value = parse_br_decimal(line.value_cash.as_deref()?)?;
    let per = [line.quoted_per_shares.as_deref(), line.ratio.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(parse_br_decimal)
        .find(|p| *p > Decimal::ZERO)
        .unwrap_or(Decimal::ONE);
    let rate = value.checked_div(per)?.normalize();
    (rate > Decimal::ZERO).then(|| CashRecord {
        type_stock,
        label,
        record_date,
        rate,
        approved_on: line.date_approval.as_deref().and_then(parse_br_date),
    })
}

/// Lê uma página do histórico de proventos. Sem o bloco `page`, é resposta
/// errada (falha), nunca "nenhum provento".
pub fn parse_cash_page(value: &serde_json::Value) -> Result<CashPage, String> {
    let raw: RawCashPage =
        serde_json::from_value(value.clone()).map_err(|e| format!("pagina de proventos: {e}"))?;
    let page = raw
        .page
        .ok_or_else(|| "pagina de proventos sem total".to_owned())?;
    let results = raw.results.unwrap_or_default();
    let rows: Vec<CashRecord> = results.iter().filter_map(cash_record).collect();
    let skipped = u32::try_from(results.len() - rows.len()).unwrap_or(u32::MAX);
    Ok(CashPage {
        total_records: page.total_records.unwrap_or(0),
        total_pages: page.total_pages.unwrap_or(0),
        rows,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use serde_json::json;
    use time::macros::date;

    #[test]
    fn the_history_is_asked_by_the_name_as_written_then_compacted() {
        assert_eq!(history_names("KLABIN S/A"), ["KLABIN S/A", "KLABINSA"]);
        assert_eq!(history_names("WEG (ANTIGA)"), ["WEG (ANTIGA)", "WEGANTIGA"]);
        assert_eq!(history_names("PETROBRAS"), ["PETROBRAS"]);
        assert_eq!(history_names("--"), ["--"]);
    }

    #[test]
    fn the_company_page_gives_the_name_and_every_stock_event() {
        let page = json!([{
            "code": "FICT", "tradingName": "FICTICIA   ",
            "cashDividends": [],
            "stockDividends": [
                {"isinCode": "BRFICTACNPR1", "label": "GRUPAMENTO", "factor": "0,01000000000",
                 "lastDatePrior": "21/06/2000", "approvedOn": "23/05/2000"},
                {"isinCode": "BRFICTACNPR1", "label": "GRUPAMENTO", "factor": "0,01000000000",
                 "lastDatePrior": "21/06/2000", "approvedOn": "23/05/2000"},
                {"assetIssued": "BRFICTACNOR4", "label": "cisao", "factor": "0,00",
                 "lastDatePrior": "10/03/2010"},
                {"isinCode": "INVALIDO", "label": "DESDOBRAMENTO", "factor": "100", "lastDatePrior": "01/01/2001"},
                {"isinCode": "BRFICTACNPR1", "label": "DESDOBRAMENTO", "factor": "-1", "lastDatePrior": "01/01/2001"}
            ]
        }]);
        let parsed = parse_company("FICT", &page).unwrap();
        assert_eq!(parsed.trading_name.as_deref(), Some("FICTICIA"));
        assert_eq!(parsed.stock.len(), 2);
        assert_eq!(parsed.recent_cash, 0);
        let paying = json!({"code": "FICT", "cashDividends": [{"label": "DIVIDENDO"}, {}]});
        assert_eq!(parse_company("FICT", &paying).unwrap().recent_cash, 2);
        let reverse = &parsed.stock[1];
        assert_eq!(
            (reverse.isin.as_str(), reverse.label.as_str()),
            ("BRFICTACNPR1", "GRUPAMENTO")
        );
        assert_eq!(reverse.factor, dec!(0.01));
        assert_eq!(reverse.record_date, date!(2000 - 06 - 21));
        assert_eq!(parsed.stock[0].label, "CISAO");
        assert_eq!(parsed.stock[0].factor, dec!(0));
        // A B3 que não conhece o emissor: lista vazia ou sem código.
        assert_eq!(parse_company("NADA", &json!([])), None);
        assert_eq!(parse_company("NADA", &serde_json::Value::Null), None);
        assert_eq!(parse_company("NADA", &json!({"code": " "})), None);
        let object = parse_company("FICT", &json!({"code": "FICT", "tradingName": ""})).unwrap();
        assert_eq!(object.trading_name, None);
    }

    #[test]
    fn the_cash_page_divides_by_the_quote_lot() {
        let page = json!({
            "page": {"pageNumber": 1, "pageSize": 120, "totalRecords": 3, "totalPages": 1},
            "results": [
                {"typeStock": "PN", "valueCash": "5,1471", "ratio": "1000", "corporateAction": "DIVIDENDO",
                 "lastDatePriorEx": "21/03/1996", "quotedPerShares": "1000", "dateApproval": "21/03/1996"},
                {"typeStock": "ON ", "valueCash": "0,47156696", "ratio": "1", "corporateAction": "JRS CAP PROPRIO",
                 "lastDatePriorEx": "21/08/2026", "quotedPerShares": "1"},
                {"typeStock": "PN", "valueCash": "0", "corporateAction": "DIVIDENDO", "lastDatePriorEx": "21/08/2026"}
            ]
        });
        let parsed = parse_cash_page(&page).unwrap();
        assert_eq!(
            (parsed.total_records, parsed.total_pages, parsed.skipped),
            (3, 1, 1)
        );
        assert_eq!(parsed.rows[0].rate, dec!(0.0051471));
        assert_eq!(parsed.rows[0].record_date, date!(1996 - 03 - 21));
        assert_eq!(parsed.rows[0].approved_on, Some(date!(1996 - 03 - 21)));
        assert_eq!(parsed.rows[1].type_stock, "ON");
        assert_eq!(parsed.rows[1].label, "JRS CAP PROPRIO");
        assert_eq!(parsed.rows[1].rate, dec!(0.47156696));
        // Sem o bloco da página: falha.
        assert!(parse_cash_page(&json!({"results": []})).is_err());
        assert!(parse_cash_page(&json!("x")).is_err());
        // O nome vai escapado.
        assert_eq!(
            cash_query("A \"B\"", 2),
            r#"{"language":"pt-br","pageNumber":2,"pageSize":120,"tradingName":"A \"B\""}"#
        );
    }
}
