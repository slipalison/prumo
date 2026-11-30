//! Várias carteiras, fatia A: carteira, metas, aporte, livro, caixa, ajuste
//! do aporte, painel do dia, preço ao vivo, transferência entre carteiras e a
//! importação da B3 pela corretora. Duas carteiras fictícias da mesma pessoa:
//! o dado de uma nunca aparece na outra, "Todas" é a soma, e com uma carteira
//! só "Todas" responde o que a carteira 1 responde.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::str::FromStr;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use rust_xlsxwriter::Workbook;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn num(value: &Value) -> Decimal {
    Decimal::from_str(&value.to_string()).unwrap_or_else(|_| panic!("numero: {value}"))
}

fn ids(list: &Value, key: &str) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|item| item[key].as_str().unwrap().to_owned())
        .collect()
}

/// Uma pessoa com duas carteiras ("Minha carteira" e "Reserva"), as chaves por
/// pessoa já soltas (o que a 0046 fará).
struct Two {
    db: Database,
    app: TestApp,
    user: Uuid,
    second: Uuid,
    _dir: tempfile_dir::Dir,
}

impl Two {
    async fn new(email: &str) -> Self {
        let db = database().await;
        let dir = tempfile_dir::Dir::new();
        let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());
        let user = db.store.ensure_user(email).await.unwrap();
        let second = add_portfolio(&db.url, user, "Reserva", 2).await;
        release_person_keys(&db.url).await;
        // O caixa das duas conta desde o começo do ano dos lançamentos.
        let pool = PgPool::connect(&db.url).await.unwrap();
        sqlx::query("update portfolios set cash_since = '2026-01-01' where user_id = $1")
            .bind(user)
            .execute(&pool)
            .await
            .unwrap();
        Self {
            db,
            app,
            user,
            second,
            _dir: dir,
        }
    }

    fn at(&self, portfolio: &str, path: &str) -> String {
        format!("/api/v1/portfolios/{portfolio}{path}")
    }

    fn second(&self, path: &str) -> String {
        self.at(&self.second.to_string(), path)
    }

    fn all(&self, path: &str) -> String {
        self.at("all", path)
    }

    /// Cadastra um ativo; `prefix` é `""` (carteira 1) ou `/portfolios/{id}`.
    async fn asset(&self, prefix: &str, body: Value) -> Value {
        let reply = post(&self.app.router, &format!("/api/v1{prefix}/assets"), body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
        reply.body
    }
}

fn knri(quantity: i64, average: i64) -> Value {
    json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": quantity, "average_price": average })
}

/// Compra (ou vende) pelo livro da carteira da rota `base` (`/api/v1` ou com
/// prefixo).
async fn trade(
    router: &axum::Router,
    base: &str,
    asset: &str,
    kind: &str,
    date: &str,
    quantity: i64,
    price: i64,
) -> Value {
    let reply = post(
        router,
        &format!("{base}/transactions"),
        json!({ "asset_id": asset, "kind": kind, "trade_date": date, "quantity": quantity, "unit_price": price }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body
}

#[tokio::test]
async fn each_portfolio_sees_only_its_own_and_all_is_the_sum() {
    let env = Two::new("isola@prumo.test").await;
    let router = &env.app.router;
    let second_prefix = format!("/portfolios/{}", env.second);
    // O mesmo papel nas duas carteiras é permitido.
    let k1 = env
        .asset("", json!({ "asset_class": "br_reits", "symbol": "KNRI11" }))
        .await;
    let k2 = env.asset(&second_prefix, knri(5, 120)).await;
    let w2 = env
        .asset(
            &second_prefix,
            json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 4 }),
        )
        .await;
    let (k1, k2, w2) = (
        k1["id"].as_str().unwrap().to_owned(),
        k2["id"].as_str().unwrap().to_owned(),
        w2["id"].as_str().unwrap().to_owned(),
    );
    trade(router, "/api/v1", &k1, "buy", "2026-01-05", 10, 100).await;
    let sell = trade(router, "/api/v1", &k1, "sell", "2026-01-06", 2, 150).await;
    assert_eq!(sell["portfolio_id"], env.user.to_string());

    // Carteira: cada uma com os seus; "Todas" junta o KNRI11 com a parte de cada.
    let first = get(router, "/api/v1/portfolio").await;
    assert_eq!(ids(&first.body["assets"], "id"), vec![k1.clone()]);
    assert_eq!(first.body["scope"]["name"], "Minha carteira");
    let second = get(router, &env.second("/portfolio")).await;
    assert_eq!(
        ids(&second.body["assets"], "id"),
        vec![k2.clone(), w2.clone()]
    );
    assert_eq!(second.body["scope"]["id"], env.second.to_string());
    let all = get(router, &env.all("/portfolio")).await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["scope"], "all");
    assert_eq!(ids(&all.body["assets"], "id"), vec![k1.clone(), w2.clone()]);
    let joined = &all.body["assets"][0];
    assert_eq!(num(&joined["quantity"]), Decimal::from(13));
    assert_eq!(num(&joined["cost_basis"]), Decimal::from(1400));
    assert_eq!(joined["portfolios"].as_array().unwrap().len(), 2);
    assert_eq!(
        joined["portfolios"][1]["portfolio_id"],
        env.second.to_string()
    );
    assert_eq!(joined["portfolios"][1]["asset_id"], k2);
    assert_eq!(
        num(&joined["portfolios"][1]["average_price"]),
        Decimal::from(120)
    );
    assert_eq!(
        num(&all.body["total_value"]),
        num(&first.body["total_value"]) + num(&second.body["total_value"])
    );

    // Por id: o ativo de outra carteira não existe nesta.
    for (method, uri) in [
        (Method::PATCH, format!("/api/v1/assets/{k2}")),
        (Method::DELETE, format!("/api/v1/assets/{k2}")),
        (Method::PATCH, env.second(&format!("/assets/{k1}"))),
    ] {
        let reply = call(router, method, &uri, Some(json!({ "display_name": "x" }))).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}");
    }
    let foreign = post(
        router,
        "/api/v1/transactions",
        json!({ "asset_id": k2, "kind": "buy", "trade_date": "2026-01-05", "quantity": 1, "unit_price": 100 }),
    )
    .await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);

    // Livro: cada carteira lista o seu; "Todas", os dois, com a carteira.
    let book = |list: &Value| -> Vec<String> { ids(list, "portfolio_id") };
    let mine = get(router, "/api/v1/transactions").await.body;
    assert!(book(&mine).iter().all(|p| *p == env.user.to_string()));
    let theirs = get(router, &env.second("/transactions")).await.body;
    assert!(book(&theirs).iter().all(|p| *p == env.second.to_string()));
    let both = get(router, &env.all("/transactions")).await.body;
    assert_eq!(
        both.as_array().unwrap().len(),
        mine.as_array().unwrap().len() + theirs.as_array().unwrap().len()
    );

    // Metas e ajuste do aporte: por carteira; "Todas" não tem.
    let goals = put(
        router,
        &env.second("/goals"),
        json!({ "targets": { "br_stocks": 100 } }),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    let target = |view: &Value, class: &str| {
        num(&view["classes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["asset_class"] == class)
            .unwrap()["target_percent"])
    };
    let second = get(router, &env.second("/portfolio")).await.body;
    assert_eq!(target(&second, "br_stocks"), Decimal::from(100));
    let first = get(router, "/api/v1/portfolio").await.body;
    assert_eq!(target(&first, "br_stocks"), Decimal::ZERO);
    let all = get(router, &env.all("/portfolio")).await.body;
    assert_eq!(target(&all, "br_stocks"), Decimal::ZERO);
    let limit = put(
        router,
        &env.second("/settings/allocation"),
        json!({ "max_asset_percent": 15 }),
    )
    .await;
    assert_eq!(limit.status, StatusCode::OK, "{}", limit.text);
    assert_eq!(
        get(router, "/api/v1/settings/allocation").await.body["max_asset_percent"],
        Value::Null
    );
    assert_eq!(
        get(router, &env.second("/settings/allocation")).await.body["max_asset_percent"],
        15.0
    );

    // Caixa: a venda da carteira 1 só paga aporte da carteira 1.
    let cash = get(router, "/api/v1/cash").await.body;
    assert_eq!(num(&cash["balance"]), Decimal::from(300));
    assert_eq!(cash["recent"][0]["portfolio_id"], env.user.to_string());
    let empty = get(router, &env.second("/cash")).await.body;
    assert_eq!(num(&empty["balance"]), Decimal::ZERO);
    let total = get(router, &env.all("/cash")).await.body;
    assert_eq!(num(&total["balance"]), Decimal::from(300));
    let refused = post(
        router,
        &env.second("/contributions"),
        json!({ "amount": 100, "cash_used": 100, "items": [{ "asset_id": w2, "quantity": 2, "unit_price": 50 }] }),
    )
    .await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );

    // Aporte e plano: na carteira da rota.
    let plan = post(router, &env.second("/plans"), json!({ "amount": 1000 })).await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    for item in plan.body["items"].as_array().unwrap() {
        assert_ne!(item["asset_id"], k1.as_str());
    }
    let paid = post(
        router,
        &env.second("/contributions"),
        json!({ "amount": 100, "items": [{ "asset_id": w2, "quantity": 2, "unit_price": 50 }] }),
    )
    .await;
    assert_eq!(paid.status, StatusCode::CREATED, "{}", paid.text);
    assert_eq!(paid.body["portfolio_id"], env.second.to_string());
    let cross = post(
        router,
        "/api/v1/contributions",
        json!({ "amount": 100, "items": [{ "asset_id": w2, "quantity": 2, "unit_price": 50 }] }),
    )
    .await;
    assert_eq!(cross.status, StatusCode::NOT_FOUND);
    assert_eq!(get(router, "/api/v1/contributions").await.body, json!([]));
    assert_eq!(
        get(router, &env.second("/contributions"))
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        get(router, &env.all("/contributions")).await.body[0]["portfolio_id"],
        env.second.to_string()
    );

    // Escrita em "Todas": 422 em toda rota desta fatia.
    for (method, uri) in [
        (Method::POST, env.all("/assets")),
        (Method::POST, env.all("/transactions")),
        (Method::POST, env.all("/transfers")),
        (Method::POST, env.all("/contributions")),
        (Method::POST, env.all("/plans")),
        (Method::PUT, env.all("/goals")),
        (Method::PUT, env.all("/settings/allocation")),
        (Method::POST, env.all("/imports/b3/preview")),
    ] {
        let reply = call(router, method, &uri, Some(json!({}))).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
        assert_eq!(reply.body["code"], "portfolio_required", "{uri}");
    }

    // As outras leituras desta fatia respondem em cada alcance.
    for path in ["/portfolio/day-reference", "/history/allocation"] {
        for uri in [format!("/api/v1{path}"), env.second(path), env.all(path)] {
            let reply = get(router, &uri).await;
            assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
        }
    }

    // Preço ao vivo: o primeiro evento é o da carteira da rota (ou o de "Todas").
    for (uri, expected) in [
        (
            env.second("/portfolio/stream"),
            vec![k2.clone(), w2.clone()],
        ),
        (env.all("/portfolio/stream"), vec![k1.clone(), w2.clone()]),
    ] {
        let response = router
            .clone()
            .oneshot(Request::get(&uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let mut body = response.into_body();
        let mut text = String::new();
        while !text.contains("\n\n") {
            let frame = body.frame().await.unwrap().unwrap();
            if let Ok(data) = frame.into_data() {
                text.push_str(&String::from_utf8_lossy(&data));
            }
        }
        let data = text
            .lines()
            .find_map(|l| l.strip_prefix("data:"))
            .unwrap()
            .trim();
        let event: Value = serde_json::from_str(data).unwrap();
        assert_eq!(ids(&event["assets"], "id"), expected, "{uri}");
    }
}

#[tokio::test]
async fn with_one_portfolio_all_is_the_first() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "uma@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let router = &app.router;
    let user = db.store.ensure_user("uma@prumo.test").await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update portfolios set cash_since = '2026-01-01' where id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let created = post(
        router,
        "/api/v1/assets",
        json!({ "asset_class": "br_reits", "symbol": "KNRI11" }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let id = created.body["id"].as_str().unwrap().to_owned();
    put(
        router,
        "/api/v1/goals",
        json!({ "targets": { "br_reits": 100 } }),
    )
    .await;
    trade(router, "/api/v1", &id, "buy", "2026-01-05", 10, 100).await;
    trade(router, "/api/v1", &id, "sell", "2026-01-06", 1, 150).await;
    let paid = post(
        router,
        "/api/v1/contributions",
        json!({ "amount": 142, "cash_used": 100, "items": [{ "asset_id": id, "quantity": 1, "unit_price": 142 }] }),
    )
    .await;
    assert_eq!(paid.status, StatusCode::CREATED, "{}", paid.text);
    for path in [
        "/portfolio",
        "/transactions",
        "/cash",
        "/contributions",
        "/history/allocation",
        "/portfolio/day-reference",
    ] {
        let mut first = get(router, &format!("/api/v1{path}")).await.body;
        let mut all = get(router, &format!("/api/v1/portfolios/all{path}"))
            .await
            .body;
        if path == "/portfolio" {
            // Só o rótulo do alcance muda.
            assert_eq!(all["scope"], "all");
            first["scope"] = Value::Null;
            all["scope"] = Value::Null;
        }
        assert_eq!(first, all, "{path}");
    }
}

#[tokio::test]
async fn a_transfer_moves_shares_at_the_average_cost() {
    let env = Two::new("transfere@prumo.test").await;
    let router = &env.app.router;
    let pool = PgPool::connect(&env.db.url).await.unwrap();
    let source = env
        .asset("", json!({ "asset_class": "br_reits", "symbol": "KNRI11" }))
        .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut buys = Vec::new();
    for (date, price) in [("2026-01-05", 100), ("2026-01-06", 120)] {
        let buy = post(
            router,
            "/api/v1/transactions",
            json!({ "asset_id": source, "kind": "buy", "trade_date": date, "quantity": 10, "unit_price": price }),
        )
        .await;
        assert_eq!(buy.status, StatusCode::CREATED, "{}", buy.text);
        buys.push(buy.body["id"].as_str().unwrap().to_owned());
    }
    let transfer = |quantity: i64, date: &str, to: Uuid| json!({ "asset_id": source, "to_portfolio_id": to, "trade_date": date, "quantity": quantity });

    let done = post(
        router,
        "/api/v1/transfers",
        transfer(5, "2026-01-10", env.second),
    )
    .await;
    assert_eq!(done.status, StatusCode::CREATED, "{}", done.text);
    assert_eq!(done.body["created_asset"], true);
    assert_eq!(done.body["out"]["kind"], "transfer_out");
    assert_eq!(done.body["in"]["kind"], "transfer_in");
    assert_eq!(done.body["out"]["portfolio_id"], env.user.to_string());
    assert_eq!(done.body["in"]["portfolio_id"], env.second.to_string());
    assert_eq!(num(&done.body["out"]["unit_price"]), Decimal::from(110));
    assert_eq!(num(&done.body["in"]["unit_price"]), Decimal::from(110));
    assert_eq!(done.body["out"]["transfer_id"], done.body["transfer_id"]);
    let target = done.body["to_asset_id"].as_str().unwrap().to_owned();
    let out_leg = done.body["out"]["id"].as_str().unwrap().to_owned();
    let in_leg = done.body["in"]["id"].as_str().unwrap().to_owned();

    let position = |view: &Value, id: &str| -> (Decimal, Decimal, Decimal) {
        let asset = find(&view["assets"], "id", id);
        (
            num(&asset["quantity"]),
            num(&asset["cost_basis"]),
            num(&asset["realized_gain"]),
        )
    };
    let first = get(router, "/api/v1/portfolio").await.body;
    // Sai pelo custo médio: nada realizado (não é venda).
    assert_eq!(
        position(&first, &source),
        (Decimal::from(15), Decimal::from(1650), Decimal::ZERO)
    );
    let second = get(router, &env.second("/portfolio")).await.body;
    assert_eq!(
        position(&second, &target),
        (Decimal::from(5), Decimal::from(550), Decimal::ZERO)
    );
    // Em "Todas" a posição e o custo não mudam.
    let all = get(router, &env.all("/portfolio")).await.body;
    assert_eq!(
        position(&all, &source),
        (Decimal::from(20), Decimal::from(2200), Decimal::ZERO)
    );
    // As duas carteiras ficam marcadas para refazer a série desde a data.
    let dirty: Vec<(Uuid,)> = sqlx::query_as(
        "select portfolio_id from performance_rebuilds where dirty_since <= '2026-01-10' order by portfolio_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(dirty.iter().any(|(p,)| *p == env.second));
    assert!(dirty.iter().any(|(p,)| *p == env.user));

    // Mexer num lançamento antigo da origem refaz o preço das duas pernas.
    let edited = patch(
        router,
        &format!("/api/v1/transactions/{}", buys[0]),
        json!({ "unit_price": 80 }),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    let second = get(router, &env.second("/portfolio")).await.body;
    assert_eq!(
        position(&second, &target),
        (Decimal::from(5), Decimal::from(500), Decimal::ZERO)
    );

    // Recusas: além da posição na data, antes da compra, mesma carteira,
    // carteira de outra pessoa, arquivada, de "Todas", e o livro comum.
    let stranger = env
        .db
        .store
        .ensure_user("outra-transf@prumo.test")
        .await
        .unwrap();
    for (body, code) in [
        (transfer(100, "2026-01-10", env.second), "exceeds_position"),
        (transfer(1, "2026-01-01", env.second), "exceeds_position"),
        (transfer(1, "2026-01-10", env.user), "validation_failed"),
        (transfer(1, "2026-01-10", stranger), "validation_failed"),
        (transfer(1, "2099-01-10", env.second), "validation_failed"),
    ] {
        let reply = post(router, "/api/v1/transfers", body.clone()).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(reply.body["code"], code, "{body}: {}", reply.text);
    }
    let from_other = post(
        router,
        &env.second("/transfers"),
        transfer(1, "2026-01-10", env.user),
    )
    .await;
    assert_eq!(
        from_other.status,
        StatusCode::NOT_FOUND,
        "{}",
        from_other.text
    );
    let manual = post(
        router,
        "/api/v1/transactions",
        json!({ "asset_id": source, "kind": "transfer_out", "trade_date": "2026-01-10", "quantity": 1 }),
    )
    .await;
    assert_eq!(manual.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Editar uma perna muda o par; preço não se edita.
    let moved = patch(
        router,
        &env.second(&format!("/transactions/{in_leg}")),
        json!({ "quantity": 8, "trade_date": "2026-01-11" }),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    assert_eq!(num(&moved.body["quantity"]), Decimal::from(8));
    let out_now = get(router, "/api/v1/transactions").await.body;
    let out_row = find(&out_now, "id", &out_leg);
    assert_eq!(
        (num(&out_row["quantity"]), out_row["trade_date"].clone()),
        (Decimal::from(8), json!("2026-01-11"))
    );
    let priced = patch(
        router,
        &format!("/api/v1/transactions/{out_leg}"),
        json!({ "unit_price": 1 }),
    )
    .await;
    assert_eq!(priced.status, StatusCode::UNPROCESSABLE_ENTITY);
    // A perna de outra carteira não existe nesta.
    assert_eq!(
        patch(
            router,
            &format!("/api/v1/transactions/{in_leg}"),
            json!({ "quantity": 1 })
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Transferir de novo usa o ativo que já está no destino.
    let again = post(
        router,
        "/api/v1/transfers",
        transfer(2, "2026-01-12", env.second),
    )
    .await;
    assert_eq!(again.status, StatusCode::CREATED, "{}", again.text);
    assert_eq!(again.body["created_asset"], false);
    assert_eq!(again.body["to_asset_id"], target);

    // O destino vendeu o que recebeu: apagar a transferência não fecha o livro.
    let sold = post(
        router,
        &env.second("/transactions"),
        json!({ "asset_id": target, "kind": "sell", "trade_date": "2026-01-20", "quantity": 9, "unit_price": 150 }),
    )
    .await;
    assert_eq!(sold.status, StatusCode::CREATED, "{}", sold.text);
    let blocked = delete(router, &format!("/api/v1/transactions/{out_leg}")).await;
    assert_eq!(
        blocked.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        blocked.text
    );
    assert_eq!(blocked.body["code"], "exceeds_position");
    delete(
        router,
        &env.second(&format!(
            "/transactions/{}",
            sold.body["id"].as_str().unwrap()
        )),
    )
    .await;

    // Apagar uma perna apaga as duas e refaz os dois ativos.
    let gone = delete(router, &format!("/api/v1/transactions/{out_leg}")).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.text);
    let legs: (i64,) = sqlx::query_as("select count(*) from transactions where transfer_id = $1")
        .bind(Uuid::parse_str(done.body["transfer_id"].as_str().unwrap()).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(legs.0, 0);
    let first = get(router, "/api/v1/portfolio").await.body;
    assert_eq!(position(&first, &source).0, Decimal::from(18));
    let second = get(router, &env.second("/portfolio")).await.body;
    assert_eq!(position(&second, &target).0, Decimal::from(2));

    // Para carteira arquivada, não.
    sqlx::query("update portfolios set archived_at = now() where id = $1")
        .bind(env.second)
        .execute(&pool)
        .await
        .unwrap();
    let archived = post(
        router,
        "/api/v1/transfers",
        transfer(1, "2026-01-12", env.second),
    )
    .await;
    assert_eq!(archived.status, StatusCode::UNPROCESSABLE_ENTITY);
}

// --- importação da B3 pela corretora -----------------------------------------

const FIRST_BROKER: &str = "CORRETORA FICTÍCIA S.A.";
const OTHER_BROKER: &str = "OUTRA DTVM FICTICIA";

/// Negociação fictícia: (data, código, quantidade, preço, corretora).
fn trades(rows: &[(&str, &str, f64, f64, &str)]) -> Vec<u8> {
    let header = [
        "Data do Negócio",
        "Tipo de Movimentação",
        "Mercado",
        "Prazo/Vencimento",
        "Instituição",
        "Código de Negociação",
        "Quantidade",
        "Preço",
        "Valor",
    ];
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("Negociação").unwrap();
    for (c, title) in header.iter().enumerate() {
        sheet
            .write_string(0, u16::try_from(c).unwrap(), *title)
            .unwrap();
    }
    for (r, (date, code, quantity, price, broker)) in rows.iter().enumerate() {
        let r = u32::try_from(r + 1).unwrap();
        sheet.write_string(r, 0, *date).unwrap();
        sheet.write_string(r, 1, "Compra").unwrap();
        sheet.write_string(r, 2, "Mercado à Vista").unwrap();
        sheet.write_string(r, 3, "-").unwrap();
        sheet.write_string(r, 4, *broker).unwrap();
        sheet.write_string(r, 5, *code).unwrap();
        sheet.write_number(r, 6, *quantity).unwrap();
        sheet.write_number(r, 7, *price).unwrap();
        sheet.write_number(r, 8, quantity * price).unwrap();
    }
    book.save_to_buffer().unwrap()
}

const BOUNDARY: &str = "----prumo-teste-corretora";

async fn send(router: &axum::Router, uri: &str, file: &[u8], decisions: &Value) -> Reply {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"decisions\"\r\nContent-Type: application/json\r\n\r\n{decisions}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"negociacao.xlsx\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let request = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        headers,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

fn two_brokers() -> Vec<u8> {
    trades(&[
        ("05/01/2026", "WEGE3", 10.0, 40.0, FIRST_BROKER),
        ("06/01/2026", "WEGE3", 4.0, 42.0, OTHER_BROKER),
        ("07/01/2026", "KNRI11", 3.0, 140.0, OTHER_BROKER),
    ])
}

fn decided(keys: &[(&str, Uuid, bool)], digest: Option<&str>) -> Value {
    let institutions: serde_json::Map<String, Value> = keys
        .iter()
        .map(|(key, portfolio, remember)| {
            (
                (*key).to_owned(),
                json!({ "portfolio_id": portfolio, "remember": remember }),
            )
        })
        .collect();
    json!({
        "digest": digest,
        "assets": { "KNRI11": { "asset_class": "br_reits" }, "WEGE3": { "asset_class": "br_stocks" } },
        "institutions": institutions,
    })
}

#[tokio::test]
async fn with_one_portfolio_every_broker_goes_to_it() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "b3-uma@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let user = db.store.ensure_user("b3-uma@prumo.test").await.unwrap();
    let preview = send(
        &app.router,
        "/api/v1/imports/b3/preview",
        &two_brokers(),
        &decided(&[], None),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(preview.body["needs_portfolio"], 0);
    assert_eq!(preview.body["ready"], true);
    for institution in preview.body["institutions"].as_array().unwrap() {
        assert_eq!(institution["portfolio_id"], user.to_string());
        assert_eq!(institution["source"], "only_portfolio");
    }
    // O `digest` do envio é o do plano, e `plan` é o único plano: a tela de
    // antes continua valendo.
    assert_eq!(preview.body["digest"], preview.body["plan"]["digest"]);
    assert_eq!(preview.body["plans"].as_array().unwrap().len(), 1);
    assert_eq!(preview.body["plans"][0]["plan"], preview.body["plan"]);
    let digest = preview.body["digest"].as_str().unwrap();
    let commit = send(
        &app.router,
        "/api/v1/imports/b3/commit",
        &two_brokers(),
        &decided(&[], Some(digest)),
    )
    .await;
    assert_eq!(commit.status, StatusCode::OK, "{}", commit.text);
    assert_eq!(commit.body["summary"]["transactions_new"], 3);
}

#[tokio::test]
async fn each_broker_goes_to_its_portfolio() {
    let env = Two::new("b3-duas@prumo.test").await;
    let router = &env.app.router;
    let preview_uri = "/api/v1/imports/b3/preview";
    let commit_uri = "/api/v1/imports/b3/commit";

    // Sem ligação nem escolha: as duas corretoras por escolher, gravação travada.
    let open = send(router, preview_uri, &two_brokers(), &decided(&[], None)).await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.text);
    assert_eq!(open.body["needs_portfolio"], 2);
    assert_eq!(open.body["ready"], false);
    let keys = ids(&open.body["institutions"], "key");
    assert_eq!(keys, vec!["corretora ficticia s.a.", "outra dtvm ficticia"]);
    assert!(open.body["institutions"][0]["portfolio_id"].is_null());
    let digest = open.body["digest"].as_str().unwrap().to_owned();
    let blocked = send(
        router,
        commit_uri,
        &two_brokers(),
        &decided(&[], Some(&digest)),
    )
    .await;
    assert_eq!(
        blocked.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        blocked.text
    );
    assert_eq!(blocked.body["code"], "import_blocked");

    // A primeira para a carteira 1, a outra para a Reserva (e vira ligação).
    let choices = [
        ("corretora ficticia s.a.", env.user, false),
        ("outra dtvm ficticia", env.second, true),
    ];
    let preview = send(
        router,
        preview_uri,
        &two_brokers(),
        &decided(&choices, None),
    )
    .await;
    assert_eq!(preview.body["ready"], true, "{}", preview.text);
    assert_eq!(preview.body["plans"].as_array().unwrap().len(), 2);
    assert_eq!(
        preview.body["plans"][0]["portfolio_id"],
        env.user.to_string()
    );
    assert_eq!(preview.body["plans"][1]["name"], "Reserva");
    let digest = preview.body["digest"].as_str().unwrap().to_owned();
    assert_ne!(digest, preview.body["plan"]["digest"].as_str().unwrap());
    let commit = send(
        router,
        commit_uri,
        &two_brokers(),
        &decided(&choices, Some(&digest)),
    )
    .await;
    assert_eq!(commit.status, StatusCode::OK, "{}", commit.text);
    assert_eq!(commit.body["summary"]["transactions_new"], 3);
    assert_eq!(commit.body["linked_institutions"], 1);
    assert_eq!(commit.body["portfolios"].as_array().unwrap().len(), 2);

    let first = get(router, "/api/v1/transactions").await.body;
    assert_eq!(first.as_array().unwrap().len(), 1);
    assert_eq!(first[0]["symbol"], "WEGE3");
    let second = get(router, &env.second("/transactions")).await.body;
    assert_eq!(second.as_array().unwrap().len(), 2);
    let all = get(router, &env.all("/portfolio")).await.body;
    let wege = find(&all["assets"], "symbol", "WEGE3");
    assert_eq!(num(&wege["quantity"]), Decimal::from(14));

    // A ligação gravada; a escolha sem `remember`, não.
    let links = get(router, "/api/v1/imports/b3/institutions").await.body;
    assert_eq!(
        links,
        json!({ "institutions": [{ "institution": "outra dtvm ficticia", "portfolio_id": env.second }] })
    );
    // Ligar a primeira pela rota da pessoa: o próximo envio não pergunta nada.
    let saved = put(
        router,
        "/api/v1/imports/b3/institutions",
        json!({ "institution": FIRST_BROKER, "portfolio_id": env.user }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["institutions"].as_array().unwrap().len(), 2);
    let again = send(router, preview_uri, &two_brokers(), &decided(&[], None)).await;
    assert_eq!(again.body["needs_portfolio"], 0);
    assert_eq!(again.body["institutions"][0]["source"], "link");
    assert_eq!(
        again.body["plans"][0]["plan"]["summary"]["transactions_existing"],
        1
    );

    // Mudar a corretora de carteira não duplica o que já foi gravado noutra.
    let moved = [("corretora ficticia s.a.", env.second, false)];
    let preview = send(router, preview_uri, &two_brokers(), &decided(&moved, None)).await;
    let plans = preview.body["plans"].as_array().unwrap();
    let reserve = plans
        .iter()
        .find(|p| p["portfolio_id"] == env.second.to_string())
        .unwrap();
    assert_eq!(reserve["plan"]["summary"]["transactions_new"], 0);
    assert_eq!(reserve["plan"]["summary"]["transactions_existing"], 3);

    // Ligações: carteira de outra pessoa e corretora vazia recusadas;
    // desligar com `null`; com prefixo, a rota não existe.
    let stranger = env
        .db
        .store
        .ensure_user("b3-outra@prumo.test")
        .await
        .unwrap();
    for body in [
        json!({ "institution": "X", "portfolio_id": stranger }),
        json!({ "institution": "  ", "portfolio_id": env.user }),
    ] {
        let reply = put(router, "/api/v1/imports/b3/institutions", body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.text
        );
    }
    let off = put(
        router,
        "/api/v1/imports/b3/institutions",
        json!({ "institution": FIRST_BROKER, "portfolio_id": null }),
    )
    .await;
    assert_eq!(off.body["institutions"].as_array().unwrap().len(), 1);
    assert_eq!(
        get(router, &env.second("/imports/b3/institutions"))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    // Escolha para carteira que não é da pessoa: recusada.
    let bad = send(
        router,
        preview_uri,
        &two_brokers(),
        &decided(&[("outra dtvm ficticia", stranger, false)], None),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}
