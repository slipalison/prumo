//! O histórico das metas por classe e as fotos do fim de cada mês: o que a
//! "distância da meta ao longo do tempo" lê (`domain::allocation_history`).

use sqlx::{Postgres, Transaction};
use time::Date;
use uuid::Uuid;

use super::{decode_error, Store, StoreError};
use crate::domain::allocation::Targets;
use crate::domain::allocation_history::{GoalVersion, MonthEnd};
use crate::domain::asset_class::AssetClass;
use crate::domain::performance::Position;

/// As metas de uma versão, lidas das linhas `(classe, pontos-base)`.
fn targets_of(rows: &[(String, i32)]) -> Result<Targets, sqlx::Error> {
    let mut targets = Targets::default();
    for (class, bp) in rows {
        let class = AssetClass::parse(class).ok_or_else(|| decode_error(class))?;
        targets.set(class, u32::try_from(*bp).unwrap_or(0));
    }
    Ok(targets)
}

/// Grava a versão das metas que vale desde `today`, se ela mudou: igual à última
/// versão, não grava nada; no mesmo dia da última versão, a de hoje a substitui
/// (vale a última mudança do dia). Roda na transação que grava `goals`.
pub(super) async fn record_goal_version(
    tx: &mut Transaction<'_, Postgres>,
    user: Uuid,
    targets: Targets,
    today: Date,
) -> Result<(), sqlx::Error> {
    let (latest,): (Option<Date>,) =
        sqlx::query_as("select max(effective_on) from goal_history where user_id = $1")
            .bind(user)
            .fetch_one(&mut **tx)
            .await?;
    if let Some(on) = latest {
        let rows: Vec<(String, i32)> = sqlx::query_as(
            "select asset_class, target_bp from goal_history
              where user_id = $1 and effective_on = $2",
        )
        .bind(user)
        .bind(on)
        .fetch_all(&mut **tx)
        .await?;
        if targets_of(&rows)? == targets {
            return Ok(());
        }
    }
    sqlx::query("delete from goal_history where user_id = $1 and effective_on = $2")
        .bind(user)
        .bind(today)
        .execute(&mut **tx)
        .await?;
    for class in AssetClass::ALL {
        sqlx::query(
            "insert into goal_history (user_id, effective_on, asset_class, target_bp)
             values ($1, $2, $3, $4)",
        )
        .bind(user)
        .bind(today)
        .bind(class.as_str())
        .bind(i32::try_from(targets.get(class)).unwrap_or(0))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

impl Store {
    /// As versões das metas da pessoa, da mais antiga para a mais nova.
    pub async fn goal_versions(&self, user: Uuid) -> Result<Vec<GoalVersion>, StoreError> {
        let rows: Vec<(Date, String, i32)> = sqlx::query_as(
            "select effective_on, asset_class, target_bp from goal_history
              where user_id = $1 order by effective_on",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        let mut versions: Vec<(Date, Vec<(String, i32)>)> = Vec::new();
        for (on, class, bp) in rows {
            match versions.last_mut() {
                Some((last, group)) if *last == on => group.push((class, bp)),
                _ => versions.push((on, vec![(class, bp)])),
            }
        }
        versions
            .into_iter()
            .map(|(from, group)| {
                Ok(GoalVersion {
                    from,
                    targets: targets_of(&group)?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(StoreError::from)
    }

    /// A última foto de cada mês da pessoa, a partir de `from` (todas, sem ele),
    /// com as posições. Mês sem foto não aparece.
    pub async fn month_end_positions(
        &self,
        user: Uuid,
        from: Option<Date>,
    ) -> Result<Vec<MonthEnd>, StoreError> {
        let rows: Vec<(Date, String)> = sqlx::query_as(
            "select distinct on (date_trunc('month', date)) date, positions::text
               from portfolio_snapshots
              where user_id = $1 and ($2::date is null or date >= $2)
              order by date_trunc('month', date), date desc",
        )
        .bind(user)
        .bind(from)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(date, positions)| {
                let positions: Vec<Position> = serde_json::from_str(&positions)
                    .map_err(|e| sqlx::Error::Decode(format!("posicoes da foto: {e}").into()))?;
                Ok(MonthEnd { date, positions })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(StoreError::from)
    }
}
