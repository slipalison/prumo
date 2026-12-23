//! Os desdobramentos do Yahoo que completam a lista da B3 no histórico desde
//! 1995 (docs/mercado.md § Histórico desde 1995, "O ajuste"): quais papéis
//! consultar, a conferência de cada um (`b3_history_yahoo`) e os eventos,
//! guardados no cache que o Prumo já tem (`price_splits`, migração 0030).

use std::collections::HashMap;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use super::{Store, StoreError};
use crate::domain::b3_history::{YahooSplit, FIRST_YEAR};

/// O ticker do papel no Yahoo.
pub fn yahoo_symbol(symbol: &str) -> String {
    format!("{symbol}.SA")
}

/// Um papel a consultar no Yahoo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YahooDue {
    pub isin: String,
    /// O último ticker do papel (sem `.SA`).
    pub symbol: String,
}

/// A conferência de um papel no Yahoo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YahooCheck {
    pub isin: String,
    pub symbol: String,
    /// `read`, `absent` (o Yahoo não conhece o ticker) ou `failed`.
    pub status: String,
    pub splits: Option<i32>,
    /// Quando a lista foi lida inteira pela última vez.
    pub checked_at: Option<OffsetDateTime>,
}

/// As janelas da consulta ao Yahoo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YahooWindows {
    /// Quantos dias sem negociar (antes do último pregão do histórico) o
    /// papel ainda conta como listado.
    pub listed_days: i32,
    /// De quantos em quantos dias o papel lido é lido de novo.
    pub every_days: i32,
    /// De quantos em quantos dias o ticker que o Yahoo não conhecia é
    /// tentado de novo.
    pub absent_days: i32,
    /// Depois de quantas horas a consulta que falhou é tentada de novo.
    pub retry_hours: i32,
}

/// A conferência de um papel e os desdobramentos da lista lida.
pub type YahooSplits = (YahooCheck, Vec<YahooSplit>);

type CheckRow = (String, String, String, Option<i32>, Option<OffsetDateTime>);

impl Store {
    /// Os papéis listados a consultar no Yahoo: nunca consultados (ou com o
    /// ticker trocado) primeiro, depois os de consulta mais velha. Listado é
    /// o que negociou até `listed_days` dias antes do último pregão do
    /// histórico; o que saiu da bolsa fica só com a B3.
    pub async fn b3_history_yahoo_due(
        &self,
        now: OffsetDateTime,
        windows: YahooWindows,
        limit: i64,
    ) -> Result<Vec<YahooDue>, StoreError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "select a.isin, a.symbol
               from b3_history_assets a
               left join b3_history_yahoo y on y.isin = a.isin
              where a.last_date >= (select max(trade_date) from b3_history_sessions) - $2
                and (y.isin is null
                     or y.symbol <> a.symbol
                     or (y.status = 'read' and y.attempted_at <= $1 - make_interval(days => $3))
                     or (y.status = 'absent' and y.attempted_at <= $1 - make_interval(days => $4))
                     or (y.status = 'failed' and y.attempted_at <= $1 - make_interval(hours => $5)))
              order by y.attempted_at nulls first, a.isin
              limit $6",
        )
        .bind(now)
        .bind(windows.listed_days)
        .bind(windows.every_days)
        .bind(windows.absent_days)
        .bind(windows.retry_hours)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(isin, symbol)| YahooDue { isin, symbol })
            .collect())
    }

    /// A lista inteira do Yahoo para o papel: os eventos desde 1995 no cache
    /// (`price_splits`, trocando os da janela) e a conferência.
    pub async fn save_b3_history_yahoo(
        &self,
        isin: &str,
        symbol: &str,
        splits: &[(Date, Decimal)],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let from = Date::from_ordinal_date(FIRST_YEAR, 1).unwrap_or(Date::MIN);
        self.save_price_splits(&yahoo_symbol(symbol), from, splits, now)
            .await?;
        sqlx::query(
            "insert into b3_history_yahoo (isin, symbol, status, splits, checked_at, attempted_at)
             values ($1, $2, 'read', $3, $4, $4)
             on conflict (isin) do update set
                symbol = excluded.symbol, status = 'read', splits = excluded.splits,
                checked_at = excluded.checked_at, attempted_at = excluded.attempted_at,
                error = null",
        )
        .bind(isin)
        .bind(symbol)
        .bind(i32::try_from(splits.len()).unwrap_or(i32::MAX))
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A consulta não leu a lista: `absent` (o Yahoo não conhece o ticker)
    /// ou `failed`. A lista lida antes com o mesmo ticker continua valendo
    /// (`checked_at` fica); com o ticker trocado, deixa de valer.
    pub async fn record_b3_history_yahoo(
        &self,
        isin: &str,
        symbol: &str,
        status: &str,
        error: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into b3_history_yahoo as y (isin, symbol, status, attempted_at, error)
             values ($1, $2, $3, $4, $5)
             on conflict (isin) do update set
                checked_at = case when y.symbol = excluded.symbol then y.checked_at end,
                splits = case when y.symbol = excluded.symbol then y.splits end,
                symbol = excluded.symbol, status = excluded.status,
                attempted_at = excluded.attempted_at, error = excluded.error",
        )
        .bind(isin)
        .bind(symbol)
        .bind(status)
        .bind(now)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn b3_history_yahoo(&self, isin: &str) -> Result<Option<YahooCheck>, StoreError> {
        Ok(self
            .yahoo_checks(&[isin.to_owned()])
            .await?
            .into_iter()
            .next())
    }

    async fn yahoo_checks(&self, isins: &[String]) -> Result<Vec<YahooCheck>, StoreError> {
        let rows: Vec<CheckRow> = sqlx::query_as(
            "select isin, symbol, status, splits, checked_at
               from b3_history_yahoo where isin = any($1)",
        )
        .bind(isins)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(isin, symbol, status, splits, checked_at)| YahooCheck {
                isin,
                symbol,
                status,
                splits,
                checked_at,
            })
            .collect())
    }

    /// A conferência do papel e os desdobramentos do Yahoo dele, quando a
    /// lista foi lida (`None`: nunca lida, ou o Yahoo não conhece o ticker).
    pub async fn b3_history_yahoo_splits(
        &self,
        isin: &str,
    ) -> Result<Option<YahooSplits>, StoreError> {
        Ok(self
            .b3_history_yahoo_splits_of(&[isin.to_owned()])
            .await?
            .remove(isin))
    }

    /// O mesmo de [`Store::b3_history_yahoo_splits`], de vários papéis: só os
    /// de lista lida.
    pub async fn b3_history_yahoo_splits_of(
        &self,
        isins: &[String],
    ) -> Result<HashMap<String, YahooSplits>, StoreError> {
        let checks: Vec<YahooCheck> = self
            .yahoo_checks(isins)
            .await?
            .into_iter()
            .filter(|c| c.checked_at.is_some())
            .collect();
        let symbols: Vec<String> = checks.iter().map(|c| yahoo_symbol(&c.symbol)).collect();
        let splits = self.price_splits(&symbols).await?;
        Ok(checks
            .into_iter()
            .map(|check| {
                let events = splits
                    .get(&yahoo_symbol(&check.symbol))
                    .into_iter()
                    .flatten()
                    .map(|&(ex_date, factor)| YahooSplit { ex_date, factor })
                    .collect();
                (check.isin.clone(), (check, events))
            })
            .collect())
    }
}
