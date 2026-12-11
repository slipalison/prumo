//! A atividade dos assistentes (`GET /assistants/activity`) com `sort` e
//! `direction` (docs/api.md, "Ordenar no servidor"), contra um Postgres de
//! verdade: a lista de cada visão é ordenada inteira, no período, antes do
//! teto; sem `sort` é a de sempre; a chave de outra visão é recusada.
//! Assistentes, papéis e horários fictícios, gravados direto no banco.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use axum::Router;
use common::*;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

const EMAIL: &str = "atividade-ordem@prumo.test";

/// Um lote de respostas do assistente: `count` eventos, o primeiro há
/// `minutes` minutos.
async fn batch(
    pool: &PgPool,
    user: Uuid,
    minutes: i32,
    count: i32,
    client: Option<&str>,
    symbol: &str,
) -> String {
    let batch = Uuid::new_v4();
    for i in 0..count {
        sqlx::query(
            "insert into answer_events (id, batch_id, user_id, market, symbol, origin, action,
                                        client_key, client_name, at)
             values ($1, $2, $3, 'b3', $4, 'mcp', 'answer', 'cliente', $5,
                     now() - make_interval(mins => $6) + make_interval(secs => $7))",
        )
        .bind(Uuid::new_v4())
        .bind(batch)
        .bind(user)
        .bind(symbol)
        .bind(client)
        .bind(minutes)
        .bind(f64::from(i))
        .execute(pool)
        .await
        .unwrap();
    }
    batch.to_string()
}

async fn access(
    pool: &PgPool,
    user: Uuid,
    minutes: i32,
    outcome: &str,
    client: Option<&str>,
    symbol: Option<&str>,
) {
    sqlx::query(
        "insert into assistant_access_log (id, user_id, client_key, client_name, at, tool, kind,
                                           symbol, outcome)
         values ($1, $2, 'cliente', $3, now() - make_interval(mins => $4), 'get_asset', 'read',
                 $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(client)
    .bind(minutes)
    .bind(symbol)
    .bind(outcome)
    .execute(pool)
    .await
    .unwrap();
}

async fn change(
    pool: &PgPool,
    user: Uuid,
    minutes: i32,
    action: &str,
    client: Option<&str>,
    symbol: &str,
) -> String {
    let id = Uuid::new_v4();
    sqlx::query(
        "insert into assistant_changes (id, user_id, client_key, client_name, action, market,
                                        symbol, at)
         values ($1, $2, 'cliente', $3, $4, 'b3', $5, now() - make_interval(mins => $6))",
    )
    .bind(id)
    .bind(user)
    .bind(client)
    .bind(action)
    .bind(symbol)
    .bind(minutes)
    .execute(pool)
    .await
    .unwrap();
    id.to_string()
}

async fn activity(router: &Router, query: &str) -> Reply {
    let reply = get(
        router,
        &format!("/api/v1/assistants/activity?period=all&{query}"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.text);
    reply
}

fn field(list: &Value, name: &str) -> Vec<Value> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|item| item[name].clone())
        .collect()
}

#[tokio::test]
async fn each_view_sorts_its_whole_list_before_the_cut() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(&db.store, EMAIL, FakeQuotes::with_market(), &dir.path());
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();

    the_answer_batches(&app.router, &pool, user).await;
    the_accesses(&app.router, &pool, user).await;
    the_changes(&app.router, &pool, user).await;
}

/// 101 lotes recentes (contagens repetidas, alguns sem nome de assistente) e
/// um lote antigo, o maior de todos: fora dos 100 mais recentes, primeiro
/// pela contagem.
async fn the_answer_batches(router: &Router, pool: &PgPool, user: Uuid) {
    for i in 1..=101 {
        let client = (i % 4 != 0).then_some(if i % 2 == 0 { "Beta" } else { "alfa" });
        batch(
            pool,
            user,
            i,
            1 + i % 3,
            client,
            if i % 2 == 0 { "FICT3" } else { "FUND11" },
        )
        .await;
    }
    let old = batch(pool, user, 60 * 24 * 20, 9, Some("Gama"), "AAAA11").await;
    let plain = activity(router, "view=answers").await;
    let batches = &plain.body["batches"];
    assert_eq!(batches.as_array().unwrap().len(), 100);
    // `counts.<período>.batches`: quantos lotes a lista tem no período, sem
    // o teto de 100 (o antigo só entra em 30 dias e em tudo), em qualquer
    // visão.
    for view in ["answers", "access", "changes"] {
        let counts = &activity(router, &format!("view={view}")).await.body["counts"];
        assert_eq!(counts["7d"]["batches"], 101, "{view}");
        assert_eq!(counts["30d"]["batches"], 102, "{view}");
        assert_eq!(counts["all"]["batches"], 102, "{view}");
    }
    assert!(!field(batches, "batch_id").contains(&Value::from(old.clone())));
    assert_eq!(
        plain.text,
        activity(router, "view=answers&sort=at&direction=desc")
            .await
            .text
    );

    // Pela contagem, do maior: o antigo vem primeiro; o empate fica na
    // ordem de sem `sort` (do lote mais novo).
    let by_count = activity(router, "view=answers&sort=count").await.body;
    assert_eq!(by_count["batches"][0]["batch_id"], old.as_str());
    let counts: Vec<u64> = field(&by_count["batches"], "count")
        .iter()
        .map(|c| c.as_u64().unwrap())
        .collect();
    assert!(counts.windows(2).all(|w| w[0] >= w[1]), "{counts:?}");
    let threes: Vec<Value> = by_count["batches"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["count"] == 3)
        .map(|b| b["batch_id"].clone())
        .collect();
    let threes_plain: Vec<Value> = batches
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["count"] == 3)
        .map(|b| b["batch_id"].clone())
        .collect();
    // Os de 3 dos 100 mais recentes, na ordem de sempre, e depois o 101º
    // (o mais velho dos recentes, que sem `sort` ficava fora do corte).
    assert_eq!(threes[..threes_plain.len()], threes_plain[..]);
    assert_eq!(threes.len(), threes_plain.len() + 1);
    // Os eventos de cada lote vêm com ele.
    assert_eq!(
        by_count["batches"][0]["events"].as_array().unwrap().len(),
        9
    );
    let fewest = activity(router, "view=answers&sort=count&direction=asc")
        .await
        .body;
    assert!(!field(&fewest["batches"], "batch_id").contains(&Value::from(old.clone())));
    // Assistente sem nome no fim nos dois sentidos; "alfa" antes de "Beta".
    for direction in ["asc", "desc"] {
        let body = activity(
            router,
            &format!("view=answers&sort=client&direction={direction}"),
        )
        .await
        .body;
        let names = field(&body["batches"], "client_name");
        let first_null = names.iter().position(Value::is_null).unwrap();
        assert!(
            names[first_null..].iter().all(Value::is_null),
            "{direction}"
        );
        assert!(first_null > 0, "{direction}");
    }
    let by_client = activity(router, "view=answers&sort=client").await.body;
    assert_eq!(by_client["batches"][0]["client_name"], "alfa");
    let oldest = activity(router, "view=answers&sort=at&direction=asc")
        .await
        .body;
    assert_eq!(oldest["batches"][0]["batch_id"], old.as_str());
    let by_symbol = activity(router, "view=answers&sort=symbol").await.body;
    assert_eq!(by_symbol["batches"][0]["symbol"], "AAAA11");
}

/// 201 chamadas recentes `ok` (algumas sem ativo) e uma falha antiga: fora
/// das 200 mais recentes, primeiro pelo resultado.
async fn the_accesses(router: &Router, pool: &PgPool, user: Uuid) {
    for i in 1..=201 {
        let symbol = (i % 5 != 0).then_some(if i % 2 == 0 { "FICT3" } else { "FUND11" });
        access(pool, user, i, "ok", Some("Assistente"), symbol).await;
    }
    access(pool, user, 60 * 24 * 20, "failed", None, Some("AAAA11")).await;
    let plain = activity(router, "view=access").await;
    let outcomes = field(&plain.body["accesses"], "outcome");
    assert_eq!(outcomes.len(), 200);
    assert!(!outcomes.contains(&Value::from("failed")));
    assert_eq!(
        plain.text,
        activity(router, "view=access&sort=at&direction=desc")
            .await
            .text
    );
    // Falha e recusas primeiro, `ok` por último.
    let failed_first = activity(router, "view=access&sort=outcome").await.body;
    assert_eq!(failed_first["accesses"][0]["outcome"], "failed");
    let ok_first = activity(router, "view=access&sort=outcome&direction=desc")
        .await
        .body;
    assert!(!field(&ok_first["accesses"], "outcome").contains(&Value::from("failed")));
    // Sem ativo no fim nos dois sentidos.
    for direction in ["asc", "desc"] {
        let body = activity(
            router,
            &format!("view=access&sort=symbol&direction={direction}"),
        )
        .await
        .body;
        let symbols = field(&body["accesses"], "symbol");
        let first_null = symbols.iter().position(Value::is_null).unwrap();
        assert!(
            symbols[first_null..].iter().all(Value::is_null),
            "{direction}"
        );
    }
    let by_client = activity(router, "view=access&sort=client").await.body;
    assert_eq!(by_client["accesses"].as_array().unwrap().len(), 200);
    assert!(!field(&by_client["accesses"], "client_name").contains(&Value::Null));
}

/// 101 mudanças recentes (seguir, deixar de seguir, teto) e uma entrada na
/// carteira antiga: fora das 100 mais recentes, primeiro pelo tipo.
async fn the_changes(router: &Router, pool: &PgPool, user: Uuid) {
    let actions = ["follow", "unfollow", "set_ceiling"];
    for i in 1..=101 {
        let client = (i % 3 != 0).then_some("Assistente");
        change(pool, user, i, actions[(i % 3) as usize], client, "FICT3").await;
    }
    let old = change(
        pool,
        user,
        60 * 24 * 20,
        "add_asset",
        Some("Assistente"),
        "AAAA11",
    )
    .await;
    let plain = activity(router, "view=changes").await;
    let ids = field(&plain.body["changes"], "id");
    assert_eq!(ids.len(), 100);
    assert!(!ids.contains(&Value::from(old.clone())));
    assert_eq!(
        plain.text,
        activity(router, "view=changes&sort=at&direction=desc")
            .await
            .text
    );
    // "Entrou na carteira" antes de seguir, deixar de seguir e teto.
    let by_action = activity(router, "view=changes&sort=action").await.body;
    let order = field(&by_action["changes"], "action");
    assert_eq!(by_action["changes"][0]["id"], old.as_str());
    let first_unfollow = order.iter().position(|a| a == "unfollow").unwrap();
    assert!(order[1..first_unfollow].iter().all(|a| a == "follow"));
    let reversed = activity(router, "view=changes&sort=action&direction=desc")
        .await
        .body;
    assert_eq!(reversed["changes"][0]["action"], "set_ceiling");
    assert!(!field(&reversed["changes"], "id").contains(&Value::from(old.clone())));
    for direction in ["asc", "desc"] {
        let body = activity(
            router,
            &format!("view=changes&sort=client&direction={direction}"),
        )
        .await
        .body;
        let names = field(&body["changes"], "client_name");
        let first_null = names.iter().position(Value::is_null).unwrap();
        assert!(
            names[first_null..].iter().all(Value::is_null),
            "{direction}"
        );
    }

    // A chave de outra visão, a desconhecida e `direction` sozinho: 422.
    for (query, detail) in [
        (
            "view=changes&sort=outcome",
            "Valor desconhecido em sort: outcome.",
        ),
        (
            "view=access&sort=count",
            "Valor desconhecido em sort: count.",
        ),
        (
            "view=answers&sort=action",
            "Valor desconhecido em sort: action.",
        ),
        (
            "view=access&sort=at&direction=up",
            "Valor desconhecido em direction: up.",
        ),
        ("view=access&direction=asc", "direction vai junto com sort."),
    ] {
        let reply = get(router, &format!("/api/v1/assistants/activity?{query}")).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(reply.body["detail"], detail, "{query}");
    }
}
