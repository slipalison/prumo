//! Os assistentes de IA da pessoa (migração 0072; docs/mcp.md): o
//! interruptor, os clientes que já entraram e o registro de cada chamada de
//! ferramenta, que também conta o limite de escritas por minuto (lido do
//! banco, vale para as duas réplicas).

use sqlx::FromRow;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::{Store, StoreError};
use crate::domain::answers::Client;

/// Por quantos dias o registro das chamadas fica guardado.
pub const ACCESS_LOG_DAYS: i64 = 90;

/// O interruptor da pessoa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AssistantAccess {
    pub enabled: bool,
    pub since: Option<OffsetDateTime>,
}

/// Um cliente que já entrou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantClient {
    pub key: String,
    pub name: Option<String>,
    pub first_seen: OffsetDateTime,
    pub last_seen: OffsetDateTime,
    pub blocked_at: Option<OffsetDateTime>,
    /// Respostas gravadas por ele.
    pub answers: u32,
}

/// Leitura ou escrita (a escrita conta no limite).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallKind {
    Read,
    Write,
}

impl CallKind {
    fn as_str(self) -> &'static str {
        match self {
            CallKind::Read => "read",
            CallKind::Write => "write",
        }
    }
}

/// Uma chamada de ferramenta a registrar.
#[derive(Debug, Clone)]
pub struct NewAccess<'a> {
    pub user: Uuid,
    pub client: &'a Client,
    pub tool: &'a str,
    pub kind: CallKind,
    pub market: Option<&'a str>,
    pub symbol: Option<&'a str>,
    /// `ok`, `refused_*` ou `failed` (a regra da migração 0072).
    pub outcome: &'static str,
    pub count: Option<u32>,
    pub batch_id: Option<Uuid>,
    pub at: OffsetDateTime,
}

/// Uma chamada registrada, como a tela lê.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct AccessEntry {
    pub at: OffsetDateTime,
    pub client_name: Option<String>,
    pub tool: String,
    pub market: Option<String>,
    pub symbol: Option<String>,
    pub outcome: String,
    pub count: Option<i32>,
}

#[derive(FromRow)]
struct ClientRow {
    client_key: String,
    name: Option<String>,
    first_seen: OffsetDateTime,
    last_seen: OffsetDateTime,
    blocked_at: Option<OffsetDateTime>,
    answers: i64,
}

impl From<ClientRow> for AssistantClient {
    fn from(r: ClientRow) -> Self {
        AssistantClient {
            key: r.client_key,
            name: r.name,
            first_seen: r.first_seen,
            last_seen: r.last_seen,
            blocked_at: r.blocked_at,
            answers: u32::try_from(r.answers).unwrap_or(u32::MAX),
        }
    }
}

/// Os clientes com a conta de respostas de cada um.
macro_rules! client_select {
    () => {
        "select c.client_key, c.name, c.first_seen, c.last_seen, c.blocked_at,
                (select count(*) from answer_events e
                  where e.user_id = c.user_id and e.client_key = c.client_key
                    and e.origin = 'mcp' and e.action = 'answer') as answers
           from assistant_clients c"
    };
}

impl Store {
    /// O interruptor da pessoa (sem linha: desligado).
    pub async fn assistant_access(&self, user: Uuid) -> Result<AssistantAccess, StoreError> {
        let row: Option<(bool, Option<OffsetDateTime>)> = sqlx::query_as(
            "select enabled, enabled_since from assistant_settings where user_id = $1",
        )
        .bind(user)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row
            .map(|(enabled, since)| AssistantAccess { enabled, since })
            .unwrap_or_default())
    }

    /// Liga ou desliga o acesso; "ligado desde" só muda ao ligar.
    pub async fn set_assistant_access(
        &self,
        user: Uuid,
        enabled: bool,
        now: OffsetDateTime,
    ) -> Result<AssistantAccess, StoreError> {
        let (enabled, since): (bool, Option<OffsetDateTime>) = sqlx::query_as(
            "insert into assistant_settings (user_id, enabled, enabled_since, updated_at)
             values ($1, $2, case when $2 then $3 end, $3)
             on conflict (user_id) do update set
                enabled = excluded.enabled,
                enabled_since = case
                    when not excluded.enabled then null
                    when assistant_settings.enabled then assistant_settings.enabled_since
                    else excluded.enabled_since end,
                updated_at = excluded.updated_at
             returning enabled, enabled_since",
        )
        .bind(user)
        .bind(enabled)
        .bind(now)
        .fetch_one(&self.pool)
        .await?;
        Ok(AssistantAccess { enabled, since })
    }

    /// Marca a passagem do cliente (cria na primeira vez; o nome só é trocado
    /// quando ele informa um) e devolve como ele está.
    pub async fn touch_assistant_client(
        &self,
        user: Uuid,
        client: &Client,
        now: OffsetDateTime,
    ) -> Result<AssistantClient, StoreError> {
        let row: ClientRow = sqlx::query_as(
            "insert into assistant_clients (user_id, client_key, name, first_seen, last_seen)
             values ($1, $2, $3, $4, $4)
             on conflict (user_id, client_key) do update set
                name = coalesce(excluded.name, assistant_clients.name),
                last_seen = excluded.last_seen
             returning client_key, name, first_seen, last_seen, blocked_at, 0::bigint as answers",
        )
        .bind(user)
        .bind(&client.key)
        .bind(&client.name)
        .bind(now)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }

    /// O nome guardado de um cliente (o que ele informou numa vez anterior).
    pub async fn assistant_client_name(
        &self,
        user: Uuid,
        key: &str,
    ) -> Result<Option<String>, StoreError> {
        let row: Option<(Option<String>,)> = sqlx::query_as(
            "select name from assistant_clients where user_id = $1 and client_key = $2",
        )
        .bind(user)
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.and_then(|(name,)| name))
    }

    /// Os clientes que já entraram, do último uso mais novo.
    pub async fn assistant_clients(&self, user: Uuid) -> Result<Vec<AssistantClient>, StoreError> {
        let rows: Vec<ClientRow> = sqlx::query_as(concat!(
            client_select!(),
            " where c.user_id = $1 order by c.last_seen desc, c.client_key"
        ))
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(AssistantClient::from).collect())
    }

    /// Bloqueia ou desbloqueia um cliente; `None` se ele nunca entrou.
    pub async fn block_assistant_client(
        &self,
        user: Uuid,
        key: &str,
        blocked: bool,
        now: OffsetDateTime,
    ) -> Result<Option<AssistantClient>, StoreError> {
        let done = sqlx::query(
            "update assistant_clients
                set blocked_at = case when $3 then coalesce(blocked_at, $4) end
              where user_id = $1 and client_key = $2",
        )
        .bind(user)
        .bind(key)
        .bind(blocked)
        .bind(now)
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(None);
        }
        let row: Option<ClientRow> = sqlx::query_as(concat!(
            client_select!(),
            " where c.user_id = $1 and c.client_key = $2"
        ))
        .bind(user)
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(AssistantClient::from))
    }

    /// Registra uma chamada de ferramenta e apaga o que passou de
    /// [`ACCESS_LOG_DAYS`] dias da pessoa.
    pub async fn log_assistant_access(&self, entry: &NewAccess<'_>) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "insert into assistant_access_log (id, user_id, client_key, client_name, at, tool, kind,
                                               market, symbol, outcome, count, batch_id)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(Uuid::new_v4())
        .bind(entry.user)
        .bind(&entry.client.key)
        .bind(&entry.client.name)
        .bind(entry.at)
        .bind(entry.tool)
        .bind(entry.kind.as_str())
        .bind(entry.market)
        .bind(entry.symbol)
        .bind(entry.outcome)
        .bind(entry.count.map(|c| i32::try_from(c).unwrap_or(i32::MAX)))
        .bind(entry.batch_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("delete from assistant_access_log where user_id = $1 and at < $2")
            .bind(entry.user)
            .bind(entry.at - Duration::days(ACCESS_LOG_DAYS))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Quantas escritas aceitas a pessoa fez desde `since` (o limite por
    /// minuto).
    pub async fn assistant_writes_since(
        &self,
        user: Uuid,
        since: OffsetDateTime,
    ) -> Result<u32, StoreError> {
        let (count,): (i64,) = sqlx::query_as(
            "select count(*) from assistant_access_log
              where user_id = $1 and kind = 'write' and outcome = 'ok' and at >= $2",
        )
        .bind(user)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Quantas chamadas desde `since` (todas com `None`).
    pub async fn assistant_access_count(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
    ) -> Result<u32, StoreError> {
        let (count,): (i64,) = sqlx::query_as(
            "select count(*) from assistant_access_log
              where user_id = $1 and ($2::timestamptz is null or at >= $2)",
        )
        .bind(user)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// As chamadas desde `since`, da mais nova (`at desc, id`), até `limit`
    /// (`None`: todas; quem ordena por outra chave corta depois).
    pub async fn assistant_access_log(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
        limit: Option<i64>,
    ) -> Result<Vec<AccessEntry>, StoreError> {
        Ok(sqlx::query_as(
            "select at, client_name, tool, market, symbol, outcome, count
               from assistant_access_log
              where user_id = $1 and ($2::timestamptz is null or at >= $2)
              order by at desc, id limit $3",
        )
        .bind(user)
        .bind(since)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }
}
