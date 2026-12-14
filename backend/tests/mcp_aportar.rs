//! O cálculo do Aportar pelo MCP (docs/mcp.md, "Ferramentas"):
//! `plan_contribution` e `compare_paths` dão o mesmo número que `POST /plans`
//! e `POST /plans/paths` para a mesma entrada, só calculam (nada é gravado) e
//! recusam o que a rota recusa — "Todas", carteira ou objetivo de fora, valor
//! negativo —, com o motivo. Carteira, objetivos e proventos fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::mcp::*;
use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// `per_window` pagamentos de `amount` em cada uma de 6 janelas de 365 dias,
/// um por mês do calendário diferente (como em `tests/strategies.rs`).
async fn paid(db: &Database, symbol: &str, amount: Decimal, per_window: i64) {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    let gap = 12 / per_window;
    let day = today.day().min(28);
    let events = (0..6)
        .flat_map(|k| {
            (0..per_window).map(move |j| {
                let back = i32::try_from(gap * j).unwrap();
                let months = today.year() * 12 + i32::from(u8::from(today.month())) - 1 - back;
                let month = time::Month::try_from(u8::try_from(months.rem_euclid(12) + 1).unwrap())
                    .unwrap();
                let date =
                    time::Date::from_calendar_date(months.div_euclid(12), month, day).unwrap();
                DividendEvent {
                    ex_date: date - Duration::days(365 * k),
                    amount,
                }
            })
        })
        .collect();
    db.store
        .save_dividends(
            symbol,
            &DividendHistory {
                currency: "BRL".into(),
                events,
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

/// FIIs 14.200 (meta 40%), ações 10.000 (30%, com teto próprio de R$ 60),
/// renda fixa 10.000 (30%); um objetivo de renda de R$ 500 por mês e um de
/// ganhar do CDI. Devolve o id do objetivo de renda.
async fn portfolio(f: &Fixture) -> String {
    let goals = site(
        f,
        "PUT",
        "/api/v1/goals",
        Some(json!({ "targets": { "br_reits": 40, "br_stocks": 30, "fixed_income": 30 } })),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    add_by_app(
        f,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 100, "score_override": 8 }),
    )
    .await;
    add_by_app(
        f,
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 200, "score_override": 8,
                "ceiling": { "method": "manual", "value": 60 } }),
    )
    .await;
    add_by_app(
        f,
        json!({ "asset_class": "fixed_income", "display_name": "Tesouro Selic", "amount": 10000, "score_override": 5 }),
    )
    .await;
    let index = site(
        f,
        "POST",
        "/api/v1/benchmark-objectives",
        Some(json!({ "index_code": "cdi", "rule": "spread", "value": 2, "main_window": "12m" })),
    )
    .await;
    assert_eq!(index.status, StatusCode::CREATED, "{}", index.text);
    let objective = site(
        f,
        "POST",
        "/api/v1/objectives",
        Some(json!({ "kind": "monthly_income", "target": 500, "monthly_contribution": 1500 })),
    )
    .await;
    assert_eq!(objective.status, StatusCode::CREATED, "{}", objective.text);
    objective.body["id"].as_str().unwrap().to_owned()
}

/// A tela pede o plano.
async fn screen_plan(f: &Fixture, body: Value) -> Value {
    let reply = site(f, "POST", "/api/v1/plans", Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body
}

/// A tela pede o mesmo valor em cada caminho.
async fn screen_paths(f: &Fixture, body: Value) -> Value {
    let reply = site(f, "POST", "/api/v1/plans/paths", Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body
}

/// Uma lista sem o campo que só o assistente ganha.
fn without(list: &Value, key: &str) -> Vec<Value> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let mut entry = entry.clone();
            entry.as_object_mut().unwrap().remove(key);
            entry
        })
        .collect()
}

/// O plano do assistente é o da tela: os mesmos números, campo a campo.
fn same_plan(mcp: &Value, screen: &Value) {
    for key in [
        "amount",
        "invested",
        "change",
        "unallocated",
        "total_before",
        "total_after",
        "classes",
        "notices",
        "income",
        "goal_effect",
        "benchmark_effects",
    ] {
        assert_eq!(mcp[key], screen[key], "{key}: {mcp}");
    }
    for key in ["kind", "classes", "objective_id"] {
        assert_eq!(mcp["strategy"][key], screen["strategy"][key], "{key}");
    }
    let mine = mcp["items"].as_array().unwrap();
    let theirs = screen["items"].as_array().unwrap();
    assert_eq!(mine.len(), theirs.len(), "{mcp}");
    for (m, s) in mine.iter().zip(theirs) {
        for key in [
            "symbol",
            "asset_class",
            "quantity",
            "unit_price",
            "value",
            "divisible",
            "class_percent_after",
            "estimated_monthly_income",
            "price_references",
        ] {
            assert_eq!(m[key], s[key], "{key}: {m} x {s}");
        }
        assert_eq!(m["name"], s["display_name"]);
    }
    assert_eq!(
        without(&mcp["objective_effects"], "name"),
        screen["objective_effects"].as_array().unwrap().clone()
    );
    assert_eq!(
        mcp["study"].as_array().unwrap().len(),
        screen["study"].as_array().unwrap().len()
    );
    assert_eq!(mcp["calculation_only"], true);
}

/// Os caminhos do assistente são os da tela, cada um com o nome.
fn same_paths(mcp: &Value, screen: &Value) -> Vec<String> {
    assert_eq!(mcp["amount"], screen["amount"]);
    assert_eq!(
        without(&mcp["paths"], "name"),
        screen["paths"].as_array().unwrap().clone()
    );
    assert_eq!(mcp["calculation_only"], true);
    mcp["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_assistant_calculates_like_the_aportar() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    paid(&db, "KNRI11.SA", dec!(0.10), 12).await;
    paid(&db, "WEGE3.SA", dec!(0.25), 4).await;
    let income = portfolio(&f).await;
    let before = book(&f).await;

    // Pela meta da carteira: o plano da tela, com o teto e o caminho nomeados.
    let mcp = ok(&f, "plan_contribution", json!({ "amount": 1500 })).await;
    same_plan(&mcp, &screen_plan(&f, json!({ "amount": 1500 })).await);
    assert!(mcp["invested"].as_f64().unwrap() > 0.0, "{mcp}");
    assert!(!mcp["items"].as_array().unwrap().is_empty(), "{mcp}");
    assert!(mcp["goal_effect"]["distance_before"].is_number(), "{mcp}");
    assert!(mcp["goal_effect"]["distance_after"].is_number(), "{mcp}");
    assert_eq!(mcp["portfolio"]["name"], "Minha carteira");
    assert_eq!(mcp["strategy"]["name"], "Pela meta da carteira");
    assert_eq!(mcp["strategy"]["objective"], Value::Null);
    assert_eq!(mcp["benchmark_effects"].as_array().unwrap().len(), 1);
    assert!(mcp["note"]
        .as_str()
        .unwrap()
        .contains("register_contribution"));
    let effect = find(&mcp["objective_effects"], "objective_id", &income);
    assert_eq!(effect["name"], "Renda mensal (média)");

    // Direcionado às ações: o item com o símbolo, o mercado e o teto da pessoa.
    let directed = json!([{ "asset_class": "br_stocks", "share": 100 }]);
    let mcp = ok(
        &f,
        "plan_contribution",
        json!({ "amount": 1500, "strategy": "directed", "classes": directed }),
    )
    .await;
    same_plan(
        &mcp,
        &screen_plan(
            &f,
            json!({ "amount": 1500, "strategy": { "kind": "directed", "classes": directed } }),
        )
        .await,
    );
    assert_eq!(mcp["strategy"]["name"], "Direcionado a Ações Nacionais");
    let weg = find(&mcp["items"], "symbol", "WEGE3");
    assert_eq!(weg["market"], "b3");
    assert_eq!(weg["name"], "WEG");
    assert_eq!(weg["quantity"], 30.0);
    assert_eq!(weg["value"], 1500.0);
    assert_eq!(
        weg["ceiling"],
        json!({ "method": "manual", "value": 60.0, "unavailable_reason": null })
    );

    // Com o objetivo de renda (pelo nome, pelo tipo ou pelo id): quem não paga
    // provento fica fora, como na tela.
    let screen = screen_plan(
        &f,
        json!({ "amount": 1500, "strategy": { "kind": "balanced", "objective_id": income } }),
    )
    .await;
    for objective in ["Renda mensal (média)", "monthly_income", income.as_str()] {
        let mcp = ok(
            &f,
            "plan_contribution",
            json!({ "amount": 1500, "objective": objective }),
        )
        .await;
        same_plan(&mcp, &screen);
        assert_eq!(mcp["strategy"]["objective_id"], income.as_str());
        assert_eq!(mcp["strategy"]["objective"], "Renda mensal (média)");
        assert!(mcp["invested"].as_f64().unwrap() > 0.0, "{mcp}");
        assert!(mcp["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["asset_class"] != "fixed_income"));
    }

    // A cesta com as classes pedidas é a da tela; sem elas, a linha da cesta
    // do mesmo valor em cada caminho.
    let classes = json!([{ "asset_class": "br_reits", "share": 100 }]);
    let mcp = ok(
        &f,
        "plan_contribution",
        json!({ "amount": 1500, "strategy": "basket", "classes": classes }),
    )
    .await;
    same_plan(
        &mcp,
        &screen_plan(
            &f,
            json!({ "amount": 1500, "strategy": { "kind": "basket", "classes": classes } }),
        )
        .await,
    );
    assert_eq!(mcp["strategy"]["name"], "Cesta pelos seus critérios");
    let basket = ok(
        &f,
        "plan_contribution",
        json!({ "amount": 1500, "strategy": "basket" }),
    )
    .await;
    let paths = ok(&f, "compare_paths", json!({ "amount": 1500 })).await;
    let line = find(&paths["paths"], "name", "Cesta pelos seus critérios");
    assert_eq!(basket["strategy"]["classes"], line["strategy"]["classes"]);
    assert_eq!(basket["goal_effect"], line["goal_effect"]);

    // O mesmo valor em cada caminho: os da tela, na ordem do quadro.
    let names = same_paths(&paths, &screen_paths(&f, json!({ "amount": 1500 })).await);
    assert_eq!(
        names,
        [
            "Pela meta da carteira",
            "Direcionado a Ações Nacionais",
            "Direcionado a FIIs",
            "Direcionado a Renda Fixa",
            "Cesta pelos seus critérios",
        ]
    );
    let mix = json!([{ "asset_class": "br_reits", "share": 60 },
                     { "asset_class": "br_stocks", "share": 40 }]);
    let mcp = ok(
        &f,
        "compare_paths",
        json!({ "amount": 1500, "objective": "Renda mensal (média)", "mix": mix }),
    )
    .await;
    let names = same_paths(
        &mcp,
        &screen_paths(
            &f,
            json!({ "amount": 1500, "objective_id": income, "mix": mix }),
        )
        .await,
    );
    assert_eq!(
        names.last().unwrap(),
        "Direcionado: FIIs 60% · Ações Nacionais 40%"
    );
    assert_eq!(mcp["objective"]["id"], income.as_str());
    assert_eq!(mcp["objective"]["name"], "Renda mensal (média)");

    // O que a rota recusa, o assistente recusa, com o motivo.
    for tool in ["plan_contribution", "compare_paths"] {
        let negative = refused(&f, tool, json!({ "amount": -1 })).await;
        assert!(negative.contains("O valor do aporte"), "{negative}");
        let stranger = refused(
            &f,
            tool,
            json!({ "amount": 100, "objective": Uuid::new_v4().to_string() }),
        )
        .await;
        assert!(stranger.contains("não encontrado"), "{stranger}");
        assert!(stranger.contains("Renda mensal (média)"), "{stranger}");
        let all = refused(&f, tool, json!({ "amount": 100, "portfolio": "Todas" })).await;
        assert!(all.contains("uma carteira só"), "{all}");
    }
    let sum = refused(
        &f,
        "plan_contribution",
        json!({ "amount": 100, "strategy": "directed",
                "classes": [{ "asset_class": "br_reits", "share": 50 }] }),
    )
    .await;
    assert!(sum.contains("somam 50"), "{sum}");
    let unknown = refused(
        &f,
        "plan_contribution",
        json!({ "amount": 100, "strategy": "random" }),
    )
    .await;
    assert!(unknown.contains("Argumentos inválidos"), "{unknown}");

    // Outra pessoa: a carteira e o objetivo dela não são encontrados.
    let dir = tempfile_dir::Dir::new();
    let other = app(
        &db.store,
        "outra@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let theirs = post(
        &other.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100000 }),
    )
    .await;
    assert_eq!(theirs.status, StatusCode::CREATED, "{}", theirs.text);
    let their_objective = theirs.body["id"].as_str().unwrap();
    let their_portfolio = get(&other.router, "/api/v1/portfolios").await.body["portfolios"][0]
        ["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for tool in ["plan_contribution", "compare_paths"] {
        let objective = refused(
            &f,
            tool,
            json!({ "amount": 100, "objective": their_objective }),
        )
        .await;
        assert!(objective.contains("não encontrado"), "{objective}");
        let portfolio = refused(
            &f,
            tool,
            json!({ "amount": 100, "portfolio": their_portfolio }),
        )
        .await;
        assert!(portfolio.contains("não encontrada"), "{portfolio}");
    }

    // Com duas carteiras: sem dizer qual, recusa com o motivo e os nomes; o
    // objetivo de outra carteira da pessoa fica fora do alcance.
    let reserve = create_portfolio_by_site(&f, "Reserva").await;
    let elsewhere = site(
        &f,
        "POST",
        &format!("/api/v1/portfolios/{reserve}/objectives"),
        Some(json!({ "kind": "net_worth", "target": 50000 })),
    )
    .await;
    assert_eq!(elsewhere.status, StatusCode::CREATED, "{}", elsewhere.text);
    let elsewhere = elsewhere.body["id"].as_str().unwrap();
    for tool in ["plan_contribution", "compare_paths"] {
        let which = refused(&f, tool, json!({ "amount": 100 })).await;
        assert!(which.contains("uma carteira só"), "{which}");
        assert!(which.contains("Minha carteira, Reserva"), "{which}");
        let reach = refused(
            &f,
            tool,
            json!({ "amount": 100, "portfolio": "Minha carteira", "objective": elsewhere }),
        )
        .await;
        assert!(reach.contains("não encontrado"), "{reach}");
    }
    let chosen = ok(
        &f,
        "plan_contribution",
        json!({ "amount": 1500, "portfolio": "minha carteira" }),
    )
    .await;
    same_plan(&chosen, &screen_plan(&f, json!({ "amount": 1500 })).await);

    // Só leitura: nada mudou no livro, e as recusas ficaram no registro.
    assert_eq!(book(&f).await, before);
    let log = outcomes(&f).await;
    for code in [
        "ok",
        "refused_invalid",
        "refused_not_found",
        "refused_ambiguous",
    ] {
        assert!(log.iter().any(|o| o == code), "{code}: {log:?}");
    }
}

/// O livro e os aportes da pessoa, como a tela os lê.
async fn book(f: &Fixture) -> (Value, Value) {
    let transactions = site(f, "GET", "/api/v1/transactions", None).await;
    assert_eq!(transactions.status, StatusCode::OK, "{}", transactions.text);
    let contributions = site(f, "GET", "/api/v1/contributions", None).await;
    assert_eq!(
        contributions.status,
        StatusCode::OK,
        "{}",
        contributions.text
    );
    (transactions.body, contributions.body)
}

/// Uma carteira a mais da pessoa, pela tela. Devolve o id.
async fn create_portfolio_by_site(f: &Fixture, name: &str) -> String {
    let created = site(
        f,
        "POST",
        "/api/v1/portfolios",
        Some(json!({ "name": name })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}
