//! A diferença para o índice em 12 meses do ETF da B3 pelo preço de
//! fechamento (docs/dados-etf.md):
//!
//! - o ETF: o fechamento **ajustado por proventos** do Yahoo
//!   (`indicators.adjclose[0].adjclose` do `v8/finance/chart`, `XXXX11.SA`);
//! - o índice da B3 (Ibovespa, IBrX, Small Cap, Dividendos…): os
//!   fechamentos das estatísticas históricas da B3, que já são de retorno
//!   total;
//! - o S&P 500: `^SP500TR` (com dividendos reinvestidos) no Yahoo, em reais
//!   pela PTAX de venda do mesmo dia;
//! - índice da ANBIMA (IMA-B, IRF-M) ou sem série aberta: sem conta, com o motivo.
//!
//! É a diferença do **preço** (o que a pessoa ganhou na bolsa), não a da cota:
//! inclui o ágio ou deságio do dia nas duas pontas.

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use rust_decimal::Decimal;
use serde::Deserialize;
use time::{Date, OffsetDateTime, UtcOffset};

use crate::domain::etf_metrics::{
    index_for_name, price_jump, price_tracking, IndexGuess, PriceTracking, B3_OPEN_INDEXES,
};
use crate::domain::tax::abroad::Ptax;
use crate::history::b3::{B3Index, B3Indexes};
use crate::history::Series;

const YAHOO_BASE: &str = "https://query1.finance.yahoo.com";
/// O símbolo do S&P 500 com dividendos reinvestidos no Yahoo.
pub const SP500_TR: &str = "^SP500TR";
/// O código gravado do S&P 500 em reais.
pub const SP500_TR_CODE: &str = "SP500TR";
/// Quantos dias de série se pedem (um ano e uma folga para achar o começo).
pub const WINDOW_DAYS: i64 = 380;

/// Por que não há conta (vai em `etf_tracking.problem`).
pub const PROBLEM_INDEX_NOT_OPEN: &str = "index_not_open";
pub const PROBLEM_UNKNOWN_INDEX: &str = "unknown_index";
pub const PROBLEM_SHORT_HISTORY: &str = "short_history";
/// O fechamento ajustado do ETF salta mais que `MAX_DAILY_MOVE` num pregão.
pub const PROBLEM_PRICE_JUMP: &str = "price_jump";

/// O resultado de uma conta, como fica gravado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackingRow {
    pub index_code: Option<String>,
    pub tracking: Option<PriceTracking>,
    pub problem: Option<&'static str>,
}

impl TrackingRow {
    fn problem(index_code: Option<&str>, problem: &'static str) -> Self {
        Self {
            index_code: index_code.map(str::to_owned),
            tracking: None,
            problem: Some(problem),
        }
    }
}

/// O nome mostrado de cada código gravado.
pub fn index_label(code: &str) -> String {
    if code == SP500_TR_CODE {
        return "S&P 500 (retorno total, em reais pela PTAX)".to_owned();
    }
    B3_OPEN_INDEXES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_owned(), |(_, label)| (*label).to_owned())
}

/// As séries de preço (trocadas por um falso nos testes).
#[async_trait]
pub trait PriceSources: Send + Sync {
    /// Fechamento ajustado por proventos de `symbol` (Yahoo).
    async fn adjusted(&self, symbol: &str, from: Date, to: Date) -> Result<Series, String>;
    /// Fechamento de um índice da B3.
    async fn b3_index(&self, code: &'static str, from: Date, to: Date) -> Result<Series, String>;
}

/// Yahoo e B3 de verdade.
pub struct OpenPrices {
    http: reqwest::Client,
    yahoo: String,
    b3: B3Indexes,
}

impl OpenPrices {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            b3: B3Indexes::new(http.clone()),
            http,
            yahoo: YAHOO_BASE.to_owned(),
        }
    }

    pub fn with_bases(http: reqwest::Client, yahoo: &str, b3: &str) -> Self {
        Self {
            b3: B3Indexes::with_base(http.clone(), b3).with_pause(Duration::ZERO),
            http,
            yahoo: yahoo.trim_end_matches('/').to_owned(),
        }
    }
}

#[async_trait]
impl PriceSources for OpenPrices {
    async fn adjusted(&self, symbol: &str, from: Date, to: Date) -> Result<Series, String> {
        if !symbol
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '^' | '-'))
        {
            return Err("simbolo invalido".to_owned());
        }
        let period1 = (from - time::Duration::days(1)).midnight().assume_utc();
        let period2 = (to + time::Duration::days(2)).midnight().assume_utc();
        let url = format!(
            "{}/v8/finance/chart/{}",
            self.yahoo,
            symbol.replace('^', "%5E")
        );
        let response = self
            .http
            .get(url)
            .query(&[
                ("period1", period1.unix_timestamp().to_string()),
                ("period2", period2.unix_timestamp().to_string()),
                ("interval", "1d".to_owned()),
                ("events", "div,split".to_owned()),
            ])
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| format!("Yahoo indisponivel: {}", e.without_url()))?;
        if !response.status().is_success() {
            return Err(format!("Yahoo respondeu {}", response.status()));
        }
        let body = response
            .text()
            .await
            .map_err(|e| format!("Yahoo cortou a resposta: {}", e.without_url()))?;
        let series = parse_adjusted(&body)?;
        Ok(series
            .into_iter()
            .filter(|(d, _)| *d >= from && *d <= to)
            .collect())
    }

    async fn b3_index(&self, code: &'static str, from: Date, to: Date) -> Result<Series, String> {
        self.b3
            .levels(
                B3Index {
                    code,
                    first_year: 1994,
                },
                from,
                to,
            )
            .await
            .map_err(|e| e.to_string())
    }
}

#[derive(Deserialize)]
struct Envelope {
    chart: ChartBody,
}

#[derive(Deserialize)]
struct ChartBody {
    result: Option<Vec<ChartResult>>,
}

#[derive(Deserialize)]
struct ChartResult {
    #[serde(default)]
    meta: Meta,
    #[serde(default)]
    timestamp: Vec<i64>,
    indicators: Indicators,
}

#[derive(Deserialize, Default)]
struct Meta {
    #[serde(default)]
    gmtoffset: i32,
}

#[derive(Deserialize)]
struct Indicators {
    #[serde(default)]
    adjclose: Vec<AdjClose>,
}

#[derive(Deserialize)]
struct AdjClose {
    #[serde(default)]
    adjclose: Vec<Option<f64>>,
}

/// O fechamento ajustado por dia do pregão (no fuso da bolsa). Dia sem
/// negócio (`null`) fica de fora; resposta sem `adjclose` é erro.
pub fn parse_adjusted(body: &str) -> Result<Series, String> {
    let envelope: Envelope =
        serde_json::from_str(body).map_err(|e| format!("resposta do Yahoo ilegivel: {e}"))?;
    let result = envelope
        .chart
        .result
        .and_then(|r| r.into_iter().next())
        .ok_or_else(|| "Yahoo sem serie para o simbolo".to_owned())?;
    let offset = UtcOffset::from_whole_seconds(result.meta.gmtoffset).unwrap_or(UtcOffset::UTC);
    let closes = result
        .indicators
        .adjclose
        .into_iter()
        .next()
        .ok_or_else(|| "Yahoo sem adjclose".to_owned())?
        .adjclose;
    let mut out: Series = result
        .timestamp
        .iter()
        .zip(closes)
        .filter_map(|(at, close)| {
            let date = OffsetDateTime::from_unix_timestamp(*at)
                .ok()?
                .to_offset(offset)
                .date();
            let value = Decimal::try_from(close?).ok()?.round_dp(8);
            (value > Decimal::ZERO).then_some((date, value))
        })
        .collect();
    out.sort_by_key(|(d, _)| *d);
    out.dedup_by_key(|(d, _)| *d);
    Ok(out)
}

/// O índice em reais: cada fechamento × a PTAX de venda do mesmo dia (dia sem
/// PTAX fica de fora; a conta acha o dia mais perto que os dois têm).
pub fn in_reais(index: &Series, ptax: &BTreeMap<Date, Ptax>) -> Series {
    index
        .iter()
        .filter_map(|(d, v)| ptax.get(d).map(|p| (*d, (*v * p.sell).round_dp(8))))
        .collect()
}

/// A conta de um ETF da B3: acha o índice pelo nome do fundo, busca as
/// séries e calcula. `Err` só quando a fonte falha (o gravado fica).
pub async fn compute(
    sources: &dyn PriceSources,
    ptax: &BTreeMap<Date, Ptax>,
    trading_code: &str,
    fund_name: &str,
    today: Date,
) -> Result<TrackingRow, String> {
    let from = today - time::Duration::days(WINDOW_DAYS);
    let (code, label, index): (String, String, Series) = match index_for_name(fund_name) {
        IndexGuess::Unknown => return Ok(TrackingRow::problem(None, PROBLEM_UNKNOWN_INDEX)),
        IndexGuess::NotOpen(label) => {
            return Ok(TrackingRow::problem(Some(label), PROBLEM_INDEX_NOT_OPEN));
        }
        IndexGuess::B3(code, label) => (
            code.to_owned(),
            label.to_owned(),
            sources.b3_index(code, from, today).await?,
        ),
        IndexGuess::Sp500TotalReturn => {
            let raw = sources.adjusted(SP500_TR, from, today).await?;
            (
                SP500_TR_CODE.to_owned(),
                index_label(SP500_TR_CODE),
                in_reais(&raw, ptax),
            )
        }
    };
    let etf = sources
        .adjusted(&format!("{trading_code}.SA"), from, today)
        .await?;
    Ok(match price_tracking(&label, &etf, &index, today) {
        Some(tracking) if price_jump(&etf, tracking.from, tracking.to) => {
            TrackingRow::problem(Some(&code), PROBLEM_PRICE_JUMP)
        }
        Some(tracking) => TrackingRow {
            index_code: Some(code),
            tracking: Some(tracking),
            problem: None,
        },
        None => TrackingRow::problem(Some(&code), PROBLEM_SHORT_HISTORY),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::sync::Mutex;
    use time::macros::date;

    #[test]
    fn adjusted_closes_by_exchange_day() {
        // 02/01/2026 13:00 UTC = 10:00 em Brasília; o null fica de fora.
        let body = r#"{"chart":{"result":[{"meta":{"gmtoffset":-10800},
            "timestamp":[1767358800,1767445200,1767618000],
            "indicators":{"quote":[{"close":[10,11,12]}],"adjclose":[{"adjclose":[9.5,null,11.25]}]}}],"error":null}}"#;
        let series = parse_adjusted(body).unwrap();
        assert_eq!(
            series,
            vec![
                (date!(2026 - 01 - 02), dec!(9.5)),
                (date!(2026 - 01 - 05), dec!(11.25))
            ]
        );
        assert!(parse_adjusted(r#"{"chart":{"result":null}}"#).is_err());
        assert!(parse_adjusted(
            r#"{"chart":{"result":[{"timestamp":[1],"indicators":{"quote":[]}}]}}"#
        )
        .is_err());
    }

    #[test]
    fn the_index_in_reais_uses_the_same_day_ptax() {
        let index = vec![
            (date!(2026 - 01 - 02), dec!(100)),
            (date!(2026 - 01 - 03), dec!(101)),
        ];
        let ptax = BTreeMap::from([(
            date!(2026 - 01 - 02),
            Ptax {
                buy: dec!(5.0),
                sell: dec!(5.5),
            },
        )]);
        assert_eq!(
            in_reais(&index, &ptax),
            vec![(date!(2026 - 01 - 02), dec!(550))]
        );
    }

    struct Fake {
        series: Vec<(String, Series)>,
        asked: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl PriceSources for Fake {
        async fn adjusted(&self, symbol: &str, _: Date, _: Date) -> Result<Series, String> {
            self.asked.lock().unwrap().push(symbol.to_owned());
            self.series
                .iter()
                .find(|(s, _)| s == symbol)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| "fora do ar".to_owned())
        }
        async fn b3_index(&self, code: &'static str, _: Date, _: Date) -> Result<Series, String> {
            self.adjusted(code, date!(2026 - 01 - 01), date!(2026 - 01 - 01))
                .await
        }
    }

    fn year(start: Decimal, end: Decimal) -> Series {
        vec![(date!(2025 - 11 - 28), start), (date!(2026 - 11 - 30), end)]
    }

    #[tokio::test]
    async fn a_b3_index_fund_is_compared_by_closing_price() {
        let fake = Fake {
            series: vec![
                ("IBOV".into(), year(dec!(100), dec!(110))),
                ("TEST11.SA".into(), year(dec!(50), dec!(54.9))),
            ],
            asked: Mutex::new(Vec::new()),
        };
        let row = compute(
            &fake,
            &BTreeMap::new(),
            "TEST11",
            "FUNDO TESTE IBOVESPA FUNDO DE INDICE",
            date!(2026 - 12 - 01),
        )
        .await
        .unwrap();
        assert_eq!(row.index_code.as_deref(), Some("IBOV"));
        let t = row.tracking.unwrap();
        assert_eq!(t.etf_return, dec!(0.098));
        assert_eq!(t.index_return, dec!(0.1));
        assert_eq!(t.difference(), dec!(-0.002));
        assert_eq!(t.to, date!(2026 - 11 - 30));
    }

    #[tokio::test]
    async fn the_sp500_is_converted_by_ptax() {
        let ptax = BTreeMap::from([
            (
                date!(2025 - 11 - 28),
                Ptax {
                    buy: dec!(5),
                    sell: dec!(5),
                },
            ),
            (
                date!(2026 - 11 - 30),
                Ptax {
                    buy: dec!(5.5),
                    sell: dec!(5.5),
                },
            ),
        ]);
        let fake = Fake {
            series: vec![
                (SP500_TR.into(), year(dec!(100), dec!(100))),
                ("TEST11.SA".into(), year(dec!(10), dec!(10.95))),
            ],
            asked: Mutex::new(Vec::new()),
        };
        let row = compute(
            &fake,
            &ptax,
            "TEST11",
            "FUNDO TESTE S&P 500 FUNDO DE INDICE",
            date!(2026 - 12 - 01),
        )
        .await
        .unwrap();
        assert_eq!(row.index_code.as_deref(), Some("SP500TR"));
        let t = row.tracking.unwrap();
        assert_eq!(t.index_return, dec!(0.1));
        assert_eq!(t.difference(), dec!(-0.005));
    }

    #[tokio::test]
    async fn an_unadjusted_split_is_not_a_tracking_gap() {
        // Desdobramento de 1 para 10 que a fonte não ajustou: −90% num dia.
        let fake = Fake {
            series: vec![
                ("IBOV".into(), year(dec!(100), dec!(110))),
                (
                    "SPLT11.SA".into(),
                    vec![
                        (date!(2025 - 11 - 28), dec!(100)),
                        (date!(2026 - 06 - 01), dec!(105)),
                        (date!(2026 - 06 - 02), dec!(10.6)),
                        (date!(2026 - 11 - 30), dec!(11)),
                    ],
                ),
            ],
            asked: Mutex::new(Vec::new()),
        };
        let row = compute(
            &fake,
            &BTreeMap::new(),
            "SPLT11",
            "FUNDO TESTE IBOVESPA",
            date!(2026 - 12 - 01),
        )
        .await
        .unwrap();
        assert_eq!(row.problem, Some(PROBLEM_PRICE_JUMP));
        assert_eq!(row.tracking, None);
        assert_eq!(row.index_code.as_deref(), Some("IBOV"));
    }

    #[tokio::test]
    async fn closed_or_unknown_index_and_short_history_have_a_reason() {
        let fake = Fake {
            series: vec![
                ("IBOV".into(), year(dec!(100), dec!(110))),
                ("NEW11.SA".into(), vec![(date!(2026 - 11 - 30), dec!(10))]),
            ],
            asked: Mutex::new(Vec::new()),
        };
        let today = date!(2026 - 12 - 01);
        let closed = compute(
            &fake,
            &BTreeMap::new(),
            "IMAB11",
            "FUNDO TESTE IMA-B FUNDO DE INDICE",
            today,
        )
        .await
        .unwrap();
        assert_eq!(closed.problem, Some(PROBLEM_INDEX_NOT_OPEN));
        let unknown = compute(
            &fake,
            &BTreeMap::new(),
            "XPTO11",
            "FUNDO TESTE QUALQUER",
            today,
        )
        .await
        .unwrap();
        assert_eq!(unknown.problem, Some(PROBLEM_UNKNOWN_INDEX));
        let short = compute(
            &fake,
            &BTreeMap::new(),
            "NEW11",
            "FUNDO NOVO IBOVESPA",
            today,
        )
        .await
        .unwrap();
        assert_eq!(short.problem, Some(PROBLEM_SHORT_HISTORY));
        assert!(fake.asked.lock().unwrap().iter().all(|s| s != "IMAB11.SA"));
        // A fonte fora do ar é erro (o gravado fica), não "sem conta".
        assert!(
            compute(&fake, &BTreeMap::new(), "OFF11", "FUNDO IBOVESPA", today)
                .await
                .is_err()
        );
    }
}
