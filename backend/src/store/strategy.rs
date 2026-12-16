//! A estratégia escolhida de um objetivo (`objective_strategies`) e a
//! registrada no aporte (as colunas `strategy_*` de `contributions`).

use std::collections::HashMap;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, Transaction as DbTransaction};
use uuid::Uuid;

use super::assistant_changes::rows::{rows_before, Effect, Kept, RowKey, RowsBefore};
use super::assistant_changes::NewChange;
use super::objectives::{owner_binds, owner_filter, record};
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
    /// A cesta pelos seus critérios (fase 2): o servidor monta os membros.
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

/// Uma estratégia guardada: o tipo e as classes com as partes; na cesta
/// registrada num aporte, os símbolos da cesta daquele dia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredStrategy {
    pub kind: StrategyKind,
    pub classes: Vec<ClassShare>,
    pub symbols: Vec<String>,
}

impl StoredStrategy {
    pub fn of(strategy: &Strategy) -> Self {
        match strategy {
            Strategy::Balanced => Self {
                kind: StrategyKind::Balanced,
                classes: Vec::new(),
                symbols: Vec::new(),
            },
            Strategy::Directed(shares) => Self {
                kind: StrategyKind::Directed,
                classes: shares.clone(),
                symbols: Vec::new(),
            },
            Strategy::Basket(mix) => Self {
                kind: StrategyKind::Basket,
                classes: mix.shares.clone(),
                symbols: mix.symbols.clone(),
            },
        }
    }

    /// Os parâmetros como o banco guarda (`{"classes": [{asset_class,
    /// share}]}`): o antes e o depois que o histórico do assistente mostra.
    pub fn params(&self) -> serde_json::Value {
        serde_json::to_value(params_json(self)).unwrap_or(serde_json::Value::Null)
    }

    /// A estratégia que a conta usa; `None` na cesta (os membros são os de
    /// agora, montados por quem lê).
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
    /// Só na cesta registrada num aporte.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    symbols: Vec<String>,
}

fn params_json(strategy: &StoredStrategy) -> ParamsJson {
    ParamsJson {
        classes: strategy
            .classes
            .iter()
            .map(|c| ShareJson {
                asset_class: c.asset_class.as_str().to_owned(),
                share: c.share,
            })
            .collect(),
        symbols: strategy.symbols.clone(),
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
    Some(StoredStrategy {
        kind,
        classes,
        symbols: parsed.symbols,
    })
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
    .bind(Json(params_json(&record.strategy)))
    .bind(record.objective_id)
    .bind(record.goal_distance_before)
    .bind(record.goal_distance_after)
    .bind(record.objective_before)
    .bind(record.objective_after)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// O objetivo `id` do alcance, travado: `false` se não é dele. Com `change`
/// (o assistente), também a estratégia de agora, lida na transação (a
/// trava do objetivo é a do desfazer).
async fn strategy_before(
    conn: &mut PgConnection,
    scope: &Scope,
    id: Uuid,
    change: Option<&NewChange<'_>>,
    effect: Effect,
) -> Result<Option<Option<RowsBefore>>, StoreError> {
    let (portfolio, user) = owner_binds(scope);
    let found: Option<(Uuid,)> = sqlx::query_as(concat!(
        "select id from objectives where id = $3 and ",
        owner_filter!(),
        " for update"
    ))
    .bind(portfolio)
    .bind(user)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    if found.is_none() {
        return Ok(None);
    }
    let Some(change) = change else {
        return Ok(Some(None));
    };
    let key = RowKey::Id(id);
    let before = rows_before(conn, change.user, Kept::ObjectiveStrategy, &key, effect).await?;
    Ok(Some(Some(before)))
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
    /// objetivo não é do alcance. Com `change` (o assistente), a ação entra no
    /// histórico na mesma transação (a mesma escolha de antes não grava nada).
    pub async fn set_objective_strategy(
        &self,
        scope: &Scope,
        id: Uuid,
        strategy: &StoredStrategy,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let Some(before) = strategy_before(&mut tx, scope, id, change, Effect::Writes).await?
        else {
            return Ok(false);
        };
        sqlx::query(
            "insert into objective_strategies (objective_id, kind, params, updated_at)
             values ($1, $2, $3, now())
             on conflict (objective_id) do update
                 set kind = excluded.kind, params = excluded.params, updated_at = now()",
        )
        .bind(id)
        .bind(strategy.kind.as_str())
        .bind(Json(params_json(strategy)))
        .execute(&mut *tx)
        .await?;
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Tira a estratégia escolhida do objetivo `id` do alcance. `false` quando
    /// o objetivo não é do alcance (sem escolha guardada também é `true`). Com
    /// `change` (o assistente), a ação entra no histórico na mesma transação
    /// (sem escolha guardada, nada se grava).
    pub async fn clear_objective_strategy(
        &self,
        scope: &Scope,
        id: Uuid,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let Some(before) = strategy_before(&mut tx, scope, id, change, Effect::Removes).await?
        else {
            return Ok(false);
        };
        sqlx::query("delete from objective_strategies where objective_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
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
        let directed = StoredStrategy {
            kind: StrategyKind::Directed,
            classes: classes.clone(),
            symbols: Vec::new(),
        };
        let json = serde_json::to_value(params_json(&directed)).unwrap();
        assert_eq!(stored("directed", &json), Some(directed));
        let basket = StoredStrategy {
            kind: StrategyKind::Basket,
            classes,
            symbols: vec!["KNRI11".into(), "HGLG11".into()],
        };
        let json = serde_json::to_value(params_json(&basket)).unwrap();
        assert_eq!(stored("basket", &json), Some(basket));
        assert_eq!(stored("cesta_nova", &json), None);
        let future = serde_json::json!({"classes": [{"asset_class": "gold", "share": "100"}]});
        assert_eq!(stored("directed", &future), None);
        assert_eq!(
            stored("balanced", &serde_json::Value::Null).map(|s| s.kind),
            Some(StrategyKind::Balanced)
        );
    }
}
