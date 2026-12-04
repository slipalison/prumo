//! Os arquivos da SEC sobre fundos (docs/dados-etf.md), todos em
//! `www.sec.gov` e pedidos com o `User-Agent` de `SEC_USER_AGENT`:
//!
//! - `files/company_tickers_mf.json`: ticker → CIK, série (`S…`) e classe (`C…`);
//! - `files/dera/data/form-n-cen-data-sets/{ano}q{t}_ncen.zip` (trimestral):
//!   `SUBMISSION.tsv` (data do relatório) e `FUND_REPORTED_INFO.tsv` (se é ETF,
//!   se segue índice, alavancado ou inverso, empréstimo de ativos, diferença e
//!   desvio para o índice, em %);
//! - `files/dera/data/mutual-fund-prospectus-risk/return-summary-data-sets/{ano}q{t}_rr1.zip`
//!   (trimestral): `sub.tsv` (data de entrega) e `num.tsv` (taxa e giro do
//!   prospecto). O zip é escrito em fluxo (o tamanho de cada entrada num
//!   *data descriptor*), por isso é lido pelo diretório central; o `txt.tsv`
//!   (~210 MB aberto) não é aberto;
//! - o N-PORT de cada série: o feed atom do `browse-edgar` dá o número do
//!   envio mais novo e o `primary_doc.xml` dá a carteira.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::str::FromStr;

use quick_xml::events::Event;
use quick_xml::Reader;
use rust_decimal::Decimal;
use time::Date;

use crate::domain::etf_metrics::NportPosition;
use crate::fundamentals::download::{FetchError, Limited, ZipEntries};

/// O maior TSV aberto aceito (o `num.tsv` do Risk/Return tem ~45 MB).
const MAX_TSV: u64 = 512 * 1024 * 1024;
/// O maior `primary_doc.xml` aceito (o do maior fundo de índice tem ~5 MB).
pub const MAX_NPORT_XML: usize = 32 * 1024 * 1024;

pub const MF_TICKERS_PATH: &str = "/files/company_tickers_mf.json";

pub fn ncen_path(year: i32, quarter: u8) -> String {
    format!("/files/dera/data/form-n-cen-data-sets/{year}q{quarter}_ncen.zip")
}

pub fn rr_path(year: i32, quarter: u8) -> String {
    format!(
        "/files/dera/data/mutual-fund-prospectus-risk/return-summary-data-sets/{year}q{quarter}_rr1.zip"
    )
}

/// O feed dos N-PORT de uma série (os 5 mais novos).
pub fn nport_feed_path(series_id: &str) -> String {
    format!(
        "/cgi-bin/browse-edgar?action=getcompany&CIK={series_id}&type=NPORT-P&count=5&output=atom"
    )
}

/// O XML do envio: `/Archives/edgar/data/{cik}/{número sem traços}/primary_doc.xml`.
pub fn nport_doc_path(cik: i32, accession: &str) -> String {
    let compact: String = accession.chars().filter(char::is_ascii_digit).collect();
    format!("/Archives/edgar/data/{cik}/{compact}/primary_doc.xml")
}

fn format_error(what: impl std::fmt::Display) -> FetchError {
    FetchError::Format(format!("arquivo da SEC: {what}"))
}

pub fn valid_series(id: &str) -> bool {
    valid_sec_id(id, 'S')
}

pub fn valid_class(id: &str) -> bool {
    valid_sec_id(id, 'C')
}

fn valid_sec_id(id: &str, prefix: char) -> bool {
    id.len() == 10 && id.starts_with(prefix) && id[1..].chars().all(|c| c.is_ascii_digit())
}

fn valid_symbol(symbol: &str) -> bool {
    (1..=16).contains(&symbol.len())
        && symbol
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

fn valid_accession(accession: &str) -> bool {
    accession.len() == 20
        && accession.chars().enumerate().all(|(i, c)| {
            if i == 10 || i == 13 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
}

// ---------------------------------------------------------------------------
// company_tickers_mf.json

/// Uma classe de fundo da lista da SEC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FundClass {
    pub symbol: String,
    pub cik: i32,
    pub series_id: String,
    pub class_id: String,
}

/// A lista de classes. Sem `data` é erro (formato mudou), não lista vazia.
pub fn parse_mf_tickers(body: &[u8]) -> Result<Vec<FundClass>, String> {
    let value: serde_json::Value = serde_json::from_slice(body)
        .map_err(|e| format!("lista de fundos da SEC ilegivel: {e}"))?;
    let rows = value
        .get("data")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "lista de fundos da SEC sem data".to_owned())?;
    let mut seen = HashSet::new();
    Ok(rows
        .iter()
        .filter_map(|row| {
            let row = row.as_array()?;
            let cik = i32::try_from(row.first()?.as_i64()?)
                .ok()
                .filter(|c| *c > 0)?;
            let series_id = row.get(1)?.as_str()?.trim().to_owned();
            let class_id = row.get(2)?.as_str()?.trim().to_owned();
            let symbol = row.get(3)?.as_str()?.trim().to_ascii_uppercase();
            (valid_series(&series_id) && valid_class(&class_id) && valid_symbol(&symbol)).then_some(
                FundClass {
                    symbol,
                    cik,
                    series_id,
                    class_id,
                },
            )
        })
        // O mesmo ticker duas vezes: fica o primeiro.
        .filter(|c| seen.insert(c.symbol.clone()))
        .collect())
}

// ---------------------------------------------------------------------------
// TSV (N-CEN e Risk/Return): tabulação, UTF-8, sem aspas.

fn tsv_reader<R: Read>(reader: R) -> csv::Reader<R> {
    csv::ReaderBuilder::new()
        .delimiter(b'\t')
        .quoting(false)
        .flexible(true)
        .from_reader(reader)
}

struct Columns(HashMap<String, usize>);

impl Columns {
    fn read<R: Read>(reader: &mut csv::Reader<R>) -> Result<Self, FetchError> {
        let headers = reader.byte_headers().map_err(format_error)?;
        Ok(Self(
            headers
                .iter()
                .enumerate()
                .map(|(i, h)| (String::from_utf8_lossy(h).trim().to_owned(), i))
                .collect(),
        ))
    }

    fn index(&self, name: &str) -> Result<usize, FetchError> {
        self.0
            .get(name)
            .copied()
            .ok_or_else(|| format_error(format!("falta a coluna {name}")))
    }
}

fn field(record: &csv::ByteRecord, index: usize) -> &str {
    record
        .get(index)
        .and_then(|v| std::str::from_utf8(v).ok())
        .map(str::trim)
        .unwrap_or_default()
}

fn decimal(value: &str) -> Option<Decimal> {
    if value.is_empty() {
        return None;
    }
    Decimal::from_str(value)
        .or_else(|_| Decimal::from_scientific(value))
        .ok()
        .map(|d| d.normalize())
}

fn yes_no(value: &str) -> Option<bool> {
    match value {
        "Y" => Some(true),
        "N" => Some(false),
        _ => None,
    }
}

/// `31-MAY-2026` (N-CEN).
fn dmy_date(value: &str) -> Option<Date> {
    let mut parts = value.split('-');
    let day: u8 = parts.next()?.parse().ok()?;
    let month = match parts.next()?.to_ascii_uppercase().as_str() {
        "JAN" => time::Month::January,
        "FEB" => time::Month::February,
        "MAR" => time::Month::March,
        "APR" => time::Month::April,
        "MAY" => time::Month::May,
        "JUN" => time::Month::June,
        "JUL" => time::Month::July,
        "AUG" => time::Month::August,
        "SEP" => time::Month::September,
        "OCT" => time::Month::October,
        "NOV" => time::Month::November,
        "DEC" => time::Month::December,
        _ => return None,
    };
    let year: i32 = parts.next()?.parse().ok()?;
    Date::from_calendar_date(year, month, day).ok()
}

/// `20260930` (Risk/Return).
fn compact_date(value: &str) -> Option<Date> {
    if value.len() != 8 {
        return None;
    }
    let year: i32 = value.get(0..4)?.parse().ok()?;
    let month: u8 = value.get(4..6)?.parse().ok()?;
    let day: u8 = value.get(6..8)?.parse().ok()?;
    Date::from_calendar_date(year, time::Month::try_from(month).ok()?, day).ok()
}

/// Uma entrada do zip pelo nome: lê até achar `wanted` (na ordem do arquivo),
/// chamando `read` para cada uma, e para quando todas foram lidas (as outras
/// entradas, como o `txt.tsv` do Risk/Return, não são abertas).
fn read_entries<R: Read + Seek>(
    reader: R,
    wanted: &[&str],
    mut read: impl FnMut(&str, &mut dyn Read) -> Result<(), FetchError>,
) -> Result<(), FetchError> {
    let mut left: HashSet<&str> = wanted.iter().copied().collect();
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(mut entry) = entries.next_entry().map_err(format_error)? {
        let name = entry.name().map(|n| n.into_owned()).map_err(format_error)?;
        if let Some(found) = wanted.iter().find(|w| name.eq_ignore_ascii_case(w)) {
            left.remove(found);
            read(found, &mut entry)?;
            if left.is_empty() {
                return Ok(());
            }
        }
    }
    Err(format_error(format!(
        "faltam {} no zip",
        left.into_iter().collect::<Vec<_>>().join(", ")
    )))
}

// ---------------------------------------------------------------------------
// N-CEN

/// Uma série no N-CEN.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NcenFund {
    pub series_id: String,
    pub report_date: Date,
    pub accession: String,
    pub is_etf: Option<bool>,
    pub is_index: Option<bool>,
    pub is_multi_inverse: Option<bool>,
    pub did_lend: Option<bool>,
    /// Diferença anualizada para o índice depois das taxas (fração).
    pub tracking_difference: Option<Decimal>,
    /// Desvio-padrão anualizado da diferença diária depois das taxas (fração).
    pub tracking_error: Option<Decimal>,
    pub monthly_avg_net_assets: Option<Decimal>,
}

const NCEN_SUBMISSION: &str = "SUBMISSION.tsv";
const NCEN_FUNDS: &str = "FUND_REPORTED_INFO.tsv";

/// O N-CEN de um trimestre: o mais novo de cada série (pela data do
/// relatório). Os percentuais vêm em % (−0,02 = −0,02%) e viram fração.
pub fn parse_ncen<R: Read + Seek>(reader: R) -> Result<Vec<NcenFund>, FetchError> {
    let mut reports: HashMap<String, Date> = HashMap::new();
    let mut funds: HashMap<String, NcenFund> = HashMap::new();
    read_entries(reader, &[NCEN_SUBMISSION, NCEN_FUNDS], |name, entry| {
        let mut csv = tsv_reader(Limited::new(entry, MAX_TSV));
        let columns = Columns::read(&mut csv)?;
        if name == NCEN_SUBMISSION {
            let accession = columns.index("ACCESSION_NUMBER")?;
            let period = columns.index("REPORT_ENDING_PERIOD")?;
            let mut record = csv::ByteRecord::new();
            while csv.read_byte_record(&mut record).map_err(format_error)? {
                if let Some(date) = dmy_date(field(&record, period)) {
                    reports.insert(field(&record, accession).to_owned(), date);
                }
            }
            return Ok(());
        }
        let col = |n: &str| columns.index(n);
        let (accession, series) = (col("ACCESSION_NUMBER")?, col("SERIES_ID")?);
        let (etf, index, inverse) = (
            col("IS_ETF")?,
            col("IS_INDEX")?,
            col("IS_MULTI_INVERSE_INDEX")?,
        );
        let lend = col("DID_LEND_SECURITIES")?;
        let difference = col("RETURN_AFTR_FEES_AND_EXPENSES")?;
        let deviation = col("STDV_AFTR_FEES_AND_EXPENSES")?;
        let assets = col("MONTHLY_AVG_NET_ASSETS")?;
        let percent = |v: &str| decimal(v).map(|d| (d / Decimal::ONE_HUNDRED).normalize());
        let mut record = csv::ByteRecord::new();
        while csv.read_byte_record(&mut record).map_err(format_error)? {
            let series_id = field(&record, series);
            let accession = field(&record, accession);
            if !valid_series(series_id) {
                continue;
            }
            let Some(report_date) = reports.get(accession).copied() else {
                continue;
            };
            let fund = NcenFund {
                series_id: series_id.to_owned(),
                report_date,
                accession: accession.chars().take(30).collect(),
                is_etf: yes_no(field(&record, etf)),
                is_index: yes_no(field(&record, index)),
                is_multi_inverse: yes_no(field(&record, inverse)),
                did_lend: yes_no(field(&record, lend)),
                tracking_difference: percent(field(&record, difference)),
                tracking_error: percent(field(&record, deviation)),
                monthly_avg_net_assets: decimal(field(&record, assets)),
            };
            match funds.get(series_id) {
                Some(old) if old.report_date >= report_date => {}
                _ => {
                    funds.insert(series_id.to_owned(), fund);
                }
            }
        }
        Ok(())
    })?;
    let mut out: Vec<NcenFund> = funds.into_values().collect();
    out.sort_by(|a, b| a.series_id.cmp(&b.series_id));
    Ok(out)
}

// ---------------------------------------------------------------------------
// Risk/Return

/// As tags do Risk/Return que o Prumo guarda.
pub const RR_TAGS: [&str; 3] = [
    "NetExpensesOverAssets",
    "ExpensesOverAssets",
    "PortfolioTurnoverRate",
];

/// Um número do prospecto de uma classe (ou da série, `class_id` vazio).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RrFact {
    pub series_id: String,
    pub class_id: String,
    pub tag: String,
    pub value: Decimal,
    pub period_end: Option<Date>,
    pub filed: Date,
    pub accession: String,
}

const RR_SUB: &str = "sub.tsv";
const RR_NUM: &str = "num.tsv";

/// O Risk/Return de um trimestre: o número mais novo (pela entrega e depois
/// pela data do período) de cada série, classe e tag.
pub fn parse_rr<R: Read + Seek>(reader: R) -> Result<Vec<RrFact>, FetchError> {
    let mut filed: HashMap<String, Date> = HashMap::new();
    let mut facts: HashMap<(String, String, String), RrFact> = HashMap::new();
    read_entries(reader, &[RR_SUB, RR_NUM], |name, entry| {
        let mut csv = tsv_reader(Limited::new(entry, MAX_TSV));
        let columns = Columns::read(&mut csv)?;
        let adsh = columns.index("adsh")?;
        let mut record = csv::ByteRecord::new();
        if name == RR_SUB {
            let at = columns.index("filed")?;
            while csv.read_byte_record(&mut record).map_err(format_error)? {
                if let Some(date) = compact_date(field(&record, at)) {
                    filed.insert(field(&record, adsh).to_owned(), date);
                }
            }
            return Ok(());
        }
        let (tag, ddate, series, class, value) = (
            columns.index("tag")?,
            columns.index("ddate")?,
            columns.index("series")?,
            columns.index("class")?,
            columns.index("value")?,
        );
        while csv.read_byte_record(&mut record).map_err(format_error)? {
            let tag = field(&record, tag);
            if !RR_TAGS.contains(&tag) {
                continue;
            }
            let series_id = field(&record, series);
            let class_id = field(&record, class);
            if !valid_series(series_id) || !(class_id.is_empty() || valid_class(class_id)) {
                continue;
            }
            let accession = field(&record, adsh);
            let (Some(filed), Some(value)) = (
                filed.get(accession).copied(),
                decimal(field(&record, value)),
            ) else {
                continue;
            };
            let fact = RrFact {
                series_id: series_id.to_owned(),
                class_id: class_id.to_owned(),
                tag: tag.to_owned(),
                value,
                period_end: compact_date(field(&record, ddate)),
                filed,
                accession: accession.chars().take(30).collect(),
            };
            let key = (
                fact.series_id.clone(),
                fact.class_id.clone(),
                fact.tag.clone(),
            );
            match facts.get(&key) {
                Some(old) if (old.filed, old.period_end) >= (fact.filed, fact.period_end) => {}
                _ => {
                    facts.insert(key, fact);
                }
            }
        }
        Ok(())
    })?;
    let mut out: Vec<RrFact> = facts.into_values().collect();
    out.sort_by(|a, b| {
        (&a.series_id, &a.class_id, &a.tag).cmp(&(&b.series_id, &b.class_id, &b.tag))
    });
    Ok(out)
}

// ---------------------------------------------------------------------------
// N-PORT

/// Um envio do feed do `browse-edgar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filing {
    pub accession: String,
    pub filed: Option<Date>,
}

fn xml_error(e: impl std::fmt::Display) -> String {
    format!("XML da SEC ilegivel: {e}")
}

fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or_default().to_owned()
}

/// Os envios do feed, do mais novo ao mais velho. A SEC às vezes escreve a
/// tag errada (`accession-nunber`); as duas valem.
pub fn parse_filings_feed(xml: &str) -> Result<Vec<Filing>, String> {
    let mut reader = Reader::from_str(xml);
    let mut field: Option<String> = None;
    let mut accession: Option<String> = None;
    let mut filed: Option<Date> = None;
    let mut out = Vec::new();
    let iso = time::macros::format_description!("[year]-[month]-[day]");
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(e) => {
                let name = local_name(e.name().as_ref());
                if name == "entry" {
                    accession = None;
                    filed = None;
                }
                field = Some(name);
            }
            Event::Text(t) => {
                let text = t.xml10_content();
                let text = text.trim();
                match field.as_deref() {
                    Some("accession-number" | "accession-nunber") if valid_accession(text) => {
                        accession = Some(text.to_owned());
                    }
                    Some("filing-date") => filed = Date::parse(text, &iso).ok(),
                    _ => {}
                }
            }
            Event::End(e) => {
                if local_name(e.name().as_ref()) == "entry" {
                    if let Some(accession) = accession.take() {
                        out.push(Filing { accession, filed });
                    }
                }
                field = None;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

/// A carteira de um N-PORT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NportReport {
    pub series_id: Option<String>,
    pub report_date: Date,
    pub net_assets: Decimal,
    pub positions: Vec<NportPosition>,
}

#[derive(Default)]
struct Holding {
    name: String,
    cusip: String,
    isin: String,
    pct: Option<Decimal>,
    long: bool,
}

impl Holding {
    /// Um campo de `invstOrSec` (`raw` sem aparar: o nome chega em pedaços).
    fn read_field(&mut self, field: &str, raw: &str) {
        let text = raw.trim();
        match field {
            "name" => self.name.push_str(raw),
            "cusip" => self.cusip = text.to_owned(),
            "pctVal" => self.pct = decimal(text),
            "payoffProfile" => self.long = !text.eq_ignore_ascii_case("Short"),
            _ => {}
        }
    }

    /// A posição comprada com peso, em fração; vendida ou sem peso fica de fora.
    fn into_long_position(self) -> Option<NportPosition> {
        let pct = self.pct.filter(|_| self.long)?;
        Some(NportPosition {
            asset: self.key(),
            weight: (pct / Decimal::ONE_HUNDRED).normalize(),
        })
    }

    fn key(&self) -> String {
        let cusip = self.cusip.trim();
        if !self.isin.trim().is_empty() {
            format!("isin:{}", self.isin.trim())
        } else if !cusip.is_empty() && cusip != "000000000" && !cusip.eq_ignore_ascii_case("N/A") {
            format!("cusip:{cusip}")
        } else {
            format!(
                "name:{}",
                self.name
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_uppercase()
            )
        }
    }
}

/// O `primary_doc.xml`: a data, o patrimônio e as posições compradas
/// (`pctVal` em % vira fração; posição vendida fica de fora).
pub fn parse_nport(xml: &str) -> Result<NportReport, String> {
    let mut reader = Reader::from_str(xml);
    let mut state = NportParser::default();
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(e) => state.open(local_name(e.name().as_ref())),
            Event::Empty(e) => {
                if local_name(e.name().as_ref()) == "isin" {
                    state.read_isin(&e);
                }
            }
            Event::Text(t) => state.read_text(&t.xml10_content()),
            Event::GeneralRef(r) => state.read_entity(&r)?,
            Event::End(e) => state.close(&local_name(e.name().as_ref())),
            Event::Eof => break,
            _ => {}
        }
    }
    state.finish()
}

/// O que a leitura do N-PORT já juntou: o caminho das tags abertas, os dados
/// gerais e a posição aberta.
#[derive(Default)]
struct NportParser {
    path: Vec<String>,
    series_id: Option<String>,
    report_date: Option<Date>,
    net_assets: Option<Decimal>,
    holding: Option<Holding>,
    positions: Vec<NportPosition>,
}

impl NportParser {
    fn open(&mut self, name: String) {
        if name == "invstOrSec" {
            self.holding = Some(Holding {
                long: true,
                ..Holding::default()
            });
        }
        self.path.push(name);
    }

    /// `<isin value="…"/>` dentro da posição aberta.
    fn read_isin(&mut self, e: &quick_xml::events::BytesStart<'_>) {
        let Some(h) = self.holding.as_mut() else {
            return;
        };
        for attr in e.attributes().flatten() {
            if attr.key.as_ref() == "value" {
                h.isin = attr.value.trim().to_owned();
            }
        }
    }

    fn read_text(&mut self, raw: &str) {
        let text = raw.trim();
        let leaf = self.path.last().map(String::as_str).unwrap_or_default();
        let parent = self
            .path
            .len()
            .checked_sub(2)
            .and_then(|i| self.path.get(i))
            .map(String::as_str);
        let iso = time::macros::format_description!("[year]-[month]-[day]");
        match (parent, leaf) {
            (Some("genInfo"), "seriesId") => self.series_id = Some(text.to_owned()),
            (Some("genInfo"), "repPdDate") => self.report_date = Date::parse(text, &iso).ok(),
            (Some("fundInfo"), "netAssets") => self.net_assets = decimal(text),
            (Some("invstOrSec"), field) => {
                if let Some(h) = self.holding.as_mut() {
                    h.read_field(field, raw);
                }
            }
            _ => {}
        }
    }

    /// `&amp;` no nome do ativo.
    fn read_entity(&mut self, r: &quick_xml::events::BytesRef<'_>) -> Result<(), String> {
        let in_name = self.path.last().is_some_and(|l| l == "name");
        let Some(h) = self.holding.as_mut().filter(|_| in_name) else {
            return Ok(());
        };
        if let Some(c) = r.resolve_char_ref().map_err(xml_error)? {
            h.name.push(c);
        } else if let Some(e) = quick_xml::escape::resolve_predefined_entity(r) {
            h.name.push_str(e);
        }
        Ok(())
    }

    fn close(&mut self, name: &str) {
        if name == "invstOrSec" {
            if let Some(position) = self.holding.take().and_then(Holding::into_long_position) {
                self.positions.push(position);
            }
        }
        self.path.pop();
    }

    fn finish(self) -> Result<NportReport, String> {
        let report_date = self
            .report_date
            .ok_or_else(|| "N-PORT sem repPdDate".to_owned())?;
        let net_assets = self
            .net_assets
            .ok_or_else(|| "N-PORT sem netAssets".to_owned())?;
        Ok(NportReport {
            series_id: self.series_id.filter(|s| valid_series(s)),
            report_date,
            net_assets,
            positions: self.positions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fundamentals::cvm::fixtures::zip;
    use rust_decimal_macros::dec;
    use std::io::Cursor;
    use time::macros::date;

    #[test]
    fn the_mf_list_maps_tickers_to_series_and_class() {
        let body = br#"{"fields":["cik","seriesId","classId","symbol"],"data":[
            [1100663,"S000004310","C000012040","IVV"],
            [1100663,"S000004310","C000012041","IVV"],
            [1,"X","C000000001","BAD"],
            [2,"S000000002","C000000002","vti"]
        ]}"#;
        let list = parse_mf_tickers(body).unwrap();
        assert_eq!(
            list,
            vec![
                FundClass {
                    symbol: "IVV".into(),
                    cik: 1_100_663,
                    series_id: "S000004310".into(),
                    class_id: "C000012040".into(),
                },
                FundClass {
                    symbol: "VTI".into(),
                    cik: 2,
                    series_id: "S000000002".into(),
                    class_id: "C000000002".into(),
                },
            ]
        );
        assert!(parse_mf_tickers(b"{}").is_err());
        assert!(parse_mf_tickers(b"<html>").is_err());
    }

    fn ncen_zip() -> Vec<u8> {
        let submission =
            "ACCESSION_NUMBER\tSUBMISSION_TYPE\tCIK\tFILING_DATE\tREPORT_ENDING_PERIOD\n\
            0001004726-26-004646\tN-CEN\t0001100663\t29-JUL-2026\t31-MAR-2026\n\
            0001004726-25-000001\tN-CEN\t0001100663\t29-JUL-2025\t31-MAR-2025\n";
        let funds = "FUND_ID\tACCESSION_NUMBER\tFUND_NAME\tSERIES_ID\tIS_ETF\tIS_INDEX\tIS_MULTI_INVERSE_INDEX\tDID_LEND_SECURITIES\tRETURN_B4_FEES_AND_EXPENSES\tRETURN_AFTR_FEES_AND_EXPENSES\tSTDV_B4_FEES_AND_EXPENSES\tSTDV_AFTR_FEES_AND_EXPENSES\tMONTHLY_AVG_NET_ASSETS\n\
            1\t0001004726-25-000001\tFundo Teste 500\tS000004310\tY\tY\t\tY\t.01\t-.05\t.02\t.02\t1000\n\
            2\t0001004726-26-004646\tFundo Teste 500\tS000004310\tY\tY\t\tY\t.01\t-.02\t.03\t.03\t881268883563.93\n\
            3\t0001004726-26-004646\tFundo Teste Ativo\tS000000099\tN\tN\tN\tN\t\t\t\t\t50\n\
            4\t0001004726-26-004646\tSem serie\t\tY\tY\tN\tN\t\t\t\t\t50\n";
        zip(&[
            ("ncen_metadata.json", "{}".to_owned()),
            ("SUBMISSION.tsv", submission.to_owned()),
            ("FUND_REPORTED_INFO.tsv", funds.to_owned()),
            ("CREDIT_USER.tsv", "nao lido".to_owned()),
        ])
    }

    #[test]
    fn ncen_keeps_the_newest_report_of_each_series_in_fractions() {
        let funds = parse_ncen(Cursor::new(ncen_zip())).unwrap();
        assert_eq!(funds.len(), 2);
        let ivv = &funds[1];
        assert_eq!(ivv.series_id, "S000004310");
        assert_eq!(ivv.report_date, date!(2026 - 03 - 31));
        assert_eq!(ivv.accession, "0001004726-26-004646");
        assert_eq!(ivv.is_etf, Some(true));
        assert_eq!(ivv.is_index, Some(true));
        assert_eq!(ivv.is_multi_inverse, None);
        assert_eq!(ivv.did_lend, Some(true));
        assert_eq!(ivv.tracking_difference, Some(dec!(-0.0002)));
        assert_eq!(ivv.tracking_error, Some(dec!(0.0003)));
        assert_eq!(ivv.monthly_avg_net_assets, Some(dec!(881268883563.93)));
        let active = &funds[0];
        assert_eq!(active.is_index, Some(false));
        assert_eq!(active.tracking_difference, None);
    }

    #[test]
    fn ncen_without_the_tables_is_a_format_error() {
        let only_meta = zip(&[("ncen_metadata.json", "{}".to_owned())]);
        assert!(matches!(
            parse_ncen(Cursor::new(&only_meta)),
            Err(FetchError::Format(_))
        ));
        let no_column = zip(&[
            ("SUBMISSION.tsv", "ACCESSION_NUMBER\n1\n".to_owned()),
            ("FUND_REPORTED_INFO.tsv", "X\n".to_owned()),
        ]);
        assert!(matches!(
            parse_ncen(Cursor::new(&no_column)),
            Err(FetchError::Format(_))
        ));
    }

    fn rr_zip() -> Vec<u8> {
        let sub = "adsh\tcik\tname\tform\tfiled\n\
            0000000001-26-000001\t1\tTrust\t485BPOS\t20260301\n\
            0000000001-26-000009\t1\tTrust\t497\t20260901\n";
        let num = "adsh\ttag\tversion\tddate\tqtrs\tuom\tseries\tclass\tmeasure\tdocument\totherdims\tiprx\tvalue\n\
            0000000001-26-000001\tNetExpensesOverAssets\toef/2025\t20260228\t0\tpure\tS000004310\tC000012040\t\tD\t\t0\t0.0004\n\
            0000000001-26-000009\tNetExpensesOverAssets\toef/2025\t20260831\t0\tpure\tS000004310\tC000012040\t\tD\t\t0\t0.0003\n\
            0000000001-26-000009\tPortfolioTurnoverRate\toef/2025\t20260331\t4\tpure\tS000004310\t\t\tD\t\t0\t0.03\n\
            0000000001-26-000009\tAnnlRtrPct\toef/2025\t20251231\t4\tpure\tS000004310\tC000012040\t\tD\t\t0\t0.17\n\
            0000000009-26-000009\tExpensesOverAssets\toef/2025\t20260831\t0\tpure\tS000004310\tC000012040\t\tD\t\t0\t0.9\n";
        zip(&[
            ("sub.tsv", sub.to_owned()),
            ("tag.tsv", "tag\n".to_owned()),
            ("num.tsv", num.to_owned()),
            ("txt.tsv", "nao lido".to_owned()),
        ])
    }

    /// Com o arquivo real da SEC, baixado à parte (nunca no repositório):
    /// `PRUMO_SEC_RR_ZIP=/caminho/2025q4_rr1.zip cargo test real_rr -- --ignored`.
    #[test]
    #[ignore = "precisa do arquivo real da SEC em PRUMO_SEC_RR_ZIP"]
    fn the_real_rr_file_reads() {
        let path = std::env::var("PRUMO_SEC_RR_ZIP").unwrap();
        let facts = parse_rr(std::fs::File::open(path).unwrap()).unwrap();
        assert!(!facts.is_empty());
        println!("{} fatos do Risk/Return", facts.len());
    }

    #[test]
    fn rr_keeps_the_newest_fee_and_turnover() {
        let facts = parse_rr(Cursor::new(rr_zip())).unwrap();
        assert_eq!(facts.len(), 2, "{facts:?}");
        let fee = facts
            .iter()
            .find(|f| f.tag == "NetExpensesOverAssets")
            .unwrap();
        assert_eq!(fee.value, dec!(0.0003));
        assert_eq!(fee.filed, date!(2026 - 09 - 01));
        assert_eq!(fee.period_end, Some(date!(2026 - 08 - 31)));
        assert_eq!(fee.class_id, "C000012040");
        let turnover = facts
            .iter()
            .find(|f| f.tag == "PortfolioTurnoverRate")
            .unwrap();
        assert_eq!(turnover.class_id, "");
        assert_eq!(turnover.value, dec!(0.03));
    }

    #[test]
    fn the_feed_gives_the_newest_accession() {
        let xml = r#"<?xml version="1.0" encoding="ISO-8859-1" ?>
<feed xmlns="http://www.w3.org/2005/Atom">
<title>Fundo Teste</title>
<entry>
<content type="text/xml">
<accession-number>0001752724-26-271000</accession-number>
<filing-date>2026-11-25</filing-date>
<filing-type>NPORT-P</filing-type>
</content>
</entry>
<entry>
<content type="text/xml">
<accession-nunber>0001752724-26-170000</accession-nunber>
<filing-date>2026-08-26</filing-date>
</content>
</entry>
<entry><content><accession-number>lixo</accession-number></content></entry>
</feed>"#;
        let filings = parse_filings_feed(xml).unwrap();
        assert_eq!(
            filings,
            vec![
                Filing {
                    accession: "0001752724-26-271000".into(),
                    filed: Some(date!(2026 - 11 - 25)),
                },
                Filing {
                    accession: "0001752724-26-170000".into(),
                    filed: Some(date!(2026 - 08 - 26)),
                },
            ]
        );
        assert_eq!(
            nport_doc_path(1_100_663, "0001752724-26-271000"),
            "/Archives/edgar/data/1100663/000175272426271000/primary_doc.xml"
        );
        assert!(parse_filings_feed("<feed><entry></feed>").is_err());
    }

    #[test]
    fn nport_gives_net_assets_and_long_positions() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<edgarSubmission xmlns="http://www.sec.gov/edgar/nport" xmlns:com="http://www.sec.gov/edgar/common">
  <formData>
    <genInfo><seriesName>Fundo Teste &amp; Cia</seriesName><seriesId>S000004310</seriesId><repPdEnd>2027-03-31</repPdEnd><repPdDate>2026-09-30</repPdDate></genInfo>
    <fundInfo><totAssets>1100</totAssets><netAssets>1000.50</netAssets></fundInfo>
    <invstOrSecs>
      <invstOrSec><name>Empresa A</name><cusip>00130H105</cusip><identifiers><isin value="US00130H1059"/></identifiers><pctVal>6.5</pctVal><payoffProfile>Long</payoffProfile></invstOrSec>
      <invstOrSec><name>Empresa A outra linha</name><cusip>00130H105</cusip><identifiers><isin value="US00130H1059"/></identifiers><pctVal>0.5</pctVal><payoffProfile>Long</payoffProfile></invstOrSec>
      <invstOrSec><name>Futuro</name><cusip>000000000</cusip><pctVal>1.0</pctVal><payoffProfile>Short</payoffProfile></invstOrSec>
      <invstOrSec><name>Caixa &amp; Similares</name><cusip>N/A</cusip><pctVal>2</pctVal><payoffProfile>Long</payoffProfile></invstOrSec>
    </invstOrSecs>
  </formData>
</edgarSubmission>"#;
        let report = parse_nport(xml).unwrap();
        assert_eq!(report.series_id.as_deref(), Some("S000004310"));
        assert_eq!(report.report_date, date!(2026 - 09 - 30));
        assert_eq!(report.net_assets, dec!(1000.50));
        assert_eq!(report.positions.len(), 3);
        assert_eq!(report.positions[0].asset, "isin:US00130H1059");
        assert_eq!(report.positions[0].weight, dec!(0.065));
        assert_eq!(report.positions[2].asset, "name:CAIXA & SIMILARES");
        let stats = crate::domain::etf_metrics::aggregate_nport(
            report.report_date,
            report.net_assets,
            &report.positions,
        )
        .unwrap();
        assert_eq!(stats.holdings, 2);
        assert_eq!(stats.top_weight, Some(dec!(0.07)));
        assert!(parse_nport("<edgarSubmission/>").is_err());
    }

    #[test]
    fn dates_and_ids() {
        assert_eq!(dmy_date("31-MAY-2026"), Some(date!(2026 - 05 - 31)));
        assert_eq!(dmy_date("31-XYZ-2026"), None);
        assert_eq!(compact_date("20260930"), Some(date!(2026 - 09 - 30)));
        assert_eq!(compact_date("2026093"), None);
        assert!(valid_series("S000004310") && !valid_series("C000004310"));
        assert!(valid_accession("0001004726-26-004646") && !valid_accession("1-2-3"));
        assert_eq!(
            ncen_path(2026, 2),
            "/files/dera/data/form-n-cen-data-sets/2026q2_ncen.zip"
        );
        assert!(rr_path(2026, 3).ends_with("/2026q3_rr1.zip"));
    }
}
