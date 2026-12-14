//! O histórico para simulação fora das ações e fundos da B3, no banco
//! (migração 0084), e a leitura que a simulação usa.
//!
//! - **Tesouro Direto** (`treasury_history`): todos os títulos, inclusive os
//!   vencidos, um dia por linha, com os preços e as taxas da manhã. Gravado
//!   pela carga do CSV ([`crate::treasury::archive`]).
//! - **Busca sob demanda** (`price_demands`, `dividend_archive`): o que o Yahoo
//!   disse de um símbolo dos EUA ou cripto que alguém pediu
//!   ([`crate::history::on_demand`]). O fechamento mora em `price_history`,
//!   como o de qualquer símbolo.
//! - **A leitura** ([`Store::daily_series`]): a série diária de um título, de
//!   um índice, do dólar ou de um símbolo num intervalo, com a unidade (moeda
//!   ou taxa) e o que está guardado ([`Coverage`]).

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::{Date, OffsetDateTime};

use super::{Store, StoreError};
use crate::domain::history_archive::{
    ArchiveSummary, Coverage, DemandState, TreasuryDay, TreasuryRow,
};
use crate::domain::price_history::add_years;
use crate::domain::retro::unadjust_splits;
use crate::domain::treasury::Bond;
use crate::history::{IndexCode, IndexSource, Series};

/// A chave da linha de `treasury_history_loads`.
const TREASURY_SOURCE: &str = "tesouro_transparente";

/// Quantos anos o histórico de proventos da estimativa de renda cobre (o
/// `range=10y` de `crate::dividends`).
const DIVIDEND_WINDOW_YEARS: i32 = 10;

/// Desde quando os proventos de um símbolo estão todos guardados.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividendCoverage {
    /// Todo o histórico da fonte (a busca sob demanda completa).
    All,
    /// Desde a data (a janela da estimativa de renda).
    Since(Date),
    /// Nunca buscados: nenhum provento conhecido.
    Unknown,
}

/// O que a fonte disse do arquivo do Tesouro: as marcas do GET condicional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveFile {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// A carga do CSV do Tesouro (`treasury_history_loads`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveLoad {
    /// As marcas do arquivo da última carga completa.
    pub file: ArchiveFile,
    /// A última vez que a tarefa olhou a fonte (com ou sem arquivo novo).
    pub checked_at: OffsetDateTime,
    /// Quando a última carga completa terminou.
    pub loaded_at: Option<OffsetDateTime>,
    pub first_date: Option<Date>,
    pub last_date: Option<Date>,
    pub bonds: Option<i32>,
    pub rows: Option<i32>,
}

#[derive(FromRow)]
struct LoadRow {
    etag: Option<String>,
    last_modified: Option<String>,
    checked_at: OffsetDateTime,
    loaded_at: Option<OffsetDateTime>,
    first_date: Option<Date>,
    last_date: Option<Date>,
    bonds: Option<i32>,
    rows: Option<i32>,
}

#[derive(FromRow)]
struct DayRow {
    date: Date,
    buy_rate: Option<Decimal>,
    sell_rate: Option<Decimal>,
    buy_price: Option<Decimal>,
    sell_price: Option<Decimal>,
    base_price: Option<Decimal>,
}

impl From<DayRow> for TreasuryDay {
    fn from(row: DayRow) -> Self {
        TreasuryDay {
            date: row.date,
            buy_rate: row.buy_rate.map(|d| d.normalize()),
            sell_rate: row.sell_rate.map(|d| d.normalize()),
            buy_price: row.buy_price.map(|d| d.normalize()),
            sell_price: row.sell_price.map(|d| d.normalize()),
            base_price: row.base_price.map(|d| d.normalize()),
        }
    }
}

/// O que uma série diária mede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesUnit {
    /// Preço na moeda dada (`BRL`, `USD`). `None`: a moeda ainda não é
    /// conhecida (símbolo sem cotação nem busca sob demanda).
    Price { currency: Option<String> },
    /// Pontos de um índice (Ibovespa, IFIX).
    Points,
    /// Taxa em % ao dia (CDI, Selic).
    PercentPerDay,
    /// Taxa em % no mês, datada no dia 1º (IPCA).
    PercentPerMonth,
}

/// De onde vem uma série diária.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DailySource {
    /// Um título do Tesouro Direto: o preço de resgate (`PU Venda Manha`),
    /// o valor do título na carteira. O dia inteiro (as taxas e o preço de
    /// compra) sai de [`Store::treasury_days`].
    Treasury(Bond),
    /// Um índice de `index_history` (ou montado de fechamentos).
    Index(IndexCode),
    /// O dólar em reais: a PTAX de venda do Banco Central (`tax_ptax_daily`).
    UsdBrl,
    /// O fechamento real de um símbolo da fonte (`MSFT`, `BTC-USD`) em
    /// `price_history`: o que se pagava no dia, sem ajuste de desdobramento
    /// nem de provento. Os eventos saem de `price_splits`
    /// ([`Store::price_splits`]) e os proventos de
    /// [`Store::simulation_dividends`].
    Symbol(String),
}

/// Uma série diária num intervalo: a unidade, o que está guardado no total
/// (não só no intervalo) e os valores do intervalo, em ordem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailySeries {
    pub source: DailySource,
    pub unit: SeriesUnit,
    pub coverage: Option<Coverage>,
    pub points: Series,
}

type SpanRow = (Option<Date>, Option<Date>, i64);

fn coverage((first, last, days): SpanRow) -> Option<Coverage> {
    Some(Coverage {
        first: first?,
        last: last?,
        days: u32::try_from(days).unwrap_or(u32::MAX),
    })
}

impl Store {
    // ----------------------------------------------------------- Tesouro --

    /// Grava (ou corrige) dias de títulos do Tesouro. Linha igual à guardada
    /// não é escrita de novo. Devolve quantas linhas entraram ou mudaram.
    pub async fn upsert_treasury_history(&self, rows: &[TreasuryRow]) -> Result<u64, StoreError> {
        if rows.is_empty() {
            return Ok(0);
        }
        let symbols: Vec<&str> = rows.iter().map(|r| r.symbol.as_str()).collect();
        let dates: Vec<Date> = rows.iter().map(|r| r.day.date).collect();
        let column = |pick: fn(&TreasuryDay) -> Option<Decimal>| -> Vec<Option<Decimal>> {
            rows.iter().map(|r| pick(&r.day)).collect()
        };
        let done = sqlx::query(
            "insert into treasury_history
                    (symbol, date, buy_rate, sell_rate, buy_price, sell_price, base_price)
             select * from unnest($1::text[], $2::date[], $3::numeric[], $4::numeric[],
                                  $5::numeric[], $6::numeric[], $7::numeric[])
             on conflict (symbol, date) do update set
                 buy_rate = excluded.buy_rate, sell_rate = excluded.sell_rate,
                 buy_price = excluded.buy_price, sell_price = excluded.sell_price,
                 base_price = excluded.base_price
             where (treasury_history.buy_rate, treasury_history.sell_rate,
                    treasury_history.buy_price, treasury_history.sell_price,
                    treasury_history.base_price)
                   is distinct from
                   (excluded.buy_rate, excluded.sell_rate, excluded.buy_price,
                    excluded.sell_price, excluded.base_price)",
        )
        .bind(&symbols)
        .bind(&dates)
        .bind(column(|d| d.buy_rate))
        .bind(column(|d| d.sell_rate))
        .bind(column(|d| d.buy_price))
        .bind(column(|d| d.sell_price))
        .bind(column(|d| d.base_price))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }

    /// Os dias de um título de `from` a `to`, inclusive, em ordem.
    pub async fn treasury_days(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<TreasuryDay>, StoreError> {
        let rows: Vec<DayRow> = sqlx::query_as(
            "select date, buy_rate, sell_rate, buy_price, sell_price, base_price
               from treasury_history
              where symbol = $1 and date between $2 and $3
              order by date",
        )
        .bind(symbol)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(TreasuryDay::from).collect())
    }

    /// O que está guardado de um título.
    pub async fn treasury_coverage(&self, symbol: &str) -> Result<Option<Coverage>, StoreError> {
        let row: SpanRow = sqlx::query_as(
            "select min(date), max(date), count(*) from treasury_history where symbol = $1",
        )
        .bind(symbol)
        .fetch_one(&self.pool)
        .await?;
        Ok(coverage(row))
    }

    /// Todos os títulos guardados, vencidos ou não, com o que cada um cobre,
    /// em ordem de chave.
    pub async fn treasury_archive(&self) -> Result<Vec<(String, Coverage)>, StoreError> {
        let rows: Vec<(String, Date, Date, i64)> = sqlx::query_as(
            "select symbol, min(date), max(date), count(*) from treasury_history
              group by symbol order by symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(symbol, first, last, days)| {
                coverage((Some(first), Some(last), days)).map(|c| (symbol, c))
            })
            .collect())
    }

    /// A carga do CSV do Tesouro; `None` se a tarefa nunca olhou.
    pub async fn treasury_history_load(&self) -> Result<Option<ArchiveLoad>, StoreError> {
        let row: Option<LoadRow> = sqlx::query_as(
            "select etag, last_modified, checked_at, loaded_at, first_date, last_date, bonds, rows
               from treasury_history_loads where source = $1",
        )
        .bind(TREASURY_SOURCE)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| ArchiveLoad {
            file: ArchiveFile {
                etag: r.etag,
                last_modified: r.last_modified,
            },
            checked_at: r.checked_at,
            loaded_at: r.loaded_at,
            first_date: r.first_date,
            last_date: r.last_date,
            bonds: r.bonds,
            rows: r.rows,
        }))
    }

    /// A tarefa olhou a fonte em `now` e o arquivo não mudou (ou não foi
    /// lido inteiro): a carga anterior continua valendo.
    pub async fn touch_treasury_history_load(&self, now: OffsetDateTime) -> Result<(), StoreError> {
        sqlx::query(
            "insert into treasury_history_loads (source, checked_at) values ($1, $2)
             on conflict (source) do update set checked_at = excluded.checked_at",
        )
        .bind(TREASURY_SOURCE)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Uma carga completa terminou em `now`, com o arquivo `file`.
    pub async fn save_treasury_history_load(
        &self,
        file: &ArchiveFile,
        summary: &ArchiveSummary,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into treasury_history_loads
                    (source, etag, last_modified, checked_at, loaded_at,
                     first_date, last_date, bonds, rows)
             values ($1, $2, $3, $4, $4, $5, $6, $7, $8)
             on conflict (source) do update set
                 etag = excluded.etag, last_modified = excluded.last_modified,
                 checked_at = excluded.checked_at, loaded_at = excluded.loaded_at,
                 first_date = excluded.first_date, last_date = excluded.last_date,
                 bonds = excluded.bonds, rows = excluded.rows",
        )
        .bind(TREASURY_SOURCE)
        .bind(&file.etag)
        .bind(&file.last_modified)
        .bind(now)
        .bind(summary.first)
        .bind(summary.last)
        .bind(i32::try_from(summary.bonds).unwrap_or(i32::MAX))
        .bind(i32::try_from(summary.rows).unwrap_or(i32::MAX))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ------------------------------------------------------ sob demanda --

    /// O que se sabe de um símbolo buscado sob demanda; `None` se nunca foi.
    pub async fn price_demand(&self, symbol: &str) -> Result<Option<DemandState>, StoreError> {
        type Row = (
            bool,
            Option<String>,
            Option<Date>,
            OffsetDateTime,
            Option<OffsetDateTime>,
        );
        let row: Option<Row> = sqlx::query_as(
            "select found, currency, first_date, fetched_at, full_at
               from price_demands where symbol = $1",
        )
        .bind(symbol)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(
            |(found, currency, first_date, fetched_at, full_at)| DemandState {
                found,
                currency,
                first_date,
                fetched_at,
                full_at,
            },
        ))
    }

    /// Grava o que a fonte disse. A carga inteira que já terminou não se
    /// perde quando a ida seguinte é só a ponta (`full_at` nulo mantém o de
    /// antes), nem a moeda e o primeiro pregão.
    pub async fn save_price_demand(
        &self,
        symbol: &str,
        state: &DemandState,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into price_demands (symbol, found, currency, first_date, fetched_at, full_at)
             values ($1, $2, $3, $4, $5, $6)
             on conflict (symbol) do update set
                 found = excluded.found,
                 currency = coalesce(excluded.currency, price_demands.currency),
                 first_date = coalesce(excluded.first_date, price_demands.first_date),
                 fetched_at = excluded.fetched_at,
                 full_at = coalesce(excluded.full_at, price_demands.full_at)",
        )
        .bind(symbol)
        .bind(state.found)
        .bind(&state.currency)
        .bind(state.first_date)
        .bind(state.fetched_at)
        .bind(state.full_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Troca os proventos guardados de `from` em diante pelos que a fonte
    /// acabou de dizer (o que ela não traz mais sai; o de antes de `from`
    /// fica).
    pub async fn replace_archived_dividends(
        &self,
        symbol: &str,
        from: Date,
        dividends: &Series,
    ) -> Result<(), StoreError> {
        let dates: Vec<Date> = dividends.iter().map(|(d, _)| *d).collect();
        let amounts: Vec<Decimal> = dividends.iter().map(|(_, a)| *a).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "delete from dividend_archive
              where symbol = $1 and ex_date >= $2 and ex_date <> all($3::date[])",
        )
        .bind(symbol)
        .bind(from)
        .bind(&dates)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into dividend_archive (symbol, ex_date, amount)
             select $1, d, a from unnest($2::date[], $3::numeric[]) as t (d, a)
             on conflict (symbol, ex_date) do update set amount = excluded.amount",
        )
        .bind(symbol)
        .bind(&dates)
        .bind(&amounts)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Os proventos por cota (brutos, na data ex) de `from` a `to`, em ordem,
    /// sempre na base de cotas da data ex (como o fechamento real): os de todo
    /// o histórico (`dividend_archive`, já nessa base) quando o símbolo foi
    /// buscado sob demanda desde o começo; senão, os da janela de 10 anos da
    /// estimativa de renda (`dividend_history`), que o Yahoo dá na base de
    /// cotas de hoje e aqui voltam à da data ex pelos desdobramentos guardados.
    /// Até onde a lista é completa: [`Store::simulation_dividend_coverage`].
    pub async fn simulation_dividends(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<Series, StoreError> {
        let full = self.full_demand(symbol).await?;
        let sql = if full {
            "select ex_date, amount from dividend_archive
              where symbol = $1 and ex_date between $2 and $3 order by ex_date"
        } else {
            "select ex_date, amount from dividend_history
              where symbol = $1 and ex_date between $2 and $3 order by ex_date"
        };
        let rows: Vec<(Date, Decimal)> = sqlx::query_as(sql)
            .bind(symbol)
            .bind(from)
            .bind(to)
            .fetch_all(&self.pool)
            .await?;
        let points: Series = rows.into_iter().map(|(d, a)| (d, a.normalize())).collect();
        if full {
            return Ok(points);
        }
        let splits = self
            .price_splits(&[symbol.to_owned()])
            .await?
            .remove(symbol)
            .unwrap_or_default();
        Ok(unadjust_splits(&points, &splits)
            .into_iter()
            .map(|(d, a)| (d, a.normalize()))
            .collect())
    }

    /// Desde quando a lista de [`Store::simulation_dividends`] é completa:
    /// todo o histórico (a busca sob demanda completa), os 10 anos antes da
    /// última busca da estimativa de renda, ou nada (nunca buscado).
    pub async fn simulation_dividend_coverage(
        &self,
        symbol: &str,
    ) -> Result<DividendCoverage, StoreError> {
        if self.full_demand(symbol).await? {
            return Ok(DividendCoverage::All);
        }
        let fetched: Option<(OffsetDateTime,)> =
            sqlx::query_as("select fetched_at from dividend_fetches where symbol = $1")
                .bind(symbol)
                .fetch_optional(&self.pool)
                .await?;
        Ok(fetched.map_or(DividendCoverage::Unknown, |(at,)| {
            DividendCoverage::Since(add_years(at.date(), -DIVIDEND_WINDOW_YEARS))
        }))
    }

    /// A busca sob demanda desde o primeiro pregão já terminou.
    async fn full_demand(&self, symbol: &str) -> Result<bool, StoreError> {
        Ok(self
            .price_demand(symbol)
            .await?
            .is_some_and(|d| d.found && d.full_at.is_some()))
    }

    /// O que está guardado de um símbolo em `price_history`.
    pub async fn price_span(&self, symbol: &str) -> Result<Option<Coverage>, StoreError> {
        let row: SpanRow = sqlx::query_as(
            "select min(date), max(date), count(*) from price_history where symbol = $1",
        )
        .bind(symbol)
        .fetch_one(&self.pool)
        .await?;
        Ok(coverage(row))
    }

    /// A moeda de um símbolo: a que a busca sob demanda guardou ou, sem ela,
    /// a da cotação.
    pub async fn symbol_currency(&self, symbol: &str) -> Result<Option<String>, StoreError> {
        let (currency,): (Option<String>,) = sqlx::query_as(
            "select coalesce(
                 (select currency from price_demands where symbol = $1),
                 (select currency from quotes where symbol = $1))",
        )
        .bind(symbol)
        .fetch_one(&self.pool)
        .await?;
        Ok(currency)
    }

    /// Marca para refazer, desde `since`, a série de quem tem o ativo cotado
    /// por `symbol` (o passado que entrou agora muda o valor dos dias dele).
    pub async fn mark_history_holders(&self, symbol: &str, since: Date) -> Result<(), StoreError> {
        self.mark_symbol_holders(symbol, since).await
    }

    // ----------------------------------------------------------- dólar --

    /// A PTAX de venda do dólar de `from` a `to`, em ordem.
    pub async fn usd_brl(&self, from: Date, to: Date) -> Result<Series, StoreError> {
        Ok(self
            .tax_ptax(from, to)
            .await?
            .into_iter()
            .map(|(day, ptax)| (day, ptax.sell))
            .collect())
    }

    /// O que está guardado da PTAX.
    pub async fn usd_brl_coverage(&self) -> Result<Option<Coverage>, StoreError> {
        let row: SpanRow =
            sqlx::query_as("select min(day), max(day), count(*) from tax_ptax_daily")
                .fetch_one(&self.pool)
                .await?;
        Ok(coverage(row))
    }

    // --------------------------------------------------------- a leitura --

    /// A série diária de `source` de `from` a `to`, inclusive: a unidade, o
    /// que está guardado no total e os valores do intervalo. Nada vai à
    /// rede: o símbolo dos EUA ou cripto que ninguém tem precisa antes da
    /// busca sob demanda ([`crate::history::on_demand::OnDemandHistory`]).
    pub async fn daily_series(
        &self,
        source: &DailySource,
        from: Date,
        to: Date,
    ) -> Result<DailySeries, StoreError> {
        let (unit, coverage, points) = match source {
            DailySource::Treasury(bond) => {
                let symbol = bond.symbol();
                let points = self
                    .treasury_days(&symbol, from, to)
                    .await?
                    .into_iter()
                    .filter_map(|d| d.sell_price.map(|p| (d.date, p)))
                    .collect();
                let unit = SeriesUnit::Price {
                    currency: Some("BRL".to_owned()),
                };
                (unit, self.treasury_coverage(&symbol).await?, points)
            }
            DailySource::Index(code) => (
                index_unit(*code),
                self.index_coverage(*code).await?,
                self.index_series(*code, from, to).await?,
            ),
            DailySource::UsdBrl => (
                SeriesUnit::Price {
                    currency: Some("BRL".to_owned()),
                },
                self.usd_brl_coverage().await?,
                self.usd_brl(from, to).await?,
            ),
            DailySource::Symbol(symbol) => {
                let points: Series = sqlx::query_as(
                    "select date, close from price_history
                      where symbol = $1 and date between $2 and $3 order by date",
                )
                .bind(symbol)
                .bind(from)
                .bind(to)
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .map(|(d, c): (Date, Decimal)| (d, c.normalize()))
                .collect();
                let unit = SeriesUnit::Price {
                    currency: self.symbol_currency(symbol).await?,
                };
                (unit, self.price_span(symbol).await?, points)
            }
        };
        Ok(DailySeries {
            source: source.clone(),
            unit,
            coverage,
            points,
        })
    }

    /// O que está guardado de um índice. O feito de fechamentos
    /// (`IndexSource::Closes`) cobre o que o símbolo dele cobre.
    pub async fn index_coverage(&self, code: IndexCode) -> Result<Option<Coverage>, StoreError> {
        if let IndexSource::Closes { symbol, .. } = code.source() {
            return self.price_span(symbol).await;
        }
        let row: SpanRow = sqlx::query_as(
            "select min(date), max(date), count(*) from index_history where code = $1",
        )
        .bind(code.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(coverage(row))
    }
}

/// A unidade de cada índice. Sem `_`: índice novo precisa dizer a dele.
fn index_unit(code: IndexCode) -> SeriesUnit {
    match code {
        IndexCode::Cdi | IndexCode::Selic => SeriesUnit::PercentPerDay,
        IndexCode::Ipca => SeriesUnit::PercentPerMonth,
        IndexCode::Ibov | IndexCode::Ifix | IndexCode::Smll | IndexCode::Idiv | IndexCode::Ibxx => {
            SeriesUnit::Points
        }
        IndexCode::Sp500Brl | IndexCode::BtcBrl => SeriesUnit::Price {
            currency: Some("BRL".to_owned()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn every_index_says_its_unit() {
        assert_eq!(index_unit(IndexCode::Cdi), SeriesUnit::PercentPerDay);
        assert_eq!(index_unit(IndexCode::Selic), SeriesUnit::PercentPerDay);
        assert_eq!(index_unit(IndexCode::Ipca), SeriesUnit::PercentPerMonth);
        for code in [
            IndexCode::Ibov,
            IndexCode::Ifix,
            IndexCode::Smll,
            IndexCode::Idiv,
            IndexCode::Ibxx,
        ] {
            assert_eq!(index_unit(code), SeriesUnit::Points);
        }
        assert_eq!(
            index_unit(IndexCode::BtcBrl),
            SeriesUnit::Price {
                currency: Some("BRL".to_owned())
            }
        );
    }

    #[test]
    fn an_empty_span_has_no_coverage() {
        assert_eq!(coverage((None, None, 0)), None);
        assert_eq!(
            coverage((Some(date!(2004 - 12 - 31)), Some(date!(2026 - 12 - 11)), 3)),
            Some(Coverage {
                first: date!(2004 - 12 - 31),
                last: date!(2026 - 12 - 11),
                days: 3
            })
        );
    }
}
