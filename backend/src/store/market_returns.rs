//! O retorno no período do Rastreador no Postgres (migração 0075): o de cada
//! papel (`market_returns`) e o dos índices de referência
//! (`market_benchmark_returns`). Regra pura em `domain::returns`; quem
//! calcula é a tarefa do mercado (`crate::market::returns`), na mesma
//! transação que troca a tabela do Rastreador: quem lê nunca vê a tabela de
//! um pregão com o retorno de outro.
//!
//! `gaps` é um objeto JSON da medida para o motivo, só com as medidas sem
//! número: `{"total_return": "no_dividend_data"}`.

use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection, Postgres, QueryBuilder};
use time::{Date, OffsetDateTime};

use super::market::{lock, write_market_screen};
use super::{Store, StoreError};
use crate::domain::income::today_in_brazil;
use crate::domain::market::ScreenRow;
use crate::domain::returns::{
    b3_coverage, AssetReturn, BenchmarkReturn, DividendSource, Gap, Measure, PaidDividend,
    ReturnPeriod, Trade, Window,
};
use crate::history::IndexCode;

/// O retorno de um papel num período, com o papel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketReturn {
    pub symbol: String,
    /// O ISIN da série do papel do universo; `None` no ETF (lido pelo
    /// ticker, de `etf_sessions`).
    pub isin: Option<String>,
    pub value: AssetReturn,
}

/// O retorno de um índice de referência num período.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketBenchmarkReturn {
    pub benchmark: IndexCode,
    pub value: BenchmarkReturn,
}

/// O que um refazer grava: os retornos de todos os papéis e de todos os
/// índices, nos períodos calculados.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReturnsSnapshot {
    pub assets: Vec<MarketReturn>,
    pub benchmarks: Vec<MarketBenchmarkReturn>,
}

fn gaps_json(gaps: &BTreeMap<Measure, Gap>) -> serde_json::Value {
    let map: serde_json::Map<String, serde_json::Value> = gaps
        .iter()
        .map(|(m, g)| (m.column().to_owned(), g.as_str().into()))
        .collect();
    serde_json::Value::Object(map)
}

/// Os proventos que a conta usou, em `dividend_items` (migração 0080): datas
/// em ISO e valores em texto (o `numeric` sem perder casa).
fn dividend_items_json(items: &[PaidDividend]) -> serde_json::Value {
    let day = |d: Option<Date>| d.map(|d| d.to_string());
    items
        .iter()
        .map(|d| {
            serde_json::json!({
                "source": d.source.as_str(),
                "label": d.label,
                "record_date": day(d.record_date),
                "ex_date": d.ex_date.to_string(),
                "rate": d.rate.to_string(),
                "amount": d.amount.to_string(),
                "pay_date": day(d.pay_date),
            })
        })
        .collect()
}

/// A lista guardada em `dividend_items`; `None` com algum item ilegível (a
/// lista pela metade não diz de onde veio a soma).
fn dividend_items_of(value: &serde_json::Value) -> Option<Vec<PaidDividend>> {
    let iso = time::macros::format_description!("[year]-[month]-[day]");
    let day = |v: &serde_json::Value| v.as_str().and_then(|s| Date::parse(s, &iso).ok());
    let decimal = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<Decimal>().ok());
    value
        .as_array()?
        .iter()
        .map(|item| {
            Some(PaidDividend {
                source: DividendSource::parse(item.get("source")?.as_str()?)?,
                label: item.get("label")?.as_str().map(str::to_owned),
                record_date: day(item.get("record_date")?),
                ex_date: day(item.get("ex_date")?)?,
                rate: decimal(item.get("rate")?)?.normalize(),
                amount: decimal(item.get("amount")?)?.normalize(),
                pay_date: day(item.get("pay_date")?),
            })
        })
        .collect()
}

/// Os motivos guardados em `gaps` (medida desconhecida fica de fora).
pub(super) fn gaps_of(value: &serde_json::Value) -> BTreeMap<Measure, Gap> {
    value
        .as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(m, g)| Some((Measure::parse(m)?, Gap::parse(g.as_str()?)?)))
                .collect()
        })
        .unwrap_or_default()
}

/// Os períodos que a troca apaga: só os calculados todo dia (um ano fechado,
/// quando existir, fica).
fn daily_periods() -> Vec<&'static str> {
    ReturnPeriod::ALL.iter().map(|p| p.as_str()).collect()
}

async fn write_returns(
    conn: &mut PgConnection,
    returns: &ReturnsSnapshot,
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    let periods = daily_periods();
    sqlx::query("delete from market_returns where period = any($1)")
        .bind(&periods)
        .execute(&mut *conn)
        .await?;
    sqlx::query("delete from market_benchmark_returns where period = any($1)")
        .bind(&periods)
        .execute(&mut *conn)
        .await?;
    for chunk in returns.assets.chunks(200) {
        let mut builder: QueryBuilder<Postgres> = QueryBuilder::new(
            "insert into market_returns (symbol, isin, period, base_date, end_date, \
             base_price_date, base_close, price_date, close, split_factor, dividends, \
             dividend_items, price_return, total_return, gaps, computed_at) ",
        );
        builder.push_values(chunk, |mut b, row| {
            let v = &row.value;
            b.push_bind(row.symbol.clone())
                .push_bind(row.isin.clone())
                .push_bind(v.window.period.as_str())
                .push_bind(v.window.base_date)
                .push_bind(v.window.end_date)
                .push_bind(v.base_price_date)
                .push_bind(v.base_close)
                .push_bind(v.price_date)
                .push_bind(v.close)
                .push_bind(v.split_factor)
                .push_bind(v.dividends)
                .push_bind(
                    v.dividend_items
                        .as_deref()
                        .map(|items| sqlx::types::Json(dividend_items_json(items))),
                )
                .push_bind(v.price_return)
                .push_bind(v.total_return)
                .push_bind(sqlx::types::Json(gaps_json(&v.gaps)))
                .push_bind(now);
        });
        builder.build().execute(&mut *conn).await?;
    }
    if !returns.benchmarks.is_empty() {
        let mut builder: QueryBuilder<Postgres> = QueryBuilder::new(
            "insert into market_benchmark_returns (benchmark, period, base_date, end_date, \
             value_as_of, total_return, gap, computed_at) ",
        );
        builder.push_values(&returns.benchmarks, |mut b, row| {
            let v = &row.value;
            b.push_bind(row.benchmark.as_str())
                .push_bind(v.window.period.as_str())
                .push_bind(v.window.base_date)
                .push_bind(v.window.end_date)
                .push_bind(v.value_as_of)
                .push_bind(v.total_return)
                .push_bind(v.gap.map(Gap::as_str))
                .push_bind(now);
        });
        builder.build().execute(&mut *conn).await?;
    }
    Ok(())
}

#[derive(FromRow)]
struct ReturnRow {
    symbol: String,
    isin: Option<String>,
    period: String,
    base_date: Date,
    end_date: Date,
    base_price_date: Option<Date>,
    base_close: Option<Decimal>,
    price_date: Option<Date>,
    close: Option<Decimal>,
    split_factor: Option<Decimal>,
    dividends: Option<Decimal>,
    dividend_items: Option<sqlx::types::Json<serde_json::Value>>,
    price_return: Option<Decimal>,
    total_return: Option<Decimal>,
    gaps: sqlx::types::Json<serde_json::Value>,
}

impl ReturnRow {
    fn into_return(self) -> Option<MarketReturn> {
        let period = ReturnPeriod::parse(&self.period)?;
        Some(MarketReturn {
            symbol: self.symbol,
            isin: self.isin,
            value: AssetReturn {
                window: Window {
                    period,
                    base_date: self.base_date,
                    end_date: self.end_date,
                },
                base_price_date: self.base_price_date,
                base_close: self.base_close.map(|d| d.normalize()),
                price_date: self.price_date,
                close: self.close.map(|d| d.normalize()),
                split_factor: self.split_factor.map(|d| d.normalize()),
                dividends: self.dividends.map(|d| d.normalize()),
                dividend_items: self
                    .dividend_items
                    .and_then(|items| dividend_items_of(&items.0)),
                price_return: self.price_return.map(|d| d.normalize()),
                total_return: self.total_return.map(|d| d.normalize()),
                gaps: gaps_of(&self.gaps.0),
            },
        })
    }
}

#[derive(FromRow)]
struct BenchmarkRow {
    benchmark: String,
    period: String,
    base_date: Date,
    end_date: Date,
    value_as_of: Option<Date>,
    total_return: Option<Decimal>,
    gap: Option<String>,
}

impl BenchmarkRow {
    fn into_return(self) -> Option<MarketBenchmarkReturn> {
        Some(MarketBenchmarkReturn {
            benchmark: IndexCode::parse(&self.benchmark)?,
            value: BenchmarkReturn {
                window: Window {
                    period: ReturnPeriod::parse(&self.period)?,
                    base_date: self.base_date,
                    end_date: self.end_date,
                },
                value_as_of: self.value_as_of,
                total_return: self.total_return.map(|d| d.normalize()),
                gap: self.gap.as_deref().and_then(Gap::parse),
            },
        })
    }
}

/// Os retornos guardados de um período, por símbolo, numa conexão dada (a do
/// pool ou a da leitura de uma vez só, `store::market_snapshot`).
pub(super) async fn returns(
    conn: &mut PgConnection,
    period: ReturnPeriod,
    symbols: &[String],
) -> Result<HashMap<String, MarketReturn>, StoreError> {
    let rows: Vec<ReturnRow> = sqlx::query_as(
        "select symbol, isin, period, base_date, end_date, base_price_date, base_close,
                price_date, close, split_factor, dividends, dividend_items, price_return,
                total_return, gaps
         from market_returns where period = $1 and symbol = any($2)",
    )
    .bind(period.as_str())
    .bind(symbols)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(ReturnRow::into_return)
        .map(|r| (r.symbol.clone(), r))
        .collect())
}

/// Os retornos guardados dos índices de referência num período, numa
/// conexão dada.
pub(super) async fn benchmark_returns(
    conn: &mut PgConnection,
    period: ReturnPeriod,
) -> Result<Vec<MarketBenchmarkReturn>, StoreError> {
    let rows: Vec<BenchmarkRow> = sqlx::query_as(
        "select benchmark, period, base_date, end_date, value_as_of, total_return, gap
         from market_benchmark_returns where period = $1 order by benchmark",
    )
    .bind(period.as_str())
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(BenchmarkRow::into_return)
        .collect())
}

impl Store {
    /// Troca a tabela do Rastreador e os retornos no período numa transação
    /// só (o `replace_market_screen` com os retornos).
    pub async fn replace_market_screen_and_returns(
        &self,
        rows: &[ScreenRow],
        returns: &ReturnsSnapshot,
        session: Option<Date>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, "screen").await?;
        write_market_screen(&mut tx, rows, session, now).await?;
        write_returns(&mut tx, returns, now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Os retornos guardados de um período, por símbolo (os que não estão
    /// guardados ficam de fora).
    pub async fn market_returns(
        &self,
        period: ReturnPeriod,
        symbols: &[String],
    ) -> Result<HashMap<String, MarketReturn>, StoreError> {
        returns(&mut *self.pool.acquire().await?, period, symbols).await
    }

    /// Os retornos guardados dos índices de referência num período.
    pub async fn market_benchmark_returns(
        &self,
        period: ReturnPeriod,
    ) -> Result<Vec<MarketBenchmarkReturn>, StoreError> {
        benchmark_returns(&mut *self.pool.acquire().await?, period).await
    }

    /// Os fechamentos de cada ISIN desde `from`, em ordem de data (`None`: só
    /// o fracionário negociou). Pelo ISIN, não pelo ticker: o ticker pode
    /// mudar. Dois tickers do mesmo ISIN no mesmo pregão (a troca de ticker)
    /// dão um só, o com fechamento.
    pub async fn market_closes_by_isin(
        &self,
        isins: &[String],
        from: Date,
    ) -> Result<HashMap<String, Vec<Trade>>, StoreError> {
        let rows: Vec<(String, Date, Option<Decimal>)> = sqlx::query_as(
            "select distinct on (isin, trade_date) isin, trade_date, close
               from market_quotes where isin = any($1) and trade_date >= $2
              order by isin, trade_date, close desc nulls last",
        )
        .bind(isins)
        .bind(from)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<Trade>> = HashMap::new();
        for (isin, date, close) in rows {
            out.entry(isin)
                .or_default()
                .push((date, close.map(|c| c.normalize())));
        }
        Ok(out)
    }

    /// Os ETFs da B3 com fechamento guardado desde `from` (`etf_sessions`).
    pub async fn etf_symbols_since(&self, from: Date) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar(
            "select distinct symbol from etf_sessions
              where trade_date >= $1 and close is not null order by symbol",
        )
        .bind(from)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Os fechamentos de cada ETF desde `from`, em ordem de data (`None`: sem
    /// negócio no lote padrão). Pelo ticker: o ETF fica fora do universo.
    pub async fn etf_closes(
        &self,
        symbols: &[String],
        from: Date,
    ) -> Result<HashMap<String, Vec<Trade>>, StoreError> {
        let rows: Vec<(String, Date, Option<Decimal>)> = sqlx::query_as(
            "select symbol, trade_date, close from etf_sessions
              where symbol = any($1) and trade_date >= $2
              order by symbol, trade_date",
        )
        .bind(symbols)
        .bind(from)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<Trade>> = HashMap::new();
        for (symbol, date, close) in rows {
            out.entry(symbol)
                .or_default()
                .push((date, close.map(|c| c.normalize())));
        }
        Ok(out)
    }

    /// Os emissores já lidos na B3 e desde que data com os proventos
    /// guardados cobrem tudo: a cobertura somada das leituras seguidas
    /// (`dividends_since`, `domain::returns::extend_b3_coverage`); no emissor
    /// que uma versão anterior gravou sem ela, a conta de uma leitura só
    /// (`domain::returns::b3_coverage`: a data com mais antiga guardada, de
    /// qualquer ISIN dele, e o dia da última leitura).
    pub async fn market_dividend_coverage(
        &self,
        issuers: &[String],
    ) -> Result<HashMap<String, Date>, StoreError> {
        let rows: Vec<(String, Option<Date>, Option<Date>, OffsetDateTime)> = sqlx::query_as(
            "select i.issuer, i.dividends_since, min(d.record_date), i.fetched_at
               from market_issuers i
               left join market_dividends d on d.issuer = i.issuer
              where i.issuer = any($1) and i.fetched_at is not null
              group by i.issuer, i.dividends_since, i.fetched_at",
        )
        .bind(issuers)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(issuer, since, oldest, fetched_at)| {
                let since =
                    since.unwrap_or_else(|| b3_coverage(oldest, today_in_brazil(fetched_at)));
                (issuer, since)
            })
            .collect())
    }

    /// Se os retornos dos índices estão atrás do que está guardado: nenhum
    /// calculado ainda, ou um índice com dado mais novo que o usado, dentro
    /// da janela (no CDI, a taxa de um dia rende até o pregão seguinte: a
    /// taxa do dia em que o cálculo parou já é nova).
    pub async fn market_returns_behind(&self) -> Result<bool, StoreError> {
        let behind: bool = sqlx::query_scalar(
            "select not exists (select 1 from market_benchmark_returns)
                 or exists (
                     select 1 from market_benchmark_returns b
                     join index_history h on h.code = b.benchmark
                     where h.date > b.base_date
                       and case when b.benchmark = 'cdi'
                                then h.date < b.end_date
                                     and (b.value_as_of is null or h.date >= b.value_as_of)
                                else h.date <= b.end_date
                                     and (b.value_as_of is null or h.date > b.value_as_of)
                           end)",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(behind)
    }
}
