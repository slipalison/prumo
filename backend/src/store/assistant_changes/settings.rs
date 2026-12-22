//! O motor de valores do desfazer (docs/mcp.md, "Ajustes"; migração 0089;
//! frente C do PR 2): os ajustes por chave — o limite por ativo de uma
//! carteira, as regras da análise, a chave dos proventos automáticos, os
//! alertas, os ajustes da cesta e os limites e notas do selo (migração 0090).
//! A ação guarda, só das chaves que mexeu, o valor de antes e o de depois
//! (decisão 8), em texto exato (`{"values": {"before": {...}, "after":
//! {...}}}`); o desfazer confere que cada uma ainda tem o valor de depois e
//! grava de volta o de antes pelo mesmo setter da tela, na versão `_in` (na
//! transação do desfazer).
//!
//! **Gravar**: o setter de cada ajuste lê o antes, grava e chama
//! [`record_values`], na transação da escrita; se nada mudou, nada se grava.
//! **Hoje** ([`values_today`]): lê, na conexão, o valor de agora das chaves
//! que a ação mexeu. Mudar na tela outra chave não segura o desfazer; mudar a
//! mesma, sim.
//!
//! O chat do Telegram (`telegram_chat_id`, `linked_at`, `last_run_on`) nunca
//! entra no antes nem no depois, e nunca é regravado.

use std::collections::HashMap;

use serde_json::{json, Value};
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, Transaction as DbTransaction};
use uuid::Uuid;

use super::{record_change, AssistantChange, NewChange};
use crate::domain::assistant_changes::{ChangeAction, ValuesToday};
use crate::store::alerts::{alert_values_in, restore_alerts_in};
use crate::store::allocation::{limit_values_in, restore_limit_in};
use crate::store::analysis::{restore_rules_in, rule_values_in};
use crate::store::income_auto::{income_auto_enabled_in, income_auto_lock, set_income_auto_in};
use crate::store::seal::{restore_seal_in, seal_values_in};
use crate::store::strategy_settings::{restore_settings_in, setting_values_in};
use crate::store::{lock_user, StoreError};

/// Grava a ação de um ajuste na transação da escrita: o antes e o depois só
/// das chaves que mudaram, em texto exato (o que o desfazer guarda e o que a
/// tela do histórico mostra, a não ser que `change` já traga o seu).
pub(crate) async fn record_values(
    conn: &mut PgConnection,
    change: &NewChange<'_>,
    before: Value,
    after: Value,
) -> Result<(), StoreError> {
    let state = json!({ "values": { "before": &before, "after": &after } });
    let change = NewChange {
        before: change.before.clone().or(Some(before)),
        after: change.after.clone().or(Some(after)),
        state: Some(state),
        ceiling: None,
        book: None,
        ..change.clone()
    };
    record_change(conn, &change).await
}

/// O que a ação guardou: os valores de antes e de depois das chaves mexidas.
struct Saved {
    before: Value,
    after: Value,
}

/// Os valores guardados de cada ação de `ids`; sem eles (histórico que não se
/// lê), a ação fica de fora.
async fn saved(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Saved>, StoreError> {
    let rows: Vec<(Uuid, Json<Value>)> = sqlx::query_as(
        "select id, undo_state -> 'values' from assistant_changes
          where user_id = $1 and id = any($2) and undo_state -> 'values' is not null",
    )
    .bind(user)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, Json(values))| {
            let before = values.get("before")?.clone();
            let after = values.get("after")?.clone();
            Some((id, Saved { before, after }))
        })
        .collect())
}

/// Os valores de hoje das chaves de `shape`, do ajuste da ação. `None`: o que
/// a ação guardou não se lê.
async fn read_now(
    conn: &mut PgConnection,
    user: Uuid,
    change: &AssistantChange,
    shape: &Value,
) -> Result<Option<Value>, StoreError> {
    let portfolio = change.portfolio.as_ref().map(|(id, _)| *id);
    match change.action {
        ChangeAction::SetAssetLimit => match portfolio {
            Some(portfolio) => Ok(Some(limit_values_in(conn, portfolio).await?)),
            None => Ok(None),
        },
        ChangeAction::SetAnalysisRules => rule_values_in(conn, user, portfolio, shape).await,
        ChangeAction::SetIncomeAuto => Ok(Some(
            json!({ "enabled": income_auto_enabled_in(conn, user).await? }),
        )),
        ChangeAction::SetAlerts => alert_values_in(conn, user, shape).await,
        ChangeAction::SetBasketSettings => Ok(Some(setting_values_in(conn, user, shape).await?)),
        ChangeAction::SetSeal => seal_values_in(conn, user, shape).await,
        _ => Ok(None),
    }
}

/// Os ajustes de `pending`, hoje: cada chave que a ação mexeu ainda tem o
/// valor que ela deixou? Sem a ação na lista: o histórico dela não se lê.
pub(super) async fn values_today(
    conn: &mut PgConnection,
    user: Uuid,
    pending: &[&AssistantChange],
) -> Result<HashMap<Uuid, ValuesToday>, StoreError> {
    let ours: Vec<&&AssistantChange> = pending
        .iter()
        .filter(|c| c.action.restores_values())
        .collect();
    let ids: Vec<Uuid> = ours.iter().map(|c| c.id).collect();
    let mut kept = saved(conn, user, &ids).await?;
    let mut today = HashMap::new();
    for change in ours {
        let Some(kept) = kept.remove(&change.id) else {
            continue;
        };
        let now = read_now(conn, user, change, &kept.after).await?;
        today.insert(
            change.id,
            ValuesToday {
                as_left: now.as_ref() == Some(&kept.after),
            },
        );
    }
    Ok(today)
}

/// Trava o que o desfazer do ajuste grava: a pessoa (onde moram as regras da
/// análise, os alertas, os ajustes da cesta e o selo) e, na chave dos proventos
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
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<bool, StoreError> {
    let Some(kept) = saved(tx, user, &[change.id]).await?.remove(&change.id) else {
        return Ok(false);
    };
    // Com a trava na mão, confere de novo antes de gravar.
    let now = read_now(tx, user, change, &kept.after).await?;
    if now.as_ref() != Some(&kept.after) {
        return Ok(false);
    }
    let portfolio = change.portfolio.as_ref().map(|(id, _)| *id);
    match change.action {
        ChangeAction::SetAssetLimit => match portfolio {
            Some(portfolio) => restore_limit_in(tx, user, portfolio, &kept.before).await,
            None => Ok(false),
        },
        ChangeAction::SetAnalysisRules => restore_rules_in(tx, user, portfolio, &kept.before).await,
        ChangeAction::SetIncomeAuto => match kept.before.get("enabled").and_then(Value::as_bool) {
            Some(enabled) => set_income_auto_in(tx, user, enabled).await.map(|_| true),
            None => Ok(false),
        },
        ChangeAction::SetAlerts => restore_alerts_in(tx, user, &kept.before).await,
        ChangeAction::SetBasketSettings => restore_settings_in(tx, user, &kept.before).await,
        ChangeAction::SetSeal => restore_seal_in(tx, user, &kept.before).await,
        _ => Ok(false),
    }
}
