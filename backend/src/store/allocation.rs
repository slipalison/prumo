//! A configuração do motor do aporte por carteira (`allocation_settings`).

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::assistant_changes::{settings::record_values, NewChange};
use super::{lock_user, Store, StoreError};
use crate::domain::allocation::Limits;
use crate::domain::assistant_changes::decimal_text;
use crate::domain::portfolio::PortfolioId;

/// Os guarda-corpos da carteira, na conexão dada. Sem linha gravada, tudo
/// desligado.
pub(crate) async fn limits_in(
    conn: &mut PgConnection,
    portfolio: PortfolioId,
) -> Result<Limits, StoreError> {
    let row: Option<(Option<i32>,)> =
        sqlx::query_as("select max_asset_bp from allocation_settings where portfolio_id = $1")
            .bind(portfolio.as_uuid())
            .fetch_optional(conn)
            .await?;
    Ok(Limits {
        max_asset_bp: row
            .and_then(|(bp,)| bp)
            .and_then(|bp| u32::try_from(bp).ok()),
    })
}

/// Grava o limite da carteira, na conexão dada (o setter da tela).
pub(crate) async fn save_limits_in(
    conn: &mut PgConnection,
    user: Uuid,
    portfolio: PortfolioId,
    limits: Limits,
) -> Result<(), StoreError> {
    let bp = limits
        .max_asset_bp
        .map(|bp| i32::try_from(bp).map_err(|_| StoreError::Invalid("limite fora da faixa".into())))
        .transpose()?;
    sqlx::query(
        "insert into allocation_settings (user_id, portfolio_id, max_asset_bp) values ($1, $2, $3)
         on conflict (portfolio_id) do update set max_asset_bp = excluded.max_asset_bp, updated_at = now()",
    )
    .bind(user)
    .bind(portfolio.as_uuid())
    .bind(bp)
    .execute(conn)
    .await?;
    Ok(())
}

/// O limite como o histórico guarda: o percentual em texto exato, ou `null`.
fn limit_value(limits: Limits) -> Value {
    json!({
        "max_asset_percent": limits
            .max_asset_bp
            .map(|bp| decimal_text(Decimal::new(i64::from(bp), 2))),
    })
}

/// O limite de hoje no formato do desfazer.
pub(crate) async fn limit_values_in(
    conn: &mut PgConnection,
    portfolio: PortfolioId,
) -> Result<Value, StoreError> {
    Ok(limit_value(limits_in(conn, portfolio).await?))
}

/// Grava de volta o limite de `values` (`{"max_asset_percent": "15" | null}`).
/// `false`: o valor guardado não se lê (nada se faz).
pub(crate) async fn restore_limit_in(
    conn: &mut PgConnection,
    user: Uuid,
    portfolio: PortfolioId,
    values: &Value,
) -> Result<bool, StoreError> {
    let Some(percent) = values.get("max_asset_percent") else {
        return Ok(false);
    };
    let bp = match percent {
        Value::Null => None,
        Value::String(text) => {
            let Some(bp) = text
                .parse::<Decimal>()
                .ok()
                .and_then(|p| (p * Decimal::ONE_HUNDRED).to_u32())
            else {
                return Ok(false);
            };
            Some(bp)
        }
        _ => return Ok(false),
    };
    save_limits_in(conn, user, portfolio, Limits { max_asset_bp: bp }).await?;
    Ok(true)
}

impl Store {
    /// Os guarda-corpos da carteira. Sem linha gravada, tudo desligado.
    pub async fn allocation_limits(&self, portfolio: PortfolioId) -> Result<Limits, StoreError> {
        let mut conn = self.pool.acquire().await?;
        limits_in(&mut conn, portfolio).await
    }

    pub async fn set_allocation_limits(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        limits: Limits,
    ) -> Result<(), StoreError> {
        let mut conn = self.pool.acquire().await?;
        save_limits_in(&mut conn, user, portfolio, limits).await
    }

    /// Grava o limite e, com `change` (a ação de um assistente), o histórico
    /// na mesma transação. `false`: o limite já era esse, nada se gravou.
    pub async fn save_allocation_limits(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        limits: Limits,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let before = limits_in(&mut tx, portfolio).await?;
        if before == limits {
            return Ok(false);
        }
        save_limits_in(&mut tx, user, portfolio, limits).await?;
        if let Some(change) = change {
            record_values(&mut tx, change, limit_value(before), limit_value(limits)).await?;
        }
        tx.commit().await?;
        Ok(true)
    }
}
