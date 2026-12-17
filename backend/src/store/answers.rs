//! As respostas dadas à mão e o histórico delas (migrações 0070 e 0071;
//! docs/api.md, "Respostas do questionário"): as de estudo
//! (`study_answers`, da pessoa por mercado e símbolo), as da carteira
//! (`asset_answers`, por ativo) e os eventos (`answer_events`). Toda escrita
//! de resposta à mão passa por aqui e grava o evento na mesma transação.

use std::collections::{HashMap, HashSet};

use sqlx::{FromRow, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{Asset, Store, StoreError};
use crate::domain::answers::{diff, plan_undo, Action, Change, Origin, UndoCandidate, UndoStep};
use crate::domain::asset_class::{AssetClass, Checklist, Market};
use crate::domain::sorting::Direction;

/// Quantos eventos a leitura de um ativo devolve.
pub const EVENTS_SHOWN: i64 = 200;

/// Quem grava e quando (vale para o lote inteiro).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventMeta {
    pub origin: Origin,
    pub client_key: Option<String>,
    pub client_name: Option<String>,
    pub at: OffsetDateTime,
}

impl EventMeta {
    /// Na tela do Prumo.
    pub fn app(at: OffsetDateTime) -> Self {
        Self {
            origin: Origin::App,
            client_key: None,
            client_name: None,
            at,
        }
    }
}

/// Onde mora uma resposta de estudo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudyKey {
    pub user: Uuid,
    /// `B3` ou `Us`.
    pub market: Market,
    pub symbol: String,
}

/// Uma resposta à mão, com quem a deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualAnswer {
    pub answer: bool,
    pub origin: Origin,
    pub client_name: Option<String>,
    pub note: Option<String>,
    /// `None` em resposta de carteira de antes do histórico.
    pub at: Option<OffsetDateTime>,
}

/// Uma resposta pedida: `None` limpa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requested {
    pub question_id: Uuid,
    pub answer: Option<bool>,
    pub note: Option<String>,
}

/// Uma mudança do histórico, como as telas leem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerEvent {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub at: OffsetDateTime,
    pub market: String,
    pub symbol: String,
    pub asset_id: Option<Uuid>,
    pub portfolio_id: Option<Uuid>,
    pub question_id: Option<Uuid>,
    /// `None`: a pergunta foi apagada.
    pub prompt: Option<String>,
    pub before: Option<bool>,
    pub after: Option<bool>,
    pub origin: Origin,
    pub action: Action,
    pub client_name: Option<String>,
    pub note: Option<String>,
    pub undone: bool,
}

/// Um lote de respostas do assistente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchSummary {
    pub batch_id: Uuid,
    pub at: OffsetDateTime,
    pub client_name: Option<String>,
    pub market: String,
    pub symbol: String,
    pub count: u32,
    pub undone: bool,
    pub undo_batch_id: Option<Uuid>,
}

/// O que desfazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoTarget {
    Event(Uuid),
    Batch(Uuid),
}

/// O que um "Desfazer" fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UndoOutcome {
    pub undone: u32,
    pub skipped: u32,
    /// O lote de undo (`None` sem nada desfeito).
    pub batch_id: Option<Uuid>,
}

/// O que se lê de quem respondeu um símbolo (a coluna "Questionário" dos
/// seguidos).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StudySummary {
    pub answers: HashMap<Uuid, bool>,
    pub last: Option<(Origin, OffsetDateTime)>,
}

/// O código do mercado no banco (o mesmo da API).
pub fn market_text(market: Market) -> &'static str {
    match market {
        Market::B3 => "b3",
        Market::Us => "us",
        Market::Crypto => "crypto",
        Market::Treasury => "treasury",
        Market::UsTreasury => "us_treasury",
        Market::Manual => "manual",
    }
}

/// O símbolo cabe numa resposta de estudo (a regra da migração 0070): B3 com
/// quatro letras ou números e um ou dois dígitos; EUA com até 10 caracteres,
/// letra na frente.
pub fn study_symbol_ok(market: Market, symbol: &str) -> bool {
    let bytes = symbol.as_bytes();
    match market {
        Market::B3 => {
            (5..=6).contains(&bytes.len())
                && bytes[..4]
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                && bytes[4..].iter().all(u8::is_ascii_digit)
        }
        Market::Us => {
            bytes.first().is_some_and(u8::is_ascii_uppercase)
                && bytes.len() <= 10
                && bytes.iter().all(|b| {
                    b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'.' || *b == b'-'
                })
        }
        _ => false,
    }
}

fn decode(what: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("valor desconhecido no banco: {what}").into())
}

/// Confere que todas as perguntas são da pessoa e de um dos checklists.
async fn check_questions(
    tx: &mut Transaction<'_, Postgres>,
    user: Uuid,
    checklists: &[Checklist],
    questions: &[Uuid],
) -> Result<(), StoreError> {
    if questions.is_empty() {
        return Ok(());
    }
    if checklists.is_empty() {
        return Err(StoreError::Invalid(
            "esse ativo nao tem questionario".into(),
        ));
    }
    let allowed: Vec<&str> = checklists.iter().map(|c| c.as_str()).collect();
    let found: Vec<(Uuid,)> = sqlx::query_as(
        "select id from checklist_questions
          where user_id = $1 and checklist = any($2) and id = any($3)",
    )
    .bind(user)
    .bind(&allowed)
    .bind(questions)
    .fetch_all(&mut **tx)
    .await?;
    if let Some(missing) = questions
        .iter()
        .find(|q| !found.iter().any(|(id,)| id == *q))
    {
        return Err(StoreError::Invalid(format!(
            "pergunta {missing} nao pertence ao questionario deste ativo"
        )));
    }
    Ok(())
}

/// Onde a mudança de um evento aconteceu.
#[derive(Debug, Clone, Copy)]
enum Place<'a> {
    Study {
        user: Uuid,
        market: &'a str,
        symbol: &'a str,
    },
    Portfolio {
        asset: Uuid,
        portfolio: Uuid,
        market: &'a str,
        symbol: &'a str,
    },
}

impl Place<'_> {
    fn market(&self) -> &str {
        match self {
            Place::Study { market, .. } | Place::Portfolio { market, .. } => market,
        }
    }

    fn symbol(&self) -> &str {
        match self {
            Place::Study { symbol, .. } | Place::Portfolio { symbol, .. } => symbol,
        }
    }

    fn ids(&self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            Place::Study { .. } => (None, None),
            Place::Portfolio {
                asset, portfolio, ..
            } => (Some(*asset), Some(*portfolio)),
        }
    }
}

/// O que acompanha a resposta gravada: quem, a nota e quando.
#[derive(Debug, Clone, Copy)]
struct Stamp<'a> {
    origin: Origin,
    client_key: Option<&'a str>,
    client_name: Option<&'a str>,
    note: Option<&'a str>,
    at: Option<OffsetDateTime>,
}

impl<'a> Stamp<'a> {
    fn of(meta: &'a EventMeta, note: Option<&'a str>) -> Self {
        Self {
            origin: meta.origin,
            client_key: meta.client_key.as_deref(),
            client_name: meta.client_name.as_deref(),
            note,
            at: Some(meta.at),
        }
    }
}

/// Grava (ou apaga) a resposta no lugar.
async fn put(
    tx: &mut Transaction<'_, Postgres>,
    place: Place<'_>,
    question: Uuid,
    answer: Option<bool>,
    stamp: Stamp<'_>,
) -> Result<(), sqlx::Error> {
    match (place, answer) {
        (
            Place::Study {
                user,
                market,
                symbol,
            },
            Some(value),
        ) => {
            sqlx::query(
                "insert into study_answers (user_id, market, symbol, question_id, answer, origin,
                                            client_key, client_name, note, updated_at)
                 values ($1, $2, $3, $4, $5, $6, $7, $8, $9, coalesce($10, now()))
                 on conflict (user_id, market, symbol, question_id) do update set
                    answer = excluded.answer, origin = excluded.origin,
                    client_key = excluded.client_key, client_name = excluded.client_name,
                    note = excluded.note, updated_at = excluded.updated_at",
            )
            .bind(user)
            .bind(market)
            .bind(symbol)
            .bind(question)
            .bind(value)
            .bind(stamp.origin.as_str())
            .bind(stamp.client_key)
            .bind(stamp.client_name)
            .bind(stamp.note)
            .bind(stamp.at)
            .execute(&mut **tx)
            .await?;
        }
        (
            Place::Study {
                user,
                market,
                symbol,
            },
            None,
        ) => {
            sqlx::query(
                "delete from study_answers
                  where user_id = $1 and market = $2 and symbol = $3 and question_id = $4",
            )
            .bind(user)
            .bind(market)
            .bind(symbol)
            .bind(question)
            .execute(&mut **tx)
            .await?;
        }
        (Place::Portfolio { asset, .. }, Some(value)) => {
            sqlx::query(
                "insert into asset_answers (asset_id, question_id, answer, origin, client_key,
                                            client_name, note, updated_at)
                 values ($1, $2, $3, $4, $5, $6, $7, $8)
                 on conflict (asset_id, question_id) do update set
                    answer = excluded.answer, origin = excluded.origin,
                    client_key = excluded.client_key, client_name = excluded.client_name,
                    note = excluded.note, updated_at = excluded.updated_at",
            )
            .bind(asset)
            .bind(question)
            .bind(value)
            .bind(stamp.origin.as_str())
            .bind(stamp.client_key)
            .bind(stamp.client_name)
            .bind(stamp.note)
            .bind(stamp.at)
            .execute(&mut **tx)
            .await?;
        }
        (Place::Portfolio { asset, .. }, None) => {
            sqlx::query("delete from asset_answers where asset_id = $1 and question_id = $2")
                .bind(asset)
                .bind(question)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}

/// Um evento a gravar.
struct NewEvent<'a> {
    batch_id: Uuid,
    place: Place<'a>,
    change: Change,
    action: Action,
    meta: &'a EventMeta,
    note: Option<&'a str>,
    reverts: Option<Uuid>,
}

async fn record(
    tx: &mut Transaction<'_, Postgres>,
    user: Uuid,
    event: NewEvent<'_>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::new_v4();
    let (asset, portfolio) = event.place.ids();
    sqlx::query(
        "insert into answer_events (id, batch_id, user_id, market, symbol, asset_id, portfolio_id,
                                    question_id, before, after, origin, action, client_key,
                                    client_name, note, at, reverts)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
    )
    .bind(id)
    .bind(event.batch_id)
    .bind(user)
    .bind(event.place.market())
    .bind(event.place.symbol())
    .bind(asset)
    .bind(portfolio)
    .bind(event.change.question_id)
    .bind(event.change.before)
    .bind(event.change.after)
    .bind(event.meta.origin.as_str())
    .bind(event.action.as_str())
    .bind(&event.meta.client_key)
    .bind(&event.meta.client_name)
    .bind(event.note)
    .bind(event.meta.at)
    .bind(event.reverts)
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

/// O lote de uma gravação: de quem, com que carimbo e o que foi.
struct Lot<'a> {
    user: Uuid,
    meta: &'a EventMeta,
    batch_id: Uuid,
    action: Action,
}

/// Aplica as mudanças num lugar, cada uma com o evento.
async fn apply(
    tx: &mut Transaction<'_, Postgres>,
    lot: &Lot<'_>,
    place: Place<'_>,
    changes: &[Change],
    notes: &HashMap<Uuid, Option<String>>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let mut events = Vec::with_capacity(changes.len());
    for change in changes {
        let note = notes
            .get(&change.question_id)
            .and_then(|n| n.as_deref())
            .filter(|_| change.after.is_some());
        put(
            tx,
            place,
            change.question_id,
            change.after,
            Stamp::of(lot.meta, note),
        )
        .await?;
        events.push(
            record(
                tx,
                lot.user,
                NewEvent {
                    batch_id: lot.batch_id,
                    place,
                    change: *change,
                    action: lot.action,
                    meta: lot.meta,
                    note,
                    reverts: None,
                },
            )
            .await?,
        );
    }
    Ok(events)
}

/// Um pedido de gravação desmontado: as respostas, as notas e os ids.
struct Unpacked {
    pairs: Vec<(Uuid, Option<bool>)>,
    notes: HashMap<Uuid, Option<String>>,
    ids: Vec<Uuid>,
}

fn unpack(requested: &[Requested]) -> Unpacked {
    Unpacked {
        pairs: requested
            .iter()
            .map(|r| (r.question_id, r.answer))
            .collect(),
        notes: requested
            .iter()
            .map(|r| (r.question_id, r.note.clone()))
            .collect(),
        ids: requested.iter().map(|r| r.question_id).collect(),
    }
}

#[derive(FromRow)]
struct ManualRow {
    question_id: Uuid,
    answer: bool,
    origin: String,
    client_name: Option<String>,
    note: Option<String>,
    updated_at: Option<OffsetDateTime>,
}

fn manual(rows: Vec<ManualRow>) -> Result<HashMap<Uuid, ManualAnswer>, sqlx::Error> {
    rows.into_iter()
        .map(|r| {
            let origin = Origin::parse(&r.origin).ok_or_else(|| decode(&r.origin))?;
            Ok((
                r.question_id,
                ManualAnswer {
                    answer: r.answer,
                    origin,
                    client_name: r.client_name,
                    note: r.note,
                    at: r.updated_at,
                },
            ))
        })
        .collect()
}

#[derive(FromRow)]
struct EventRow {
    id: Uuid,
    batch_id: Uuid,
    at: OffsetDateTime,
    market: String,
    symbol: String,
    asset_id: Option<Uuid>,
    portfolio_id: Option<Uuid>,
    question_id: Option<Uuid>,
    prompt: Option<String>,
    before: Option<bool>,
    after: Option<bool>,
    origin: String,
    action: String,
    client_name: Option<String>,
    note: Option<String>,
    undone_by: Option<Uuid>,
}

impl TryFrom<EventRow> for AnswerEvent {
    type Error = sqlx::Error;

    fn try_from(r: EventRow) -> Result<Self, Self::Error> {
        Ok(AnswerEvent {
            origin: Origin::parse(&r.origin).ok_or_else(|| decode(&r.origin))?,
            action: Action::parse(&r.action).ok_or_else(|| decode(&r.action))?,
            id: r.id,
            batch_id: r.batch_id,
            at: r.at,
            market: r.market,
            symbol: r.symbol,
            asset_id: r.asset_id,
            portfolio_id: r.portfolio_id,
            question_id: r.question_id,
            prompt: r.prompt,
            before: r.before,
            after: r.after,
            client_name: r.client_name,
            note: r.note,
            undone: r.undone_by.is_some(),
        })
    }
}

/// As colunas de um evento com o texto da pergunta (`e` e `q`).
macro_rules! event_columns {
    () => {
        "e.id, e.batch_id, e.at, e.market, e.symbol, e.asset_id, e.portfolio_id, e.question_id,
         q.prompt, e.before, e.after, e.origin, e.action, e.client_name, e.note, e.undone_by"
    };
}

#[derive(FromRow)]
struct BatchRow {
    batch_id: Uuid,
    at: OffsetDateTime,
    client_name: Option<String>,
    market: String,
    symbol: String,
    count: i64,
    undone: bool,
    undo_batch_id: Option<Uuid>,
}

impl From<BatchRow> for BatchSummary {
    fn from(r: BatchRow) -> Self {
        BatchSummary {
            batch_id: r.batch_id,
            at: r.at,
            client_name: r.client_name,
            market: r.market,
            symbol: r.symbol,
            count: u32::try_from(r.count).unwrap_or(u32::MAX),
            undone: r.undone,
            undo_batch_id: r.undo_batch_id,
        }
    }
}

/// A consulta de [`Store::answer_events`] numa das duas ordens (texto fixo:
/// nada do pedido entra no SQL).
macro_rules! answer_events_sql {
    ($order:literal) => {
        concat!(
            "select ",
            event_columns!(),
            " from answer_events e left join checklist_questions q on q.id = e.question_id
             where e.user_id = $1 and e.market = $2 and e.symbol = $3
             order by ",
            $order,
            " limit $4"
        )
    };
}

/// As respostas do assistente num período ([`Store::mcp_answer_counts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpAnswerCounts {
    /// Respostas gravadas.
    pub answers: u32,
    /// Ativos (mercado e símbolo) delas.
    pub assets: u32,
    /// Lotes delas: os mesmos de [`Store::mcp_batches`] no período (um lote
    /// entra se tem resposta no período), sem teto.
    pub batches: u32,
}

/// O resumo dos lotes (`answer_events` como `e`), agrupado por lote.
macro_rules! batch_select {
    () => {
        "select e.batch_id, min(e.at) as at, max(e.client_name) as client_name,
                min(e.market) as market, min(e.symbol) as symbol, count(*) as count,
                bool_and(e.undone_by is not null) as undone,
                (array_agg(e.undone_by) filter (where e.undone_by is not null))[1] as undo_batch_id
           from answer_events e"
    };
}

/// Um evento que se pede para desfazer, com o que se precisa para isso.
#[derive(FromRow)]
struct UndoRow {
    id: Uuid,
    user_id: Uuid,
    market: String,
    symbol: String,
    asset_id: Option<Uuid>,
    portfolio_id: Option<Uuid>,
    question_id: Option<Uuid>,
    before: Option<bool>,
    after: Option<bool>,
    action: String,
    reverts: Option<Uuid>,
    undone_by: Option<Uuid>,
}

impl UndoRow {
    fn place(&self) -> Place<'_> {
        match (self.asset_id, self.portfolio_id) {
            (Some(asset), Some(portfolio)) => Place::Portfolio {
                asset,
                portfolio,
                market: &self.market,
                symbol: &self.symbol,
            },
            _ => Place::Study {
                user: self.user_id,
                market: &self.market,
                symbol: &self.symbol,
            },
        }
    }
}

/// Dos eventos `ids`, os que têm uma resposta do assistente mais nova e ainda
/// não desfeita na mesma pergunta do mesmo lugar (estudo do símbolo, ou o
/// ativo da carteira).
async fn newer_assistant_answers(
    tx: &mut Transaction<'_, Postgres>,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, sqlx::Error> {
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "select e.id from answer_events e
          where e.user_id = $1 and e.id = any($2) and e.question_id is not null
            and exists (select 1 from answer_events n
                         where n.user_id = e.user_id and n.market = e.market
                           and n.symbol = e.symbol
                           and n.asset_id is not distinct from e.asset_id
                           and n.portfolio_id is not distinct from e.portfolio_id
                           and n.question_id = e.question_id
                           and n.origin = 'mcp' and n.action = 'answer'
                           and n.undone_by is null and n.batch_id <> e.batch_id
                           and n.at > e.at)",
    )
    .bind(user)
    .bind(ids)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// A resposta de agora no lugar do evento, travada para a transação;
/// `Err(())` se o lugar não existe mais.
async fn current_at(
    tx: &mut Transaction<'_, Postgres>,
    place: Place<'_>,
    question: Uuid,
) -> Result<Result<Option<bool>, ()>, sqlx::Error> {
    match place {
        Place::Study {
            user,
            market,
            symbol,
        } => {
            let row: Option<(bool,)> = sqlx::query_as(
                "select answer from study_answers
                  where user_id = $1 and market = $2 and symbol = $3 and question_id = $4
                  for update",
            )
            .bind(user)
            .bind(market)
            .bind(symbol)
            .bind(question)
            .fetch_optional(&mut **tx)
            .await?;
            Ok(Ok(row.map(|(a,)| a)))
        }
        Place::Portfolio { asset, .. } => {
            let exists: Option<(Uuid,)> =
                sqlx::query_as("select id from assets where id = $1 for update")
                    .bind(asset)
                    .fetch_optional(&mut **tx)
                    .await?;
            if exists.is_none() {
                return Ok(Err(()));
            }
            let row: Option<(bool,)> = sqlx::query_as(
                "select answer from asset_answers where asset_id = $1 and question_id = $2
                  for update",
            )
            .bind(asset)
            .bind(question)
            .fetch_optional(&mut **tx)
            .await?;
            Ok(Ok(row.map(|(a,)| a)))
        }
    }
}

/// As respostas de um ativo da carteira, com as partes do questionário dele.
#[derive(Debug, Clone, Copy)]
pub struct PortfolioWrite<'a> {
    pub asset: &'a Asset,
    pub checklists: &'a [Checklist],
    pub requested: &'a [Requested],
}

async fn portfolio_write(
    tx: &mut Transaction<'_, Postgres>,
    lot: &Lot<'_>,
    write: &PortfolioWrite<'_>,
) -> Result<Vec<Uuid>, StoreError> {
    let asset = write.asset;
    let Unpacked { pairs, notes, ids } = unpack(write.requested);
    let owner: Option<(Uuid,)> =
        sqlx::query_as("select portfolio_id from assets where id = $1 and user_id = $2 for update")
            .bind(asset.id)
            .bind(lot.user)
            .fetch_optional(&mut **tx)
            .await?;
    let (portfolio,) = owner.ok_or(StoreError::NotFound)?;
    check_questions(tx, lot.user, write.checklists, &ids).await?;
    let current: HashMap<Uuid, bool> = sqlx::query_as::<_, (Uuid, bool)>(
        "select question_id, answer from asset_answers
          where asset_id = $1 and question_id = any($2) for update",
    )
    .bind(asset.id)
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();
    let changes = diff(&current, &pairs);
    let symbol = asset.symbol.clone().unwrap_or_default();
    let place = Place::Portfolio {
        asset: asset.id,
        portfolio,
        market: market_text(asset.market()),
        symbol: &symbol,
    };
    Ok(apply(tx, lot, place, &changes, &notes).await?)
}

impl Store {
    /// As respostas de estudo de um símbolo.
    pub async fn study_answers(
        &self,
        key: &StudyKey,
    ) -> Result<HashMap<Uuid, ManualAnswer>, StoreError> {
        let rows: Vec<ManualRow> = sqlx::query_as(
            "select question_id, answer, origin, client_name, note, updated_at
               from study_answers where user_id = $1 and market = $2 and symbol = $3",
        )
        .bind(key.user)
        .bind(market_text(key.market))
        .bind(&key.symbol)
        .fetch_all(&self.pool)
        .await?;
        Ok(manual(rows)?)
    }

    /// As respostas de estudo de vários símbolos de um mercado, com a última
    /// (origem e hora), para o andamento das listas.
    pub async fn study_summaries(
        &self,
        user: Uuid,
        market: Market,
        symbols: &[String],
    ) -> Result<HashMap<String, StudySummary>, StoreError> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(String, Uuid, bool, String, OffsetDateTime)> = sqlx::query_as(
            "select symbol, question_id, answer, origin, updated_at from study_answers
              where user_id = $1 and market = $2 and symbol = any($3)",
        )
        .bind(user)
        .bind(market_text(market))
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, StudySummary> = HashMap::new();
        for (symbol, question, answer, origin, at) in rows {
            let origin = Origin::parse(&origin).ok_or_else(|| decode(&origin))?;
            let summary = out.entry(symbol).or_default();
            summary.answers.insert(question, answer);
            if summary.last.is_none_or(|(_, last)| at > last) {
                summary.last = Some((origin, at));
            }
        }
        Ok(out)
    }

    /// As respostas de um ativo da carteira, com a origem.
    pub async fn portfolio_answers(
        &self,
        asset: Uuid,
    ) -> Result<HashMap<Uuid, ManualAnswer>, StoreError> {
        let rows: Vec<ManualRow> = sqlx::query_as(
            "select question_id, answer, origin, client_name, note, updated_at
               from asset_answers where asset_id = $1",
        )
        .bind(asset)
        .fetch_all(&self.pool)
        .await?;
        Ok(manual(rows)?)
    }

    /// A última resposta (origem e hora) de cada ativo da carteira; a de antes
    /// do histórico, sem hora, não conta.
    pub async fn portfolio_last_answers(
        &self,
        assets: &[Uuid],
    ) -> Result<HashMap<Uuid, (Origin, OffsetDateTime)>, StoreError> {
        if assets.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, String, OffsetDateTime)> = sqlx::query_as(
            "select distinct on (asset_id) asset_id, origin, updated_at from asset_answers
              where asset_id = any($1) and updated_at is not null
              order by asset_id, updated_at desc",
        )
        .bind(assets)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(asset, origin, at)| {
                let origin = Origin::parse(&origin).ok_or_else(|| decode(&origin))?;
                Ok((asset, (origin, at)))
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(StoreError::from)
    }

    /// Grava respostas de estudo num lote: a pergunta tem de ser da pessoa e de
    /// um dos `checklists`; a mesma resposta de antes não muda nada. Devolve os
    /// eventos gravados (vazio: nada mudou).
    pub async fn write_study_answers(
        &self,
        key: &StudyKey,
        checklists: &[Checklist],
        requested: &[Requested],
        meta: &EventMeta,
        batch_id: Uuid,
    ) -> Result<Vec<Uuid>, StoreError> {
        let market = market_text(key.market);
        if !study_symbol_ok(key.market, &key.symbol) {
            return Err(StoreError::Invalid("simbolo fora do estudo".into()));
        }
        let Unpacked { pairs, notes, ids } = unpack(requested);
        let mut tx = self.pool.begin().await?;
        check_questions(&mut tx, key.user, checklists, &ids).await?;
        let current: HashMap<Uuid, bool> = sqlx::query_as::<_, (Uuid, bool)>(
            "select question_id, answer from study_answers
              where user_id = $1 and market = $2 and symbol = $3 and question_id = any($4)
              for update",
        )
        .bind(key.user)
        .bind(market)
        .bind(&key.symbol)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
        let changes = diff(&current, &pairs);
        let place = Place::Study {
            user: key.user,
            market,
            symbol: &key.symbol,
        };
        let lot = Lot {
            user: key.user,
            meta,
            batch_id,
            action: Action::Answer,
        };
        let events = apply(&mut tx, &lot, place, &changes, &notes).await?;
        tx.commit().await?;
        Ok(events)
    }

    /// Grava respostas de um ativo da carteira num lote (a mesma regra das de
    /// estudo). É por aqui que passa o `PATCH /assets/{id}`.
    pub async fn write_portfolio_answers(
        &self,
        user: Uuid,
        asset: &Asset,
        checklists: &[Checklist],
        requested: &[Requested],
        meta: &EventMeta,
        batch_id: Uuid,
    ) -> Result<Vec<Uuid>, StoreError> {
        self.write_portfolio_answers_all(
            user,
            &[PortfolioWrite {
                asset,
                checklists,
                requested,
            }],
            meta,
            batch_id,
        )
        .await
    }

    /// Grava respostas de vários ativos da carteira num lote só, numa
    /// transação (o assistente responde o mesmo papel em todas as carteiras
    /// que o têm).
    pub async fn write_portfolio_answers_all(
        &self,
        user: Uuid,
        writes: &[PortfolioWrite<'_>],
        meta: &EventMeta,
        batch_id: Uuid,
    ) -> Result<Vec<Uuid>, StoreError> {
        let lot = Lot {
            user,
            meta,
            batch_id,
            action: Action::Answer,
        };
        let mut tx = self.pool.begin().await?;
        let mut events = Vec::new();
        for write in writes {
            events.extend(portfolio_write(&mut tx, &lot, write).await?);
        }
        tx.commit().await?;
        Ok(events)
    }

    /// Apaga respostas de ativos da carteira (ativo, pergunta), no lote
    /// `batch_id`: o "usar o dado" das respostas automáticas (a do dado passa
    /// a valer). Só ativos e perguntas da pessoa. Devolve quantas apagou.
    pub async fn clear_portfolio_answers(
        &self,
        user: Uuid,
        pairs: &[(Uuid, Uuid)],
        meta: &EventMeta,
        batch_id: Uuid,
    ) -> Result<u64, StoreError> {
        if pairs.is_empty() {
            return Ok(0);
        }
        let assets: Vec<Uuid> = pairs.iter().map(|(a, _)| *a).collect();
        let questions: Vec<Uuid> = pairs.iter().map(|(_, q)| *q).collect();
        let mut tx = self.pool.begin().await?;
        let rows: Vec<ClearRow> = sqlx::query_as(
            "select a.asset_id, s.portfolio_id, s.asset_class, s.symbol, s.listed_on_b3,
                    s.treasury, a.question_id, a.answer
               from asset_answers a
               join unnest($2::uuid[], $3::uuid[]) as p (asset_id, question_id)
                 on a.asset_id = p.asset_id and a.question_id = p.question_id
               join assets s on s.id = a.asset_id and s.user_id = $1
               join checklist_questions q on q.id = a.question_id and q.user_id = $1
              order by a.asset_id, a.question_id
                for update of a",
        )
        .bind(user)
        .bind(&assets)
        .bind(&questions)
        .fetch_all(&mut *tx)
        .await?;
        let lot = Lot {
            user,
            meta,
            batch_id,
            action: Action::Answer,
        };
        for row in &rows {
            let market = AssetClass::parse(&row.asset_class).map_or("manual", |c| {
                market_text(c.market_of(row.listed_on_b3, row.treasury))
            });
            let symbol = row.symbol.clone().unwrap_or_default();
            let place = Place::Portfolio {
                asset: row.asset_id,
                portfolio: row.portfolio_id,
                market,
                symbol: &symbol,
            };
            let change = Change {
                question_id: row.question_id,
                before: Some(row.answer),
                after: None,
            };
            apply(&mut tx, &lot, place, &[change], &HashMap::new()).await?;
        }
        tx.commit().await?;
        Ok(u64::try_from(rows.len()).unwrap_or(u64::MAX))
    }

    /// "Limpar todas as respostas" de estudo de um símbolo, num lote.
    pub async fn clear_study_answers(
        &self,
        key: &StudyKey,
        meta: &EventMeta,
        batch_id: Uuid,
    ) -> Result<Vec<Uuid>, StoreError> {
        let market = market_text(key.market);
        let mut tx = self.pool.begin().await?;
        let current: Vec<(Uuid, bool)> = sqlx::query_as(
            "select question_id, answer from study_answers
              where user_id = $1 and market = $2 and symbol = $3 for update",
        )
        .bind(key.user)
        .bind(market)
        .bind(&key.symbol)
        .fetch_all(&mut *tx)
        .await?;
        let changes: Vec<Change> = current
            .into_iter()
            .map(|(question_id, answer)| Change {
                question_id,
                before: Some(answer),
                after: None,
            })
            .collect();
        let place = Place::Study {
            user: key.user,
            market,
            symbol: &key.symbol,
        };
        let lot = Lot {
            user: key.user,
            meta,
            batch_id,
            action: Action::Clear,
        };
        let events = apply(&mut tx, &lot, place, &changes, &HashMap::new()).await?;
        tx.commit().await?;
        Ok(events)
    }

    /// Desfaz uma mudança ou um lote. Só volta o que ainda está como a mudança
    /// deixou ([`plan_undo`]); com um evento só, se não der, nada muda e
    /// `skipped` é 1 (a rota responde `409`). Desfazer um undo reativa o que
    /// ele tinha desfeito (o "Refazer").
    pub async fn undo_answers(
        &self,
        user: Uuid,
        target: UndoTarget,
        meta: &EventMeta,
    ) -> Result<UndoOutcome, StoreError> {
        let mut tx = self.pool.begin().await?;
        let (sql, id) = match target {
            UndoTarget::Event(id) => (
                "select id, user_id, market, symbol, asset_id, portfolio_id, question_id, before,
                        after, action, reverts, undone_by
                   from answer_events where user_id = $1 and id = $2 order by at, id for update",
                id,
            ),
            UndoTarget::Batch(id) => (
                "select id, user_id, market, symbol, asset_id, portfolio_id, question_id, before,
                        after, action, reverts, undone_by
                   from answer_events where user_id = $1 and batch_id = $2 order by at, id
                   for update",
                id,
            ),
        };
        let rows: Vec<UndoRow> = sqlx::query_as(sql)
            .bind(user)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        if rows.is_empty() {
            return Err(StoreError::NotFound);
        }
        let mut candidates = Vec::with_capacity(rows.len());
        for row in &rows {
            let (current, gone) = match row.question_id {
                None => (None, true),
                Some(question) => match current_at(&mut tx, row.place(), question).await? {
                    Ok(current) => (current, false),
                    Err(()) => (None, true),
                },
            };
            candidates.push(UndoCandidate {
                event_id: row.id,
                before: row.before,
                after: row.after,
                current,
                gone,
                undone: row.undone_by.is_some(),
                newer: false,
            });
        }
        // Depois de travadas as respostas de agora: nenhuma resposta nova do
        // assistente entra entre a conferência e a volta.
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let newer = newer_assistant_answers(&mut tx, user, &ids).await?;
        for candidate in &mut candidates {
            candidate.newer = newer.contains(&candidate.event_id);
        }
        let plan = plan_undo(&candidates);
        let applied = plan
            .iter()
            .filter(|s| matches!(s, UndoStep::Apply { .. }))
            .count();
        let skipped = plan.len() - applied;
        if applied == 0 {
            return Ok(UndoOutcome {
                undone: 0,
                skipped: u32::try_from(skipped).unwrap_or(u32::MAX),
                batch_id: None,
            });
        }
        let undo_batch = Uuid::new_v4();
        for (row, step) in rows.iter().zip(&plan) {
            let UndoStep::Apply { from, to, .. } = *step else {
                continue;
            };
            let Some(question) = row.question_id else {
                continue;
            };
            let place = row.place();
            put(
                &mut tx,
                place,
                question,
                to,
                Stamp {
                    origin: meta.origin,
                    client_key: meta.client_key.as_deref(),
                    client_name: meta.client_name.as_deref(),
                    note: None,
                    at: Some(meta.at),
                },
            )
            .await?;
            record(
                &mut tx,
                user,
                NewEvent {
                    batch_id: undo_batch,
                    place,
                    change: Change {
                        question_id: question,
                        before: from,
                        after: to,
                    },
                    action: Action::Undo,
                    meta,
                    note: None,
                    reverts: Some(row.id),
                },
            )
            .await?;
            // Desfazer um undo: o evento que ele tinha desfeito volta a valer.
            if row.action == Action::Undo.as_str() {
                if let Some(original) = row.reverts {
                    sqlx::query(
                        "update answer_events set undone_by = null where user_id = $1 and id = $2",
                    )
                    .bind(user)
                    .bind(original)
                    .execute(&mut *tx)
                    .await?;
                }
            }
        }
        // O lote inteiro conta como desfeito (o que mudou depois fica como está).
        let marked: Vec<Uuid> = rows
            .iter()
            .filter(|r| r.undone_by.is_none())
            .map(|r| r.id)
            .collect();
        sqlx::query("update answer_events set undone_by = $2 where user_id = $1 and id = any($3)")
            .bind(user)
            .bind(undo_batch)
            .bind(&marked)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(UndoOutcome {
            undone: u32::try_from(applied).unwrap_or(u32::MAX),
            skipped: u32::try_from(skipped).unwrap_or(u32::MAX),
            batch_id: Some(undo_batch),
        })
    }

    /// As mudanças de um símbolo (de estudo e de carteira), da mais nova
    /// (`Desc`: `e.at desc, e.id desc`) ou da mais velha (`Asc`: `e.at,
    /// e.id`), até [`EVENTS_SHOWN`], e quantas são ao todo.
    pub async fn answer_events(
        &self,
        user: Uuid,
        market: Market,
        symbol: &str,
        direction: Direction,
    ) -> Result<(Vec<AnswerEvent>, u32), StoreError> {
        let sql = match direction {
            Direction::Desc => answer_events_sql!("e.at desc, e.id desc"),
            Direction::Asc => answer_events_sql!("e.at, e.id"),
        };
        let rows: Vec<EventRow> = sqlx::query_as(sql)
            .bind(user)
            .bind(market_text(market))
            .bind(symbol)
            .bind(EVENTS_SHOWN)
            .fetch_all(&self.pool)
            .await?;
        let (total,): (i64,) = sqlx::query_as(
            "select count(*) from answer_events where user_id = $1 and market = $2 and symbol = $3",
        )
        .bind(user)
        .bind(market_text(market))
        .bind(symbol)
        .fetch_one(&self.pool)
        .await?;
        let events = rows
            .into_iter()
            .map(AnswerEvent::try_from)
            .collect::<Result<_, _>>()?;
        Ok((events, u32::try_from(total).unwrap_or(u32::MAX)))
    }

    /// A última mudança de cada pergunta num lugar: as de estudo do símbolo
    /// (`asset` `None`) ou as de um ativo da carteira.
    pub async fn last_events(
        &self,
        user: Uuid,
        market: Market,
        symbol: &str,
        asset: Option<Uuid>,
    ) -> Result<HashMap<Uuid, Uuid>, StoreError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "select distinct on (question_id) question_id, id from answer_events
              where user_id = $1 and market = $2 and symbol = $3 and question_id is not null
                and asset_id is not distinct from $4
              order by question_id, at desc, id desc",
        )
        .bind(user)
        .bind(market_text(market))
        .bind(symbol)
        .bind(asset)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// Os eventos de alguns lotes, da mais nova.
    pub async fn batch_events(
        &self,
        user: Uuid,
        batches: &[Uuid],
    ) -> Result<Vec<AnswerEvent>, StoreError> {
        if batches.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<EventRow> = sqlx::query_as(concat!(
            "select ",
            event_columns!(),
            " from answer_events e left join checklist_questions q on q.id = e.question_id
             where e.user_id = $1 and e.batch_id = any($2) order by e.at desc, e.id desc"
        ))
        .bind(user)
        .bind(batches)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(AnswerEvent::try_from)
            .collect::<Result<_, _>>()?)
    }

    /// O lote mais novo do assistente num símbolo, desde `since`.
    pub async fn latest_mcp_batch(
        &self,
        user: Uuid,
        market: Market,
        symbol: &str,
        since: OffsetDateTime,
    ) -> Result<Option<BatchSummary>, StoreError> {
        let row: Option<BatchRow> = sqlx::query_as(concat!(
            batch_select!(),
            " where e.user_id = $1 and e.market = $2 and e.symbol = $3 and e.origin = 'mcp'
                and e.action = 'answer' and e.at >= $4
              group by e.batch_id order by min(e.at) desc limit 1"
        ))
        .bind(user)
        .bind(market_text(market))
        .bind(symbol)
        .bind(since)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(BatchSummary::from))
    }

    /// Os lotes de respostas do assistente desde `since` (todos com `None`),
    /// do mais novo (`min(e.at) desc, batch_id`), até `limit` (`None`:
    /// todos).
    pub async fn mcp_batches(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
        limit: Option<i64>,
    ) -> Result<Vec<BatchSummary>, StoreError> {
        let rows: Vec<BatchRow> = sqlx::query_as(concat!(
            batch_select!(),
            " where e.user_id = $1 and e.origin = 'mcp' and e.action = 'answer'
                and ($2::timestamptz is null or e.at >= $2)
              group by e.batch_id order by min(e.at) desc, e.batch_id limit $3"
        ))
        .bind(user)
        .bind(since)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(BatchSummary::from).collect())
    }

    /// Os lotes do assistente com alguma resposta ainda não desfeita, do mais
    /// novo, até `limit`.
    pub async fn open_mcp_batches(
        &self,
        user: Uuid,
        limit: i64,
    ) -> Result<Vec<BatchSummary>, StoreError> {
        let rows: Vec<BatchRow> = sqlx::query_as(concat!(
            batch_select!(),
            " where e.user_id = $1 and e.origin = 'mcp' and e.action = 'answer'
              group by e.batch_id having bool_or(e.undone_by is null)
              order by min(e.at) desc limit $2"
        ))
        .bind(user)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(BatchSummary::from).collect())
    }

    /// Um lote de respostas do assistente, pelo id; `None`: a pessoa não tem
    /// lote do assistente com ele.
    pub async fn mcp_batch(
        &self,
        user: Uuid,
        batch: Uuid,
    ) -> Result<Option<BatchSummary>, StoreError> {
        let row: Option<BatchRow> = sqlx::query_as(concat!(
            batch_select!(),
            " where e.user_id = $1 and e.origin = 'mcp' and e.action = 'answer'
                and e.batch_id = $2
              group by e.batch_id"
        ))
        .bind(user)
        .bind(batch)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(BatchSummary::from))
    }

    /// Quantas respostas o assistente gravou e em quantos ativos, desde
    /// `since` (tudo com `None`).
    pub async fn mcp_answer_counts(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
    ) -> Result<McpAnswerCounts, StoreError> {
        let (answers, assets, batches): (i64, i64, i64) = sqlx::query_as(
            "select count(*), count(distinct (market, symbol)), count(distinct batch_id)
               from answer_events
              where user_id = $1 and origin = 'mcp' and action = 'answer'
                and ($2::timestamptz is null or at >= $2)",
        )
        .bind(user)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
        Ok(McpAnswerCounts {
            answers: count(answers),
            assets: count(assets),
            batches: count(batches),
        })
    }

    /// Copia as respostas de estudo do símbolo para o ativo novo da carteira
    /// (as que são de perguntas do questionário dele), num lote "veio do
    /// estudo". A resposta copiada guarda quem a deu. Devolve quantas.
    pub async fn copy_study_to_asset(
        &self,
        user: Uuid,
        asset: &Asset,
        checklists: &[Checklist],
        meta: &EventMeta,
    ) -> Result<u32, StoreError> {
        let Some(symbol) = asset.symbol.clone() else {
            return Ok(0);
        };
        let market = asset.market();
        if checklists.is_empty() || !matches!(market, Market::B3 | Market::Us) {
            return Ok(0);
        }
        let allowed: Vec<&str> = checklists.iter().map(|c| c.as_str()).collect();
        let mut tx = self.pool.begin().await?;
        let owner: Option<(Uuid,)> = sqlx::query_as(
            "select portfolio_id from assets where id = $1 and user_id = $2 for update",
        )
        .bind(asset.id)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
        let (portfolio,) = owner.ok_or(StoreError::NotFound)?;
        let rows: Vec<StudyRow> = sqlx::query_as(
            "select s.question_id, s.answer, s.origin, s.client_key, s.client_name, s.note,
                    s.updated_at
               from study_answers s join checklist_questions q on q.id = s.question_id
              where s.user_id = $1 and s.market = $2 and s.symbol = $3 and q.checklist = any($4)",
        )
        .bind(user)
        .bind(market_text(market))
        .bind(&symbol)
        .bind(&allowed)
        .fetch_all(&mut *tx)
        .await?;
        let batch = Uuid::new_v4();
        let place = Place::Portfolio {
            asset: asset.id,
            portfolio,
            market: market_text(market),
            symbol: &symbol,
        };
        for row in &rows {
            let origin = Origin::parse(&row.origin).ok_or_else(|| decode(&row.origin))?;
            put(
                &mut tx,
                place,
                row.question_id,
                Some(row.answer),
                row.stamp(origin),
            )
            .await?;
            record(
                &mut tx,
                user,
                NewEvent {
                    batch_id: batch,
                    place,
                    change: Change {
                        question_id: row.question_id,
                        before: None,
                        after: Some(row.answer),
                    },
                    action: Action::FromStudy,
                    meta,
                    note: None,
                    reverts: None,
                },
            )
            .await?;
        }
        tx.commit().await?;
        Ok(u32::try_from(rows.len()).unwrap_or(u32::MAX))
    }

    /// Quantas respostas de estudo de um checklist a pessoa tem (o que o
    /// "Restaurar padrão" apagaria).
    pub async fn study_answers_in(
        &self,
        user: Uuid,
        checklist: Checklist,
    ) -> Result<u32, StoreError> {
        let (count,): (i64,) = sqlx::query_as(
            "select count(*) from study_answers s join checklist_questions q on q.id = s.question_id
              where s.user_id = $1 and q.checklist = $2",
        )
        .bind(user)
        .bind(checklist.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }
}

#[derive(FromRow)]
struct ClearRow {
    asset_id: Uuid,
    portfolio_id: Uuid,
    asset_class: String,
    symbol: Option<String>,
    listed_on_b3: bool,
    treasury: bool,
    question_id: Uuid,
    answer: bool,
}

#[derive(FromRow)]
struct StudyRow {
    question_id: Uuid,
    answer: bool,
    origin: String,
    client_key: Option<String>,
    client_name: Option<String>,
    note: Option<String>,
    updated_at: Option<OffsetDateTime>,
}

impl StudyRow {
    fn stamp(&self, origin: Origin) -> Stamp<'_> {
        Stamp {
            origin,
            client_key: self.client_key.as_deref(),
            client_name: self.client_name.as_deref(),
            note: self.note.as_deref(),
            at: self.updated_at,
        }
    }
}

/// O ativo da carteira vai ser apagado: as respostas dele voltam para as de
/// estudo do símbolo (B3 e EUA), num lote "veio da carteira", na transação
/// do apagar. Pergunta que já tinha resposta de estudo fica com a da carteira.
pub(super) async fn return_to_study(
    tx: &mut Transaction<'_, Postgres>,
    portfolio: Uuid,
    asset: Uuid,
    at: OffsetDateTime,
) -> Result<(), StoreError> {
    let found: Option<(Uuid, String, Option<String>, bool, bool)> = sqlx::query_as(
        "select user_id, asset_class, symbol, listed_on_b3, treasury from assets
          where portfolio_id = $1 and id = $2 for update",
    )
    .bind(portfolio)
    .bind(asset)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((user, class, Some(symbol), listed_on_b3, treasury)) = found else {
        return Ok(());
    };
    let Some(class) = AssetClass::parse(&class) else {
        return Ok(());
    };
    let market = class.market_of(listed_on_b3, treasury);
    if !study_symbol_ok(market, &symbol) {
        return Ok(());
    }
    let market_code = market_text(market);
    let rows: Vec<StudyRow> = sqlx::query_as(
        "select question_id, answer, origin, client_key, client_name, note, updated_at
           from asset_answers where asset_id = $1",
    )
    .bind(asset)
    .fetch_all(&mut **tx)
    .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = rows.iter().map(|r| r.question_id).collect();
    let current: HashMap<Uuid, bool> = sqlx::query_as::<_, (Uuid, bool)>(
        "select question_id, answer from study_answers
          where user_id = $1 and market = $2 and symbol = $3 and question_id = any($4)
          for update",
    )
    .bind(user)
    .bind(market_code)
    .bind(&symbol)
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();
    let meta = EventMeta::app(at);
    let batch = Uuid::new_v4();
    let place = Place::Study {
        user,
        market: market_code,
        symbol: &symbol,
    };
    for row in &rows {
        let before = current.get(&row.question_id).copied();
        if before == Some(row.answer) {
            continue;
        }
        let origin = Origin::parse(&row.origin).ok_or_else(|| decode(&row.origin))?;
        put(
            tx,
            place,
            row.question_id,
            Some(row.answer),
            row.stamp(origin),
        )
        .await?;
        record(
            tx,
            user,
            NewEvent {
                batch_id: batch,
                place,
                change: Change {
                    question_id: row.question_id,
                    before,
                    after: Some(row.answer),
                },
                action: Action::FromPortfolio,
                meta: &meta,
                note: None,
                reverts: None,
            },
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn study_symbols_follow_the_migration_rule() {
        assert!(study_symbol_ok(Market::B3, "FORT3"));
        assert!(study_symbol_ok(Market::B3, "TIJO11"));
        assert!(!study_symbol_ok(Market::B3, "FORT"));
        assert!(!study_symbol_ok(Market::B3, "fort3"));
        assert!(study_symbol_ok(Market::Us, "XMPL"));
        assert!(study_symbol_ok(Market::Us, "BRK.B"));
        assert!(!study_symbol_ok(Market::Us, "1ABC"));
        assert!(!study_symbol_ok(Market::Us, "ABCDEFGHIJK"));
        assert!(!study_symbol_ok(Market::Crypto, "BTC"));
    }
}
