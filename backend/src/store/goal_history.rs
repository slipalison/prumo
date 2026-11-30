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
use crate::domain::portfolio::{PortfolioId, Scope};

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
    portfolio: PortfolioId,
    targets: Targets,
    today: Date,
) -> Result<(), sqlx::Error> {
    let (latest,): (Option<Date>,) =
        sqlx::query_as("select max(effective_on) from goal_history where portfolio_id = $1")
            .bind(portfolio.as_uuid())
            .fetch_one(&mut **tx)
            .await?;
    if let Some(on) = latest {
        let rows: Vec<(String, i32)> = sqlx::query_as(
            "select asset_class, target_bp from goal_history
              where portfolio_id = $1 and effective_on = $2",
        )
        .bind(portfolio.as_uuid())
        .bind(on)
        .fetch_all(&mut **tx)
        .await?;
        if targets_of(&rows)? == targets {
            return Ok(());
        }
    }
    sqlx::query("delete from goal_history where portfolio_id = $1 and effective_on = $2")
        .bind(portfolio.as_uuid())
        .bind(today)
        .execute(&mut **tx)
        .await?;
    for class in AssetClass::ALL {
        sqlx::query(
            "insert into goal_history (user_id, portfolio_id, effective_on, asset_class, target_bp)
             values ($1, $5, $2, $3, $4)",
        )
        .bind(user)
        .bind(today)
        .bind(class.as_str())
        .bind(i32::try_from(targets.get(class)).unwrap_or(0))
        .bind(portfolio.as_uuid())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

impl Store {
    /// As versões das metas da carteira, da mais antiga para a mais nova.
    pub async fn goal_versions(
        &self,
        portfolio: PortfolioId,
    ) -> Result<Vec<GoalVersion>, StoreError> {
        let rows: Vec<(Date, String, i32)> = sqlx::query_as(
            "select effective_on, asset_class, target_bp from goal_history
              where portfolio_id = $1 order by effective_on",
        )
        .bind(portfolio.as_uuid())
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

    /// A última foto de cada mês do alcance, a partir de `from` (todas, sem
    /// ele), com as posições. Em "Todas", a última de cada carteira no mês,
    /// juntas (os ativos de carteiras diferentes não se misturam), na data da
    /// mais nova. Mês sem foto não aparece.
    pub async fn month_end_positions(
        &self,
        scope: &Scope,
        from: Option<Date>,
    ) -> Result<Vec<MonthEnd>, StoreError> {
        let rows: Vec<(Date, String)> = sqlx::query_as(
            "select distinct on (portfolio_id, date_trunc('month', date)) date, positions::text
               from portfolio_snapshots
              where portfolio_id = any($1) and ($2::date is null or date >= $2)
              order by portfolio_id, date_trunc('month', date), date desc",
        )
        .bind(scope.ids())
        .bind(from)
        .fetch_all(&self.pool)
        .await?;
        let mut months: std::collections::BTreeMap<(i32, u8), MonthEnd> =
            std::collections::BTreeMap::new();
        for (date, positions) in rows {
            let positions: Vec<Position> = serde_json::from_str(&positions)
                .map_err(|e| sqlx::Error::Decode(format!("posicoes da foto: {e}").into()))?;
            let month = months
                .entry((date.year(), u8::from(date.month())))
                .or_insert(MonthEnd {
                    date,
                    positions: Vec::new(),
                });
            month.date = month.date.max(date);
            month.positions.extend(positions);
        }
        Ok(months.into_values().collect())
    }
}
