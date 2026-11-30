//! Várias carteiras depois da contração (0046): a segunda carteira criada pelo
//! `POST /portfolios` de verdade, o `PATCH /portfolios/{id}` e, de ponta a
//! ponta, o que a chave por pessoa da 0045 impedia — meta, ajuste do aporte,
//! regra da saúde e o IR de outro titular nas duas — mais aporte,
//! transferência, "Todas" somando e isolamento. Carteira fictícia.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

fn num(value: &Value) -> Decimal {
    value.to_string().parse().unwrap()
}

fn names(list: &Value) -> Vec<String> {
    list["portfolios"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn portfolios_are_created_renamed_reordered_and_archived() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "gestao@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let router = &app.router;
    let user = db.store.ensure_user("gestao@prumo.test").await.unwrap();

    let first = get(router, "/api/v1/portfolios").await;
    assert_eq!(first.body["can_create"], true);
    assert_eq!(names(&first.body), vec!["Minha carteira"]);

    let created = post(
        router,
        "/api/v1/portfolios",
        json!({ "name": "  Reserva " }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    assert_eq!(created.body["name"], "Reserva");
    assert_eq!(created.body["position"], 2);
    assert_eq!(created.body["first"], false);
    assert_eq!(created.body["archived"], false);
    assert_eq!(created.body["taxpayer_id"], user.to_string());
    let reserve: Uuid = created.body["id"].as_str().unwrap().parse().unwrap();
    let pension = create_portfolio(router, "Aposentadoria").await;

    // Nome único por pessoa (aparado), de 1 a 60.
    for (body, status, code) in [
        (
            json!({ "name": "Reserva" }),
            StatusCode::CONFLICT,
            "portfolio_name_taken",
        ),
        (
            json!({ "name": "   " }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            json!({ "name": "a".repeat(61) }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            json!({ "name": "X", "extra": 1 }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
    ] {
        let reply = post(router, "/api/v1/portfolios", body.clone()).await;
        assert_eq!(reply.status, status, "{body}");
        assert_eq!(reply.body["code"], code, "{body}");
    }
    let clash = patch(
        router,
        &format!("/api/v1/portfolios/{pension}"),
        json!({ "name": "Reserva" }),
    )
    .await;
    assert_eq!(clash.status, StatusCode::CONFLICT);

    // Reordenar: a Aposentadoria sobe para o topo e as outras andam.
    let moved = patch(
        router,
        &format!("/api/v1/portfolios/{pension}"),
        json!({ "position": 1, "name": "Longo prazo" }),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    assert_eq!(moved.body["position"], 1);
    let order = get(router, "/api/v1/portfolios").await;
    assert_eq!(
        names(&order.body),
        vec!["Longo prazo", "Minha carteira", "Reserva"]
    );
    let to_end = patch(
        router,
        &format!("/api/v1/portfolios/{pension}"),
        json!({ "position": 99 }),
    )
    .await;
    assert_eq!(to_end.body["position"], 3);

    // Arquivar sai de "Todas" e volta; a carteira 1 não arquiva.
    let archived = patch(
        router,
        &format!("/api/v1/portfolios/{reserve}"),
        json!({ "archived": true }),
    )
    .await;
    assert_eq!(archived.body["archived"], true);
    let probe = get(router, "/api/v1/portfolios/all/transactions").await;
    assert_eq!(probe.status, StatusCode::OK);
    let first_archived = patch(
        router,
        &format!("/api/v1/portfolios/{user}"),
        json!({ "archived": true }),
    )
    .await;
    assert_eq!(first_archived.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        first_archived.body["code"],
        "first_portfolio_not_archivable"
    );
    let back = patch(
        router,
        &format!("/api/v1/portfolios/{reserve}"),
        json!({ "archived": false }),
    )
    .await;
    assert_eq!(back.body["archived"], false);

    // Titular: fora do IR e de volta; titular de outra pessoa não vale.
    let out = patch(
        router,
        &format!("/api/v1/portfolios/{reserve}"),
        json!({ "taxpayer_id": null }),
    )
    .await;
    assert_eq!(out.body["taxpayer_id"], Value::Null);
    let unknown = patch(
        router,
        &format!("/api/v1/portfolios/{reserve}"),
        json!({ "taxpayer_id": Uuid::new_v4() }),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);
    // Nada mudou com a recusa (tudo ou nada).
    let kept = get(router, "/api/v1/portfolios").await;
    let reserve_row = kept.body["portfolios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == reserve.to_string())
        .unwrap()
        .clone();
    assert_eq!(reserve_row["taxpayer_id"], Value::Null);

    // Rota da pessoa: com prefixo é 404; carteira de outra pessoa é 404.
    let prefixed = patch(
        router,
        &format!("/api/v1/portfolios/{user}/portfolios/{reserve}"),
        json!({ "name": "x" }),
    )
    .await;
    assert_eq!(prefixed.status, StatusCode::NOT_FOUND);
    let other = common::app(
        &db.store,
        "gestao-outra@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let theirs = patch(
        &other.router,
        &format!("/api/v1/portfolios/{reserve}"),
        json!({ "name": "Minha agora" }),
    )
    .await;
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);
    assert_eq!(
        names(&get(&other.router, "/api/v1/portfolios").await.body),
        vec!["Minha carteira"]
    );

    // Limite de carteiras (arquivadas inclusive).
    for n in 4..=20 {
        create_portfolio(router, &format!("Carteira {n}")).await;
    }
    let full = get(router, "/api/v1/portfolios").await;
    assert_eq!(full.body["can_create"], false);
    let refused = post(router, "/api/v1/portfolios", json!({ "name": "A mais" })).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.body["code"], "portfolio_limit");
}

/// De ponta a ponta com a segunda carteira criada pela API: o que a chave por
/// pessoa da 0045 impedia agora grava nas duas, cada uma vê o seu e "Todas"
/// soma.
#[tokio::test]
async fn two_portfolios_from_the_api_keep_their_own_goals_rules_book_and_tax() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "ponta@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let router = &app.router;
    let family = create_portfolio(router, "Da Ana").await;
    let fam = |path: &str| format!("/api/v1/portfolios/{family}{path}");

    // Metas, ajuste do aporte e regra da saúde: a mesma chave nas duas.
    let mine_goals = put(
        router,
        "/api/v1/goals",
        json!({ "targets": { "br_reits": 100 } }),
    )
    .await;
    assert_eq!(mine_goals.status, StatusCode::OK, "{}", mine_goals.text);
    let their_goals = put(
        router,
        &fam("/goals"),
        json!({ "targets": { "br_stocks": 100 } }),
    )
    .await;
    assert_eq!(their_goals.status, StatusCode::OK, "{}", their_goals.text);
    for (base, percent) in [
        ("/api/v1".to_owned(), 15),
        (format!("/api/v1/portfolios/{family}"), 30),
    ] {
        let saved = put(
            router,
            &format!("{base}/settings/allocation"),
            json!({ "max_asset_percent": percent }),
        )
        .await;
        assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
        let rules = put(
            router,
            &format!("{base}/health/rules"),
            json!({ "rules": { "max_asset": { "threshold": percent } } }),
        )
        .await;
        assert_eq!(rules.status, StatusCode::OK, "{}", rules.text);
    }
    assert_eq!(
        get(router, "/api/v1/settings/allocation").await.body["max_asset_percent"],
        15.0
    );
    assert_eq!(
        get(router, &fam("/settings/allocation")).await.body["max_asset_percent"],
        30.0
    );
    assert_eq!(mine_goals.body["targets"]["br_reits"], 100.0);
    assert_eq!(mine_goals.body["targets"]["br_stocks"], 0.0);
    assert_eq!(their_goals.body["targets"]["br_stocks"], 100.0);

    // Livro: o mesmo papel nas duas; aporte na da Ana.
    let k1 = post(
        router,
        "/api/v1/assets",
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 0 }),
    )
    .await;
    assert_eq!(k1.status, StatusCode::CREATED, "{}", k1.text);
    let k1_id = k1.body["id"].as_str().unwrap().to_owned();
    let bought_first = post(
        router,
        "/api/v1/transactions",
        json!({ "asset_id": k1_id, "kind": "buy", "trade_date": "2026-01-05", "quantity": 10, "unit_price": 100 }),
    )
    .await;
    assert_eq!(
        bought_first.status,
        StatusCode::CREATED,
        "{}",
        bought_first.text
    );
    let w2 = post(
        router,
        &fam("/assets"),
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 0, "score_override": 5 }),
    )
    .await;
    assert_eq!(w2.status, StatusCode::CREATED, "{}", w2.text);
    let w2 = w2.body["id"].as_str().unwrap().to_owned();
    let bought = post(
        router,
        &fam("/contributions"),
        json!({ "amount": 500, "items": [{ "asset_id": w2, "quantity": 10, "unit_price": 50 }] }),
    )
    .await;
    assert_eq!(bought.status, StatusCode::CREATED, "{}", bought.text);
    assert!(get(router, "/api/v1/contributions")
        .await
        .body
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        get(router, &fam("/contributions"))
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Transferência da carteira 1 para a da Ana mantém o custo médio.
    let k1 = k1.body["id"].as_str().unwrap().to_owned();
    let moved = post(
        router,
        "/api/v1/transfers",
        json!({ "asset_id": k1, "to_portfolio_id": family, "trade_date": "2026-03-10", "quantity": 4 }),
    )
    .await;
    assert_eq!(moved.status, StatusCode::CREATED, "{}", moved.text);
    assert_eq!(num(&moved.body["in"]["unit_price"]), Decimal::from(100));

    // Cada uma vê o seu; "Todas" é a soma.
    let first = get(router, "/api/v1/portfolio").await.body;
    let theirs = get(router, &fam("/portfolio")).await.body;
    let all = get(router, "/api/v1/portfolios/all/portfolio").await.body;
    assert_eq!(first["assets"].as_array().unwrap().len(), 1);
    assert_eq!(theirs["assets"].as_array().unwrap().len(), 2);
    assert_eq!(
        num(&all["total_value"]),
        num(&first["total_value"]) + num(&theirs["total_value"])
    );
    let knri_all = all["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["symbol"] == "KNRI11")
        .unwrap();
    assert_eq!(num(&knri_all["quantity"]), Decimal::from(10));

    // Titular diferente, apuração à parte: a Ana vende, o "Eu" não vê.
    let ana = post(router, "/api/v1/taxpayers", json!({ "name": "Ana" })).await;
    assert_eq!(ana.status, StatusCode::CREATED, "{}", ana.text);
    let ana = ana.body["id"].as_str().unwrap().to_owned();
    let linked = patch(
        router,
        &format!("/api/v1/portfolios/{family}"),
        json!({ "taxpayer_id": ana }),
    )
    .await;
    assert_eq!(linked.status, StatusCode::OK, "{}", linked.text);
    // O aporte compra hoje: a venda é hoje também, e o IR é o do ano de hoje.
    let today = prumo::domain::income::today_in_brazil(time::OffsetDateTime::now_utc());
    let year = today.year();
    let sold = post(
        router,
        &fam("/transactions"),
        json!({ "asset_id": w2, "kind": "sell", "trade_date": today.to_string(), "quantity": 10, "unit_price": 60 }),
    )
    .await;
    assert_eq!(sold.status, StatusCode::CREATED, "{}", sold.text);
    let sales = |body: &Value| -> Decimal {
        body["months"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|m| m["sales"].as_array().unwrap().iter())
            // Comprou e vendeu no mesmo dia: day trade.
            .map(|s| num(&s["common_sales"]) + num(&s["day_trade_sales"]))
            .sum()
    };
    let her_tax = get(router, &fam(&format!("/tax/months?year={year}"))).await;
    assert_eq!(her_tax.status, StatusCode::OK, "{}", her_tax.text);
    assert_eq!(her_tax.body["taxpayer"]["name"], "Ana");
    assert_eq!(sales(&her_tax.body), Decimal::from(600));
    let my_tax = get(router, &format!("/api/v1/tax/months?year={year}")).await;
    assert_eq!(my_tax.body["taxpayer"]["is_self"], true);
    assert_eq!(sales(&my_tax.body), Decimal::ZERO);

    // Saldo de antes do Prumo e IR retido: um de cada titular, lado a lado.
    for (base, loss) in [
        ("/api/v1".to_owned(), 100),
        (format!("/api/v1/portfolios/{family}"), 700),
    ] {
        let saved = put(
            router,
            &format!("{base}/tax/carryforward"),
            json!({ "year": 2026, "common_loss": loss }),
        )
        .await;
        assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
        let withheld = put(
            router,
            &format!("{base}/tax/withholding/{year}/{}", u8::from(today.month())),
            json!({ "amount": 0.03 }),
        )
        .await;
        assert!(withheld.status.is_success(), "{}", withheld.text);
    }
    assert_eq!(
        num(&get(router, "/api/v1/tax/carryforward").await.body["common_loss"]),
        Decimal::from(100)
    );
    assert_eq!(
        num(&get(router, &fam("/tax/carryforward")).await.body["common_loss"]),
        Decimal::from(700)
    );

    // Isolamento por id: o ativo da Ana não existe na carteira 1.
    let foreign = patch(
        router,
        &format!("/api/v1/assets/{w2}"),
        json!({ "display_name": "Outro nome" }),
    )
    .await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);
}
