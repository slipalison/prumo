//! O histórico das ações de um assistente pelo MCP (migração 0073;
//! docs/mcp.md, "Desfazer"): seguir, deixar de seguir, adicionar à carteira e
//! escolher teto. Uma linha por ação aceita que mudou alguma coisa, com o
//! antes e o depois (`domain::assistant_changes`) e, quando desfeita, quando e
//! por onde. As respostas do questionário continuam em `answer_events`.

use std::collections::HashMap;

use serde_json::Value;
use sqlx::types::Json;
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{Store, StoreError};
use crate::domain::answers::{Client, Origin};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::{ChangeAction, Records};
use crate::domain::portfolio::PortfolioId;
use crate::store::answers::market_text;

/// Uma ação a registrar.
#[derive(Debug, Clone)]
pub struct NewChange<'a> {
    pub user: Uuid,
    pub client: &'a Client,
    pub action: ChangeAction,
    pub market: Market,
    pub symbol: &'a str,
    pub asset_class: Option<AssetClass>,
    pub portfolio: Option<PortfolioId>,
    pub asset_id: Option<Uuid>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub at: OffsetDateTime,
}

/// Uma ação registrada, com o nome da carteira (se ela ainda existe).
#[derive(Debug, Clone, PartialEq)]
pub struct AssistantChange {
    pub id: Uuid,
    pub at: OffsetDateTime,
    pub client_name: Option<String>,
    pub action: ChangeAction,
    /// `b3` ou `us`.
    pub market: String,
    pub symbol: String,
    pub asset_class: Option<AssetClass>,
    pub portfolio: Option<(PortfolioId, String)>,
    pub asset_id: Option<Uuid>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub undone: Option<(OffsetDateTime, Origin)>,
}

impl AssistantChange {
    pub fn market(&self) -> Market {
        if self.market == "us" {
            Market::Us
        } else {
            Market::B3
        }
    }
}

#[derive(FromRow)]
struct ChangeRow {
    id: Uuid,
    at: OffsetDateTime,
    client_name: Option<String>,
    action: String,
    market: String,
    symbol: String,
    asset_class: Option<String>,
    portfolio_id: Option<Uuid>,
    portfolio_name: Option<String>,
    asset_id: Option<Uuid>,
    before: Option<Json<Value>>,
    after: Option<Json<Value>>,
    undone_at: Option<OffsetDateTime>,
    undone_origin: Option<String>,
}

impl TryFrom<ChangeRow> for AssistantChange {
    type Error = StoreError;

    fn try_from(r: ChangeRow) -> Result<Self, Self::Error> {
        let action = ChangeAction::parse(&r.action)
            .ok_or_else(|| StoreError::Invalid(format!("acao do assistente: {}", r.action)))?;
        let undone = match (
            r.undone_at,
            r.undone_origin.as_deref().and_then(Origin::parse),
        ) {
            (Some(at), Some(origin)) => Some((at, origin)),
            _ => None,
        };
        Ok(AssistantChange {
            id: r.id,
            at: r.at,
            client_name: r.client_name,
            action,
            market: r.market,
            symbol: r.symbol,
            asset_class: r.asset_class.as_deref().and_then(AssetClass::parse),
            portfolio: r
                .portfolio_id
                .zip(r.portfolio_name)
                .map(|(id, name)| (PortfolioId(id), name)),
            asset_id: r.asset_id,
            before: r.before.map(|j| j.0),
            after: r.after.map(|j| j.0),
            undone,
        })
    }
}

/// As colunas de uma ação, com o nome da carteira.
macro_rules! change_select {
    () => {
        "select c.id, c.at, c.client_name, c.action, c.market, c.symbol, c.asset_class,
                c.portfolio_id, p.name as portfolio_name, c.asset_id, c.before, c.after,
                c.undone_at, c.undone_origin
           from assistant_changes c
           left join portfolios p on p.id = c.portfolio_id"
    };
}

fn changes(rows: Vec<ChangeRow>) -> Result<Vec<AssistantChange>, StoreError> {
    rows.into_iter().map(AssistantChange::try_from).collect()
}

fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl Store {
    /// Registra uma ação do assistente; devolve o id.
    pub async fn record_assistant_change(
        &self,
        change: &NewChange<'_>,
    ) -> Result<Uuid, StoreError> {
        let id = Uuid::new_v4();
        sqlx::query(
            "insert into assistant_changes (id, user_id, client_key, client_name, action, market,
                                            symbol, asset_class, portfolio_id, asset_id, before,
                                            after, at)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(change.user)
        .bind(&change.client.key)
        .bind(&change.client.name)
        .bind(change.action.as_str())
        .bind(market_text(change.market))
        .bind(change.symbol)
        .bind(change.asset_class.map(AssetClass::as_str))
        .bind(change.portfolio.map(PortfolioId::as_uuid))
        .bind(change.asset_id)
        .bind(change.before.as_ref().map(Json))
        .bind(change.after.as_ref().map(Json))
        .bind(change.at)
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// As ações desde `since` (todas com `None`), da mais nova.
    pub async fn assistant_changes(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
        limit: i64,
    ) -> Result<Vec<AssistantChange>, StoreError> {
        let rows: Vec<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and ($2::timestamptz is null or c.at >= $2)
              order by c.at desc, c.id limit $3"
        ))
        .bind(user)
        .bind(since)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        changes(rows)
    }

    /// As ações num ativo (mercado e símbolo), da mais nova.
    pub async fn assistant_changes_on(
        &self,
        user: Uuid,
        market: Market,
        symbol: &str,
        limit: i64,
    ) -> Result<Vec<AssistantChange>, StoreError> {
        let rows: Vec<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and c.market = $2 and c.symbol = $3
              order by c.at desc, c.id limit $4"
        ))
        .bind(user)
        .bind(market_text(market))
        .bind(symbol)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        changes(rows)
    }

    /// Uma ação da pessoa (de outra pessoa = não existe).
    pub async fn assistant_change(
        &self,
        user: Uuid,
        id: Uuid,
    ) -> Result<Option<AssistantChange>, StoreError> {
        let row: Option<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and c.id = $2"
        ))
        .bind(user)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(AssistantChange::try_from).transpose()
    }

    /// A ação mais nova ainda não desfeita.
    pub async fn latest_open_assistant_change(
        &self,
        user: Uuid,
    ) -> Result<Option<AssistantChange>, StoreError> {
        let row: Option<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and c.undone_at is null
              order by c.at desc, c.id limit 1"
        ))
        .bind(user)
        .fetch_optional(&self.pool)
        .await?;
        row.map(AssistantChange::try_from).transpose()
    }

    /// Marca a ação como desfeita, se ainda não estava. `false`: outro pedido
    /// já desfez (ou desfaz agora).
    pub async fn claim_assistant_undo(
        &self,
        user: Uuid,
        id: Uuid,
        origin: Origin,
        at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        let done = sqlx::query(
            "update assistant_changes set undone_at = $3, undone_origin = $4
              where user_id = $1 and id = $2 and undone_at is null",
        )
        .bind(user)
        .bind(id)
        .bind(at)
        .bind(origin.as_str())
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Desfaz a marca de [`Store::claim_assistant_undo`] (o desfazer não
    /// aconteceu).
    pub async fn release_assistant_undo(&self, user: Uuid, id: Uuid) -> Result<(), StoreError> {
        sqlx::query(
            "update assistant_changes set undone_at = null, undone_origin = null
              where user_id = $1 and id = $2",
        )
        .bind(user)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Quantas ações desde `since` (todas com `None`).
    pub async fn assistant_change_count(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
    ) -> Result<u32, StoreError> {
        let (total,): (i64,) = sqlx::query_as(
            "select count(*) from assistant_changes
              where user_id = $1 and ($2::timestamptz is null or at >= $2)",
        )
        .bind(user)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        Ok(count(total))
    }

    /// O que cada ativo da pessoa já tem no livro e na renda (só os que
    /// existem aparecem).
    pub async fn asset_records(
        &self,
        user: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Records>, StoreError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, i64, i64, i64, i64)> = sqlx::query_as(
            "select a.id,
                    (select count(*) from transactions t
                      where t.asset_id = a.id and t.kind = 'opening'),
                    (select count(*) from transactions t
                      where t.asset_id = a.id and t.kind <> 'opening'),
                    (select count(*) from contribution_items i where i.asset_id = a.id),
                    (select count(*) from income_events e where e.asset_id = a.id)
               from assets a
              where a.user_id = $1 and a.id = any($2)",
        )
        .bind(user)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, openings, others, contributions, income)| {
                (
                    id,
                    Records {
                        openings: count(openings),
                        others: count(others),
                        contributions: count(contributions),
                        income: count(income),
                    },
                )
            })
            .collect())
    }
}
