//! Os filtros guardados do Rastreador e as perguntas do questionário no motor
//! de linhas (docs/mcp.md, "Filtros e perguntas"; frente D do PR 2).
//!
//! O filtro guardado é o exemplo inteiro do motor: as colunas da pessoa, o
//! nome único que pode já ser de outro e o limite de 50 ao recriar o
//! apagado. A pergunta compara o texto e a regra; a criada que já tem
//! resposta não se desfaz (`records`); a apagada volta com as respostas dela
//! e com os eventos do histórico que a cascata deixou sem pergunta
//! (decisão 11(b), [`QuestionLinks`]).

use async_trait::async_trait;
use serde_json::Value;
use sqlx::types::Json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::super::unless_refused;
use super::{Limit, Links, Lock, Spec};
use crate::store::market::MAX_SAVED_SCREENS;
use crate::store::StoreError;

/// Um filtro guardado do Rastreador. Alvo `screen:<id>`.
pub(super) static SAVED_SCREEN: Spec = Spec {
    table: "market_saved_screens",
    target: "screen",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &["name", "criteria"],
    // A pessoa: o nome é único por pessoa e o limite é dela.
    lock: Lock::Person,
    records: None,
    // O nome de antes já é de outro filtro da pessoa.
    conflicts: Some(concat!(
        "exists (select 1 from ",
        before_rows!("market_saved_screens"),
        " b join market_saved_screens o
               on o.user_id = $1 and o.name = b.name and o.id <> b.id)"
    )),
    limit: Some(Limit {
        count: "select count(*) from market_saved_screens s where s.user_id = $1",
        max: MAX_SAVED_SCREENS,
    }),
    links: None,
};

/// Uma pergunta do questionário. Alvo `question:<id>`. A posição, a data e
/// `auto_rule_reviewed` voltam junto, mas ficam fora do resumo.
pub(super) static QUESTION: Spec = Spec {
    table: "checklist_questions",
    target: "question",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &["prompt", "auto_rule"],
    lock: Lock::Person,
    // A pergunta criada já foi respondida, na carteira ou no estudo: apagar
    // levaria a resposta junto.
    records: Some(
        "exists (select 1 from asset_answers a where a.question_id = k.id)
         or exists (select 1 from study_answers s where s.user_id = $1 and s.question_id = k.id)",
    ),
    // A apagada volta com as respostas da carteira: o ativo de uma delas saiu.
    conflicts: Some(
        "exists (select 1
                   from jsonb_populate_recordset(null::asset_answers,
                                                 c.undo_state #> '{rows,links,asset_answers}') r
                  where not exists (select 1 from assets a
                                     where a.id = r.asset_id and a.user_id = $1))",
    ),
    limit: None,
    links: Some(&QuestionLinks),
};

/// O que apagar uma pergunta leva junto, em cascata: as respostas da
/// carteira (`asset_answers`) e do estudo (`study_answers`) e, no histórico
/// das respostas (`answer_events`), a pergunta dos eventos, que fica nula.
/// Guardado como `{question, asset_answers, study_answers, events}`: as
/// linhas inteiras das respostas e os ids dos eventos.
struct QuestionLinks;

/// As respostas da carteira guardadas, de volta: só nos ativos e na pergunta
/// da pessoa. Verdadeiro se todas voltaram (nenhum ativo saiu).
const PUT_ASSET_ANSWERS: &str = "
    with wanted as (
        select * from jsonb_populate_recordset(null::asset_answers, $2::jsonb -> 'asset_answers')
    ), put as (
        insert into asset_answers (asset_id, question_id, answer, origin, client_key,
                                   client_name, note, updated_at)
        select w.asset_id, w.question_id, w.answer, w.origin, w.client_key, w.client_name,
               w.note, w.updated_at
          from wanted w
          join assets a on a.id = w.asset_id and a.user_id = $1
          join checklist_questions q on q.id = w.question_id and q.user_id = $1
        returning 1
    )
    select (select count(*) from put) = (select count(*) from wanted)";

/// As respostas de estudo guardadas, de volta, sempre da pessoa. Verdadeiro
/// se todas voltaram.
const PUT_STUDY_ANSWERS: &str = "
    with wanted as (
        select * from jsonb_populate_recordset(null::study_answers, $2::jsonb -> 'study_answers')
    ), put as (
        insert into study_answers (user_id, market, symbol, question_id, answer, origin,
                                   client_key, client_name, note, updated_at)
        select $1, w.market, w.symbol, w.question_id, w.answer, w.origin, w.client_key,
               w.client_name, w.note, w.updated_at
          from wanted w
          join checklist_questions q on q.id = w.question_id and q.user_id = $1
        returning 1
    )
    select (select count(*) from put) = (select count(*) from wanted)";

/// Os eventos do histórico que a cascata deixou sem pergunta voltam a
/// apontar para ela (só os que continuam sem nenhuma).
const PUT_EVENTS: &str = "
    update answer_events e set question_id = ($2::jsonb ->> 'question')::uuid
     where e.user_id = $1 and e.question_id is null
       and e.id in (select (jsonb_array_elements_text($2::jsonb -> 'events'))::uuid)";

#[async_trait]
impl Links for QuestionLinks {
    async fn capture(
        &self,
        conn: &mut PgConnection,
        user: Uuid,
        key: &Value,
    ) -> Result<String, StoreError> {
        let (links,): (String,) = sqlx::query_as(
            "with q as (select id from checklist_questions
                         where user_id = $1 and id = ($2::jsonb ->> 'id')::uuid)
             select jsonb_build_object(
                 'question', (select id from q),
                 'asset_answers', coalesce((select jsonb_agg(to_jsonb(a) order by a.asset_id)
                                              from asset_answers a
                                             where a.question_id = (select id from q)),
                                           '[]'::jsonb),
                 'study_answers', coalesce((select jsonb_agg(to_jsonb(s)
                                                             order by s.market, s.symbol)
                                              from study_answers s
                                             where s.user_id = $1
                                               and s.question_id = (select id from q)),
                                           '[]'::jsonb),
                 'events', coalesce((select jsonb_agg(e.id order by e.at, e.id)
                                       from answer_events e
                                      where e.user_id = $1
                                        and e.question_id = (select id from q)),
                                    '[]'::jsonb))::text",
        )
        .bind(user)
        .bind(Json(key))
        .fetch_one(conn)
        .await?;
        Ok(links)
    }

    async fn restore(
        &self,
        conn: &mut PgConnection,
        user: Uuid,
        links: &str,
    ) -> Result<bool, StoreError> {
        for sql in [PUT_ASSET_ANSWERS, PUT_STUDY_ANSWERS] {
            let all = sqlx::query_as::<_, (bool,)>(sql)
                .bind(user)
                .bind(links)
                .fetch_one(&mut *conn)
                .await;
            if !matches!(unless_refused(all)?, Some((true,))) {
                return Ok(false);
            }
        }
        let events = sqlx::query(PUT_EVENTS)
            .bind(user)
            .bind(links)
            .execute(&mut *conn)
            .await;
        Ok(unless_refused(events)?.is_some())
    }
}
