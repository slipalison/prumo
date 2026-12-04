//! Leitura tolerante: o banco que uma versão mais nova já escreveu (um
//! questionário que este binário não conhece, uma escolha de questionário no
//! ativo) não derruba o arranque nem as telas. A pergunta desconhecida some só
//! da leitura: fica no banco, intocada, e as respostas a ela continuam lá.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::*;
use prumo::config::Config;
use serde_json::json;
use uuid::Uuid;

/// O que a versão seguinte faz no banco: aceita um questionário novo e grava a
/// escolha de questionário no ativo.
async fn as_a_newer_version(pool: &sqlx::PgPool) {
    for statement in [
        "alter table checklist_questions drop constraint checklist_questions_checklist_check",
        "alter table checklist_questions add constraint checklist_questions_checklist_check
             check (checklist in ('stocks', 'real_estate', 'etf_core', 'etf_broad', 'etf_sector',
                                  'etf_fixed_income', 'etf_crypto', 'etf_foreign', 'etf_feeder',
                                  'fund_active'))",
        "alter table assets add column if not exists checklist_choice text",
    ] {
        sqlx::query(statement).execute(pool).await.unwrap();
    }
}

async fn unknown_question(pool: &sqlx::PgPool, email: &str, reviewed: bool) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "insert into checklist_questions (id, user_id, checklist, position, prompt, auto_rule,
                                          auto_rule_reviewed)
         select $1, id, 'fund_active', 1, 'A taxa total e de no maximo 0,50% ao ano?',
                'etf_fee_max', $3
           from users where email = $2",
    )
    .bind(id)
    .bind(email)
    .bind(reviewed)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn still_there(pool: &sqlx::PgPool, id: Uuid) -> (String, bool) {
    sqlx::query_as("select prompt, auto_rule_reviewed from checklist_questions where id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn an_unknown_checklist_is_ignored_and_left_untouched() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    as_a_newer_version(&pool).await;
    let dir = tempfile_dir::Dir::new();
    let email = "tolerante@prumo.test";
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());

    let stock = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 10 }),
    )
    .await;
    assert_eq!(stock.status, StatusCode::CREATED, "{}", stock.text);
    let etf = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "crypto", "symbol": "QBTC11", "quantity": 4, "listed_on_b3": true }),
    )
    .await;
    assert_eq!(etf.status, StatusCode::CREATED, "{}", etf.text);
    let etf_id: Uuid = etf.body["id"].as_str().unwrap().parse().unwrap();

    let question = unknown_question(&pool, email, false).await;
    sqlx::query("insert into asset_answers (asset_id, question_id, answer) values ($1, $2, true)")
        .bind(etf_id)
        .bind(question)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("update assets set checklist_choice = 'fund_active' where id = $1")
        .bind(etf_id)
        .execute(&pool)
        .await
        .unwrap();

    // A carteira (Carteira, aba Nota, Ajustes > Critérios) responde sem o
    // questionário desconhecido; a nota do ETF não conta a resposta a ele.
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    assert_eq!(portfolio.status, StatusCode::OK, "{}", portfolio.text);
    let checklists = portfolio.body["checklists"].as_object().unwrap();
    assert!(!checklists.contains_key("fund_active"));
    assert!(checklists.contains_key("stocks") && checklists.contains_key("etf_core"));
    assert_eq!(checklists["stocks"].as_array().unwrap().len(), 10);
    assert!(!portfolio.body["checklists"]
        .to_string()
        .contains(&question.to_string()));
    let etf_view = portfolio.body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["symbol"] == "QBTC11")
        .unwrap();
    assert_eq!(etf_view["score_source"], "none", "{etf_view}");

    // Aportar e as outras leituras que juntam perguntas e respostas.
    for (uri, body) in [
        ("/api/v1/plans", Some(json!({ "amount": 1000 }))),
        ("/api/v1/analysis", None),
        ("/api/v1/auto-rules", None),
        ("/api/v1/health", None),
    ] {
        let reply = match body {
            Some(body) => post(&app.router, uri, body).await,
            None => get(&app.router, uri).await,
        };
        assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
    }

    // A nota manual do ETF e as respostas de ações continuam funcionando.
    let manual = patch(
        &app.router,
        &format!("/api/v1/assets/{etf_id}"),
        json!({ "score_override": 6 }),
    )
    .await;
    assert_eq!(manual.status, StatusCode::OK, "{}", manual.text);
    assert_eq!(manual.body["score"], 6);
    let answered = patch(
        &app.router,
        &format!("/api/v1/assets/{etf_id}"),
        json!({ "answers": { question.to_string(): false } }),
    )
    .await;
    assert_eq!(answered.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Esta versão não edita nem apaga a pergunta que não conhece.
    let edited = patch(
        &app.router,
        &format!("/api/v1/checklist-questions/{question}"),
        json!({ "prompt": "outro texto" }),
    )
    .await;
    assert_eq!(edited.status, StatusCode::NOT_FOUND, "{}", edited.text);
    let ruled = patch(
        &app.router,
        &format!("/api/v1/checklist-questions/{question}"),
        json!({ "auto_rule": "founded_30_years" }),
    )
    .await;
    assert_eq!(ruled.status, StatusCode::NOT_FOUND, "{}", ruled.text);
    let removed = delete(
        &app.router,
        &format!("/api/v1/checklist-questions/{question}"),
    )
    .await;
    assert_eq!(removed.status, StatusCode::NOT_FOUND);
    let reset = post(&app.router, "/api/v1/checklists/stocks/reset", json!({})).await;
    assert_eq!(reset.status, StatusCode::OK, "{}", reset.text);

    // A ligação automática deixa a pergunta para a versão que a conhece.
    db.store.link_unreviewed_questions().await.unwrap();
    assert_eq!(
        still_there(&pool, question).await,
        (
            "A taxa total e de no maximo 0,50% ao ano?".to_owned(),
            false
        )
    );
    let (answer,): (bool,) =
        sqlx::query_as("select answer from asset_answers where question_id = $1")
            .bind(question)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(answer);
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn wait_ok(url: &str) -> reqwest::Response {
    for _ in 0..100 {
        if let Ok(response) = reqwest::get(url).await {
            return response;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{url} nunca respondeu");
}

/// O arranque inteiro (com as tarefas de fundo) sobre o banco da versão
/// seguinte: sobe, e a carteira da pessoa com a pergunta nova responde.
#[tokio::test]
async fn the_binary_boots_on_a_database_with_an_unknown_checklist() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    as_a_newer_version(&pool).await;
    let email = "arranque-tolerante@prumo.test";
    db.store.ensure_user(email).await.unwrap();
    let question = unknown_question(&pool, email, false).await;

    let (public, operational) = (free_port(), free_port());
    let env = [
        ("DATABASE_URL", db.url.clone()),
        ("AUTH_MODE", "dev".to_owned()),
        ("DEV_USER_EMAIL", email.to_owned()),
        ("PORT", public.to_string()),
        ("OPERATIONAL_PORT", operational.to_string()),
        ("QUOTES_ENABLED", "false".to_owned()),
        ("APP_VERSION", "1.2.3".to_owned()),
        ("GIT_SHA", "deadbee".to_owned()),
    ];
    let config =
        Config::from_lookup(|name| env.iter().find(|(k, _)| *k == name).map(|(_, v)| v.clone()))
            .unwrap();
    let server = tokio::spawn(prumo::run(config));

    let ready = wait_ok(&format!("http://127.0.0.1:{operational}/readyz")).await;
    assert_eq!(ready.status(), 200);
    let portfolio = reqwest::get(format!("http://127.0.0.1:{public}/api/v1/portfolio"))
        .await
        .unwrap();
    assert_eq!(portfolio.status(), 200);
    let body: serde_json::Value = portfolio.json().await.unwrap();
    assert_eq!(body["checklists"]["stocks"].as_array().unwrap().len(), 10);
    assert!(!body["checklists"]
        .to_string()
        .contains(&question.to_string()));
    server.abort();

    assert!(!still_there(&pool, question).await.1);
}
