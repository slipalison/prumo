//! Carteira › Aportes: o livro do alcance como a página o lê
//! (`domain::contribution_days`) e o preço do dia que o Desempenho usou (as
//! posições das fotos), para as pontes com ele.

use std::collections::HashMap;

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::Date;
use uuid::Uuid;

use super::ledger::Source;
use super::{decode_error, Store, StoreError};
use crate::domain::asset_class::AssetClass;
use crate::domain::contribution_days::{BookEntry, Origin};
use crate::domain::ledger::Kind;
use crate::domain::performance::Position;
use crate::domain::portfolio::{PortfolioId, Scope};

#[derive(FromRow)]
struct BookRow {
    id: Uuid,
    portfolio_id: Uuid,
    seq: i64,
    asset_id: Option<Uuid>,
    symbol: Option<String>,
    display_name: String,
    asset_class: String,
    listed_on_b3: bool,
    treasury: bool,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    currency: String,
    fx_rate: Option<Decimal>,
    source: String,
    has_external_ref: bool,
    contribution_id: Option<Uuid>,
    transfer_id: Option<Uuid>,
}

/// A origem que a página mostra: a importação é B3; o que veio à mão ou da
/// migração de antes do livro é Manual; o "Já comprei" do Aportar é Aportar.
fn origin(source: Source) -> Origin {
    match source {
        Source::B3Import => Origin::B3,
        Source::Manual | Source::Migration => Origin::Manual,
        Source::Plan => Origin::Aportar,
    }
}

impl TryFrom<BookRow> for BookEntry {
    type Error = sqlx::Error;

    fn try_from(row: BookRow) -> Result<Self, Self::Error> {
        let source = Source::parse(&row.source).ok_or_else(|| decode_error(&row.source))?;
        Ok(BookEntry {
            id: row.id,
            portfolio_id: PortfolioId(row.portfolio_id),
            seq: row.seq,
            asset_id: row.asset_id,
            symbol: row.symbol,
            display_name: row.display_name,
            asset_class: AssetClass::parse(&row.asset_class)
                .ok_or_else(|| decode_error(&row.asset_class))?,
            listed_on_b3: row.listed_on_b3,
            treasury: row.treasury,
            kind: Kind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
            trade_date: row.trade_date,
            quantity: row.quantity.normalize(),
            unit_price: row.unit_price.map(|p| p.normalize()),
            fees: row.fees.normalize(),
            currency: row.currency,
            fx_rate: row.fx_rate.map(|r| r.normalize()),
            origin: origin(source),
            matched_b3: row.has_external_ref && source != Source::B3Import,
            contribution_id: row.contribution_id,
            transfer_id: row.transfer_id,
        })
    }
}

impl Store {
    /// O livro inteiro do alcance (em "Todas", o das carteiras ativas), na
    /// ordem do livro, com o cadastro do ativo que a página precisa. Ativo
    /// removido vem com `asset_id` nulo (a regra o deixa fora).
    pub async fn contribution_book(&self, scope: &Scope) -> Result<Vec<BookEntry>, StoreError> {
        let rows: Vec<BookRow> = sqlx::query_as(
            "select t.id, t.portfolio_id, t.seq, t.asset_id, t.symbol, t.display_name,
                    t.asset_class, coalesce(a.listed_on_b3, false) as listed_on_b3,
                    coalesce(a.treasury, false) as treasury, t.kind, t.trade_date, t.quantity,
                    t.unit_price, t.fees, t.currency, t.fx_rate, t.source,
                    t.external_ref is not null as has_external_ref, t.contribution_id,
                    t.transfer_id
               from transactions t
               left join assets a on a.id = t.asset_id
              where t.portfolio_id = any($1)
              order by t.trade_date, t.seq",
        )
        .bind(scope.ids())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(BookEntry::try_from)
            .collect::<Result<_, _>>()?)
    }

    /// As posições das fotos gravadas da carteira nos dias pedidos (o preço
    /// do dia em reais de cada ativo, o que o Desempenho usou). Dia sem foto
    /// não vem.
    pub async fn snapshot_positions(
        &self,
        portfolio: PortfolioId,
        dates: &[Date],
    ) -> Result<HashMap<Date, Vec<Position>>, StoreError> {
        if dates.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Date, String)> = sqlx::query_as(
            "select date, positions::text from portfolio_snapshots
              where portfolio_id = $1 and date = any($2)",
        )
        .bind(portfolio.as_uuid())
        .bind(dates)
        .fetch_all(&self.pool)
        .await?;
        let positions = rows
            .into_iter()
            .map(|(date, text)| {
                serde_json::from_str::<Vec<Position>>(&text)
                    .map(|positions| (date, positions))
                    .map_err(|e| sqlx::Error::Decode(format!("posicoes da foto: {e}").into()))
            })
            .collect::<Result<HashMap<_, _>, sqlx::Error>>()?;
        Ok(positions)
    }
}
