//! O dado de mercado do questionário de ETF (`docs/questionario-etf.md`): a
//! lista de ETFs da B3 (lida pelos dados de ETF), o tipo e o primeiro pregão dos papéis dos EUA no Yahoo
//! e o volume de cada ETF da B3 por pregão (COTAHIST). Igual para todo mundo;
//! quem enche é `crate::etf` e a tarefa do mercado.

use std::collections::HashMap;

use rust_decimal::Decimal;
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};

use super::market::ETF_STORED;
use super::{Asset, AssetRow, Store, StoreError};
use crate::domain::fundamentals::{Figure, Gap};
use crate::domain::market::EtfSession;
use crate::domain::questionnaire::{limits, B3EtfListing};
use crate::etf_data::b3::EtfKind;

/// O que o `chart` do Yahoo disse de um papel dos EUA.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsInstrument {
    /// `instrumentType` (ETF, EQUITY…).
    pub instrument_type: Option<String>,
    /// `firstTradeDate`.
    pub first_trade_date: Option<Date>,
}

/// Quando cada fonte foi lida (para a próxima leitura).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReadState {
    pub fetched_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
}

/// O pregão de um ETF da B3: o último fechamento e o volume de 30 pregões.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtfMarket {
    /// O último fechamento com preço e o dia (`None`: nunca negociou na
    /// janela guardada).
    pub close: Option<(Date, Decimal)>,
    pub volume_30: Figure,
}

/// A lista de ETFs da B3 guardada ([`Store::b3_etf_listings`]) numa conexão
/// dada (a do pool ou a da leitura de uma vez só, `store::market_snapshot`).
pub(super) async fn etf_listings(
    conn: &mut PgConnection,
) -> Result<HashMap<String, B3EtfListing>, StoreError> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("select acronym, kind, name from etf_b3_listing")
            .fetch_all(conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(acronym, kind, fund_name)| {
            (
                acronym,
                B3EtfListing {
                    fixed_income: kind == EtfKind::FixedIncome.code(),
                    crypto: kind == EtfKind::Crypto.code(),
                    fund_name,
                },
            )
        })
        .collect())
}

/// O último pregão pode ter até isto de idade para a média valer.
const STALE_DAYS: i64 = 10;

impl Store {
    /// A lista de ETFs da B3 que está guardada, pela sigla do emissor: a dos
    /// dados de ETF (`etf_b3_listing`, `docs/dados-etf.md`), os três tipos da
    /// B3; a de renda fixa marca `fixed_income`.
    pub async fn b3_etf_listings(&self) -> Result<HashMap<String, B3EtfListing>, StoreError> {
        etf_listings(&mut *self.pool.acquire().await?).await
    }

    /// O que o Yahoo disse dos papéis dos EUA dados.
    pub async fn us_instruments(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, UsInstrument>, StoreError> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(String, Option<String>, Option<Date>)> = sqlx::query_as(
            "select symbol, instrument_type, first_trade_date from us_instruments
              where symbol = any($1) and fetched_at is not null",
        )
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(symbol, instrument_type, first_trade_date)| {
                (
                    symbol,
                    UsInstrument {
                        instrument_type,
                        first_trade_date,
                    },
                )
            })
            .collect())
    }

    /// Os papéis dos EUA de alguma carteira e das listas de estudo, e quando
    /// cada um foi lido.
    pub async fn us_instrument_candidates(&self) -> Result<Vec<(String, ReadState)>, StoreError> {
        let rows: Vec<(String, Option<OffsetDateTime>, Option<OffsetDateTime>)> = sqlx::query_as(
            "select distinct w.symbol, u.fetched_at, u.attempted_at
               from (select symbol from assets
                      where asset_class in ('intl_stocks', 'us_reits') and not listed_on_b3
                        and symbol ~ '^[A-Z0-9.-]{1,16}$'
                     union
                     select symbol from study_list) w
               left join us_instruments u on u.symbol = w.symbol
              order by w.symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(symbol, fetched_at, attempted_at)| {
                (
                    symbol,
                    ReadState {
                        fetched_at,
                        attempted_at,
                    },
                )
            })
            .collect())
    }

    /// Guarda a leitura do Yahoo (`Err`: só a tentativa, o dado anterior fica).
    pub async fn save_us_instrument(
        &self,
        symbol: &str,
        read: Result<&UsInstrument, &str>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        match read {
            Ok(instrument) => {
                sqlx::query(
                    "insert into us_instruments
                        (symbol, instrument_type, first_trade_date, fetched_at, attempted_at, last_error)
                     values ($1, $2, $3, $4, $4, null)
                     on conflict (symbol) do update set
                        instrument_type = excluded.instrument_type,
                        first_trade_date = excluded.first_trade_date,
                        fetched_at = excluded.fetched_at, attempted_at = excluded.attempted_at,
                        last_error = null",
                )
                .bind(symbol)
                .bind(
                    instrument
                        .instrument_type
                        .as_deref()
                        .map(|t| t.chars().take(40).collect::<String>()),
                )
                .bind(instrument.first_trade_date)
                .bind(now)
                .execute(&self.pool)
                .await?;
            }
            Err(error) => {
                sqlx::query(
                    "insert into us_instruments (symbol, attempted_at, last_error) values ($1, $2, $3)
                     on conflict (symbol) do update set attempted_at = $2, last_error = $3",
                )
                .bind(symbol)
                .bind(now)
                .bind(error.chars().take(300).collect::<String>())
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    /// Grava os ETFs de um pregão (troca o que havia dele) e marca o pregão
    /// como lido também para os ETFs, com quantos gravou (`etf_rows`: pregão
    /// que gravou algum e perdeu as linhas é lido de novo).
    pub async fn save_etf_session(
        &self,
        date: Date,
        sessions: &[EtfSession],
    ) -> Result<(), StoreError> {
        let symbols: Vec<&str> = sessions.iter().map(|s| s.symbol.as_str()).collect();
        let closes: Vec<Option<Decimal>> = sessions.iter().map(|s| s.close).collect();
        let traded: Vec<Decimal> = sessions.iter().map(|s| s.traded_value).collect();
        let trades: Vec<i32> = sessions.iter().map(|s| s.trades).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("delete from etf_sessions where trade_date = $1")
            .bind(date)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "insert into etf_sessions (symbol, trade_date, close, traded_value, trades)
             select symbol, $1, close, traded_value, trades
               from unnest($2::text[], $3::numeric[], $4::numeric[], $5::int[])
                    as e (symbol, close, traded_value, trades)",
        )
        .bind(date)
        .bind(&symbols)
        .bind(&closes)
        .bind(&traded)
        .bind(&trades)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "update market_sessions set etf_read = true, etf_rows = $2, claimed_until = null
              where trade_date = $1",
        )
        .bind(date)
        .bind(i32::try_from(sessions.len()).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Reserva a releitura de um pregão já lido sem os ETFs guardados (por uma
    /// versão anterior, ou com o volume apagado por ela). `false`: outra
    /// réplica está lendo, ou já foi.
    pub async fn claim_etf_session(
        &self,
        date: Date,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<bool, StoreError> {
        let until = now + lease;
        let claimed: Option<(Date,)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "update market_sessions s set claimed_until = $3
              where trade_date = $1 and status = 'read' and not {ETF_STORED}
                and (claimed_until is null or claimed_until <= $2)
             returning trade_date"
        )))
        .bind(date)
        .bind(now)
        .bind(until)
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.is_some())
    }

    /// O volume médio diário de um ETF da B3 nos últimos 30 pregões lidos com
    /// os ETFs (pregão sem negócio do ETF conta zero, como a liquidez do
    /// rastreador). Sem 30 pregões, com o último velho, ou sigla que nunca
    /// apareceu na COTAHIST: sem o número.
    pub async fn etf_volume_30(&self, symbol: &str, today: Date) -> Result<Figure, StoreError> {
        Ok(self
            .etf_market(std::slice::from_ref(&symbol.to_owned()), today)
            .await?
            .remove(symbol)
            .map_or(Figure::missing(Gap::NoQuote), |m| m.volume_30))
    }

    /// O volume de 30 pregões ([`Store::etf_volume_30`]) e o último
    /// fechamento de vários ETFs da B3 de uma vez (duas consultas): a régua e a
    /// cesta de quem está fora leem daqui o preço e a liquidez.
    pub async fn etf_market(
        &self,
        symbols: &[String],
        today: Date,
    ) -> Result<HashMap<String, EtfMarket>, StoreError> {
        let sessions = i64::try_from(limits::VOLUME_SESSIONS).unwrap_or(30);
        let dates: Vec<(Date,)> = sqlx::query_as(
            "select trade_date from market_sessions where status = 'read' and etf_read
              order by trade_date desc limit $1",
        )
        .bind(sessions)
        .fetch_all(&self.pool)
        .await?;
        let dates: Vec<Date> = dates.into_iter().map(|(d,)| d).collect();
        let fresh = dates
            .first()
            .is_some_and(|d| *d >= today - time::Duration::days(STALE_DAYS));
        let enough = dates.len() >= limits::VOLUME_SESSIONS && fresh;
        // O símbolo, a soma do volume nos 30 pregões e o último fechamento.
        type Row = (String, Option<Decimal>, Option<Date>, Option<Decimal>);
        let rows: Vec<Row> = sqlx::query_as(
            "select s.symbol,
                    sum(s.traded_value) filter (where s.trade_date = any($2)),
                    c.trade_date, c.close
               from etf_sessions s
               left join lateral (
                    select trade_date, close from etf_sessions
                     where symbol = s.symbol and close > 0
                     order by trade_date desc limit 1) c on true
              where s.symbol = any($1)
              group by s.symbol, c.trade_date, c.close",
        )
        .bind(symbols)
        .bind(&dates)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, EtfMarket> = rows
            .into_iter()
            .map(|(symbol, total, close_date, close)| {
                let volume_30 = if enough {
                    Figure::known(
                        (total.unwrap_or(Decimal::ZERO) / Decimal::from(limits::VOLUME_SESSIONS))
                            .round_dp(2)
                            .normalize(),
                    )
                } else {
                    Figure::missing(Gap::InsufficientHistory)
                };
                let close = close_date.zip(close);
                (symbol, EtfMarket { close, volume_30 })
            })
            .collect();
        // Sigla que nunca apareceu na COTAHIST: sem fechamento e sem volume.
        for symbol in symbols {
            out.entry(symbol.clone()).or_insert_with(|| EtfMarket {
                close: None,
                volume_30: if enough {
                    Figure::missing(Gap::NoQuote)
                } else {
                    Figure::missing(Gap::InsufficientHistory)
                },
            });
        }
        Ok(out)
    }

    /// Os ativos com símbolo negociados na B3 ou nos EUA, de todas as
    /// carteiras: de onde a tarefa das respostas automáticas tira os ETFs.
    pub async fn listed_assets(&self) -> Result<Vec<Asset>, StoreError> {
        let rows: Vec<AssetRow> = sqlx::query_as(concat!(
            "select ",
            asset_columns!(),
            " from assets where symbol is not null and not treasury
               and (listed_on_b3 or asset_class in ('br_stocks', 'br_reits', 'intl_stocks', 'us_reits'))
             order by symbol, id"
        ))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(Asset::try_from)
            .collect::<Result<_, _>>()?)
    }

    /// Uma impressão do dado de ETF: muda com pregão novo, lista nova ou
    /// leitura nova do Yahoo.
    pub async fn etf_fingerprint(&self) -> Result<String, StoreError> {
        let (print,): (Option<String>,) = sqlx::query_as(
            "select concat_ws('|',
                (select max(trade_date)::text from etf_sessions),
                (select count(*)::text from etf_sessions),
                (select count(*)::text from etf_b3_listing),
                (select max(listed_at)::text from etf_b3_listing),
                (select max(fetched_at)::text from us_instruments),
                (select count(*)::text from assets where checklist_choice is not null))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(print.unwrap_or_default())
    }
}
