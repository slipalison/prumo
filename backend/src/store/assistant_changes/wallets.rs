//! A carteira nas ações do assistente (docs/mcp.md, "Desfazer"): a carteira
//! criada sai enquanto não tem registro nenhum e está como foi criada; a
//! editada volta cada campo trocado, se ainda é o que o assistente deixou e o
//! de antes ainda cabe; as metas por classe voltam às de antes, se as de hoje
//! ainda são as do assistente.

use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{PgConnection, Postgres, Transaction as DbTransaction};
use uuid::Uuid;

use super::AssistantChange;
use crate::domain::allocation::Targets;
use crate::domain::analysis::RuleId;
use crate::domain::asset_class::AssetClass;
use crate::domain::assistant_changes::{
    targets_from_code, ChangeAction, FieldsToday, PortfolioToday,
};
use crate::domain::health::RuleSetting;
use crate::domain::portfolio::PortfolioId;
use crate::store::portfolios::{update_portfolio_in, PortfolioChanges};
use crate::store::{ledger, write_goals, StoreError};

/// As carteiras criadas pelas ações `ids`, hoje: se têm algum registro da
/// pessoa (ativo, lançamento, aporte, provento, meta, objetivo, limite por
/// ativo, regra, corretora ligada) e se estão como foram criadas. O que é o
/// mesmo que nada gravado não conta: a meta zero, o limite desligado e a regra
/// igual à de fábrica (o desfazer do limite e das regras deixa a linha assim).
pub(super) async fn created_today(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, PortfolioToday>, StoreError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, i64, bool)> = sqlx::query_as(
        "select c.id,
                (select count(*) from assets x where x.portfolio_id = p.id)
                + (select count(*) from transactions x where x.portfolio_id = p.id)
                + (select count(*) from contributions x where x.portfolio_id = p.id)
                + (select count(*) from income_events x where x.portfolio_id = p.id)
                + (select count(*) from income_auto_dismissed x where x.portfolio_id = p.id)
                + (select count(*) from objectives x where x.portfolio_id = p.id)
                + (select count(*) from benchmark_objectives x where x.portfolio_id = p.id)
                + (select count(*) from allocation_settings x
                    where x.portfolio_id = p.id and x.max_asset_bp is not null)
                + (select count(*) from portfolio_b3_institutions x where x.portfolio_id = p.id)
                + (select count(*) from goals x where x.portfolio_id = p.id and x.target_bp > 0),
                p.name = c.after ->> 'name'
                  and p.taxpayer_id::text is not distinct from c.after ->> 'taxpayer_id'
                  and p.archived_at is null
           from assistant_changes c
           join portfolios p on p.id = c.portfolio_id and p.user_id = c.user_id
          where c.user_id = $1 and c.id = any($2)",
    )
    .bind(user)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let ruled = with_own_rules(conn, user, ids).await?;
    Ok(rows
        .into_iter()
        .map(|(id, records, as_created)| {
            let today = PortfolioToday {
                records: records > 0 || ruled.contains(&id),
                as_created,
            };
            (id, today)
        })
        .collect())
}

/// As ações `ids` cuja carteira tem regra da análise diferente da de fábrica.
/// A regra que esta versão não conhece conta, por segurança.
async fn with_own_rules(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, StoreError> {
    let rows: Vec<(Uuid, String, bool, Option<Decimal>)> = sqlx::query_as(
        "select c.id, h.rule, h.enabled, h.threshold
           from assistant_changes c
           join health_rules h on h.portfolio_id = c.portfolio_id and h.user_id = c.user_id
          where c.user_id = $1 and c.id = any($2)",
    )
    .bind(user)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(_, rule, enabled, threshold)| {
            RuleId::parse(rule).is_none_or(|rule| {
                // Sem limite gravado, vale o de fábrica (como a leitura das regras).
                let saved = RuleSetting {
                    enabled: *enabled,
                    threshold: threshold.or_else(|| rule.default_threshold()),
                };
                saved != rule.default_setting()
            })
        })
        .map(|(id, ..)| id)
        .collect())
}

/// Uma carteira como a conta do desfazer a lê.
struct PortfolioNow {
    id: Uuid,
    name: String,
    position: i16,
    taxpayer_id: Option<Uuid>,
    archived: bool,
}

/// O titular de um campo do histórico: `null` (fora do IR) ou o id.
fn taxpayer_of(value: &Value) -> Option<Option<Uuid>> {
    match value {
        Value::Null => Some(None),
        Value::String(text) => Uuid::parse_str(text).ok().map(Some),
        _ => None,
    }
}

/// A mudança que volta a carteira aos campos de `fields` (o antes).
fn changes_from(fields: &Value) -> Option<PortfolioChanges> {
    let mut changes = PortfolioChanges::default();
    for (key, value) in fields.as_object()? {
        match key.as_str() {
            "name" => changes.name = Some(value.as_str()?.to_owned()),
            "position" => changes.position = Some(i16::try_from(value.as_i64()?).ok()?),
            "taxpayer_id" => changes.taxpayer_id = Some(taxpayer_of(value)?),
            "archived" => changes.archived = Some(value.as_bool()?),
            _ => return None,
        }
    }
    Some(changes)
}

/// Cada campo de `after` ainda é o da carteira.
fn as_left(portfolio: &PortfolioNow, after: &Value) -> bool {
    let Some(fields) = after.as_object() else {
        return false;
    };
    fields.iter().all(|(key, value)| match key.as_str() {
        "name" => value.as_str() == Some(portfolio.name.as_str()),
        "position" => value.as_i64() == Some(i64::from(portfolio.position)),
        "taxpayer_id" => taxpayer_of(value) == Some(portfolio.taxpayer_id),
        "archived" => value.as_bool() == Some(portfolio.archived),
        _ => false,
    })
}

/// O antes ainda cabe: o nome livre nas outras carteiras, o titular existe, a
/// carteira 1 não se arquiva.
fn restorable(
    user: Uuid,
    portfolio: &PortfolioNow,
    before: Option<&Value>,
    all: &[PortfolioNow],
    taxpayers: &HashSet<Uuid>,
) -> bool {
    let Some(changes) = before.and_then(changes_from) else {
        return false;
    };
    let name_free = changes.name.as_ref().is_none_or(|name| {
        all.iter()
            .all(|other| other.id == portfolio.id || other.name != *name)
    });
    let taxpayer_ok = match changes.taxpayer_id {
        Some(Some(taxpayer)) => taxpayers.contains(&taxpayer),
        _ => true,
    };
    let archive_ok = changes.archived != Some(true) || !PortfolioId(portfolio.id).is_first_of(user);
    name_free && taxpayer_ok && archive_ok
}

/// As metas de antes e de depois guardadas no histórico.
fn targets_of(change: &AssistantChange, key: &str) -> Option<Targets> {
    change
        .state
        .as_ref()
        .and_then(|s| targets_from_code(&s[key]))
}

/// A edição de carteira e as metas, hoje, pela ação. Sem a ação na lista: a
/// carteira saiu.
pub(super) async fn fields_today(
    conn: &mut PgConnection,
    user: Uuid,
    pending: &[&AssistantChange],
) -> Result<HashMap<Uuid, FieldsToday>, StoreError> {
    let edits: Vec<&AssistantChange> = pending
        .iter()
        .copied()
        .filter(|c| {
            matches!(
                c.action,
                ChangeAction::UpdatePortfolio | ChangeAction::SetClassTargets
            )
        })
        .collect();
    if edits.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, String, i16, Option<Uuid>, bool)> = sqlx::query_as(
        "select id, name, position, taxpayer_id, archived_at is not null
           from portfolios where user_id = $1",
    )
    .bind(user)
    .fetch_all(&mut *conn)
    .await?;
    let all: Vec<PortfolioNow> = rows
        .into_iter()
        .map(|(id, name, position, taxpayer_id, archived)| PortfolioNow {
            id,
            name,
            position,
            taxpayer_id,
            archived,
        })
        .collect();
    let taxpayers: HashSet<Uuid> =
        sqlx::query_as::<_, (Uuid,)>("select id from taxpayers where user_id = $1")
            .bind(user)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .map(|(id,)| id)
            .collect();
    let goal_rows: Vec<(Uuid, String, i32)> = sqlx::query_as(
        "select g.portfolio_id, g.asset_class, g.target_bp
           from goals g join portfolios p on p.id = g.portfolio_id
          where p.user_id = $1",
    )
    .bind(user)
    .fetch_all(&mut *conn)
    .await?;
    let mut goals: HashMap<Uuid, Targets> = HashMap::new();
    for (portfolio, class, bp) in goal_rows {
        if let Some(class) = AssetClass::parse(&class) {
            let bp = u32::try_from(bp).unwrap_or(0);
            goals.entry(portfolio).or_default().set(class, bp);
        }
    }
    let mut today = HashMap::with_capacity(edits.len());
    for change in edits {
        let Some(portfolio) = change
            .portfolio
            .as_ref()
            .and_then(|(id, _)| all.iter().find(|p| p.id == id.as_uuid()))
        else {
            continue;
        };
        let fields = if change.action == ChangeAction::SetClassTargets {
            let now = goals.get(&portfolio.id).copied().unwrap_or_default();
            FieldsToday {
                as_left: targets_of(change, "targets_after") == Some(now),
                restorable: targets_of(change, "targets_before").is_some(),
            }
        } else {
            FieldsToday {
                as_left: change.after.as_ref().is_some_and(|a| as_left(portfolio, a)),
                restorable: restorable(user, portfolio, change.before.as_ref(), &all, &taxpayers),
            }
        };
        today.insert(change.id, fields);
    }
    Ok(today)
}

/// Trava a carteira das metas (a mesma trava de quem grava as metas).
pub(super) async fn lock_portfolio(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<(), StoreError> {
    if let Some((portfolio, _)) = &change.portfolio {
        sqlx::query("select 1 from portfolios where user_id = $1 and id = $2 for no key update")
            .bind(user)
            .bind(portfolio.as_uuid())
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Tira a carteira criada (vazia, conferido) e refaz a ordem das outras.
pub(super) async fn revert_created(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<bool, StoreError> {
    let Some((portfolio, _)) = &change.portfolio else {
        return Ok(false);
    };
    let done = sqlx::query("delete from portfolios where user_id = $1 and id = $2")
        .bind(user)
        .bind(portfolio.as_uuid())
        .execute(&mut **tx)
        .await?;
    if done.rows_affected() != 1 {
        return Ok(false);
    }
    sqlx::query(
        "update portfolios p set position = o.n
           from (select id, (row_number() over (order by position, name, id))::smallint as n
                   from portfolios where user_id = $1) o
          where p.id = o.id and p.position <> o.n",
    )
    .bind(user)
    .execute(&mut **tx)
    .await?;
    Ok(true)
}

/// Volta os campos da carteira ao antes, pela mesma escrita da tela.
pub(super) async fn revert_update(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<bool, StoreError> {
    let (Some((portfolio, _)), Some(changes)) = (
        &change.portfolio,
        change.before.as_ref().and_then(changes_from),
    ) else {
        return Ok(false);
    };
    Ok(update_portfolio_in(tx, user, *portfolio, &changes)
        .await?
        .is_ok())
}

/// Volta as metas às de antes, pela mesma escrita da tela (com a versão do
/// histórico das metas).
pub(super) async fn revert_targets(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<bool, StoreError> {
    let (Some((portfolio, _)), Some(before)) =
        (&change.portfolio, targets_of(change, "targets_before"))
    else {
        return Ok(false);
    };
    let today = ledger::today(tx).await?;
    write_goals(tx, user, *portfolio, before, today).await?;
    Ok(true)
}
