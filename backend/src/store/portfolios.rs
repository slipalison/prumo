//! As carteiras da pessoa (migração 0045). Contrato das consultas por carteira
//! em `docs/api.md`, "Carteiras": leitura recebe `&Scope` e filtra
//! `portfolio_id = any($1)`; escrita recebe `PortfolioId`.

use sqlx::{Postgres, Transaction as DbTransaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Store, StoreError};
use crate::domain::portfolio::{PortfolioId, Scope};

/// Nome da carteira 1 de quem chega. Texto que a pessoa lê.
pub const FIRST_PORTFOLIO_NAME: &str = "Minha carteira";
/// Nome do titular da própria pessoa.
pub const SELF_TAXPAYER_NAME: &str = "Eu";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portfolio {
    pub id: PortfolioId,
    pub name: String,
    pub position: i16,
    /// O titular do IR; nulo = a carteira fica fora do IR.
    pub taxpayer_id: Option<Uuid>,
    /// A partir de quando o caixa da carteira conta (`domain::cash`).
    pub cash_since: Date,
    pub archived_at: Option<OffsetDateTime>,
}

type PortfolioRow = (
    Uuid,
    String,
    i16,
    Option<Uuid>,
    Date,
    Option<OffsetDateTime>,
);

fn from_row((id, name, position, taxpayer_id, cash_since, archived_at): PortfolioRow) -> Portfolio {
    Portfolio {
        id: PortfolioId(id),
        name,
        position,
        taxpayer_id,
        cash_since,
        archived_at,
    }
}

impl Store {
    /// As carteiras da pessoa, arquivadas inclusive, na ordem dela.
    pub async fn portfolios(&self, user: Uuid) -> Result<Vec<Portfolio>, StoreError> {
        let rows: Vec<PortfolioRow> = sqlx::query_as(
            "select id, name, position, taxpayer_id, cash_since, archived_at
               from portfolios where user_id = $1
              order by position, name, id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(from_row).collect())
    }

    /// A carteira, se for da pessoa (de outra pessoa = não existe).
    pub async fn portfolio(
        &self,
        user: Uuid,
        id: PortfolioId,
    ) -> Result<Option<Portfolio>, StoreError> {
        let row: Option<PortfolioRow> = sqlx::query_as(
            "select id, name, position, taxpayer_id, cash_since, archived_at
               from portfolios where user_id = $1 and id = $2",
        )
        .bind(user)
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(from_row))
    }

    /// As carteiras de "Todas": as não arquivadas, na ordem da pessoa.
    pub async fn active_portfolio_ids(&self, user: Uuid) -> Result<Vec<PortfolioId>, StoreError> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "select id from portfolios
              where user_id = $1 and archived_at is null
              order by position, name, id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(id,)| PortfolioId(id)).collect())
    }

    /// A união das carteiras da pessoa ("Todas"): o alcance das rotas da
    /// pessoa que marcam "está na carteira" e das tarefas que olham a pessoa
    /// inteira.
    pub async fn person_scope(&self, user: Uuid) -> Result<Scope, StoreError> {
        Ok(Scope::All {
            user,
            ids: self.active_portfolio_ids(user).await?,
        })
    }
}

/// Garante a carteira 1 e o titular "Eu" da pessoa, com o id dela. O gatilho
/// de `users` (0045/0046) já cria os dois quando a pessoa entra; aqui é o
/// caminho do código, que não depende dele. O caixa começa hoje (Brasília):
/// `users.cash_since` sai na 0046, e este caminho não o lê mais.
pub(super) async fn ensure_first_portfolio(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
) -> Result<(), StoreError> {
    sqlx::query(
        "insert into taxpayers (id, user_id, name, is_self, created_at)
         select id, id, $2, true, created_at from users where id = $1
         on conflict do nothing",
    )
    .bind(user)
    .bind(SELF_TAXPAYER_NAME)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "insert into portfolios (id, user_id, name, position, taxpayer_id, cash_since, created_at)
         select id, id, $2, 1, id, (now() at time zone 'America/Sao_Paulo')::date, created_at
           from users where id = $1
         on conflict do nothing",
    )
    .bind(user)
    .bind(FIRST_PORTFOLIO_NAME)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
