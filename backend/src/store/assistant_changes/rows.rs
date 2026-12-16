//! O motor de linhas do desfazer (docs/mcp.md, "Desfazer"; migração 0089):
//! as ações sobre coisas com id ou chave — objetivo, estratégia, provento,
//! DARF pago, IR retido, saldo de antes, titular, filtro guardado, pergunta.
//! Uma conta só para todas, com a tabela de cada uma descrita por um [`Spec`]
//! (os de cada frente moram em [`objectives`], [`income_tax`] e [`lists`]).
//!
//! **Gravar**, na transação da escrita: antes de mexer, [`rows_before`] lê as
//! linhas inteiras da chave (`to_jsonb`, texto do banco: número não passa por
//! ponto flutuante) e, quando a escrita apaga, o que a cascata leva junto
//! ([`Links::capture`]); depois de mexer, [`record_rows`] grava a ação com o
//! alvo, as colunas da tabela naquela hora e o resumo (SHA-256) das colunas da
//! pessoa como a escrita as deixou. Se o resumo não mudou, nada se grava.
//!
//! **Hoje** ([`rows_today`]): o resumo de agora bate com o da escrita
//! (`as_left`)? Mais três sinais, cada um um SQL do [`Spec`]: `records` (só
//! no desfazer de uma criação: há registro da pessoa que depende do que a
//! ação criou), `fits` (só ao voltar linhas de antes: nada esbarra numa
//! regra) e `full` (só ao recriar o apagado: passaria do limite).
//!
//! **Desfazer** ([`revert_rows`]), com a chave e o pai travados
//! ([`lock_rows`]): sem linha de antes (a ação criou), apaga a da chave; com
//! ela, grava de volta a linha inteira, com o mesmo id — `insert … on conflict
//! (chave) do update`, que recria o apagado e volta o editado sem apagar
//! (apagar levaria os filhos em cascata) —, só nas colunas guardadas que a
//! tabela ainda tem (uma coluna nova com padrão fica com o padrão). Uma regra
//! do banco que recusa (23503, 23505, 23514) vira "mudou depois", sem nada
//! gravado. Por fim, as ligações voltam ([`Links::restore`]).
//!
//! A tabela, as colunas e os trechos de SQL vêm sempre de um [`Spec`]
//! (fechado em [`Kept`], constante no código), e as colunas guardadas, do
//! catálogo do banco, só com letra minúscula, dígito e `_`; o que vem da
//! pessoa entra só por parâmetro. É o que deixa montar o SQL em tempo de
//! execução (`AssertSqlSafe`).
//!
//! **O SQL de um [`Spec`]** (`owner`, `records`, `conflicts`, `limit`) lê:
//! `c`, a linha do histórico (`assistant_changes`); `k`, a chave como registro
//! da tabela (`k.id`, `k.taxpayer_id`…); `$1`, a pessoa. `before_rows!` dá as
//! linhas de antes como registros da tabela; as ligações guardadas ficam em
//! `c.undo_state #> '{rows,links}'`. `owner` lê a linha `t` da tabela.

use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::{json, Map, Value};
use sqlx::types::Json;
use sqlx::{AssertSqlSafe, PgConnection, Postgres, Transaction as DbTransaction};
use uuid::Uuid;

use super::{record_change, unless_refused, AssistantChange, NewChange};
use crate::domain::assistant_changes::RowsToday;
use crate::store::{lock_user, StoreError};

/// As linhas de antes da ação `c`, como registros da tabela `$table`.
macro_rules! before_rows {
    ($table:literal) => {
        concat!(
            "jsonb_populate_recordset(null::",
            $table,
            ", c.undo_state #> '{rows,before}')"
        )
    };
}

mod income_tax;
mod lists;
mod objectives;

/// As tabelas que o motor guarda e devolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Objective,
    BenchmarkObjective,
    ObjectiveStrategy,
    IncomeEvent,
    DarfPayment,
    Withholding,
    Carryforward,
    Taxpayer,
    SavedScreen,
    Question,
}

impl Kept {
    pub const ALL: [Kept; 10] = [
        Kept::Objective,
        Kept::BenchmarkObjective,
        Kept::ObjectiveStrategy,
        Kept::IncomeEvent,
        Kept::DarfPayment,
        Kept::Withholding,
        Kept::Carryforward,
        Kept::Taxpayer,
        Kept::SavedScreen,
        Kept::Question,
    ];

    fn spec(self) -> &'static Spec {
        match self {
            Kept::Objective => &objectives::OBJECTIVE,
            Kept::BenchmarkObjective => &objectives::BENCHMARK_OBJECTIVE,
            Kept::ObjectiveStrategy => &objectives::OBJECTIVE_STRATEGY,
            Kept::IncomeEvent => &income_tax::INCOME_EVENT,
            Kept::DarfPayment => &income_tax::DARF_PAYMENT,
            Kept::Withholding => &income_tax::WITHHOLDING,
            Kept::Carryforward => &income_tax::CARRYFORWARD,
            Kept::Taxpayer => &income_tax::TAXPAYER,
            Kept::SavedScreen => &lists::SAVED_SCREEN,
            Kept::Question => &lists::QUESTION,
        }
    }

    /// A tabela guardada no histórico, de volta; outra (de uma versão mais
    /// nova), `None`.
    fn of_table(table: &str) -> Option<Kept> {
        Kept::ALL
            .into_iter()
            .find(|kept| kept.spec().table == table)
    }
}

/// A chave das linhas de uma ação, tipada (as colunas vêm do [`Spec`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKey {
    /// Uma coluna de id (`id`; na estratégia, `objective_id`).
    Id(Uuid),
    /// O mês do IR de um titular: `taxpayer_id`, `year`, `month` e, no DARF,
    /// `code`.
    TaxMonth {
        taxpayer: Uuid,
        year: i32,
        month: u8,
        code: Option<String>,
    },
    /// O titular (`taxpayer_id`): o saldo de antes do Prumo.
    Taxpayer(Uuid),
}

impl RowKey {
    /// A chave como objeto JSON pelas colunas do `spec`; `None` se a forma
    /// não é a da tabela.
    fn columns(&self, spec: &Spec) -> Option<Value> {
        let mut object = Map::new();
        match self {
            RowKey::Id(id) => {
                let [column] = spec.key else {
                    return None;
                };
                object.insert((*column).to_owned(), json!(id));
            }
            RowKey::TaxMonth {
                taxpayer,
                year,
                month,
                code,
            } => {
                object.insert("taxpayer_id".to_owned(), json!(taxpayer));
                object.insert("year".to_owned(), json!(year));
                object.insert("month".to_owned(), json!(month));
                if let Some(code) = code {
                    object.insert("code".to_owned(), json!(code));
                }
            }
            RowKey::Taxpayer(taxpayer) => {
                object.insert("taxpayer_id".to_owned(), json!(taxpayer));
            }
        }
        let same = object.len() == spec.key.len()
            && spec.key.iter().all(|column| object.contains_key(*column));
        same.then_some(Value::Object(object))
    }

    /// A chave no alvo da ação: o id; o titular e o mês (`aaaa-mm`), com o
    /// código no DARF; o titular.
    fn target_text(&self) -> String {
        match self {
            RowKey::Id(id) | RowKey::Taxpayer(id) => id.to_string(),
            RowKey::TaxMonth {
                taxpayer,
                year,
                month,
                code,
            } => match code {
                Some(code) => format!("{taxpayer}:{year:04}-{month:02}:{code}"),
                None => format!("{taxpayer}:{year:04}-{month:02}"),
            },
        }
    }
}

/// O que travar antes das linhas da chave (que o motor trava sempre, com
/// `for update`).
#[derive(Debug, Clone, Copy)]
enum Lock {
    /// A pessoa (`lock_user`): o limite e o nome único por pessoa.
    Person,
    /// A linha pai, por este SQL (`$1`: a pessoa; `$2`: a chave, `jsonb`):
    /// o titular, o objetivo.
    Parent(&'static str),
    /// Só as linhas da chave.
    Rows,
}

/// Um limite que recriar o apagado não pode passar: quantas há (SQL) e o teto.
#[derive(Debug, Clone, Copy)]
struct Limit {
    count: &'static str,
    max: i64,
}

/// O que volta junto com as linhas quando a ação apaga: o que a cascata leva
/// (a estratégia e a ligação dos aportes de um objetivo, as respostas de uma
/// pergunta). Um por [`Spec`], no arquivo da frente.
#[async_trait]
trait Links: Sync {
    /// Antes de apagar, na transação da escrita: o que guardar, como texto
    /// JSON do banco (número não passa por ponto flutuante). `key`: a chave,
    /// JSON das colunas do [`Spec`].
    async fn capture(
        &self,
        conn: &mut PgConnection,
        user: Uuid,
        key: &Value,
    ) -> Result<String, StoreError>;

    /// No desfazer, depois de voltar as linhas: refaz as ligações com o que
    /// [`Links::capture`] guardou. `false`: não cabem mais (nada se faz: quem
    /// chama descarta a transação).
    async fn restore(
        &self,
        conn: &mut PgConnection,
        user: Uuid,
        links: &str,
    ) -> Result<bool, StoreError>;
}

/// Uma tabela que o motor guarda e devolve. Tudo fixo no código: nada vem de
/// argumento.
struct Spec {
    /// A tabela.
    table: &'static str,
    /// O começo do alvo (`screen`, `objective`…): o alvo é `<target>:<chave>`.
    target: &'static str,
    /// As colunas da chave (única na tabela), na forma da [`RowKey`].
    key: &'static [&'static str],
    /// A linha `t` é da pessoa `$1`.
    owner: &'static str,
    /// As colunas da pessoa: o resumo compara só elas. As que o sistema
    /// escreve (`updated_at`, `created_at`, `achieved_at`…) ficam fora.
    compared: &'static [&'static str],
    /// O que travar antes das linhas.
    lock: Lock,
    /// SQL booleano, só no desfazer de uma criação: há registro da pessoa que
    /// depende do que a ação criou (`has_records`).
    records: Option<&'static str>,
    /// SQL booleano, só ao voltar linhas de antes: voltar esbarra numa regra
    /// (`changed_later`).
    conflicts: Option<&'static str>,
    /// Só ao recriar o apagado (`limit`).
    limit: Option<Limit>,
    /// O que volta junto quando a ação apaga.
    links: Option<&'static dyn Links>,
}

/// Um nome de coluna do código ou do catálogo do banco, entre aspas.
fn quoted(column: &str) -> String {
    format!("\"{column}\"")
}

impl Spec {
    /// `t."id" = k."id" and …`
    fn key_match(&self) -> String {
        self.key
            .iter()
            .map(|column| format!("t.{0} = k.{0}", quoted(column)))
            .collect::<Vec<_>>()
            .join(" and ")
    }

    /// `t."id", …`: a ordem das linhas de uma chave.
    fn key_order(&self) -> String {
        self.key
            .iter()
            .map(|column| format!("t.{}", quoted(column)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// O resumo das colunas da pessoa nas linhas da chave `k`, como texto
    /// hexadecimal; nulo sem linha. Montado no banco.
    fn digest(&self) -> String {
        let pairs = self
            .compared
            .iter()
            .map(|column| format!("'{column}', t.{}", quoted(column)))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "(select case when count(*) = 0 then null
                          else encode(sha256(convert_to(
                                   jsonb_agg(jsonb_build_object({pairs}) order by {order})::text,
                                   'UTF8')), 'hex') end
                from {table} t where {key} and ({owner}))",
            order = self.key_order(),
            table = self.table,
            key = self.key_match(),
            owner = self.owner,
        )
    }

    /// A chave em JSON pelas colunas daqui.
    fn key_of(&self, key: &RowKey) -> Result<Value, StoreError> {
        key.columns(self)
            .ok_or_else(|| StoreError::Invalid(format!("chave fora da forma de {}", self.table)))
    }

    /// O alvo da ação sobre a chave.
    fn target_of(&self, key: &RowKey) -> String {
        format!("{}:{}", self.target, key.target_text())
    }
}

/// O que a escrita faz com as linhas da chave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Cria ou muda: as ligações ficam onde estão.
    Writes,
    /// Apaga: o que a cascata leva volta junto no desfazer ([`Links`]).
    Removes,
}

/// As linhas da chave antes da escrita, lidas na transação dela.
#[derive(Debug, Clone)]
pub struct RowsBefore {
    kept: Kept,
    key: Value,
    target: String,
    /// As linhas inteiras (`to_jsonb`), como texto JSON do banco.
    rows: String,
    /// O resumo das colunas da pessoa antes; nulo sem linha.
    digest: Option<String>,
    /// O que volta junto (só quando a escrita apaga).
    links: Option<String>,
}

/// Antes de mexer, na transação da escrita: as linhas da chave como estão (e,
/// quando a escrita apaga, as ligações que a cascata leva).
pub async fn rows_before(
    conn: &mut PgConnection,
    user: Uuid,
    kept: Kept,
    key: &RowKey,
    effect: Effect,
) -> Result<RowsBefore, StoreError> {
    let spec = kept.spec();
    let key_json = spec.key_of(key)?;
    let sql = format!(
        "select (select coalesce(jsonb_agg(to_jsonb(t) order by {order}), '[]'::jsonb)::text
                   from {table} t where {key} and ({owner})),
                {digest}
           from jsonb_populate_record(null::{table}, $2::jsonb) k",
        order = spec.key_order(),
        table = spec.table,
        key = spec.key_match(),
        owner = spec.owner,
        digest = spec.digest(),
    );
    let (rows, digest): (String, Option<String>) = sqlx::query_as(AssertSqlSafe(sql))
        .bind(user)
        .bind(Json(&key_json))
        .fetch_one(&mut *conn)
        .await?;
    let links = match (effect, spec.links) {
        (Effect::Removes, Some(links)) => Some(links.capture(conn, user, &key_json).await?),
        _ => None,
    };
    Ok(RowsBefore {
        kept,
        target: spec.target_of(key),
        key: key_json,
        rows,
        digest,
        links,
    })
}

/// Depois de mexer, na mesma transação: grava a ação (com o alvo da chave, se
/// a escrita não deu outro) e o desfazer das linhas. `false`: as colunas da
/// pessoa ficaram como estavam (nada se grava; a resposta diz
/// `changed: false`).
pub async fn record_rows(
    conn: &mut PgConnection,
    change: &NewChange<'_>,
    before: &RowsBefore,
) -> Result<bool, StoreError> {
    let spec = before.kept.spec();
    let sql = format!(
        "select {digest} from jsonb_populate_record(null::{table}, $2::jsonb) k",
        digest = spec.digest(),
        table = spec.table,
    );
    let (after,): (Option<String>,) = sqlx::query_as(AssertSqlSafe(sql))
        .bind(change.user)
        .bind(Json(&before.key))
        .fetch_one(&mut *conn)
        .await?;
    if after == before.digest {
        return Ok(false);
    }
    let change = NewChange {
        target: change
            .target
            .clone()
            .or_else(|| Some(before.target.clone())),
        state: None,
        ceiling: None,
        book: None,
        ..change.clone()
    };
    record_change(conn, &change).await?;
    sqlx::query(
        "update assistant_changes set undo_state = jsonb_build_object('rows', jsonb_build_object(
                'table', $3::text,
                'key', $4::jsonb,
                'columns', to_jsonb(array(
                    select a.attname::text from pg_attribute a
                     where a.attrelid = $3::regclass and a.attnum > 0
                       and not a.attisdropped and a.attgenerated = ''
                     order by a.attnum)),
                'before', $5::jsonb,
                'after', $6::text,
                'links', $7::jsonb))
          where id = $1 and user_id = $2",
    )
    .bind(change.id)
    .bind(change.user)
    .bind(spec.table)
    .bind(Json(&before.key))
    .bind(&before.rows)
    .bind(after)
    .bind(before.links.as_deref())
    .execute(&mut *conn)
    .await?;
    Ok(true)
}

// ------------------------------------------------------- estado de hoje --

/// O SQL booleano opcional de um [`Spec`], ou `false`.
fn or_false(sql: Option<&str>) -> String {
    sql.map_or_else(|| "false".to_owned(), |sql| format!("({sql})"))
}

/// A conta de hoje das ações de uma tabela.
fn today_sql(spec: &Spec) -> String {
    let full = spec.limit.map_or_else(
        || "false".to_owned(),
        |limit| format!("(({}) >= {})", limit.count, limit.max),
    );
    format!(
        "select c.id,
                {digest} is not distinct from (c.undo_state #>> '{{rows,after}}'),
                case when jsonb_array_length(c.undo_state #> '{{rows,before}}') = 0
                     then coalesce({records}, false) else false end,
                case when jsonb_array_length(c.undo_state #> '{{rows,before}}') > 0
                     then not coalesce({conflicts}, false) else true end,
                case when c.undo_state #>> '{{rows,after}}' is null
                      and jsonb_array_length(c.undo_state #> '{{rows,before}}') > 0
                     then coalesce({full}, false) else false end
           from assistant_changes c,
                jsonb_populate_record(null::{table}, c.undo_state #> '{{rows,key}}') k
          where c.user_id = $1 and c.id = any($2)
            and c.undo_state #>> '{{rows,table}}' = '{table}'",
        digest = spec.digest(),
        records = or_false(spec.records),
        conflicts = or_false(spec.conflicts),
        table = spec.table,
    )
}

/// As ações sobre linhas de `pending`, hoje. Sem a ação na lista: o histórico
/// dela não se lê (tabela que esta versão não conhece).
pub(super) async fn rows_today(
    conn: &mut PgConnection,
    user: Uuid,
    pending: &[&AssistantChange],
) -> Result<HashMap<Uuid, RowsToday>, StoreError> {
    let ids: Vec<Uuid> = pending
        .iter()
        .filter(|c| c.action.restores_rows())
        .map(|c| c.id)
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let tables: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "select c.id, c.undo_state #>> '{rows,table}' from assistant_changes c
          where c.user_id = $1 and c.id = any($2)",
    )
    .bind(user)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut by_table: HashMap<&str, Vec<Uuid>> = HashMap::new();
    for (id, table) in &tables {
        if let Some(kept) = table.as_deref().and_then(Kept::of_table) {
            by_table.entry(kept.spec().table).or_default().push(*id);
        }
    }
    let mut today = HashMap::with_capacity(ids.len());
    for kept in Kept::ALL {
        let spec = kept.spec();
        let Some(ids) = by_table.get(spec.table) else {
            continue;
        };
        let rows: Vec<(Uuid, bool, bool, bool, bool)> =
            sqlx::query_as(AssertSqlSafe(today_sql(spec)))
                .bind(user)
                .bind(ids)
                .fetch_all(&mut *conn)
                .await?;
        for (id, as_left, records, fits, full) in rows {
            let state = RowsToday {
                as_left,
                records,
                fits,
                full,
            };
            today.insert(id, state);
        }
    }
    Ok(today)
}

// ------------------------------------------------------------- desfazer --

/// A tabela e a chave guardadas da ação.
async fn kept_of(
    conn: &mut PgConnection,
    user: Uuid,
    change: Uuid,
) -> Result<Option<(Kept, String)>, StoreError> {
    let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "select c.undo_state #>> '{rows,table}', (c.undo_state #> '{rows,key}')::text
           from assistant_changes c where c.id = $2 and c.user_id = $1",
    )
    .bind(user)
    .bind(change)
    .fetch_optional(conn)
    .await?;
    Ok(row.and_then(|(table, key)| Some((Kept::of_table(table.as_deref()?)?, key?))))
}

/// Trava o que o desfazer da ação toca: o pai (ou a pessoa), depois as linhas
/// da chave que existem.
pub(super) async fn lock_rows(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<(), StoreError> {
    let Some((kept, key)) = kept_of(tx, user, change.id).await? else {
        return Ok(());
    };
    let spec = kept.spec();
    match spec.lock {
        Lock::Person => lock_user(tx, user).await?,
        Lock::Parent(sql) => {
            sqlx::query(sql)
                .bind(user)
                .bind(&key)
                .execute(&mut **tx)
                .await?;
        }
        Lock::Rows => {}
    }
    let sql = format!(
        "select 1 from {table} t, jsonb_populate_record(null::{table}, $2::jsonb) k
          where {key} and ({owner}) for update of t",
        table = spec.table,
        key = spec.key_match(),
        owner = spec.owner,
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(user)
        .bind(&key)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// As colunas que voltam: as guardadas na escrita que a tabela ainda tem (e
/// que não são geradas).
async fn restorable_columns(
    conn: &mut PgConnection,
    spec: &Spec,
    stored: &[String],
) -> Result<Vec<String>, StoreError> {
    let current: Vec<(String,)> = sqlx::query_as(
        "select a.attname::text from pg_attribute a
          where a.attrelid = $1::regclass and a.attnum > 0
            and not a.attisdropped and a.attgenerated = ''",
    )
    .bind(spec.table)
    .fetch_all(conn)
    .await?;
    Ok(stored
        .iter()
        .filter(|column| current.iter().any(|(name,)| name == *column))
        .filter(|column| {
            column
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        })
        .cloned()
        .collect())
}

/// Volta a ação, já conferida com a chave travada: sem linha de antes, apaga
/// a da chave; com ela, grava de volta (`on conflict do update`: recria o
/// apagado, volta o editado). Depois, as ligações. `false`: uma regra do banco
/// recusou, ou as ligações não cabem (nada se faz: quem chama descarta a
/// transação).
pub(super) async fn revert_rows(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<bool, StoreError> {
    let Some((kept, _)) = kept_of(tx, user, change.id).await? else {
        return Ok(false);
    };
    let spec = kept.spec();
    let (stored, before, links): (Vec<String>, i32, Option<String>) = sqlx::query_as(
        "select array(select jsonb_array_elements_text(
                          coalesce(c.undo_state #> '{rows,columns}', '[]'::jsonb))),
                jsonb_array_length(coalesce(c.undo_state #> '{rows,before}', '[]'::jsonb)),
                nullif(c.undo_state #> '{rows,links}', 'null'::jsonb)::text
           from assistant_changes c where c.id = $2 and c.user_id = $1",
    )
    .bind(user)
    .bind(change.id)
    .fetch_one(&mut **tx)
    .await?;
    let restored = if before == 0 {
        remove_created(tx, user, change.id, spec).await?
    } else {
        let columns = restorable_columns(tx, spec, &stored).await?;
        put_back(tx, user, change.id, spec, &columns).await?
    };
    if !restored {
        return Ok(false);
    }
    match (spec.links, links) {
        (Some(hook), Some(links)) => hook.restore(tx, user, &links).await,
        _ => Ok(true),
    }
}

/// A ação criou: a linha da chave sai.
async fn remove_created(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: Uuid,
    spec: &Spec,
) -> Result<bool, StoreError> {
    let sql = format!(
        "delete from {table} t
          using assistant_changes c,
                jsonb_populate_record(null::{table}, c.undo_state #> '{{rows,key}}') k
          where c.id = $2 and c.user_id = $1 and {key} and ({owner})",
        table = spec.table,
        key = spec.key_match(),
        owner = spec.owner,
    );
    let done = sqlx::query(AssertSqlSafe(sql))
        .bind(user)
        .bind(change)
        .execute(&mut **tx)
        .await;
    Ok(unless_refused(done)?.is_some())
}

/// As linhas de antes voltam inteiras, com a mesma chave: recriadas, se a ação
/// apagou; nas colunas de antes, se a ação editou.
async fn put_back(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: Uuid,
    spec: &Spec,
    columns: &[String],
) -> Result<bool, StoreError> {
    if columns.is_empty() {
        return Ok(false);
    }
    let names: Vec<String> = columns.iter().map(|c| quoted(c)).collect();
    let values: Vec<String> = names.iter().map(|c| format!("r.{c}")).collect();
    let sets: Vec<String> = columns
        .iter()
        .filter(|column| !spec.key.contains(&column.as_str()))
        .map(|column| format!("{0} = excluded.{0}", quoted(column)))
        .collect();
    let on_conflict = if sets.is_empty() {
        "do nothing".to_owned()
    } else {
        format!("do update set {}", sets.join(", "))
    };
    let conflict_key: Vec<String> = spec.key.iter().map(|c| quoted(c)).collect();
    let sql = format!(
        "insert into {table} ({names}) overriding system value
         select {values}
           from assistant_changes c,
                jsonb_populate_recordset(null::{table}, c.undo_state #> '{{rows,before}}') r
          where c.id = $2 and c.user_id = $1
         on conflict ({conflict_key}) {on_conflict}",
        table = spec.table,
        names = names.join(", "),
        values = values.join(", "),
        conflict_key = conflict_key.join(", "),
    );
    let done = sqlx::query(AssertSqlSafe(sql))
        .bind(user)
        .bind(change)
        .execute(&mut **tx)
        .await;
    Ok(unless_refused(done)?.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(kept: Kept) -> RowKey {
        let taxpayer = Uuid::from_u128(7);
        match kept {
            Kept::DarfPayment => RowKey::TaxMonth {
                taxpayer,
                year: 2026,
                month: 3,
                code: Some("6015".to_owned()),
            },
            Kept::Withholding => RowKey::TaxMonth {
                taxpayer,
                year: 2026,
                month: 3,
                code: None,
            },
            Kept::Carryforward => RowKey::Taxpayer(taxpayer),
            _ => RowKey::Id(Uuid::from_u128(9)),
        }
    }

    #[test]
    fn every_table_takes_its_key_and_comes_back_by_name() {
        for kept in Kept::ALL {
            let spec = kept.spec();
            assert_eq!(Kept::of_table(spec.table), Some(kept), "{kept:?}");
            let key = spec.key_of(&sample(kept)).unwrap();
            assert_eq!(key.as_object().unwrap().len(), spec.key.len(), "{kept:?}");
            assert!(!spec.compared.is_empty(), "{kept:?}");
            assert!(
                spec.compared.iter().all(|c| !spec.key.contains(c)),
                "a chave não entra no resumo: {kept:?}"
            );
            // A chave de outra forma é recusada, sem SQL.
            let wrong = match sample(kept) {
                RowKey::TaxMonth { .. } => RowKey::Id(Uuid::from_u128(1)),
                _ => RowKey::TaxMonth {
                    taxpayer: Uuid::from_u128(1),
                    year: 2026,
                    month: 1,
                    code: None,
                },
            };
            assert!(spec.key_of(&wrong).is_err(), "{kept:?}");
        }
        assert_eq!(Kept::of_table("future_table"), None);
    }

    #[test]
    fn targets_name_the_table_and_the_key() {
        let id = Uuid::from_u128(9);
        assert_eq!(
            Kept::SavedScreen.spec().target_of(&RowKey::Id(id)),
            format!("screen:{id}")
        );
        assert_eq!(
            Kept::ObjectiveStrategy.spec().target_of(&RowKey::Id(id)),
            format!("objective:{id}"),
            "a estratégia segura o objetivo e o contrário"
        );
        let taxpayer = Uuid::from_u128(7);
        assert_eq!(
            Kept::DarfPayment
                .spec()
                .target_of(&sample(Kept::DarfPayment)),
            format!("darf:{taxpayer}:2026-03:6015")
        );
        assert_eq!(
            Kept::Withholding
                .spec()
                .target_of(&sample(Kept::Withholding)),
            format!("withholding:{taxpayer}:2026-03")
        );
        assert_eq!(
            Kept::Carryforward
                .spec()
                .target_of(&sample(Kept::Carryforward)),
            format!("carryforward:{taxpayer}")
        );
        for kept in Kept::ALL {
            let target = kept.spec().target_of(&sample(kept));
            assert!((1..=200).contains(&target.chars().count()), "{target}");
        }
    }

    #[test]
    fn the_sql_reads_only_named_columns_of_the_table() {
        let spec = Kept::SavedScreen.spec();
        assert_eq!(spec.key_match(), "t.\"id\" = k.\"id\"");
        let digest = spec.digest();
        assert!(digest.contains("'name', t.\"name\""), "{digest}");
        assert!(digest.contains("'criteria', t.\"criteria\""), "{digest}");
        assert!(!digest.contains("created_at"), "{digest}");
        let today = today_sql(spec);
        assert!(today.contains(">= 50"), "{today}");
        assert!(today.contains("'market_saved_screens'"), "{today}");
        assert_eq!(or_false(None), "false");
        assert_eq!(or_false(Some("x")), "(x)");
    }
}
