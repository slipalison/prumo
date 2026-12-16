//! O motor de valores do desfazer (docs/mcp.md, "Ajustes"; migração 0089;
//! frente C do PR 2): os ajustes por chave — o limite por ativo de uma
//! carteira, as regras da análise, a chave dos proventos automáticos, os
//! alertas e os ajustes da cesta. A ação guarda, só das chaves que mexeu, o
//! valor de antes e o de depois (decisão 8); o desfazer confere que cada uma
//! ainda tem o valor de depois e grava de volta o de antes.
//!
//! Esqueleto: as assinaturas valem. A frente C lê o estado de hoje
//! ([`values_today`]) e grava de volta ([`revert_values`]); até lá, nenhum
//! ajuste é gravado pelo assistente e nada aqui se desfaz.

use std::collections::HashMap;

use sqlx::{PgConnection, Postgres, Transaction as DbTransaction};
use uuid::Uuid;

use super::AssistantChange;
use crate::domain::assistant_changes::{ChangeAction, ValuesToday};
use crate::store::income_auto::income_auto_lock;
use crate::store::{lock_user, StoreError};

/// Os ajustes de `pending`, hoje: cada chave que a ação mexeu ainda tem o
/// valor que ela deixou? Sem a ação na lista: o histórico dela não se lê.
pub(super) async fn values_today(
    _conn: &mut PgConnection,
    _user: Uuid,
    _pending: &[&AssistantChange],
) -> Result<HashMap<Uuid, ValuesToday>, StoreError> {
    Ok(HashMap::new())
}

/// Trava o que o desfazer do ajuste grava: a pessoa (onde moram as regras da
/// análise, os alertas e os ajustes da cesta) e, na chave dos proventos
/// automáticos, também a rodada deles em cada carteira da pessoa (a mesma
/// trava da rodada e da importação da B3, em ordem).
pub(super) async fn lock_values(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<(), StoreError> {
    if change.action == ChangeAction::SetIncomeAuto {
        let portfolios: Vec<(Uuid,)> =
            sqlx::query_as("select id from portfolios where user_id = $1")
                .bind(user)
                .fetch_all(&mut **tx)
                .await?;
        let mut locks: Vec<String> = portfolios
            .into_iter()
            .map(|(portfolio,)| income_auto_lock(portfolio))
            .chain([income_auto_lock(user)])
            .collect();
        locks.sort();
        locks.dedup();
        for lock in locks {
            sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
                .bind(lock)
                .execute(&mut **tx)
                .await?;
        }
    }
    lock_user(tx, user).await
}

/// Grava de volta os valores de antes das chaves que a ação mexeu, já
/// conferidos com a trava. `false`: nada se fez (quem chama descarta a
/// transação e diz que mudou depois).
pub(super) async fn revert_values(
    _tx: &mut DbTransaction<'_, Postgres>,
    _user: Uuid,
    _change: &AssistantChange,
) -> Result<bool, StoreError> {
    Ok(false)
}
