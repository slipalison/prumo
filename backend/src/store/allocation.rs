//! A configuração do motor do aporte por carteira (`allocation_settings`).

use uuid::Uuid;

use super::{Store, StoreError};
use crate::domain::allocation::Limits;
use crate::domain::portfolio::PortfolioId;

impl Store {
    /// Os guarda-corpos da carteira. Sem linha gravada, tudo desligado.
    pub async fn allocation_limits(&self, portfolio: PortfolioId) -> Result<Limits, StoreError> {
        let row: Option<(Option<i32>,)> =
            sqlx::query_as("select max_asset_bp from allocation_settings where portfolio_id = $1")
                .bind(portfolio.as_uuid())
                .fetch_optional(&self.pool)
                .await?;
        Ok(Limits {
            max_asset_bp: row
                .and_then(|(bp,)| bp)
                .and_then(|bp| u32::try_from(bp).ok()),
        })
    }

    pub async fn set_allocation_limits(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        limits: Limits,
    ) -> Result<(), StoreError> {
        let bp = limits
            .max_asset_bp
            .map(|bp| {
                i32::try_from(bp).map_err(|_| StoreError::Invalid("limite fora da faixa".into()))
            })
            .transpose()?;
        sqlx::query(
            "insert into allocation_settings (user_id, portfolio_id, max_asset_bp) values ($1, $2, $3)
             on conflict (portfolio_id) do update set max_asset_bp = excluded.max_asset_bp, updated_at = now()",
        )
        .bind(user)
        .bind(portfolio.as_uuid())
        .bind(bp)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
