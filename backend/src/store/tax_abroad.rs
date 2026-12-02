//! O que o IR do exterior (Lei 14.754/2023) lê e grava: a PTAX de cada dia
//! (`tax_ptax_daily`, migração 0049) e, por titular, o livro e os proventos
//! dos ativos cotados nos EUA de todas as carteiras dele.
//!
//! Um ativo é do exterior quando a classe é Ações Internacionais, REITs ou
//! Renda Fixa Internacional e ele não é negociado na B3 (o BDR e o ETF da B3
//! ficam no IR da B3). Lançamento de ativo já removido não tem a marca da
//! B3: vale a moeda dele (dólar é do exterior). A transferência entre
//! carteiras do titular não é evento e sai, como no IR da B3; a com outro
//! titular deixa o ticker pendente (quem diz é `TaxLedger::pending`).

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::Date;
use uuid::Uuid;

use super::{decode_error, Store, StoreError};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::income::IncomeKind;
use crate::domain::ledger::{Entry, Kind};
use crate::domain::tax::abroad::Ptax;

/// Um lançamento de ativo do exterior, com o que a conta precisa do ativo.
#[derive(Debug, Clone, PartialEq)]
pub struct AbroadLedgerRow {
    /// O ticker (ou o nome, sem ticker).
    pub key: String,
    pub name: String,
    pub class: AssetClass,
    /// O mercado do ativo; `None` no lançamento de ativo removido.
    pub market: Option<Market>,
    pub currency: String,
    pub entry: Entry,
}

/// Um provento de ativo do exterior (ou de ativo removido, que a ponte casa
/// pelo ticker), em reais como foi lançado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbroadIncomeRow {
    pub key: String,
    pub name: String,
    /// A classe e o mercado do ativo; `None` com o ativo removido.
    pub asset: Option<(AssetClass, Market)>,
    pub kind: IncomeKind,
    pub pay_date: Date,
    pub gross: Decimal,
    pub withholding: Decimal,
}

#[derive(FromRow)]
struct LedgerRow {
    seq: i64,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    fx_rate: Option<Decimal>,
    currency: String,
    symbol: Option<String>,
    display_name: String,
    asset_class: String,
    listed_on_b3: Option<bool>,
    treasury: Option<bool>,
}

#[derive(FromRow)]
struct IncomeRow {
    symbol: Option<String>,
    display_name: String,
    asset_class: Option<String>,
    listed_on_b3: Option<bool>,
    treasury: Option<bool>,
    kind: String,
    pay_date: Date,
    gross: Decimal,
    withholding: Decimal,
}

fn class_of(text: &str) -> Result<AssetClass, StoreError> {
    AssetClass::parse(text).ok_or_else(|| StoreError::from(decode_error(text)))
}

impl Store {
    /// O livro dos ativos das classes do exterior nas carteiras do titular
    /// (arquivadas inclusive), sem as pernas de transferência.
    pub async fn abroad_ledger(
        &self,
        portfolios: &[Uuid],
    ) -> Result<Vec<AbroadLedgerRow>, StoreError> {
        let rows: Vec<LedgerRow> = sqlx::query_as(
            "select t.seq, t.kind, t.trade_date, t.quantity, t.unit_price, t.fees, t.fx_rate,
                    t.currency,
                    coalesce(a.symbol, t.symbol) as symbol,
                    coalesce(a.display_name, t.display_name) as display_name,
                    coalesce(a.asset_class, t.asset_class) as asset_class,
                    a.listed_on_b3, a.treasury
               from transactions t
               left join assets a on a.id = t.asset_id and a.portfolio_id = t.portfolio_id
              where t.portfolio_id = any($1)
                and coalesce(a.asset_class, t.asset_class) in ('intl_stocks', 'us_reits', 'intl_fixed_income')
                and t.kind not in ('transfer_out', 'transfer_in')
              order by t.trade_date, t.seq",
        )
        .bind(portfolios)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let class = class_of(&row.asset_class)?;
                let kind = Kind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?;
                let market = row
                    .listed_on_b3
                    .zip(row.treasury)
                    .map(|(listed, treasury)| class.market_of(listed, treasury));
                Ok(AbroadLedgerRow {
                    key: row
                        .symbol
                        .clone()
                        .unwrap_or_else(|| row.display_name.clone()),
                    name: row.display_name,
                    class,
                    market,
                    currency: row.currency,
                    entry: Entry {
                        kind,
                        trade_date: row.trade_date,
                        seq: row.seq,
                        quantity: row.quantity.normalize(),
                        unit_price: row.unit_price.map(|p| p.normalize()),
                        fees: row.fees,
                        fx_rate: row.fx_rate.unwrap_or(Decimal::ONE),
                    },
                })
            })
            .collect()
    }

    /// Os proventos recebidos até `today` (sem estimativa) das carteiras do
    /// titular que podem ser do exterior: de ativo das classes do exterior, ou
    /// de ativo removido (a ponte decide pelo ticker).
    pub async fn abroad_incomes(
        &self,
        portfolios: &[Uuid],
        today: Date,
    ) -> Result<Vec<AbroadIncomeRow>, StoreError> {
        let rows: Vec<IncomeRow> = sqlx::query_as(
            "select e.symbol, e.display_name, a.asset_class, a.listed_on_b3, a.treasury,
                    e.kind, e.pay_date, e.gross, e.withholding
               from income_events e
               left join assets a on a.id = e.asset_id
              where e.portfolio_id = any($1) and e.source <> 'estimate' and e.pay_date <= $2
                and (a.id is null or a.asset_class in ('intl_stocks', 'us_reits', 'intl_fixed_income'))
              order by e.pay_date, e.created_at, e.id",
        )
        .bind(portfolios)
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let asset = match (&row.asset_class, row.listed_on_b3, row.treasury) {
                    (Some(class), Some(listed), Some(treasury)) => {
                        let class = class_of(class)?;
                        Some((class, class.market_of(listed, treasury)))
                    }
                    _ => None,
                };
                Ok(AbroadIncomeRow {
                    key: row
                        .symbol
                        .clone()
                        .unwrap_or_else(|| row.display_name.clone()),
                    name: row.display_name,
                    asset,
                    kind: IncomeKind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
                    pay_date: row.pay_date,
                    gross: row.gross,
                    withholding: row.withholding,
                })
            })
            .collect()
    }

    /// A PTAX guardada de `from` a `to`, inclusive.
    pub async fn tax_ptax(&self, from: Date, to: Date) -> Result<BTreeMap<Date, Ptax>, StoreError> {
        let rows: Vec<(Date, Decimal, Decimal)> = sqlx::query_as(
            "select day, buy, sell from tax_ptax_daily where day between $1 and $2 order by day",
        )
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(day, buy, sell)| {
                (
                    day,
                    Ptax {
                        buy: buy.normalize(),
                        sell: sell.normalize(),
                    },
                )
            })
            .collect())
    }

    /// O primeiro e o último dia guardados.
    pub async fn tax_ptax_span(&self) -> Result<Option<(Date, Date)>, StoreError> {
        let (first, last): (Option<Date>, Option<Date>) =
            sqlx::query_as("select min(day), max(day) from tax_ptax_daily")
                .fetch_one(&self.pool)
                .await?;
        Ok(first.zip(last))
    }

    /// Grava (ou corrige) a PTAX dos dias dados, sob o advisory lock da tabela
    /// (duas réplicas gravam uma de cada vez; o resultado é o mesmo).
    pub async fn upsert_tax_ptax(&self, values: &[(Date, Ptax)]) -> Result<(), StoreError> {
        if values.is_empty() {
            return Ok(());
        }
        let days: Vec<Date> = values.iter().map(|(day, _)| *day).collect();
        let buys: Vec<Decimal> = values.iter().map(|(_, p)| p.buy).collect();
        let sells: Vec<Decimal> = values.iter().map(|(_, p)| p.sell).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind("tax_ptax_daily")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "insert into tax_ptax_daily (day, buy, sell, fetched_at)
             select d, b, s, now() from unnest($1::date[], $2::numeric[], $3::numeric[]) as t (d, b, s)
             on conflict (day) do update
                set buy = excluded.buy, sell = excluded.sell, fetched_at = excluded.fetched_at",
        )
        .bind(&days)
        .bind(&buys)
        .bind(&sells)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
