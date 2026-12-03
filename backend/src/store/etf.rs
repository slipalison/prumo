//! O dado de mercado do questionário de ETF (`docs/questionario-etf.md`): a
//! lista de ETFs da B3, o tipo e o primeiro pregão dos papéis dos EUA no Yahoo
//! e o volume de cada ETF da B3 por pregão (COTAHIST). Igual para todo mundo;
//! quem enche é `crate::etf` e a tarefa do mercado.

use std::collections::HashMap;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use super::{Asset, AssetRow, Store, StoreError};
use crate::domain::fundamentals::{Figure, Gap};
use crate::domain::market::EtfSession;
use crate::domain::questionnaire::{limits, B3EtfListing};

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

/// O último pregão pode ter até isto de idade para a média valer.
const STALE_DAYS: i64 = 10;

impl Store {
    /// A lista de ETFs da B3 que está guardada, pela sigla do emissor.
    pub async fn b3_etf_listings(&self) -> Result<HashMap<String, B3EtfListing>, StoreError> {
        let rows: Vec<(String, bool, String)> =
            sqlx::query_as("select issuer, fixed_income, fund_name from b3_etfs")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(issuer, fixed_income, fund_name)| {
                (
                    issuer,
                    B3EtfListing {
                        fixed_income,
                        fund_name,
                    },
                )
            })
            .collect())
    }

    /// Troca a lista inteira (uma leitura completa da B3).
    pub async fn replace_b3_etfs(
        &self,
        list: &[(String, B3EtfListing)],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        // A mesma sigla nas duas listas (renda variável e renda fixa): fica a
        // de renda fixa.
        let mut unique: std::collections::BTreeMap<&str, &B3EtfListing> =
            std::collections::BTreeMap::new();
        for (issuer, listing) in list {
            let keep = unique
                .get(issuer.as_str())
                .is_none_or(|known| listing.fixed_income && !known.fixed_income);
            if keep {
                unique.insert(issuer.as_str(), listing);
            }
        }
        let issuers: Vec<&str> = unique.keys().copied().collect();
        let fixed: Vec<bool> = unique.values().map(|l| l.fixed_income).collect();
        let names: Vec<&str> = unique.values().map(|l| l.fund_name.as_str()).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("delete from b3_etfs").execute(&mut *tx).await?;
        sqlx::query(
            "insert into b3_etfs (issuer, fixed_income, fund_name, fetched_at)
             select issuer, fixed_income, fund_name, $4
               from unnest($1::text[], $2::bool[], $3::text[]) as l (issuer, fixed_income, fund_name)",
        )
        .bind(&issuers)
        .bind(&fixed)
        .bind(&names)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into etf_list_state (id, fetched_at, attempted_at, last_error)
             values (true, $1, $1, null)
             on conflict (id) do update set fetched_at = $1, attempted_at = $1, last_error = null",
        )
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// A lista não veio: guarda a tentativa (a anterior continua valendo).
    pub async fn record_etf_list_failure(
        &self,
        error: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into etf_list_state (id, attempted_at, last_error) values (true, $1, $2)
             on conflict (id) do update set attempted_at = $1, last_error = $2",
        )
        .bind(now)
        .bind(error.chars().take(300).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn etf_list_state(&self) -> Result<ReadState, StoreError> {
        let row: Option<(Option<OffsetDateTime>, Option<OffsetDateTime>)> =
            sqlx::query_as("select fetched_at, attempted_at from etf_list_state")
                .fetch_optional(&self.pool)
                .await?;
        Ok(
            row.map_or_else(ReadState::default, |(fetched_at, attempted_at)| ReadState {
                fetched_at,
                attempted_at,
            }),
        )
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

    /// Os papéis dos EUA de alguma carteira e quando cada um foi lido.
    pub async fn us_instrument_candidates(&self) -> Result<Vec<(String, ReadState)>, StoreError> {
        let rows: Vec<(String, Option<OffsetDateTime>, Option<OffsetDateTime>)> = sqlx::query_as(
            "select distinct a.symbol, u.fetched_at, u.attempted_at
               from assets a left join us_instruments u on u.symbol = a.symbol
              where a.asset_class in ('intl_stocks', 'us_reits') and not a.listed_on_b3
                and a.symbol ~ '^[A-Z0-9.-]{1,16}$'
              order by a.symbol",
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
    /// como lido também para os ETFs.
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
            "update market_sessions set etf_read = true, claimed_until = null where trade_date = $1",
        )
        .bind(date)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Reserva a releitura de um pregão já lido sem os ETFs (por uma versão
    /// anterior). `false`: outra réplica está lendo, ou já foi.
    pub async fn claim_etf_session(
        &self,
        date: Date,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<bool, StoreError> {
        let until = now + lease;
        let claimed: Option<(Date,)> = sqlx::query_as(
            "update market_sessions set claimed_until = $3
              where trade_date = $1 and status = 'read' and not etf_read
                and (claimed_until is null or claimed_until <= $2)
             returning trade_date",
        )
        .bind(date)
        .bind(now)
        .bind(until)
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.is_some())
    }

    /// Apaga o volume dos ETFs que ficou para trás da janela.
    pub async fn prune_etf_sessions(&self, before: Date) -> Result<(), StoreError> {
        sqlx::query("delete from etf_sessions where trade_date < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// O volume médio diário de um ETF da B3 nos últimos 30 pregões lidos com
    /// os ETFs (pregão sem negócio do ETF conta zero, como a liquidez do
    /// rastreador). Sem 30 pregões, com o último velho, ou sigla que nunca
    /// apareceu na COTAHIST: sem o número.
    pub async fn etf_volume_30(&self, symbol: &str, today: Date) -> Result<Figure, StoreError> {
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
        if dates.len() < limits::VOLUME_SESSIONS || !fresh {
            return Ok(Figure::missing(Gap::InsufficientHistory));
        }
        let (seen, total): (bool, Option<Decimal>) = sqlx::query_as(
            "select exists (select 1 from etf_sessions where symbol = $1),
                    (select sum(traded_value) from etf_sessions
                      where symbol = $1 and trade_date = any($2))",
        )
        .bind(symbol)
        .bind(&dates)
        .fetch_one(&self.pool)
        .await?;
        if !seen {
            return Ok(Figure::missing(Gap::NoQuote));
        }
        let total = total.unwrap_or(Decimal::ZERO);
        Ok(Figure::known(
            (total / Decimal::from(limits::VOLUME_SESSIONS))
                .round_dp(2)
                .normalize(),
        ))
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
                (select max(fetched_at)::text from b3_etfs),
                (select max(fetched_at)::text from us_instruments),
                (select count(*)::text from assets where checklist_choice is not null))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(print.unwrap_or_default())
    }
}
