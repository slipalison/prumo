//! Fechamento diário pelo `chart` do Yahoo:
//! `GET /v8/finance/chart/{symbol}?period1=..&period2=..&interval=1d`.
//!
//! Medido com `curl` em 25/11/2026 (`^BVSP` e `KNRI11.SA`):
//!
//! - `timestamp[i]` é a abertura do pregão em segundos Unix; a data do pregão
//!   é a do horário da bolsa (`meta.gmtoffset`, −10800 na B3);
//! - `indicators.quote[0].close[i]` é o fechamento (ajustado só por
//!   desdobramento); `indicators.adjclose[0].adjclose[i]` desconta também os
//!   proventos. O Prumo guarda o **`close`** — ver `docs/desempenho.md`;
//! - o pregão de hoje vem com o preço do momento, e pode haver `null` em dia
//!   sem negócio: os dois ficam de fora;
//! - símbolo inexistente responde `404` com `{"chart":{"result":null,...}}`.
//!
//! Com `events=split` (medido com `curl` em 25/11/2026, `AAPL` e `ITSA4.SA`):
//!
//! - `events.splits` traz cada evento com `date` (abertura do pregão do dia
//!   do evento), `numerator` e `denominator` (`4:1`; a bonificação da B3 vem
//!   como desdobramento, `105:100`);
//! - o `close` de **todos** os dias antes do evento já vem dividido pelo fator,
//!   mas o evento só aparece se cair dentro de `period1..period2`. Por isso o
//!   pedido vai sempre até hoje: só assim os eventos depois da janela, que
//!   ajustaram os preços dela, vêm junto.
//!
//! `indicators.quote[0].volume[i]` é a quantidade de cotas negociadas no
//! pregão, ajustada por desdobramento como o `close` (medido com `curl` em
//! 27/11/2026, `MXRF11.SA`: nenhum `null` de volume em dia com fechamento). O
//! produto dos dois é o **volume financeiro** do pregão, e não muda com o
//! ajuste (o preço cai pelo fator e a quantidade sobe pelo mesmo fator): é o
//! que o Prumo guarda (`docs/fundamentos.md`, liquidez média diária).
//!
//! O cliente devolve o fechamento **real** do dia (o que se pagava naquele
//! dia), com o ajuste desfeito — ver `docs/desempenho.md`.
//!
//! A busca sob demanda ([`YahooHistory::full_chart`]) pede `events=split,div`
//! (medido com `curl` em 14/12/2026, `MSFT` e `BTC-USD`): `events.dividends`
//! traz cada provento com `date` (a abertura do pregão da data ex) e `amount`
//! (bruto, por cota, no pé de hoje do desdobramento, como o `close`: o
//! cliente desfaz o ajuste dos dois), e `meta.currency` a moeda do símbolo. O `range=max` devolve barras
//! trimestrais (`dataGranularity: 3mo`); com `period1` antes do primeiro
//! pregão e `interval=1d`, vem cada pregão (IBM desde 1962, `period1`
//! negativo).

use std::time::Duration;

use rust_decimal::Decimal;
use serde::Deserialize;
use time::{Date, OffsetDateTime, UtcOffset};

use super::{Chart, FullChart, HistoryError, Series};
use crate::domain::retro::unadjust_splits;

pub struct YahooHistory {
    http: reqwest::Client,
    base: String,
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
    meta: Meta,
    #[serde(default)]
    timestamp: Vec<i64>,
    indicators: Indicators,
    #[serde(default)]
    events: Option<Events>,
}

#[derive(Deserialize)]
struct Events {
    /// Chave = o mesmo `date` em texto.
    #[serde(default)]
    splits: std::collections::BTreeMap<String, Split>,
    /// Só com `events=div`.
    #[serde(default)]
    dividends: std::collections::BTreeMap<String, Dividend>,
}

#[derive(Deserialize)]
struct Dividend {
    date: i64,
    amount: f64,
}

#[derive(Deserialize)]
struct Split {
    date: i64,
    numerator: f64,
    denominator: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    #[serde(default)]
    gmtoffset: i32,
    current_trading_period: Option<TradingPeriods>,
    #[serde(default)]
    currency: Option<String>,
}

#[derive(Deserialize)]
struct TradingPeriods {
    regular: Option<TradingPeriod>,
}

#[derive(Deserialize)]
struct TradingPeriod {
    end: i64,
}

#[derive(Deserialize)]
struct Indicators {
    #[serde(default)]
    quote: Vec<QuoteSeries>,
}

#[derive(Deserialize)]
struct QuoteSeries {
    #[serde(default)]
    close: Vec<Option<f64>>,
    #[serde(default)]
    volume: Vec<Option<f64>>,
}

impl YahooHistory {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, "https://query1.finance.yahoo.com")
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    /// Fechamentos reais de `from` a `to`, inclusive (o ajuste de
    /// desdobramento desfeito). O pregão que ainda não fechou fica de fora: o
    /// preço dele muda até o fim do dia.
    pub async fn closes(&self, symbol: &str, from: Date, to: Date) -> Result<Series, HistoryError> {
        self.closes_at(symbol, from, to, OffsetDateTime::now_utc())
            .await
    }

    /// [`YahooHistory::closes`] com o relógio dado (para teste).
    pub async fn closes_at(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
        now: OffsetDateTime,
    ) -> Result<Series, HistoryError> {
        Ok(self.closes_and_splits_at(symbol, from, to, now).await?.0)
    }

    /// Os fechamentos reais (como em [`YahooHistory::closes`]) e os
    /// desdobramentos do mesmo pedido, com a data do evento e o fator (cotas
    /// novas por cota antiga). O comparador guarda os eventos para medir o
    /// retorno de um ativo na base de hoje.
    pub async fn closes_and_splits(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<(Series, Vec<(Date, Decimal)>), HistoryError> {
        self.closes_and_splits_at(symbol, from, to, OffsetDateTime::now_utc())
            .await
    }

    /// [`YahooHistory::closes_and_splits`] com o relógio dado (para teste).
    pub async fn closes_and_splits_at(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
        now: OffsetDateTime,
    ) -> Result<(Series, Vec<(Date, Decimal)>), HistoryError> {
        let chart = self.chart_at(symbol, from, to, now).await?;
        Ok((chart.closes, chart.splits))
    }

    /// Os fechamentos reais, os desdobramentos e o volume financeiro de cada
    /// pregão (o mesmo pedido de [`YahooHistory::closes_and_splits`]).
    pub async fn chart(&self, symbol: &str, from: Date, to: Date) -> Result<Chart, HistoryError> {
        self.chart_at(symbol, from, to, OffsetDateTime::now_utc())
            .await
    }

    /// [`YahooHistory::chart`] com o relógio dado (para teste).
    pub async fn chart_at(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
        now: OffsetDateTime,
    ) -> Result<Chart, HistoryError> {
        let result = self
            .request(symbol, (from, to), now, ("split", "1d"))
            .await?;
        Ok(read(result, from, to, now).chart)
    }

    /// O [`YahooHistory::chart`] com os proventos e a moeda, no mesmo pedido
    /// (`events=split,div`): a busca sob demanda.
    pub async fn full_chart(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<FullChart, HistoryError> {
        self.full_chart_at(symbol, from, to, OffsetDateTime::now_utc())
            .await
    }

    /// [`YahooHistory::full_chart`] com o relógio dado (para teste).
    pub async fn full_chart_at(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
        now: OffsetDateTime,
    ) -> Result<FullChart, HistoryError> {
        let result = self
            .request(symbol, (from, to), now, ("split,div", "1d"))
            .await?;
        Ok(read(result, from, to, now))
    }

    /// Só os desdobramentos de `from` até hoje (a data do evento e o fator,
    /// cotas novas por cota antiga), num pedido leve: barras mensais
    /// (`interval=1mo`), que trazem os mesmos eventos com a data do dia
    /// (medido com `curl` em 14/12/2026, `MGLU3.SA`: os cinco eventos de 2017
    /// a 2025, ~380 barras). O histórico da B3 completa a lista dela com eles
    /// (`b3_history`).
    pub async fn splits(
        &self,
        symbol: &str,
        from: Date,
    ) -> Result<Vec<(Date, Decimal)>, HistoryError> {
        let now = OffsetDateTime::now_utc();
        let result = self
            .request(symbol, (from, now.date()), now, ("split", "1mo"))
            .await?;
        let offset = UtcOffset::from_whole_seconds(result.meta.gmtoffset).unwrap_or(UtcOffset::UTC);
        let mut splits = splits_of(result.events.map(|e| e.splits).unwrap_or_default(), offset);
        splits.sort_by_key(|(date, _)| *date);
        Ok(splits)
    }

    /// O pedido ao `chart`, de `from` a `to` (com margem) e até hoje, com os
    /// eventos e o intervalo das barras pedidos.
    async fn request(
        &self,
        symbol: &str,
        (from, to): (Date, Date),
        now: OffsetDateTime,
        (events, interval): (&str, &str),
    ) -> Result<ChartResult, HistoryError> {
        let unavailable = |e: &dyn std::fmt::Display| HistoryError::Unavailable(e.to_string());
        // Margem de um dia nas pontas: a data do pregão é no fuso da bolsa.
        let period1 = (from - time::Duration::days(1)).midnight().assume_utc();
        // Até hoje, nem que a janela acabe antes: os desdobramentos depois dela
        // só vêm se estiverem no período pedido.
        let period2 = (to + time::Duration::days(2))
            .max(now.date() + time::Duration::days(1))
            .midnight()
            .assume_utc();
        let url = format!(
            "{}/v8/finance/chart/{}",
            self.base,
            urlencoding_path(symbol)
        );
        let response = self
            .http
            .get(url)
            .query(&[
                ("period1", period1.unix_timestamp().to_string()),
                ("period2", period2.unix_timestamp().to_string()),
                ("interval", interval.to_owned()),
                ("events", events.to_owned()),
            ])
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| unavailable(&e))?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(HistoryError::NotFound);
        }
        let envelope: Envelope = response
            .error_for_status()
            .map_err(|e| unavailable(&e))?
            .json()
            .await
            .map_err(|e| unavailable(&e))?;
        envelope
            .chart
            .result
            .and_then(|r| r.into_iter().next())
            .ok_or(HistoryError::NotFound)
    }
}

/// O dia do calendário da bolsa de um instante Unix.
fn exchange_date(at: i64, offset: UtcOffset) -> Option<Date> {
    Some(
        OffsetDateTime::from_unix_timestamp(at)
            .ok()?
            .to_offset(offset)
            .date(),
    )
}

/// A resposta lida: os fechamentos reais de `from` a `to` (sem o pregão
/// aberto), os desdobramentos, o volume financeiro, os proventos reais (o
/// valor por cota do dia, com o ajuste desfeito como no fechamento) de `from`
/// a `to` e a moeda.
fn read(result: ChartResult, from: Date, to: Date, now: OffsetDateTime) -> FullChart {
    let offset = UtcOffset::from_whole_seconds(result.meta.gmtoffset).unwrap_or(UtcOffset::UTC);
    let open = open_session(result.meta.current_trading_period, offset, now);
    let quote = result.indicators.quote.into_iter().next();
    let (closes, traded) = bars(&result.timestamp, quote, offset, (from, to), open);
    let (splits, dividends) = result
        .events
        .map(|e| (e.splits, e.dividends))
        .unwrap_or_default();
    let splits = splits_of(splits, offset);
    let dividends = unadjust_splits(&dividends_of(dividends, offset, (from, to)), &splits);
    FullChart {
        chart: Chart {
            closes: unadjust_splits(&closes, &splits),
            splits,
            traded,
        },
        dividends,
        currency: result
            .meta
            .currency
            .map(|c| c.trim().to_uppercase())
            .filter(|c| !c.is_empty()),
    }
}

/// O dia do pregão em andamento: o último negócio é anterior ao fim do pregão
/// regular de hoje, e o "fechamento" dele ainda é o preço do momento.
fn open_session(
    periods: Option<TradingPeriods>,
    offset: UtcOffset,
    now: OffsetDateTime,
) -> Option<Date> {
    let regular = periods?.regular?;
    let end = OffsetDateTime::from_unix_timestamp(regular.end).ok()?;
    (now < end).then(|| end.to_offset(offset).date())
}

/// Os fechamentos (ajustados por desdobramento, como a fonte dá) e o volume
/// financeiro de cada pregão de `window`, menos o pregão aberto. O volume só
/// entra com o fechamento do mesmo pregão.
fn bars(
    timestamps: &[i64],
    quote: Option<QuoteSeries>,
    offset: UtcOffset,
    (from, to): (Date, Date),
    open: Option<Date>,
) -> (Series, Series) {
    let (closes, volumes) = quote.map(|q| (q.close, q.volume)).unwrap_or_default();
    let mut bars: Vec<(Date, Decimal, Option<Decimal>)> = timestamps
        .iter()
        .zip(closes)
        .enumerate()
        .filter_map(|(i, (at, close))| {
            let date = exchange_date(*at, offset)?;
            let raw = Decimal::try_from(close?).ok()?;
            let close = raw.round_dp(8);
            let traded = volumes
                .get(i)
                .copied()
                .flatten()
                .and_then(|v| Decimal::try_from(v).ok())
                .filter(|v| *v >= Decimal::ZERO)
                .map(|v| (v * raw).round_dp(2));
            (close > Decimal::ZERO && date >= from && date <= to && Some(date) != open)
                .then_some((date, close, traded))
        })
        .collect();
    bars.sort_by_key(|(date, _, _)| *date);
    bars.dedup_by_key(|(date, _, _)| *date);
    let closes: Series = bars.iter().map(|(d, c, _)| (*d, *c)).collect();
    let traded: Series = bars
        .iter()
        .filter_map(|(d, _, t)| t.map(|t| (*d, t)))
        .collect();
    (closes, traded)
}

/// Os desdobramentos: a data do evento e o fator (cotas novas por cota
/// antiga).
fn splits_of(
    splits: std::collections::BTreeMap<String, Split>,
    offset: UtcOffset,
) -> Vec<(Date, Decimal)> {
    splits
        .into_values()
        .filter_map(|split| {
            let date = exchange_date(split.date, offset)?;
            let denominator = Decimal::try_from(split.denominator)
                .ok()
                .filter(|d| *d > Decimal::ZERO)?;
            Some((date, Decimal::try_from(split.numerator).ok()? / denominator))
        })
        .collect()
}

/// Os proventos por cota de `window`, na data ex. Dois no mesmo dia
/// (dividendo e JCP) viram um, somados; valor zero ou ilegível fica de fora.
fn dividends_of(
    dividends: std::collections::BTreeMap<String, Dividend>,
    offset: UtcOffset,
    (from, to): (Date, Date),
) -> Series {
    let mut paid: std::collections::BTreeMap<Date, Decimal> = std::collections::BTreeMap::new();
    for dividend in dividends.into_values() {
        let date = exchange_date(dividend.date, offset).filter(|d| *d >= from && *d <= to);
        let amount = Decimal::try_from(dividend.amount)
            .ok()
            .map(|a| a.round_dp(8))
            .filter(|a| *a > Decimal::ZERO);
        if let (Some(date), Some(amount)) = (date, amount) {
            *paid.entry(date).or_insert(Decimal::ZERO) += amount;
        }
    }
    paid.into_iter().collect()
}

/// `^BVSP` e `USDBRL=X` no caminho: só `^` e `=` precisam de escape aqui.
fn urlencoding_path(symbol: &str) -> String {
    symbol.replace('^', "%5E").replace('=', "%3D")
}
