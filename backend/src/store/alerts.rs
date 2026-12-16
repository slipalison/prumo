//! Alertas: o canal vinculado, os tipos ligados, o que já foi avisado e o
//! código de vinculação (docs/alertas.md).

use std::collections::HashSet;

use rust_decimal::Decimal;
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::assistant_changes::{settings::record_values, NewChange};
use super::{decode_error, lock_user, Store, StoreError};
use crate::domain::alerts::{
    format_send_at, parse_send_at, AlertConfig, AlertKind, TypeSetting, DEFAULT_SEND_AT,
};
use crate::domain::assistant_changes::decimal_text;
use crate::domain::income::ObjectiveKind;
use crate::domain::portfolio::PortfolioId;

/// O canal e as preferências de envio de uma pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertSettings {
    pub chat_id: Option<i64>,
    pub linked_at: Option<OffsetDateTime>,
    /// Horário de Brasília do resumo.
    pub send_at: Time,
    pub hide_values: bool,
    pub last_run_on: Option<Date>,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            chat_id: None,
            linked_at: None,
            send_at: DEFAULT_SEND_AT,
            hide_values: false,
            last_run_on: None,
        }
    }
}

/// Um objetivo atingido.
#[derive(Debug, Clone, PartialEq)]
pub struct AchievedObjective {
    pub id: Uuid,
    /// A carteira do objetivo; `None` = objetivo de "Todas".
    pub portfolio: Option<PortfolioId>,
    pub kind: ObjectiveKind,
    pub target: Decimal,
}

#[derive(sqlx::FromRow)]
struct AlertSettingsRow {
    telegram_chat_id: Option<i64>,
    linked_at: Option<OffsetDateTime>,
    send_at: Time,
    hide_values: bool,
    last_run_on: Option<Date>,
}

/// O canal e as preferências de envio, na conexão dada.
pub(crate) async fn alert_settings_in(
    conn: &mut PgConnection,
    user: Uuid,
) -> Result<AlertSettings, StoreError> {
    let row: Option<AlertSettingsRow> = sqlx::query_as(
        "select telegram_chat_id, linked_at, send_at, hide_values, last_run_on
           from alert_settings where user_id = $1",
    )
    .bind(user)
    .fetch_optional(conn)
    .await?;
    Ok(
        row.map_or_else(AlertSettings::default, |row| AlertSettings {
            chat_id: row.telegram_chat_id,
            linked_at: row.linked_at,
            send_at: row.send_at,
            hide_values: row.hide_values,
            last_run_on: row.last_run_on,
        }),
    )
}

/// Grava o horário e/ou "sem valores", na conexão dada; o que vem `None` fica
/// como está (o chat e o dia da última rodada nunca são tocados).
pub(crate) async fn save_alert_settings_in(
    conn: &mut PgConnection,
    user: Uuid,
    send_at: Option<Time>,
    hide_values: Option<bool>,
) -> Result<(), StoreError> {
    sqlx::query(
        "insert into alert_settings (user_id, send_at, hide_values)
         values ($1, coalesce($2, $4), coalesce($3, false))
         on conflict (user_id) do update set
            send_at = coalesce($2, alert_settings.send_at),
            hide_values = coalesce($3, alert_settings.hide_values),
            updated_at = now()",
    )
    .bind(user)
    .bind(send_at)
    .bind(hide_values)
    .bind(DEFAULT_SEND_AT)
    .execute(conn)
    .await?;
    Ok(())
}

/// Os tipos da pessoa e quais já tiveram a primeira apuração, na conexão dada.
pub(crate) async fn alert_config_in(
    conn: &mut PgConnection,
    user: Uuid,
) -> Result<(AlertConfig, HashSet<AlertKind>), StoreError> {
    let rows: Vec<(String, bool, Option<Decimal>, bool)> = sqlx::query_as(
        "select kind, enabled, threshold, seeded from alert_types where user_id = $1",
    )
    .bind(user)
    .fetch_all(conn)
    .await?;
    let mut config = AlertConfig::default();
    let mut seeded = HashSet::new();
    for (kind, enabled, threshold, was_seeded) in rows {
        let kind = AlertKind::parse(&kind).ok_or_else(|| decode_error(&kind))?;
        config.set(
            kind,
            TypeSetting {
                enabled,
                threshold: threshold
                    .map(|t| t.normalize())
                    .or_else(|| kind.default_threshold()),
            },
        );
        if was_seeded {
            seeded.insert(kind);
        }
    }
    Ok((config, seeded))
}

/// Grava os tipos dados, na conexão dada. Ligar um tipo, ou mudar o limite
/// dele, refaz a primeira apuração (ver `alert_types.seeded` na migração).
pub(crate) async fn save_alert_types_in(
    conn: &mut PgConnection,
    user: Uuid,
    types: &[(AlertKind, TypeSetting)],
) -> Result<(), StoreError> {
    for (kind, setting) in types {
        sqlx::query(
            "insert into alert_types (user_id, kind, enabled, threshold, seeded)
             values ($1, $2, $3, $4, false)
             on conflict (user_id, kind) do update set
                enabled = excluded.enabled,
                threshold = excluded.threshold,
                seeded = alert_types.seeded
                         and alert_types.enabled and excluded.enabled
                         and alert_types.threshold is not distinct from excluded.threshold",
        )
        .bind(user)
        .bind(kind.as_str())
        .bind(setting.enabled)
        .bind(setting.threshold)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// O que mudar num tipo de alerta; `None` fica como está.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TypePatch {
    pub enabled: Option<bool>,
    pub threshold: Option<Decimal>,
}

impl TypePatch {
    fn over(&self, current: TypeSetting) -> TypeSetting {
        TypeSetting {
            enabled: self.enabled.unwrap_or(current.enabled),
            threshold: self.threshold.map(|t| t.normalize()).or(current.threshold),
        }
    }
}

/// O que um pedido de alertas quer mudar (o que não vem fica como está).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlertsWanted {
    pub send_at: Option<Time>,
    pub hide_values: Option<bool>,
    pub types: Vec<(AlertKind, TypePatch)>,
}

/// O que um pedido mudaria, só nas chaves que diferem de hoje.
struct Moves {
    before: Map<String, Value>,
    after: Map<String, Value>,
    send_at: Option<Time>,
    hide_values: Option<bool>,
    types: Vec<(AlertKind, TypeSetting)>,
}

impl Moves {
    fn is_empty(&self) -> bool {
        self.send_at.is_none() && self.hide_values.is_none() && self.types.is_empty()
    }
}

/// As subchaves de um tipo que o pedido muda: o antes e o depois.
fn type_move(current: TypeSetting, next: TypeSetting) -> (Map<String, Value>, Map<String, Value>) {
    let (mut was, mut now) = (Map::new(), Map::new());
    if current.enabled != next.enabled {
        was.insert("enabled".to_owned(), json!(current.enabled));
        now.insert("enabled".to_owned(), json!(next.enabled));
    }
    if current.threshold != next.threshold {
        was.insert(
            "threshold".to_owned(),
            json!(current.threshold.map(decimal_text)),
        );
        now.insert(
            "threshold".to_owned(),
            json!(next.threshold.map(decimal_text)),
        );
    }
    (was, now)
}

fn moves(settings: &AlertSettings, config: &AlertConfig, wanted: &AlertsWanted) -> Moves {
    let mut moves = Moves {
        before: Map::new(),
        after: Map::new(),
        send_at: None,
        hide_values: None,
        types: Vec::new(),
    };
    if let Some(at) = wanted.send_at.filter(|at| *at != settings.send_at) {
        moves.before.insert(
            "send_at".to_owned(),
            json!(format_send_at(settings.send_at)),
        );
        moves
            .after
            .insert("send_at".to_owned(), json!(format_send_at(at)));
        moves.send_at = Some(at);
    }
    if let Some(hide) = wanted.hide_values.filter(|h| *h != settings.hide_values) {
        moves
            .before
            .insert("hide_values".to_owned(), json!(settings.hide_values));
        moves.after.insert("hide_values".to_owned(), json!(hide));
        moves.hide_values = Some(hide);
    }
    let (mut types_before, mut types_after) = (Map::new(), Map::new());
    for (kind, patch) in &wanted.types {
        let next = patch.over(config.get(*kind));
        let (was, now) = type_move(config.get(*kind), next);
        if !now.is_empty() {
            types_before.insert(kind.as_str().to_owned(), Value::Object(was));
            types_after.insert(kind.as_str().to_owned(), Value::Object(now));
            moves.types.push((*kind, next));
        }
    }
    if !moves.types.is_empty() {
        moves
            .before
            .insert("types".to_owned(), Value::Object(types_before));
        moves
            .after
            .insert("types".to_owned(), Value::Object(types_after));
    }
    moves
}

/// Os valores de hoje das chaves de `shape`, no formato do desfazer; `None`:
/// o formato guardado não se lê.
pub(crate) async fn alert_values_in(
    conn: &mut PgConnection,
    user: Uuid,
    shape: &Value,
) -> Result<Option<Value>, StoreError> {
    let Some(shape) = shape.as_object() else {
        return Ok(None);
    };
    let settings = alert_settings_in(conn, user).await?;
    let (config, _) = alert_config_in(conn, user).await?;
    let mut out = Map::new();
    if shape.contains_key("send_at") {
        out.insert(
            "send_at".to_owned(),
            json!(format_send_at(settings.send_at)),
        );
    }
    if shape.contains_key("hide_values") {
        out.insert("hide_values".to_owned(), json!(settings.hide_values));
    }
    if let Some(types) = shape.get("types").and_then(Value::as_object) {
        let mut read = Map::new();
        for (code, keys) in types {
            let Some(kind) = AlertKind::parse(code) else {
                return Ok(None);
            };
            read.insert(code.clone(), type_now(config.get(kind), keys));
        }
        out.insert("types".to_owned(), Value::Object(read));
    }
    Ok(Some(Value::Object(out)))
}

/// Os valores de hoje das subchaves de um tipo de `keys`.
fn type_now(current: TypeSetting, keys: &Value) -> Value {
    let mut now = Map::new();
    for key in keys.as_object().map(Map::keys).into_iter().flatten() {
        let value = match key.as_str() {
            "enabled" => json!(current.enabled),
            _ => json!(current.threshold.map(decimal_text)),
        };
        now.insert(key.clone(), value);
    }
    Value::Object(now)
}

/// Os tipos guardados em `saved`, cada um sobre o que vale hoje; `None`: não
/// se lê.
fn saved_types(
    config: &AlertConfig,
    saved: &Map<String, Value>,
) -> Option<Vec<(AlertKind, TypeSetting)>> {
    saved
        .iter()
        .map(|(code, keys)| {
            let kind = AlertKind::parse(code)?;
            let patch = TypePatch {
                enabled: keys.get("enabled").and_then(Value::as_bool),
                threshold: keys
                    .get("threshold")
                    .and_then(Value::as_str)
                    .and_then(|text| text.parse().ok()),
            };
            Some((kind, patch.over(config.get(kind))))
        })
        .collect()
}

/// Grava de volta as preferências de `values`, só as chaves que ele traz, pelos
/// mesmos setters da tela. `false`: o valor guardado não se lê.
pub(crate) async fn restore_alerts_in(
    conn: &mut PgConnection,
    user: Uuid,
    values: &Value,
) -> Result<bool, StoreError> {
    let Some(shape) = values.as_object() else {
        return Ok(false);
    };
    let send_at = shape
        .get("send_at")
        .map(|v| v.as_str().and_then(parse_send_at));
    let hide_values = shape.get("hide_values").map(Value::as_bool);
    if send_at == Some(None) || hide_values == Some(None) {
        return Ok(false);
    }
    let mut types = Vec::new();
    if let Some(saved) = shape.get("types").and_then(Value::as_object) {
        let (config, _) = alert_config_in(conn, user).await?;
        let Some(read) = saved_types(&config, saved) else {
            return Ok(false);
        };
        types = read;
    }
    if send_at.is_some() || hide_values.is_some() {
        save_alert_settings_in(conn, user, send_at.flatten(), hide_values.flatten()).await?;
    }
    save_alert_types_in(conn, user, &types).await?;
    Ok(true)
}

impl Store {
    pub async fn alert_settings(&self, user: Uuid) -> Result<AlertSettings, StoreError> {
        let mut conn = self.pool.acquire().await?;
        alert_settings_in(&mut conn, user).await
    }

    /// Grava o horário e/ou "sem valores"; o que vem `None` fica como está.
    pub async fn save_alert_settings(
        &self,
        user: Uuid,
        send_at: Option<Time>,
        hide_values: Option<bool>,
    ) -> Result<(), StoreError> {
        let mut conn = self.pool.acquire().await?;
        save_alert_settings_in(&mut conn, user, send_at, hide_values).await
    }

    /// Os tipos da pessoa (o que ela salvou por cima do padrão) e quais já
    /// tiveram a primeira apuração.
    pub async fn alert_config(
        &self,
        user: Uuid,
    ) -> Result<(AlertConfig, HashSet<AlertKind>), StoreError> {
        let mut conn = self.pool.acquire().await?;
        alert_config_in(&mut conn, user).await
    }

    /// Grava os tipos dados, tudo ou nada. Ligar um tipo, ou mudar o limite
    /// dele, refaz a primeira apuração (ver `alert_types.seeded` na migração).
    pub async fn save_alert_types(
        &self,
        user: Uuid,
        types: &[(AlertKind, TypeSetting)],
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        save_alert_types_in(&mut tx, user, types).await?;
        tx.commit().await?;
        Ok(())
    }

    /// A mesma gravação do `PUT /alerts`, com os pedidos de tipo parciais (o
    /// que não vem fica como está) e, com `change` (a ação de um assistente),
    /// o histórico na mesma transação, só das chaves que mudaram. O chat do
    /// Telegram nunca entra. `false`: nada mudou, nada se gravou.
    pub async fn change_alerts(
        &self,
        user: Uuid,
        wanted: &AlertsWanted,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let settings = alert_settings_in(&mut tx, user).await?;
        let (config, _) = alert_config_in(&mut tx, user).await?;
        let moved = moves(&settings, &config, wanted);
        if moved.is_empty() {
            return Ok(false);
        }
        if moved.send_at.is_some() || moved.hide_values.is_some() {
            save_alert_settings_in(&mut tx, user, moved.send_at, moved.hide_values).await?;
        }
        if !moved.types.is_empty() {
            save_alert_types_in(&mut tx, user, &moved.types).await?;
        }
        if let Some(change) = change {
            record_values(
                &mut tx,
                change,
                Value::Object(moved.before),
                Value::Object(moved.after),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// O que já valia na última apuração do tipo no alcance `scope` (a
    /// carteira, ou o titular no IR; a carteira 1 e o titular "Eu" têm o id
    /// da pessoa, então as chaves de antes continuam valendo para eles).
    pub async fn alert_seen(
        &self,
        user: Uuid,
        scope: Uuid,
        kind: AlertKind,
    ) -> Result<HashSet<String>, StoreError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "select key from alert_seen where user_id = $1 and scope_id = $2 and kind = $3",
        )
        .bind(user)
        .bind(scope)
        .bind(kind.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(key,)| key).collect())
    }

    /// Troca o que já valia no alcance por `keys` e marca o tipo como apurado.
    pub async fn replace_alert_seen(
        &self,
        user: Uuid,
        scope: Uuid,
        kind: AlertKind,
        setting: TypeSetting,
        keys: &[String],
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("delete from alert_seen where user_id = $1 and scope_id = $2 and kind = $3")
            .bind(user)
            .bind(scope)
            .bind(kind.as_str())
            .execute(&mut *tx)
            .await?;
        if !keys.is_empty() {
            sqlx::query(
                "insert into alert_seen (user_id, scope_id, kind, key)
                 select $1, $2, $3, unnest($4::text[]) on conflict do nothing",
            )
            .bind(user)
            .bind(scope)
            .bind(kind.as_str())
            .bind(keys)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "insert into alert_types (user_id, kind, enabled, threshold, seeded)
             values ($1, $2, $3, $4, true)
             on conflict (user_id, kind) do update set seeded = true",
        )
        .bind(user)
        .bind(kind.as_str())
        .bind(setting.enabled)
        .bind(setting.threshold)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Os objetivos já atingidos (`achieved_at` preenchido) da pessoa, de
    /// todas as carteiras e de "Todas".
    pub async fn achieved_objectives(
        &self,
        user: Uuid,
    ) -> Result<Vec<AchievedObjective>, StoreError> {
        let rows: Vec<(Uuid, Option<Uuid>, String, Decimal)> = sqlx::query_as(
            "select id, portfolio_id, kind, target from objectives
              where user_id = $1 and achieved_at is not null order by created_at, id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(id, portfolio, kind, target)| {
                Ok(AchievedObjective {
                    id,
                    portfolio: portfolio.map(PortfolioId),
                    kind: ObjectiveKind::parse(&kind).ok_or_else(|| decode_error(&kind))?,
                    target,
                })
            })
            .collect()
    }

    /// Quem já passou do horário do resumo hoje e ainda não o recebeu: tem chat
    /// vinculado, o horário já chegou e o último dia apurado é anterior a hoje.
    pub async fn alert_users_due(&self, today: Date, now: Time) -> Result<Vec<Uuid>, StoreError> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "select user_id from alert_settings
              where telegram_chat_id is not null
                and send_at <= $2
                and (last_run_on is null or last_run_on < $1)
              order by user_id",
        )
        .bind(today)
        .bind(now)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    pub async fn mark_alert_run(&self, user: Uuid, day: Date) -> Result<(), StoreError> {
        sqlx::query("update alert_settings set last_run_on = $2 where user_id = $1")
            .bind(user)
            .bind(day)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ------------------------------------------------------- vinculação --

    /// Guarda um código novo da pessoa; o anterior dela deixa de valer.
    /// `Duplicate` se o código já existe (quem chama sorteia outro).
    pub async fn create_link_code(
        &self,
        user: Uuid,
        code: &str,
        expires_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("delete from alert_link_codes where user_id = $1 or expires_at <= now()")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        let inserted = sqlx::query(
            "insert into alert_link_codes (code, user_id, expires_at) values ($1, $2, $3)
             on conflict do nothing",
        )
        .bind(code)
        .bind(user)
        .bind(expires_at)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            return Err(StoreError::Duplicate);
        }
        tx.commit().await?;
        Ok(())
    }

    /// Gasta o código: devolve a pessoa dele se ainda vale (e o apaga, uso
    /// único); `None` se não existe, já foi usado ou venceu.
    pub async fn consume_link_code(
        &self,
        code: &str,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, StoreError> {
        let row: Option<(Uuid,)> = sqlx::query_as(
            "delete from alert_link_codes where code = $1 and expires_at > $2 returning user_id",
        )
        .bind(code)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(user,)| user))
    }

    /// Liga o chat à pessoa. Um chat é de uma pessoa só: quem o tinha perde.
    /// Devolve a pessoa que perdeu o chat, se havia outra.
    pub async fn link_alert_chat(
        &self,
        user: Uuid,
        chat_id: i64,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let previous: Option<(Uuid,)> = sqlx::query_as(
            "update alert_settings set telegram_chat_id = null, linked_at = null, updated_at = now()
              where telegram_chat_id = $1 and user_id <> $2 returning user_id",
        )
        .bind(chat_id)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
        sqlx::query(
            "insert into alert_settings (user_id, telegram_chat_id, linked_at)
             values ($1, $2, $3)
             on conflict (user_id) do update set
                telegram_chat_id = excluded.telegram_chat_id,
                linked_at = excluded.linked_at,
                updated_at = now()",
        )
        .bind(user)
        .bind(chat_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(previous.map(|(id,)| id))
    }

    /// Desvincula a pessoa. `true` se havia chat.
    pub async fn unlink_alert_chat(&self, user: Uuid) -> Result<bool, StoreError> {
        let done = sqlx::query(
            "update alert_settings set telegram_chat_id = null, linked_at = null, updated_at = now()
              where user_id = $1 and telegram_chat_id is not null",
        )
        .bind(user)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() > 0)
    }

    /// Desvincula o chat (a pessoa mandou `/stop`, ou o Telegram recusou o
    /// envio). `true` se o chat estava vinculado.
    pub async fn unlink_alert_chat_by_id(&self, chat_id: i64) -> Result<bool, StoreError> {
        let done = sqlx::query(
            "update alert_settings set telegram_chat_id = null, linked_at = null, updated_at = now()
              where telegram_chat_id = $1",
        )
        .bind(chat_id)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() > 0)
    }

    // ---------------------------------------------------------- polling --

    /// De onde o `getUpdates` continua (0 na primeira vez).
    pub async fn telegram_offset(&self) -> Result<i64, StoreError> {
        let row: Option<(i64,)> =
            sqlx::query_as("select next_offset from telegram_poll_state where id = 1")
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map_or(0, |(offset,)| offset))
    }

    pub async fn save_telegram_offset(&self, offset: i64) -> Result<(), StoreError> {
        sqlx::query(
            "insert into telegram_poll_state (id, next_offset) values (1, $1)
             on conflict (id) do update set next_offset = greatest(telegram_poll_state.next_offset, $1)",
        )
        .bind(offset)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
