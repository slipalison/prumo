//! Titulares do IR (migração 0045): quem declara (o CPF, sem guardar o
//! número). Toda pessoa tem o titular "Eu" (`is_self`, com o id dela); a
//! carteira de familiar ganha outro titular e é apurada à parte (resposta 4
//! do dono). `portfolios.taxpayer_id` diz de quem é cada carteira; nulo = fora
//! do IR.

use sqlx::FromRow;
use uuid::Uuid;

use super::assistant_changes::rows::{Effect, Kept, RowKey};
use super::assistant_changes::NewChange;
use super::tax::{kept_before, record_kept};
use super::{is_unique_violation, Store, StoreError};

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Taxpayer {
    pub id: Uuid,
    pub name: String,
    /// O titular da própria pessoa ("Eu"): não sai.
    pub is_self: bool,
}

/// Um titular com as carteiras dele (arquivadas inclusive), na ordem da
/// pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxpayerPortfolios {
    pub taxpayer: Taxpayer,
    pub portfolios: Vec<Uuid>,
}

/// Por que um titular não saiu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxpayerRemoval {
    Removed,
    NotFound,
    /// O "Eu" não sai.
    IsSelf,
    /// Ainda há carteira com ele: troque o titular dela antes.
    InUse,
}

#[derive(FromRow)]
struct TaxpayerRow {
    id: Uuid,
    name: String,
    is_self: bool,
    portfolios: Vec<Uuid>,
}

impl Store {
    /// Os titulares da pessoa ("Eu" primeiro, depois pelo nome), cada um com
    /// as carteiras dele.
    pub async fn taxpayers(&self, user: Uuid) -> Result<Vec<TaxpayerPortfolios>, StoreError> {
        let rows: Vec<TaxpayerRow> = sqlx::query_as(
            "select t.id, t.name, t.is_self,
                    coalesce(array_agg(p.id order by p.position, p.name, p.id)
                             filter (where p.id is not null), '{}') as portfolios
               from taxpayers t
               left join portfolios p on p.taxpayer_id = t.id
              where t.user_id = $1
              group by t.id
              order by t.is_self desc, t.name, t.id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| TaxpayerPortfolios {
                taxpayer: Taxpayer {
                    id: row.id,
                    name: row.name,
                    is_self: row.is_self,
                },
                portfolios: row.portfolios,
            })
            .collect())
    }

    /// O titular, se for da pessoa.
    pub async fn taxpayer(&self, user: Uuid, id: Uuid) -> Result<Option<Taxpayer>, StoreError> {
        Ok(
            sqlx::query_as(
                "select id, name, is_self from taxpayers where user_id = $1 and id = $2",
            )
            .bind(user)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?,
        )
    }

    /// O titular "Eu" da pessoa.
    pub async fn self_taxpayer(&self, user: Uuid) -> Result<Option<Taxpayer>, StoreError> {
        Ok(
            sqlx::query_as(
                "select id, name, is_self from taxpayers where user_id = $1 and is_self",
            )
            .bind(user)
            .fetch_optional(&self.pool)
            .await?,
        )
    }

    /// As carteiras do titular, arquivadas inclusive (a venda de uma carteira
    /// arquivada aconteceu e conta no IR).
    pub async fn taxpayer_portfolios(&self, taxpayer: Uuid) -> Result<Vec<Uuid>, StoreError> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "select id from portfolios where taxpayer_id = $1 order by position, name, id",
        )
        .bind(taxpayer)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    /// Um titular novo. `Duplicate` se a pessoa já tem um com o nome. Com
    /// `change` (o assistente), a ação entra no histórico na mesma transação,
    /// pelo motor de linhas.
    pub async fn create_taxpayer(
        &self,
        user: Uuid,
        name: &str,
        change: Option<&NewChange<'_>>,
    ) -> Result<Taxpayer, StoreError> {
        let id = Uuid::new_v4();
        let mut tx = self.pool.begin().await?;
        let before = kept_before(
            &mut tx,
            change,
            Kept::Taxpayer,
            &RowKey::Id(id),
            Effect::Writes,
        )
        .await?;
        let created = sqlx::query_as(
            "insert into taxpayers (id, user_id, name) values ($1, $2, $3)
             returning id, name, is_self",
        )
        .bind(id)
        .bind(user)
        .bind(name)
        .fetch_one(&mut *tx)
        .await;
        let taxpayer = match created {
            Ok(taxpayer) => taxpayer,
            Err(error) if is_unique_violation(&error) => return Err(StoreError::Duplicate),
            Err(error) => return Err(error.into()),
        };
        record_kept(&mut tx, change, before).await?;
        tx.commit().await?;
        Ok(taxpayer)
    }

    /// Troca o nome. `None` se o titular não é da pessoa; `Duplicate` se o
    /// nome já é de outro titular dela. Com `change` (o assistente), a troca
    /// que mudou o nome entra no histórico na mesma transação.
    pub async fn rename_taxpayer(
        &self,
        user: Uuid,
        id: Uuid,
        name: &str,
        change: Option<&NewChange<'_>>,
    ) -> Result<Option<Taxpayer>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let before = kept_before(
            &mut tx,
            change,
            Kept::Taxpayer,
            &RowKey::Id(id),
            Effect::Writes,
        )
        .await?;
        let renamed = sqlx::query_as(
            "update taxpayers set name = $3 where user_id = $1 and id = $2
             returning id, name, is_self",
        )
        .bind(user)
        .bind(id)
        .bind(name)
        .fetch_optional(&mut *tx)
        .await;
        let taxpayer = match renamed {
            Ok(Some(taxpayer)) => taxpayer,
            Ok(None) => return Ok(None),
            Err(error) if is_unique_violation(&error) => return Err(StoreError::Duplicate),
            Err(error) => return Err(error.into()),
        };
        record_kept(&mut tx, change, before).await?;
        tx.commit().await?;
        Ok(Some(taxpayer))
    }

    /// Tira um titular sem carteira (o saldo, os DARFs pagos e o IR retido
    /// dele saem junto, pela chave estrangeira). O "Eu" não sai.
    pub async fn delete_taxpayer(
        &self,
        user: Uuid,
        id: Uuid,
    ) -> Result<TaxpayerRemoval, StoreError> {
        let mut tx = self.pool.begin().await?;
        let found: Option<(bool,)> = sqlx::query_as(
            "select is_self from taxpayers where user_id = $1 and id = $2 for update",
        )
        .bind(user)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let outcome = match found {
            None => TaxpayerRemoval::NotFound,
            Some((true,)) => TaxpayerRemoval::IsSelf,
            Some((false,)) => {
                // O `for update` acima segura a chave estrangeira: quem liga
                // uma carteira a este titular agora espera e depois falha.
                let (in_use,): (bool,) = sqlx::query_as(
                    "select exists (select 1 from portfolios where taxpayer_id = $1)",
                )
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                if in_use {
                    TaxpayerRemoval::InUse
                } else {
                    sqlx::query("delete from taxpayers where id = $1")
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    TaxpayerRemoval::Removed
                }
            }
        };
        tx.commit().await?;
        Ok(outcome)
    }

    /// Liga a carteira a um titular da pessoa (`None`: fora do IR). `false`
    /// se a carteira não é da pessoa. O titular já foi conferido por quem
    /// chama; a chave composta recusa titular de outra pessoa.
    pub async fn set_portfolio_taxpayer(
        &self,
        user: Uuid,
        portfolio: Uuid,
        taxpayer: Option<Uuid>,
    ) -> Result<bool, StoreError> {
        let done =
            sqlx::query("update portfolios set taxpayer_id = $3 where user_id = $1 and id = $2")
                .bind(user)
                .bind(portfolio)
                .bind(taxpayer)
                .execute(&self.pool)
                .await?;
        Ok(done.rows_affected() == 1)
    }
}
