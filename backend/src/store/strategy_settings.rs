//! Os números da cesta pelos seus critérios (`strategy_settings`): o tamanho
//! da cesta por classe, a liquidez mínima e o teto por segmento. Sem linha, os
//! padrões de `domain::strategy::basket::Settings`.

use rust_decimal::Decimal;
use uuid::Uuid;

use super::{Store, StoreError};
use crate::domain::strategy::basket::Settings;

impl Store {
    /// Os números da pessoa, ou os padrões.
    pub async fn strategy_settings(&self, user: Uuid) -> Result<Settings, StoreError> {
        let row: Option<(i16, Decimal, i16)> = sqlx::query_as(
            "select basket_size, min_liquidity, max_per_segment from strategy_settings
              where user_id = $1",
        )
        .bind(user)
        .fetch_optional(&self.pool)
        .await?;
        let defaults = Settings::default();
        Ok(row.map_or(defaults, |(size, liquidity, segment)| Settings {
            basket_size: u8::try_from(size).unwrap_or(defaults.basket_size),
            min_liquidity: liquidity.normalize(),
            max_per_segment: u8::try_from(segment).unwrap_or(defaults.max_per_segment),
        }))
    }

    /// Grava os números da pessoa (a faixa já conferida na API; o banco
    /// confere de novo).
    pub async fn set_strategy_settings(
        &self,
        user: Uuid,
        settings: &Settings,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into strategy_settings (user_id, basket_size, min_liquidity, max_per_segment)
             values ($1, $2, $3, $4)
             on conflict (user_id) do update set
                basket_size = excluded.basket_size,
                min_liquidity = excluded.min_liquidity,
                max_per_segment = excluded.max_per_segment,
                updated_at = now()",
        )
        .bind(user)
        .bind(i16::from(settings.basket_size))
        .bind(settings.min_liquidity)
        .bind(i16::from(settings.max_per_segment))
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
