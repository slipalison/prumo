//! A estratégia escolhida de um objetivo (`objective_strategies`) e a
//! registrada no aporte (as colunas `strategy_*` de `contributions`).

use std::collections::HashMap;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx::{Postgres, Transaction as DbTransaction};
use uuid::Uuid;

use super::objectives::{owner_binds, owner_filter};
use super::{Store, StoreError};
use crate::domain::asset_class::AssetClass;
use crate::domain::portfolio::Scope;
use crate::domain::strategy::{ClassShare, Strategy};

/// O tipo de estratégia, como o banco guarda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategyKind {
    Balanced,
    Directed,
    /// A cesta (fase 2): o banco já aceita, a API ainda recusa.
    Basket,
}

impl StrategyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            StrategyKind::Balanced => "balanced",
            StrategyKind::Directed => "directed",
            StrategyKind::Basket => "basket",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            StrategyKind::Balanced,
            StrategyKind::Directed,
            StrategyKind::Basket,
        ]
        .into_iter()
        .find(|k| k.as_str() == value)
    }
}

/// Uma estratégia guardada: o tipo e as classes com as partes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredStrategy {
    pub kind: StrategyKind,
    pub classes: Vec<ClassShare>,
}

impl StoredStrategy {
    pub fn of(strategy: &Strategy) -> Self {
        match strategy {
            Strategy::Balanced => Self {
                kind: StrategyKind::Balanced,
                classes: Vec::new(),
            },
            Strategy::Directed(shares) => Self {
                kind: StrategyKind::Directed,
                classes: shares.clone(),
            },
        }
    }

    /// A estratégia que a conta usa; `None` na cesta (fase 2).
    pub fn strategy(&self) -> Option<Strategy> {
        match self.kind {
            StrategyKind::Balanced => Some(Strategy::Balanced),
            StrategyKind::Directed => Some(Strategy::Directed(self.classes.clone())),
            StrategyKind::Basket => None,
        }
    }
}

/// O aporte com a estratégia e o antes e o depois, calculados pelo servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContributionStrategy {
    pub strategy: StoredStrategy,
    pub objective_id: Option<Uuid>,
    pub goal_distance_before: Option<Decimal>,
    pub goal_distance_after: Option<Decimal>,
    pub objective_before: Option<Decimal>,
    pub objective_after: Option<Decimal>,
}

#[derive(Serialize, Deserialize)]
struct ShareJson {
    asset_class: String,
    share: Decimal,
}

#[derive(Serialize, Deserialize, Default)]
struct ParamsJson {
    #[serde(default)]
    classes: Vec<ShareJson>,
}

fn params_json(classes: &[ClassShare]) -> ParamsJson {
    ParamsJson {
        classes: classes
            .iter()
            .map(|c| ShareJson {
                asset_class: c.asset_class.as_str().to_owned(),
                share: c.share,
            })
            .collect(),
    }
}

/// Lê o que o banco guardou. Tipo ou classe desconhecida (de uma versão mais
/// nova) não quebra a leitura: a estratégia fica de fora.
fn stored(kind: &str, params: &serde_json::Value) -> Option<StoredStrategy> {
    let kind = StrategyKind::parse(kind)?;
    let parsed: ParamsJson = serde_json::from_value(params.clone()).unwrap_or_default();
    let classes = parsed
        .classes
        .into_iter()
        .map(|c| {
            Some(ClassShare {
                asset_class: AssetClass::parse(&c.asset_class)?,
                share: c.share,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(StoredStrategy { kind, classes })
}

/// As colunas de estratégia de um aporte, lidas de volta.
pub(super) struct ContributionStrategyColumns {
    pub kind: Option<String>,
    pub params: Option<Json<serde_json::Value>>,
    pub objective_id: Option<Uuid>,
    pub goal_distance_before: Option<Decimal>,
    pub goal_distance_after: Option<Decimal>,
    pub objective_before: Option<Decimal>,
    pub objective_after: Option<Decimal>,
}

impl ContributionStrategyColumns {
    pub(super) fn read(self) -> Option<ContributionStrategy> {
        let params = self.params.map(|j| j.0).unwrap_or(serde_json::Value::Null);
        Some(ContributionStrategy {
            strategy: stored(self.kind.as_deref()?, &params)?,
            objective_id: self.objective_id,
            goal_distance_before: self.goal_distance_before,
            goal_distance_after: self.goal_distance_after,
            objective_before: self.objective_before,
            objective_after: self.objective_after,
        })
    }
}

/// Grava a estratégia no aporte `id`, na mesma transação do registro.
pub(super) async fn write_contribution_strategy(
    tx: &mut DbTransaction<'_, Postgres>,
    id: Uuid,
    record: &ContributionStrategy,
) -> Result<(), StoreError> {
    sqlx::query(
        "update contributions
            set strategy_kind = $2, strategy_params = $3, objective_id = $4,
                goal_distance_before = $5, goal_distance_after = $6,
                objective_before = $7, objective_after = $8
          where id = $1",
    )
    .bind(id)
    .bind(record.strategy.kind.as_str())
    .bind(Json(params_json(&record.strategy.classes)))
    .bind(record.objective_id)
    .bind(record.goal_distance_before)
    .bind(record.goal_distance_after)
    .bind(record.objective_before)
    .bind(record.objective_after)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl Store {
    /// A estratégia escolhida de cada objetivo de `ids` que tem uma.
    pub async fn objective_strategies(
        &self,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, StoredStrategy>, StoreError> {
        let rows: Vec<(Uuid, String, Json<serde_json::Value>)> = sqlx::query_as(
            "select objective_id, kind, params from objective_strategies where objective_id = any($1)",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, kind, params)| Some((id, stored(&kind, &params.0)?)))
            .collect())
    }

    /// Deixa `strategy` escolhida no objetivo `id` do alcance. `false` quando o
    /// objetivo não é do alcance.
    pub async fn set_objective_strategy(
        &self,
        scope: &Scope,
        id: Uuid,
        strategy: &StoredStrategy,
    ) -> Result<bool, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let done = sqlx::query(concat!(
            "insert into objective_strategies (objective_id, kind, params, updated_at)
             select id, $4, $5, now() from objectives where id = $3 and ",
            owner_filter!(),
            " on conflict (objective_id) do update
                 set kind = excluded.kind, params = excluded.params, updated_at = now()"
        ))
        .bind(portfolio)
        .bind(user)
        .bind(id)
        .bind(strategy.kind.as_str())
        .bind(Json(params_json(&strategy.classes)))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() > 0)
    }

    /// Tira a estratégia escolhida do objetivo `id` do alcance. `false` quando
    /// o objetivo não é do alcance (sem escolha guardada também é `true`).
    pub async fn clear_objective_strategy(
        &self,
        scope: &Scope,
        id: Uuid,
    ) -> Result<bool, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let found: Option<(Uuid,)> = sqlx::query_as(concat!(
            "select id from objectives where id = $3 and ",
            owner_filter!()
        ))
        .bind(portfolio)
        .bind(user)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        if found.is_none() {
            return Ok(false);
        }
        sqlx::query("delete from objective_strategies where objective_id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn params_round_trip_and_unknown_values_are_dropped() {
        let classes = vec![ClassShare {
            asset_class: AssetClass::BrReits,
            share: dec!(100.00),
        }];
        let json = serde_json::to_value(params_json(&classes)).unwrap();
        assert_eq!(
            stored("directed", &json),
            Some(StoredStrategy {
                kind: StrategyKind::Directed,
                classes
            })
        );
        assert_eq!(stored("cesta_nova", &json), None);
        let future = serde_json::json!({"classes": [{"asset_class": "gold", "share": "100"}]});
        assert_eq!(stored("directed", &future), None);
        assert_eq!(
            stored("balanced", &serde_json::Value::Null).map(|s| s.kind),
            Some(StrategyKind::Balanced)
        );
    }
}
