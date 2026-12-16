//! Os números da cesta pelos seus critérios (`strategy_settings`): o tamanho
//! da cesta por classe, a liquidez mínima e o teto por segmento. Sem linha, os
//! padrões de `domain::strategy::basket::Settings`.

use rust_decimal::Decimal;
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::assistant_changes::{settings::record_values, NewChange};
use super::{lock_user, Store, StoreError};
use crate::domain::assistant_changes::decimal_text;
use crate::domain::strategy::basket::Settings;

/// O que mudar nos números da cesta; `None` fica como está.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsPatch {
    pub basket_size: Option<u8>,
    pub min_liquidity: Option<Decimal>,
    pub max_per_segment: Option<u8>,
}

impl SettingsPatch {
    /// Os três números, tudo mandado (o `PUT` da tela).
    pub fn full(settings: &Settings) -> Self {
        Self {
            basket_size: Some(settings.basket_size),
            min_liquidity: Some(settings.min_liquidity),
            max_per_segment: Some(settings.max_per_segment),
        }
    }

    /// Os números de hoje com o que o pedido muda por cima.
    fn over(&self, current: &Settings) -> Settings {
        Settings {
            basket_size: self.basket_size.unwrap_or(current.basket_size),
            min_liquidity: self
                .min_liquidity
                .map_or(current.min_liquidity, |v| v.normalize()),
            max_per_segment: self.max_per_segment.unwrap_or(current.max_per_segment),
        }
    }
}

/// Os números da pessoa, ou os padrões, na conexão dada.
pub(crate) async fn settings_in(
    conn: &mut PgConnection,
    user: Uuid,
) -> Result<Settings, StoreError> {
    let row: Option<(i16, Decimal, i16)> = sqlx::query_as(
        "select basket_size, min_liquidity, max_per_segment from strategy_settings
          where user_id = $1",
    )
    .bind(user)
    .fetch_optional(conn)
    .await?;
    let defaults = Settings::default();
    Ok(row.map_or(defaults, |(size, liquidity, segment)| Settings {
        basket_size: u8::try_from(size).unwrap_or(defaults.basket_size),
        min_liquidity: liquidity.normalize(),
        max_per_segment: u8::try_from(segment).unwrap_or(defaults.max_per_segment),
    }))
}

/// Grava os números da pessoa, na conexão dada (o setter da tela).
pub(crate) async fn save_settings_in(
    conn: &mut PgConnection,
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
    .execute(conn)
    .await?;
    Ok(())
}

/// As chaves de `keys` (as que a ação mexeu) com o valor de `settings`, em
/// texto exato.
fn picked(settings: &Settings, keys: &[&str]) -> Value {
    let all = [
        ("basket_size", json!(settings.basket_size)),
        ("min_liquidity", json!(decimal_text(settings.min_liquidity))),
        ("max_per_segment", json!(settings.max_per_segment)),
    ];
    Value::Object(
        all.into_iter()
            .filter(|(key, _)| keys.contains(key))
            .map(|(key, value)| (key.to_owned(), value))
            .collect::<Map<_, _>>(),
    )
}

/// Os valores de hoje das chaves de `shape`, no formato do desfazer.
pub(crate) async fn setting_values_in(
    conn: &mut PgConnection,
    user: Uuid,
    shape: &Value,
) -> Result<Value, StoreError> {
    let settings = settings_in(conn, user).await?;
    let keys: Vec<&str> = shape
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default();
    Ok(picked(&settings, &keys))
}

/// Grava de volta os números de `values`, só as chaves que ele traz. `false`:
/// o valor guardado não se lê.
pub(crate) async fn restore_settings_in(
    conn: &mut PgConnection,
    user: Uuid,
    values: &Value,
) -> Result<bool, StoreError> {
    let number = |key: &str| values.get(key).and_then(Value::as_u64);
    let size = number("basket_size").map(u8::try_from).transpose();
    let segment = number("max_per_segment").map(u8::try_from).transpose();
    let liquidity = values
        .get("min_liquidity")
        .map(|v| v.as_str().and_then(|text| text.parse::<Decimal>().ok()));
    let (Ok(basket_size), Ok(max_per_segment)) = (size, segment) else {
        return Ok(false);
    };
    if liquidity == Some(None) {
        return Ok(false);
    }
    let patch = SettingsPatch {
        basket_size,
        min_liquidity: liquidity.flatten(),
        max_per_segment,
    };
    let current = settings_in(conn, user).await?;
    save_settings_in(conn, user, &patch.over(&current)).await?;
    Ok(true)
}

impl Store {
    /// Os números da pessoa, ou os padrões.
    pub async fn strategy_settings(&self, user: Uuid) -> Result<Settings, StoreError> {
        let mut conn = self.pool.acquire().await?;
        settings_in(&mut conn, user).await
    }

    /// Grava os números da pessoa (a faixa já conferida na API; o banco
    /// confere de novo).
    pub async fn set_strategy_settings(
        &self,
        user: Uuid,
        settings: &Settings,
    ) -> Result<(), StoreError> {
        let mut conn = self.pool.acquire().await?;
        save_settings_in(&mut conn, user, settings).await
    }

    /// Muda os números que `patch` traz (a faixa já conferida na API) e, com
    /// `change` (a ação de um assistente), grava o histórico na mesma
    /// transação, só das chaves que mudaram. Devolve os números de agora e se
    /// algo mudou (`false`: nada se gravou).
    pub async fn change_strategy_settings(
        &self,
        user: Uuid,
        patch: &SettingsPatch,
        change: Option<&NewChange<'_>>,
    ) -> Result<(Settings, bool), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let before = settings_in(&mut tx, user).await?;
        let after = patch.over(&before);
        if before == after {
            return Ok((after, false));
        }
        save_settings_in(&mut tx, user, &after).await?;
        if let Some(change) = change {
            let moved: Vec<&str> = ["basket_size", "min_liquidity", "max_per_segment"]
                .into_iter()
                .filter(|key| picked(&before, &[key]) != picked(&after, &[key]))
                .collect();
            record_values(
                &mut tx,
                change,
                picked(&before, &moved),
                picked(&after, &moved),
            )
            .await?;
        }
        tx.commit().await?;
        Ok((after, true))
    }
}
