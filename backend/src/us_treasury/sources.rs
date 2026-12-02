//! As fontes oficiais e abertas do Treasury americano, atrás de um trait (os
//! testes trocam a rede por um falso, e a troca de fonte não toca o resto).
//!
//! - **Dados do título** — Fiscal Data do Tesouro americano, "Treasury
//!   Securities Auctions Data" (`/v1/accounting/od/auctions_query`): tipo,
//!   cupom, datas, se é TIPS e o CPI de referência da dated date, um registro
//!   por leilão (a emissão e as reaberturas).
//! - **CPI de referência dos TIPS** — Fiscal Data, "TIPS and CPI Data"
//!   (`/v1/accounting/od/tips_cpi_data_detail`): o CPI de referência de cada dia.
//! - **Curvas par diárias** — `home.treasury.gov`, o arquivo anual da "Daily
//!   Treasury Par Yield Curve Rates" e da "Par Real Yield Curve Rates" (CSV,
//!   com ETag e Last-Modified: a conferência repetida custa um 304).
//! - **CPI-U mensal** — a API pública do BLS (`api.bls.gov`, v1, sem chave),
//!   série `CUUR0000SA0` (all items, U.S. city average, não dessazonalizado):
//!   de onde o Prumo calcula o CPI de referência do dia que o Fiscal Data
//!   ainda não publicou (`domain::us_treasury::ref_cpi`).
//!
//! Sem chave, sem cadastro, com o cliente HTTP do app (identificação genérica).
//! URLs, frequência e limites em `docs/treasuries.md`.

use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use reqwest::StatusCode;
use rust_decimal::Decimal;
use serde::Deserialize;
use time::{Date, Month};

use crate::domain::us_treasury::{tenor_years, Curve, CurveKind, Security, SecurityKind};

/// O servidor do Fiscal Data.
pub const FISCAL_DATA_BASE: &str = "https://api.fiscaldata.treasury.gov";
/// O servidor do site do Tesouro americano (as curvas).
pub const HOME_BASE: &str = "https://home.treasury.gov";
/// O servidor da API pública do BLS (o CPI-U).
pub const BLS_BASE: &str = "https://api.bls.gov";

const AUCTIONS_PATH: &str = "/services/api/fiscal_service/v1/accounting/od/auctions_query";
const CPI_PATH: &str = "/services/api/fiscal_service/v1/accounting/od/tips_cpi_data_detail";
/// CPI-U, all items, U.S. city average, não dessazonalizado (NSA): a série
/// que o Tesouro usa nos TIPS. A v1 da API, sem chave, devolve os últimos três
/// anos.
const CPI_U_PATH: &str = "/publicAPI/v1/timeseries/data/CUUR0000SA0";
const CURVE_ARCHIVES: &str =
    "/resource-center/data-chart-center/interest-rates/daily-treasury-rate-archives";

/// Os campos do leilão que o Prumo lê (o resto do registro fica no servidor).
const AUCTION_FIELDS: &str = "cusip,security_type,security_term,original_security_term,auction_date,issue_date,original_issue_date,dated_date,original_dated_date,maturity_date,int_rate,first_int_payment_date,inflation_index_security,floating_rate,ref_cpi_on_dated_date";

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SourceError {
    #[error("fonte do tesouro americano indisponivel: {0}")]
    Unavailable(String),
    #[error("resposta do tesouro americano fora do formato esperado: {0}")]
    Malformed(String),
    /// Existe, mas o Prumo não cobre (FRN, o título de taxa flutuante).
    #[error("titulo nao coberto: {0}")]
    Unsupported(String),
}

/// Os validadores do download condicional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Validators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// O resultado de um download condicional.
#[derive(Debug, Clone, PartialEq)]
pub enum Download<T> {
    /// 304: o guardado continua valendo.
    NotModified,
    Fresh {
        body: T,
        validators: Validators,
    },
}

#[async_trait]
pub trait UsTreasurySource: Send + Sync {
    /// O título do CUSIP; `None` se o Tesouro não o conhece.
    async fn security(&self, cusip: &str) -> Result<Option<Security>, SourceError>;

    /// O CPI de referência de cada dia de `[from, to]` (o de um TIPS: é o
    /// mesmo para todos no dia).
    async fn ref_cpi(
        &self,
        cusip: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<(Date, Decimal)>, SourceError>;

    /// As curvas diárias de um ano (o arquivo anual), com download condicional.
    async fn curve_year(
        &self,
        kind: CurveKind,
        year: i32,
        cached: &Validators,
    ) -> Result<Download<Vec<Curve>>, SourceError>;

    /// O CPI-U mensal (NSA) que o BLS publicou: o primeiro dia do mês e o
    /// índice, em ordem.
    async fn cpi_u(&self) -> Result<Vec<(Date, Decimal)>, SourceError>;
}

/// Fontes desligadas (`QUOTES_ENABLED=false`): nada sai do app.
pub struct DisabledUsTreasury;

#[async_trait]
impl UsTreasurySource for DisabledUsTreasury {
    async fn security(&self, _cusip: &str) -> Result<Option<Security>, SourceError> {
        Err(SourceError::Unavailable(
            "fontes externas desligadas".into(),
        ))
    }

    async fn ref_cpi(
        &self,
        _cusip: &str,
        _from: Date,
        _to: Date,
    ) -> Result<Vec<(Date, Decimal)>, SourceError> {
        Err(SourceError::Unavailable(
            "fontes externas desligadas".into(),
        ))
    }

    async fn curve_year(
        &self,
        _kind: CurveKind,
        _year: i32,
        _cached: &Validators,
    ) -> Result<Download<Vec<Curve>>, SourceError> {
        Err(SourceError::Unavailable(
            "fontes externas desligadas".into(),
        ))
    }

    async fn cpi_u(&self) -> Result<Vec<(Date, Decimal)>, SourceError> {
        Err(SourceError::Unavailable(
            "fontes externas desligadas".into(),
        ))
    }
}

/// As fontes de verdade.
pub struct TreasuryOpenData {
    http: reqwest::Client,
    fiscal_base: String,
    home_base: String,
    bls_base: String,
}

impl TreasuryOpenData {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_bases(http, FISCAL_DATA_BASE, HOME_BASE)
    }

    pub fn with_bases(http: reqwest::Client, fiscal_base: &str, home_base: &str) -> Self {
        Self {
            http,
            fiscal_base: fiscal_base.trim_end_matches('/').to_owned(),
            home_base: home_base.trim_end_matches('/').to_owned(),
            bls_base: BLS_BASE.to_owned(),
        }
    }

    /// Troca o servidor do BLS (os testes apontam para um servidor de mentira).
    pub fn with_bls_base(mut self, bls_base: &str) -> Self {
        self.bls_base = bls_base.trim_end_matches('/').to_owned();
        self
    }

    async fn fiscal(&self, path: &str, query: &[(&str, String)]) -> Result<String, SourceError> {
        self.http
            .get(format!("{}{path}", self.fiscal_base))
            .query(query)
            .timeout(TIMEOUT)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| SourceError::Unavailable(e.to_string()))?
            .text()
            .await
            .map_err(|e| SourceError::Unavailable(e.to_string()))
    }
}

/// O nome do arquivo anual da curva.
pub fn curve_file(kind: CurveKind, year: i32) -> String {
    let base = match kind {
        CurveKind::Nominal => "par-yield-curve-rates",
        CurveKind::Real => "par-real-yield-curve-rates",
    };
    format!("{base}-{year}.csv")
}

#[async_trait]
impl UsTreasurySource for TreasuryOpenData {
    async fn security(&self, cusip: &str) -> Result<Option<Security>, SourceError> {
        let body = self
            .fiscal(
                AUCTIONS_PATH,
                &[
                    ("filter", format!("cusip:eq:{cusip}")),
                    ("fields", AUCTION_FIELDS.to_owned()),
                    ("sort", "auction_date".to_owned()),
                    ("page[size]", "100".to_owned()),
                ],
            )
            .await?;
        parse_auctions(&body, cusip)
    }

    async fn ref_cpi(
        &self,
        cusip: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<(Date, Decimal)>, SourceError> {
        let body = self
            .fiscal(
                CPI_PATH,
                &[
                    (
                        "filter",
                        format!("cusip:eq:{cusip},index_date:gte:{from},index_date:lte:{to}"),
                    ),
                    ("fields", "index_date,ref_cpi".to_owned()),
                    ("sort", "index_date".to_owned()),
                    ("page[size]", "10000".to_owned()),
                ],
            )
            .await?;
        parse_ref_cpi(&body)
    }

    async fn curve_year(
        &self,
        kind: CurveKind,
        year: i32,
        cached: &Validators,
    ) -> Result<Download<Vec<Curve>>, SourceError> {
        let mut request = self
            .http
            .get(format!(
                "{}{CURVE_ARCHIVES}/{}",
                self.home_base,
                curve_file(kind, year)
            ))
            .timeout(TIMEOUT);
        if let Some(etag) = &cached.etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        if let Some(modified) = &cached.last_modified {
            request = request.header(IF_MODIFIED_SINCE, modified);
        }
        let response = request
            .send()
            .await
            .map_err(|e| SourceError::Unavailable(e.to_string()))?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(Download::NotModified);
        }
        let response = response
            .error_for_status()
            .map_err(|e| SourceError::Unavailable(e.to_string()))?;
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let validators = Validators {
            etag: header(ETAG),
            last_modified: header(LAST_MODIFIED),
        };
        let text = response
            .text()
            .await
            .map_err(|e| SourceError::Unavailable(e.to_string()))?;
        Ok(Download::Fresh {
            body: parse_curve_csv(kind, &text)?,
            validators,
        })
    }

    async fn cpi_u(&self) -> Result<Vec<(Date, Decimal)>, SourceError> {
        let body = self
            .http
            .get(format!("{}{CPI_U_PATH}", self.bls_base))
            .timeout(TIMEOUT)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| SourceError::Unavailable(e.to_string()))?
            .text()
            .await
            .map_err(|e| SourceError::Unavailable(e.to_string()))?;
        parse_bls_cpi_u(&body)
    }
}

// ----------------------------------------------------------------- leitura --

#[derive(Deserialize)]
struct Page<T> {
    data: Vec<T>,
}

/// Um leilão como o Fiscal Data devolve: tudo texto, e o nulo é `"null"`.
#[derive(Deserialize, Default)]
#[serde(default)]
struct AuctionRow {
    cusip: String,
    security_type: String,
    security_term: String,
    original_security_term: String,
    auction_date: String,
    issue_date: String,
    original_issue_date: String,
    dated_date: String,
    original_dated_date: String,
    maturity_date: String,
    int_rate: String,
    first_int_payment_date: String,
    inflation_index_security: String,
    floating_rate: String,
    ref_cpi_on_dated_date: String,
}

/// O texto do Fiscal Data como valor: vazio e `"null"` são ausentes.
fn present(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty() && !text.eq_ignore_ascii_case("null")).then_some(text)
}

/// `2026-07-15` → data.
pub fn iso_date(text: &str) -> Option<Date> {
    let mut parts = present(text)?.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    Date::from_calendar_date(
        year.parse().ok()?,
        Month::try_from(month.parse::<u8>().ok()?).ok()?,
        day.parse().ok()?,
    )
    .ok()
}

fn decimal(text: &str) -> Option<Decimal> {
    present(text)?.parse().ok()
}

/// Os leilões de um CUSIP viram o título: a emissão original dá a dated date e
/// a emissão (as reaberturas repetem o resto). FRN é recusado; TIPS sem o CPI
/// da dated date, ou Note sem cupom, é resposta fora do formato.
pub fn parse_auctions(json: &str, cusip: &str) -> Result<Option<Security>, SourceError> {
    let page: Page<AuctionRow> =
        serde_json::from_str(json).map_err(|e| SourceError::Malformed(e.to_string()))?;
    let mut rows: Vec<AuctionRow> = page
        .data
        .into_iter()
        .filter(|r| r.cusip.trim() == cusip)
        .collect();
    if rows.is_empty() {
        return Ok(None);
    }
    rows.sort_by(|a, b| a.auction_date.cmp(&b.auction_date));
    let any = |field: fn(&AuctionRow) -> &str| rows.iter().find_map(|r| present(field(r)));
    if any(|r| &r.floating_rate).is_some_and(|f| f.eq_ignore_ascii_case("yes")) {
        return Err(SourceError::Unsupported(
            "FRN (taxa flutuante) nao e coberto".into(),
        ));
    }
    let tips = any(|r| &r.inflation_index_security).is_some_and(|f| f.eq_ignore_ascii_case("yes"));
    let kind = if tips {
        SecurityKind::Tips
    } else {
        match any(|r| &r.security_type)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("bill") => SecurityKind::Bill,
            Some("note") => SecurityKind::Note,
            Some("bond") => SecurityKind::Bond,
            other => {
                return Err(SourceError::Unsupported(format!(
                    "tipo {} nao e coberto",
                    other.unwrap_or("desconhecido")
                )))
            }
        }
    };
    let first = &rows[0];
    let issue_date = iso_date(&first.original_issue_date)
        .or_else(|| rows.iter().filter_map(|r| iso_date(&r.issue_date)).min())
        .ok_or_else(|| SourceError::Malformed("leilao sem data de emissao".into()))?;
    let dated_date = iso_date(&first.original_dated_date)
        .or_else(|| rows.iter().find_map(|r| iso_date(&r.original_dated_date)))
        .or_else(|| iso_date(&first.dated_date))
        .unwrap_or(issue_date)
        .min(issue_date);
    let maturity = any(|r| &r.maturity_date)
        .and_then(iso_date)
        .ok_or_else(|| SourceError::Malformed("leilao sem vencimento".into()))?;
    let coupon_rate = match kind {
        SecurityKind::Bill => Decimal::ZERO,
        _ => any(|r| &r.int_rate)
            .and_then(decimal)
            .filter(|r| *r > Decimal::ZERO)
            .ok_or_else(|| SourceError::Malformed("titulo com cupom sem taxa".into()))?
            .normalize(),
    };
    let ref_cpi_base = match kind {
        SecurityKind::Tips => Some(
            any(|r| &r.ref_cpi_on_dated_date)
                .and_then(decimal)
                .filter(|c| *c > Decimal::ZERO)
                .ok_or_else(|| SourceError::Malformed("TIPS sem CPI de referencia".into()))?
                .normalize(),
        ),
        _ => None,
    };
    if maturity <= dated_date {
        return Err(SourceError::Malformed("vencimento antes da emissao".into()));
    }
    let term = present(&first.original_security_term)
        .or_else(|| present(&first.security_term))
        .unwrap_or("")
        .to_owned();
    Ok(Some(Security {
        cusip: cusip.to_owned(),
        kind,
        coupon_rate,
        issue_date,
        dated_date,
        first_coupon: any(|r| &r.first_int_payment_date).and_then(iso_date),
        maturity,
        ref_cpi_base,
        term,
    }))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CpiRow {
    index_date: String,
    ref_cpi: String,
}

/// O CPI de referência de cada dia. Linha ilegível fica de fora.
pub fn parse_ref_cpi(json: &str) -> Result<Vec<(Date, Decimal)>, SourceError> {
    let page: Page<CpiRow> =
        serde_json::from_str(json).map_err(|e| SourceError::Malformed(e.to_string()))?;
    let mut values: Vec<(Date, Decimal)> = page
        .data
        .iter()
        .filter_map(|r| {
            let cpi = decimal(&r.ref_cpi).filter(|c| *c > Decimal::ZERO)?;
            Some((iso_date(&r.index_date)?, cpi.normalize()))
        })
        .collect();
    values.sort_by_key(|(d, _)| *d);
    values.dedup_by_key(|(d, _)| *d);
    Ok(values)
}

#[derive(Deserialize)]
struct BlsAnswer {
    #[serde(default)]
    status: String,
    #[serde(default)]
    message: Vec<String>,
    #[serde(default, rename = "Results")]
    results: Option<BlsResults>,
}

#[derive(Deserialize)]
struct BlsResults {
    #[serde(default)]
    series: Vec<BlsSeries>,
}

#[derive(Deserialize)]
struct BlsSeries {
    #[serde(default)]
    data: Vec<BlsPoint>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct BlsPoint {
    year: String,
    period: String,
    value: String,
}

/// A resposta do BLS (`Results.series[0].data[]`, com `year`, `period`
/// `"M01"`…`"M12"` e `value`) vira o CPI-U de cada mês, no primeiro dia dele.
/// A média anual (`"M13"`) e o mês sem dado (`"-"`, como outubro de 2025, que
/// não saiu na paralisação do governo americano) ficam de fora. Pedido
/// recusado (o limite diário da v1, por exemplo) é a fonte indisponível, com a
/// mensagem.
pub fn parse_bls_cpi_u(json: &str) -> Result<Vec<(Date, Decimal)>, SourceError> {
    let answer: BlsAnswer =
        serde_json::from_str(json).map_err(|e| SourceError::Malformed(e.to_string()))?;
    if answer.status != "REQUEST_SUCCEEDED" {
        return Err(SourceError::Unavailable(format!(
            "BLS respondeu {}: {}",
            answer.status,
            answer.message.join(" ")
        )));
    }
    let series = answer
        .results
        .and_then(|r| r.series.into_iter().next())
        .ok_or_else(|| SourceError::Malformed("BLS sem a serie".into()))?;
    let mut values: Vec<(Date, Decimal)> = series
        .data
        .iter()
        .filter_map(|point| {
            let month: u8 = point.period.trim().strip_prefix('M')?.parse().ok()?;
            let month = Month::try_from(month).ok()?;
            let year: i32 = point.year.trim().parse().ok()?;
            let value = decimal(&point.value).filter(|v| *v > Decimal::ZERO)?;
            Some((
                Date::from_calendar_date(year, month, 1).ok()?,
                value.normalize(),
            ))
        })
        .collect();
    values.sort_by_key(|(m, _)| *m);
    values.dedup_by_key(|(m, _)| *m);
    Ok(values)
}

/// `12/01/2026` → data.
fn us_date(text: &str) -> Option<Date> {
    let mut parts = text.trim().trim_matches('"').split('/');
    let (month, day, year) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    Date::from_calendar_date(
        year.parse().ok()?,
        Month::try_from(month.parse::<u8>().ok()?).ok()?,
        day.parse().ok()?,
    )
    .ok()
}

/// O CSV anual da curva: a primeira coluna é a data (`MM/DD/AAAA`), as outras
/// são prazos (`"1 Mo"`, `"10 Yr"`), achados pelo nome. Célula vazia ou `N/A`
/// fica de fora (o vértice de 1,5 mês só existe desde 2025). Arquivo sem a
/// coluna da data ou sem prazo é erro (uma página de erro não apaga nada);
/// arquivo sem linha (o começo de janeiro) é a lista vazia.
pub fn parse_curve_csv(kind: CurveKind, csv: &str) -> Result<Vec<Curve>, SourceError> {
    let mut lines = csv
        .lines()
        .map(|l| l.trim_start_matches('\u{feff}').trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty());
    let header: Vec<&str> = lines
        .next()
        .ok_or_else(|| SourceError::Malformed("arquivo vazio".into()))?
        .split(',')
        .collect();
    let date_column = header
        .iter()
        .position(|h| h.trim().trim_matches('"').eq_ignore_ascii_case("date"))
        .ok_or_else(|| SourceError::Malformed("coluna Date ausente".into()))?;
    let tenors: Vec<(usize, f64)> = header
        .iter()
        .enumerate()
        .filter_map(|(i, h)| tenor_years(h).map(|t| (i, t)))
        .collect();
    if tenors.is_empty() {
        return Err(SourceError::Malformed("nenhum prazo no cabecalho".into()));
    }
    let mut curves: Vec<Curve> = lines
        .filter_map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            let date = us_date(cells.get(date_column)?)?;
            let mut points: Vec<(f64, f64)> = tenors
                .iter()
                .filter_map(|(i, tenor)| {
                    let rate: f64 = cells.get(*i)?.trim().trim_matches('"').parse().ok()?;
                    rate.is_finite().then_some((*tenor, rate))
                })
                .collect();
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            (!points.is_empty()).then_some(Curve { kind, date, points })
        })
        .collect();
    curves.sort_by_key(|c| c.date);
    curves.dedup_by_key(|c| c.date);
    Ok(curves)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    /// Recorte escrito à mão no formato do `auctions_query` (o leilão
    /// original e uma reabertura de um TIPS fictício).
    const TIPS_AUCTIONS: &str = r#"{"data":[
      {"cusip":"91282CZZ7","security_type":"Note","security_term":"9-Year 10-Month","original_security_term":"10-Year","auction_date":"2026-09-17","issue_date":"2026-09-30","original_issue_date":"2026-07-31","dated_date":"2026-07-15","original_dated_date":"2026-07-15","maturity_date":"2036-07-15","int_rate":"2.375000","first_int_payment_date":"2027-01-15","inflation_index_security":"Yes","floating_rate":"No","ref_cpi_on_dated_date":"333.969740"},
      {"cusip":"91282CZZ7","security_type":"Note","security_term":"10-Year","original_security_term":"10-Year","auction_date":"2026-07-23","issue_date":"2026-07-31","original_issue_date":"null","dated_date":"2026-07-15","original_dated_date":"null","maturity_date":"2036-07-15","int_rate":"2.375000","first_int_payment_date":"2027-01-15","inflation_index_security":"Yes","floating_rate":"No","ref_cpi_on_dated_date":"333.969740"}
    ],"meta":{"count":2}}"#;

    #[test]
    fn auctions_become_the_security_from_its_original_issue() {
        let tips = parse_auctions(TIPS_AUCTIONS, "91282CZZ7").unwrap().unwrap();
        assert_eq!(tips.kind, SecurityKind::Tips);
        assert_eq!(tips.coupon_rate, dec!(2.375));
        assert_eq!(tips.issue_date, date!(2026 - 07 - 31));
        assert_eq!(tips.dated_date, date!(2026 - 07 - 15));
        assert_eq!(tips.first_coupon, Some(date!(2027 - 01 - 15)));
        assert_eq!(tips.maturity, date!(2036 - 07 - 15));
        assert_eq!(tips.ref_cpi_base, Some(dec!(333.96974)));
        assert_eq!(tips.term, "10-Year");
    }

    #[test]
    fn a_bill_has_no_coupon_and_starts_on_its_issue() {
        let json = r#"{"data":[{"cusip":"912797ZZ3","security_type":"Bill","security_term":"52-Week","auction_date":"2026-09-29","issue_date":"2026-10-01","original_issue_date":"null","dated_date":"null","original_dated_date":"null","maturity_date":"2027-09-30","int_rate":"null","first_int_payment_date":"null","inflation_index_security":"No","floating_rate":"No","ref_cpi_on_dated_date":"null"}]}"#;
        let bill = parse_auctions(json, "912797ZZ3").unwrap().unwrap();
        assert_eq!(bill.kind, SecurityKind::Bill);
        assert_eq!(bill.coupon_rate, Decimal::ZERO);
        assert_eq!(bill.dated_date, date!(2026 - 10 - 01));
        assert_eq!(bill.first_coupon, None);
    }

    #[test]
    fn unknown_frn_and_broken_answers_are_told_apart() {
        assert_eq!(parse_auctions(r#"{"data":[]}"#, "91282CJN2"), Ok(None));
        let frn = r#"{"data":[{"cusip":"91282CMJ7","security_type":"Note","auction_date":"2025-01-29","issue_date":"2025-01-31","maturity_date":"2027-01-31","int_rate":"0.100000","floating_rate":"Yes","inflation_index_security":"No"}]}"#;
        assert!(matches!(
            parse_auctions(frn, "91282CMJ7"),
            Err(SourceError::Unsupported(_))
        ));
        let no_cpi = TIPS_AUCTIONS.replace("333.969740", "null");
        assert!(matches!(
            parse_auctions(&no_cpi, "91282CZZ7"),
            Err(SourceError::Malformed(_))
        ));
        assert!(matches!(
            parse_auctions("<html>erro</html>", "91282CZZ7"),
            Err(SourceError::Malformed(_))
        ));
    }

    #[test]
    fn ref_cpi_rows_are_read_and_sorted() {
        let json = r#"{"data":[{"index_date":"2026-12-02","ref_cpi":"337.10000"},{"index_date":"2026-12-01","ref_cpi":"337.00000"},{"index_date":"x","ref_cpi":"1"}]}"#;
        assert_eq!(
            parse_ref_cpi(json).unwrap(),
            vec![
                (date!(2026 - 12 - 01), dec!(337)),
                (date!(2026 - 12 - 02), dec!(337.1))
            ]
        );
    }

    #[test]
    fn the_yearly_curve_file_is_read_by_its_header() {
        let csv = "Date,\"1 Mo\",\"1.5 Month\",\"2 Mo\",\"1 Yr\",\"10 Yr\"\r\n12/01/2026,4.30,4.32,4.30,4.69,5.06\r\n11/30/2026,4.28,,4.31,4.64,N/A\r\n";
        let curves = parse_curve_csv(CurveKind::Nominal, csv).unwrap();
        assert_eq!(curves.len(), 2);
        assert_eq!(curves[0].date, date!(2026 - 11 - 30));
        assert_eq!(curves[0].points.len(), 3);
        assert_eq!(curves[1].points.len(), 5);
        assert!((curves[1].points[1].0 - 0.125).abs() < 1e-12);
        assert!(parse_curve_csv(CurveKind::Real, "Date,\"5 YR\"\n")
            .unwrap()
            .is_empty());
        assert!(matches!(
            parse_curve_csv(CurveKind::Nominal, "<!doctype html><title>404</title>"),
            Err(SourceError::Malformed(_))
        ));
        assert!(matches!(
            parse_curve_csv(CurveKind::Nominal, ""),
            Err(SourceError::Malformed(_))
        ));
    }

    /// Recorte escrito à mão no formato da v1 do BLS (CUUR0000SA0), com os
    /// valores públicos de agosto a outubro de 2026, a média anual, o mês sem
    /// dado de 2025 e uma linha ilegível.
    const BLS_CPI_U: &str = r#"{"status":"REQUEST_SUCCEEDED","responseTime":21,"message":[],"Results":{
      "series":[{"seriesID":"CUUR0000SA0","data":[
        {"year":"2026","period":"M10","periodName":"October","latest":"true","value":"337.511","footnotes":[{}]},
        {"year":"2026","period":"M09","periodName":"September","value":"336.940","footnotes":[{}]},
        {"year":"2026","period":"M08","periodName":"August","value":"334.980","footnotes":[{}]},
        {"year":"2025","period":"M13","periodName":"Annual","value":"321.943","footnotes":[{}]},
        {"year":"2025","period":"M10","periodName":"October","value":"-","footnotes":[{"code":"X","text":"Data unavailable due to the 2025 lapse in appropriations"}]},
        {"year":"x","period":"M01","value":"1"}
      ]}]}}"#;

    #[test]
    fn bls_months_are_read_and_the_annual_average_is_left_out() {
        assert_eq!(
            parse_bls_cpi_u(BLS_CPI_U).unwrap(),
            vec![
                (date!(2026 - 08 - 01), dec!(334.98)),
                (date!(2026 - 09 - 01), dec!(336.94)),
                (date!(2026 - 10 - 01), dec!(337.511)),
            ]
        );
    }

    #[test]
    fn a_refused_or_broken_bls_answer_is_an_error() {
        let refused = r#"{"status":"REQUEST_NOT_PROCESSED","responseTime":1,"message":["daily threshold reached"],"Results":{}}"#;
        assert!(matches!(
            parse_bls_cpi_u(refused),
            Err(SourceError::Unavailable(m)) if m.contains("threshold")
        ));
        assert!(matches!(
            parse_bls_cpi_u("<html>erro</html>"),
            Err(SourceError::Malformed(_))
        ));
        assert!(matches!(
            parse_bls_cpi_u(r#"{"status":"REQUEST_SUCCEEDED","Results":{"series":[]}}"#),
            Err(SourceError::Malformed(_))
        ));
    }

    #[test]
    fn curve_files_are_named_per_kind_and_year() {
        assert_eq!(
            curve_file(CurveKind::Nominal, 2026),
            "par-yield-curve-rates-2026.csv"
        );
        assert_eq!(
            curve_file(CurveKind::Real, 2025),
            "par-real-yield-curve-rates-2025.csv"
        );
    }
}
