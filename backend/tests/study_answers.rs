//! As respostas de estudo, o histórico e o "Desfazer" (docs/api.md, "Respostas
//! do questionário: estudo, histórico e Desfazer"), contra um Postgres de
//! verdade. Papéis e perguntas fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use axum::Router;
use common::*;
use serde_json::{json, Value};

/// Um papel do rastreador da B3 (`kind`: `stock` ou `fund`).
async fn screen(url: &str, symbol: &str, kind: &str) {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
         values ($1, $2, substr($1, 1, 4), 'BR' || $1, 'Empresa Ficticia ' || $1, 10, current_date, 30, now())",
    )
    .bind(symbol)
    .bind(kind)
    .execute(&pool)
    .await
    .unwrap();
}

/// Uma pergunta fictícia nova no checklist; devolve o id.
async fn question(router: &Router, checklist: &str, prompt: &str) -> String {
    let created = post(
        router,
        &format!("/api/v1/checklists/{checklist}/questions"),
        json!({ "prompt": prompt }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}

fn mine<'a>(answers: &'a Value, question: &str) -> &'a Value {
    &find(&answers["questions"], "question_id", question)["mine"]
}

#[tokio::test]
async fn study_answers_follow_have_history_and_undo() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "estudo@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let r = &app.router;
    screen(&db.url, "FORT3", "stock").await;
    let q1 = question(r, "stocks", "Pergunta fictícia 1?").await;
    let q2 = question(r, "stocks", "Pergunta fictícia 2?").await;
    let fii = question(r, "real_estate", "Pergunta fictícia de FII?").await;

    // Fora da carteira e sem seguir: responder segue.
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.body["questionnaire"], "stocks");
    assert_eq!(page.body["followed"], false);
    assert_eq!(page.body["auto_follow_on_answer"], true);
    assert_eq!(mine(&page.body, &q1), &Value::Null);
    assert_eq!(
        get(r, "/api/v1/market/assets/NADA3/answers").await.status,
        StatusCode::NOT_FOUND
    );

    // Pergunta de outro questionário: 422, e não segue nada.
    let wrong = put(
        r,
        &format!("/api/v1/market/assets/FORT3/answers/{fii}"),
        json!({ "answer": true }),
    )
    .await;
    assert_eq!(
        wrong.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        wrong.text
    );
    assert_eq!(
        get(r, "/api/v1/market/follows").await.body["follows"],
        json!([])
    );

    let first = put(
        r,
        &format!("/api/v1/market/assets/FORT3/answers/{q1}"),
        json!({ "answer": true }),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["followed_now"], true);
    let e1 = first.body["event_id"].as_str().unwrap().to_owned();
    let same = put(
        r,
        &format!("/api/v1/market/assets/FORT3/answers/{q1}"),
        json!({ "answer": true }),
    )
    .await;
    assert_eq!(same.body["event_id"], Value::Null);
    assert_eq!(same.body["followed_now"], false);

    let follows = get(r, "/api/v1/market/follows").await;
    let item = find(&follows.body["follows"], "symbol", "FORT3");
    assert_eq!(item["questionnaire"]["answered"], 1, "{}", follows.text);
    assert_eq!(item["questionnaire"]["last_answer"]["origin"], "app");

    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    // A nota nos seguidos é a da página do ativo: o mesmo número e o mesmo
    // intervalo (um sim: +1; cada uma sem resposta abre um para cada lado).
    let progress = &item["questionnaire"];
    assert_eq!(progress["score_so_far"], page.body["score_so_far"]);
    assert_eq!(progress["full_score_range"], page.body["full_score_range"]);
    assert_eq!(progress["unanswered"], page.body["counts"]["unanswered"]);
    assert_eq!(progress["score_so_far"], 1, "{}", follows.text);
    let unanswered = progress["unanswered"].as_i64().unwrap();
    assert!(unanswered >= 1, "{}", follows.text);
    assert_eq!(
        progress["full_score_range"],
        json!({ "min": 1 - unanswered, "max": 1 + unanswered })
    );
    assert_eq!(page.body["followed"], true);
    assert_eq!(mine(&page.body, &q1)["answer"], true);
    assert_eq!(mine(&page.body, &q1)["origin"], "app");
    assert_eq!(
        find(&page.body["questions"], "question_id", &q1)["last_event_id"],
        e1.as_str()
    );
    assert_eq!(page.body["counts"]["mine"], 1);
    assert_eq!(page.body["events_total"], 1);
    assert_eq!(page.body["events"][0]["scope"], "study");
    assert_eq!(page.body["events"][0]["prompt"], "Pergunta fictícia 1?");

    // Desfazer a mudança, e desfazer o desfazer (o "Refazer").
    let undone = post(r, "/api/v1/market/answers/undo", json!({ "event_id": e1 })).await;
    assert_eq!(undone.status, StatusCode::OK, "{}", undone.text);
    assert_eq!(undone.body["undone"], 1);
    let undo_batch = undone.body["batch_id"].as_str().unwrap().to_owned();
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(mine(&page.body, &q1), &Value::Null);
    assert_eq!(page.body["events"][1]["undone"], true);
    let redo = post(
        r,
        "/api/v1/market/answers/undo",
        json!({ "batch_id": undo_batch }),
    )
    .await;
    assert_eq!(redo.body["undone"], 1, "{}", redo.text);
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(mine(&page.body, &q1)["answer"], true);
    assert_eq!(page.body["events_total"], 3);
    let original = page.body["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == e1.as_str())
        .unwrap();
    assert_eq!(original["undone"], false, "o Refazer reativa a mudança");

    // A resposta mudou depois: desfazer aquela mudança é 409.
    put(
        r,
        &format!("/api/v1/market/assets/FORT3/answers/{q1}"),
        json!({ "answer": false }),
    )
    .await;
    let changed = post(r, "/api/v1/market/answers/undo", json!({ "event_id": e1 })).await;
    assert_eq!(changed.status, StatusCode::CONFLICT, "{}", changed.text);
    assert_eq!(changed.body["code"], "answer_changed");

    // Limpar todas num lote, que se desfaz de uma vez.
    put(
        r,
        &format!("/api/v1/market/assets/FORT3/answers/{q2}"),
        json!({ "answer": true }),
    )
    .await;
    let cleared = post(r, "/api/v1/market/assets/FORT3/answers/clear", json!({})).await;
    assert_eq!(cleared.body["cleared"], 2, "{}", cleared.text);
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(page.body["counts"]["mine"], 0);
    let back = post(
        r,
        "/api/v1/market/answers/undo",
        json!({ "batch_id": cleared.body["batch_id"] }),
    )
    .await;
    assert_eq!(back.body["undone"], 2, "{}", back.text);
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(mine(&page.body, &q1)["answer"], false);
    assert_eq!(mine(&page.body, &q2)["answer"], true);

    // Um dos dois, de outra pessoa ou inexistente.
    let both = post(
        r,
        "/api/v1/market/answers/undo",
        json!({ "event_id": e1, "batch_id": e1 }),
    )
    .await;
    assert_eq!(both.status, StatusCode::UNPROCESSABLE_ENTITY);
    let missing = post(
        r,
        "/api/v1/market/answers/undo",
        json!({ "batch_id": uuid::Uuid::new_v4() }),
    )
    .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    let other = app_for(&db, "outra@prumo.test", &dir);
    let theirs = post(
        &other,
        "/api/v1/market/answers/undo",
        json!({ "event_id": e1 }),
    )
    .await;
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);

    // Rota da pessoa: com prefixo de carteira, 404.
    let prefixed = get(r, "/api/v1/portfolios/all/market/assets/FORT3/answers").await;
    assert_eq!(prefixed.status, StatusCode::NOT_FOUND);

    // O "Restaurar padrão" avisa quantas respostas de estudo levaria.
    let preview = get(r, "/api/v1/checklists/stocks/reset-preview").await;
    assert_eq!(
        preview.body["study_answers_affected"], 2,
        "{}",
        preview.text
    );
}

fn app_for(db: &Database, email: &str, dir: &tempfile_dir::Dir) -> Router {
    app(&db.store, email, FakeQuotes::with_market(), &dir.path()).router
}

#[tokio::test]
async fn answers_go_to_the_portfolio_and_come_back() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "carteira@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let r = &app.router;
    screen(&db.url, "FORT3", "stock").await;
    let q1 = question(r, "stocks", "Pergunta fictícia 1?").await;
    let q2 = question(r, "stocks", "Pergunta fictícia 2?").await;
    put(
        r,
        &format!("/api/v1/market/assets/FORT3/answers/{q1}"),
        json!({ "answer": true }),
    )
    .await;

    // Sem pedir, nada vem junto; pedindo, a resposta de estudo vai para o ativo.
    let created = post(
        r,
        "/api/v1/assets",
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": "10", "bring_study_answers": true }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    assert_eq!(created.body["answers_copied"], 1);
    let id = created.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created.body["answers"][&q1], true, "{}", created.text);

    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(page.body["in_portfolio"], true);
    assert_eq!(page.body["asset_id"], id.as_str());
    assert_eq!(page.body["auto_follow_on_answer"], false);
    assert_eq!(mine(&page.body, &q1)["answer"], true);
    let follows = get(r, "/api/v1/market/follows").await;
    assert_eq!(
        find(&follows.body["follows"], "symbol", "FORT3")["questionnaire"],
        Value::Null
    );

    // Na carteira, a rota de estudo recusa; a resposta vai pelo PATCH, com histórico.
    let refused = put(
        r,
        &format!("/api/v1/market/assets/FORT3/answers/{q2}"),
        json!({ "answer": true }),
    )
    .await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.body["code"], "asset_in_portfolio");
    let patched = patch(
        r,
        &format!("/api/v1/assets/{id}"),
        json!({ "answers": { q2.clone(): false } }),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    let latest = &page.body["events"][0];
    assert_eq!(latest["scope"], "portfolio");
    assert_eq!(latest["asset_id"], id.as_str());
    assert_eq!(latest["after"], false);
    assert!(page.body["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["action"] == "from_study"));

    // Desfazer pela página muda a resposta da carteira (e a nota).
    let undo = post(
        r,
        "/api/v1/market/answers/undo",
        json!({ "event_id": latest["id"] }),
    )
    .await;
    assert_eq!(undo.body["undone"], 1, "{}", undo.text);
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(mine(&page.body, &q2), &Value::Null);
    patch(
        r,
        &format!("/api/v1/assets/{id}"),
        json!({ "answers": { q2.clone(): false } }),
    )
    .await;

    // Saiu da carteira: as respostas voltam para o estudo.
    let deleted = delete(r, &format!("/api/v1/assets/{id}")).await;
    assert!(deleted.status.is_success(), "{}", deleted.text);
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(page.body["in_portfolio"], false);
    assert_eq!(mine(&page.body, &q1)["answer"], true);
    assert_eq!(mine(&page.body, &q2)["answer"], false);
    assert_eq!(page.body["events"][0]["action"], "from_portfolio");
    // Deixar de seguir não apaga.
    delete(r, "/api/v1/market/follows/FORT3").await;
    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(page.body["followed"], false);
    assert_eq!(mine(&page.body, &q1)["answer"], true);
}

#[tokio::test]
async fn a_us_paper_goes_to_the_study_list_when_answered() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "eua@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let r = &app.router;
    let q1 = question(r, "stocks", "Pergunta fictícia 1?").await;

    let page = get(r, "/api/v1/market/us/XMPL/answers").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.body["asset_class"], "intl_stocks");
    assert_eq!(page.body["auto_follow_on_answer"], true);
    let bad_class = get(r, "/api/v1/market/us/XMPL/answers?class=br_stocks").await;
    assert_eq!(bad_class.status, StatusCode::UNPROCESSABLE_ENTITY);

    let answered = put(
        r,
        &format!("/api/v1/market/us/XMPL/answers/{q1}"),
        json!({ "answer": false }),
    )
    .await;
    assert_eq!(answered.status, StatusCode::OK, "{}", answered.text);
    assert_eq!(answered.body["followed_now"], true);
    let list = get(r, "/api/v1/study-list").await;
    let item = find(&list.body["items"], "symbol", "XMPL");
    assert_eq!(item["questionnaire"]["answered"], 1, "{}", list.text);
    let page = get(r, "/api/v1/market/us/XMPL/answers").await;
    // Na lista de estudo, a mesma nota da página: um não, −1.
    assert_eq!(
        item["questionnaire"]["score_so_far"],
        page.body["score_so_far"]
    );
    assert_eq!(
        item["questionnaire"]["full_score_range"],
        page.body["full_score_range"]
    );
    assert_eq!(item["questionnaire"]["score_so_far"], -1, "{}", list.text);
    assert_eq!(page.body["followed"], true);
    assert_eq!(mine(&page.body, &q1)["answer"], false);
    assert_eq!(page.body["market"], "us");
}

/// Os ids de uma lista de eventos, na ordem da resposta.
fn event_ids(events: &Value) -> Vec<String> {
    events
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Uma mudança gravada direto no banco, há `minutes` minutos; devolve o id.
async fn event_at(
    pool: &sqlx::PgPool,
    email: &str,
    market: &str,
    symbol: &str,
    minutes: i32,
) -> String {
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "insert into answer_events (id, batch_id, user_id, market, symbol, origin, action, at)
         select $1, $1, id, $3, $4, 'app', 'answer', now() - make_interval(mins => $5)
           from users where email = $2",
    )
    .bind(id)
    .bind(email)
    .bind(market)
    .bind(symbol)
    .bind(minutes)
    .execute(pool)
    .await
    .unwrap();
    id.to_string()
}

/// `GET …/answers/events?direction=` (docs/api.md, "Histórico de respostas"):
/// o sentido vale sobre o histórico inteiro antes do teto de 200; o `events`
/// das respostas continua do mais novo; o que a rota não conhece é 422.
#[tokio::test]
async fn the_history_reads_in_both_directions_before_the_cap() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let email = "historico@prumo.test";
    let r = &app_for(&db, email, &dir);
    db.store.ensure_user(email).await.unwrap();
    screen(&db.url, "FORT3", "stock").await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    // 202 mudanças: a mais velha e a mais nova ficam nas pontas.
    let mut ids = Vec::new();
    for minutes in (1..=202).rev() {
        ids.push(event_at(&pool, email, "b3", "FORT3", minutes).await);
    }
    let oldest = ids[0].clone();
    let newest = ids[201].clone();

    let page = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    let history = get(r, "/api/v1/market/assets/FORT3/answers/events").await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text);
    assert_eq!(history.body["events_total"], 202);
    // Sem nada, o mesmo do questionário: as 200 mais novas.
    assert_eq!(history.body["events"], page.body["events"]);
    let desc = event_ids(&history.body["events"]);
    assert_eq!(desc.len(), 200);
    assert_eq!(desc[0], newest);
    assert!(!desc.contains(&oldest));
    let named = get(
        r,
        "/api/v1/market/assets/FORT3/answers/events?sort=at&direction=desc",
    )
    .await;
    assert_eq!(named.text, history.text);

    // Da mais velha: a ordem vale antes do teto, e a mais velha entra.
    for uri in [
        "/api/v1/market/assets/FORT3/answers/events?direction=asc",
        "/api/v1/market/assets/FORT3/answers/events?sort=at&direction=asc",
    ] {
        let asc = get(r, uri).await;
        assert_eq!(asc.status, StatusCode::OK, "{uri}: {}", asc.text);
        assert_eq!(asc.body["events_total"], 202);
        assert_eq!(event_ids(&asc.body["events"]), ids[..200], "{uri}");
    }
    // O questionário não muda com o histórico.
    let again = get(r, "/api/v1/market/assets/FORT3/answers").await;
    assert_eq!(again.body["events"], page.body["events"]);

    for (uri, status) in [
        (
            "/api/v1/market/assets/FORT3/answers/events?direction=up",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/market/assets/FORT3/answers/events?sort=prompt",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/market/assets/FORT3/answers/events?limit=5",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/market/assets/NADA3/answers/events",
            StatusCode::NOT_FOUND,
        ),
        // Rota da pessoa: com prefixo de carteira, 404.
        (
            "/api/v1/portfolios/all/market/assets/FORT3/answers/events",
            StatusCode::NOT_FOUND,
        ),
    ] {
        assert_eq!(get(r, uri).await.status, status, "{uri}");
    }
    let detail = get(r, "/api/v1/market/assets/FORT3/answers/events?direction=up").await;
    assert_eq!(
        detail.body["detail"],
        "Valor desconhecido em direction: up."
    );

    // A rota dos EUA, com a classe que já valia nas respostas.
    let us_old = event_at(&pool, email, "us", "XMPL", 30).await;
    let us_new = event_at(&pool, email, "us", "XMPL", 10).await;
    let us = get(
        r,
        "/api/v1/market/us/XMPL/answers/events?class=intl_stocks&direction=asc",
    )
    .await;
    assert_eq!(us.status, StatusCode::OK, "{}", us.text);
    assert_eq!(
        event_ids(&us.body["events"]),
        [us_old.clone(), us_new.clone()]
    );
    let us_desc = get(r, "/api/v1/market/us/XMPL/answers/events").await;
    assert_eq!(event_ids(&us_desc.body["events"]), [us_new, us_old]);
    let bad_class = get(r, "/api/v1/market/us/XMPL/answers/events?class=br_stocks").await;
    assert_eq!(bad_class.status, StatusCode::UNPROCESSABLE_ENTITY);
}
