//! `get_income_history` e `get_income_projection` de ponta a ponta pelo MCP,
//! contra um Postgres de verdade: as duas leem o mesmo que as rotas da tela
//! (`/income/history`, `/income/heatmap`, `/income/yield-on-cost`,
//! `/income/goal`, `/income/projection`), os cortes (`periods`, `years`,
//! `limit`) e as recusas. Carteira, ativos e valores fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::mcp::*;
use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::income::today_in_brazil;
use prumo::domain::performance::months_before;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::OffsetDateTime;

/// O histórico de dividendos de um papel: um pagamento por mês nos últimos 12.
async fn dividends(db: &Database, symbol: &str, amount: rust_decimal::Decimal) {
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let history = DividendHistory {
        currency: "BRL".to_owned(),
        events: (1..=12)
            .map(|i| DividendEvent {
                ex_date: months_before(today, i),
                amount,
            })
            .collect(),
    };
    db.store
        .save_dividends(symbol, &history, OffsetDateTime::now_utc())
        .await
        .unwrap();
}

async fn seed(db: &Database, f: &Fixture) {
    dividends(db, "KNRI11.SA", dec!(1.10)).await;
    dividends(db, "FORT3.SA", dec!(0.30)).await;
    switch_on(f).await;
    let knri = add_by_app(
        f,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10, "average_price": 130 }),
    )
    .await;
    let fort = add_by_app(
        f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 4, "average_price": 20 }),
    )
    .await;
    for (asset, kind, offset, per_unit) in [
        (&knri, "reit_income", -420, 1.0),
        (&knri, "reit_income", -300, 1.1),
        (&knri, "reit_income", -200, 1.2),
        (&fort, "dividend", -100, 0.5),
        (&knri, "reit_income", -20, 1.3),
        (&knri, "reit_income", 12, 1.4),
    ] {
        let reply = site(
            f,
            "POST",
            "/api/v1/income",
            Some(json!({ "asset_id": asset, "kind": kind, "pay_date": day(offset), "amount_per_unit": per_unit })),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    }
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[tokio::test]
async fn the_history_reads_the_same_numbers_as_the_income_screens() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    seed(&db, &f).await;

    let all = ok(
        &f,
        "get_income_history",
        json!({ "parts": ["history", "rolling", "heatmap", "typical_months", "yield_on_cost", "goal"] }),
    )
    .await;
    assert_eq!(all["scope"], "all");

    let screen = site(&f, "GET", "/api/v1/income/history", None).await;
    assert_eq!(all["history"]["buckets"], screen.body["buckets"]);
    assert_eq!(all["history"]["groups"], screen.body["groups"]);
    assert_eq!(all["history"]["periods_cut"], false);

    let heat = site(&f, "GET", "/api/v1/income/heatmap", None).await;
    assert_eq!(all["heatmap"]["years"], heat.body["years"]);
    assert_eq!(all["heatmap"]["years_truncated"], false);

    let yoc = site(&f, "GET", "/api/v1/income/yield-on-cost", None).await;
    assert_eq!(all["yield_on_cost"]["portfolio"], yoc.body["portfolio"]);
    let payers = all["yield_on_cost"]["by_payer"].as_array().unwrap();
    assert_eq!(payers.len(), 2, "{all}");
    assert!(payers[0]["yield_on_cost"]["percent"].is_number());

    let typical = site(&f, "GET", "/api/v1/income/typical-months", None).await;
    assert_eq!(
        all["typical_months"]["assets"].as_array().unwrap().len(),
        typical.body["assets"].as_array().unwrap().len()
    );
    assert_eq!(all["typical_months"]["assets_truncated"], false);
    let first = &all["typical_months"]["assets"][0];
    assert_eq!(first["status"], "ok", "{all}");
    assert_eq!(first["months"].as_array().unwrap().len(), 12);

    // Os 12 meses móveis fecham com o recebido dos 12 meses do app.
    let points = all["rolling"]["points"].as_array().unwrap();
    assert!(!points.is_empty(), "{all}");
    let summary = site(&f, "GET", "/api/v1/income/summary", None).await;
    let last = points.last().unwrap()["total_12m"].as_f64().unwrap();
    let total_12m = summary.body["total_12m"].as_f64().unwrap();
    assert!((last - total_12m).abs() < 0.01, "{last} contra {total_12m}");

    assert!(all["goal"]["goal"].is_null());
    assert_eq!(all["goal"]["steps"], json!([]));
}

#[tokio::test]
async fn the_goal_and_the_default_parts() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    seed(&db, &f).await;
    let put = site(
        &f,
        "PUT",
        "/api/v1/income/goal",
        Some(json!({ "target": 500 })),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);

    let default = ok(&f, "get_income_history", json!({})).await;
    assert_eq!(
        keys(&default),
        [
            "goal",
            "history",
            "rolling",
            "scope",
            "today",
            "yield_on_cost"
        ]
    );
    // A meta é da carteira; "Todas" tem a sua, e a pessoa ainda não pôs.
    assert!(default["goal"]["goal"].is_null());
    let name = ok(&f, "get_portfolio", json!({})).await["portfolios"][0]["name"].clone();
    let default = ok(&f, "get_income_history", json!({ "portfolio": name })).await;
    let screen = site(&f, "GET", "/api/v1/income/goal", None).await;
    assert_eq!(default["goal"]["goal"], screen.body);
    assert_eq!(default["goal"]["goal"]["target"], 500.0);
    assert_eq!(default["goal"]["steps"].as_array().unwrap().len(), 1);

    let only_goal = ok(
        &f,
        "get_income_history",
        json!({ "parts": ["goal"], "portfolio": name }),
    )
    .await;
    assert_eq!(keys(&only_goal), ["goal", "scope", "today"]);
}

#[tokio::test]
async fn options_cut_the_answer_and_change_the_view() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    seed(&db, &f).await;
    // Uma parcela que cai daqui a mais de dois anos (provento pago em
    // parcelas): não pode empurrar a janela para o futuro nem trazer os meses
    // vazios até lá. Mais de dois, para sobrar um ano inteiro sem nada no meio
    // também em dezembro, quando o provento de daqui a 12 dias é do ano novo.
    let positions = site(&f, "GET", "/api/v1/portfolio", None).await;
    let knri = find(&positions.body["assets"], "symbol", "KNRI11")["id"].clone();
    let far = day(800);
    let parcel = site(
        &f,
        "POST",
        "/api/v1/income",
        Some(json!({ "asset_id": knri, "kind": "reit_income", "pay_date": far, "amount_per_unit": 0.5 })),
    )
    .await;
    assert_eq!(parcel.status, StatusCode::CREATED, "{}", parcel.text);

    let cut = ok(
        &f,
        "get_income_history",
        json!({ "parts": ["history", "rolling"], "periods": 2 }),
    )
    .await;
    let this_month = &day(0)[..7];
    let buckets = cut["history"]["buckets"].as_array().unwrap();
    let start = |b: &Value| b["start"].as_str().unwrap().to_owned();
    let past: Vec<String> = buckets
        .iter()
        .map(start)
        .filter(|s| s.as_str() <= this_month)
        .collect();
    assert_eq!(past.len(), 2, "{buckets:?}");
    assert_eq!(past[1], this_month, "a janela termina no mês de hoje");
    for bucket in buckets.iter().filter(|b| start(b).as_str() > this_month) {
        assert!(
            bucket["upcoming"].as_f64().unwrap() > 0.0,
            "mês futuro vazio: {bucket}"
        );
    }
    assert_eq!(start(buckets.last().unwrap()), &far[..7]);
    assert_eq!(cut["history"]["periods_cut"], true);
    assert_eq!(cut["rolling"]["points"].as_array().unwrap().len(), 2);

    let yearly = ok(
        &f,
        "get_income_history",
        json!({ "parts": ["history"], "interval": "year", "group": "asset", "value": "gross",
                "basis": "record", "limit": 1 }),
    )
    .await;
    let screen = site(
        &f,
        "GET",
        "/api/v1/income/history?interval=year&group=asset&value=gross&basis=record",
        None,
    )
    .await;
    assert_eq!(yearly["history"]["interval"], "year");
    assert_eq!(yearly["history"]["value"], "gross");
    // Os anos da tela, menos os futuros sem nada a receber (entre hoje e a
    // parcela distante).
    let screen_years: Vec<String> = screen.body["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| start(b).as_str() <= this_month || b["upcoming"].as_f64().unwrap() > 0.0)
        .map(start)
        .collect();
    let years: Vec<String> = yearly["history"]["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(start)
        .collect();
    assert_eq!(years, screen_years);
    assert!(years.len() < screen.body["buckets"].as_array().unwrap().len());
    assert_eq!(yearly["history"]["groups"].as_array().unwrap().len(), 1);
    assert_eq!(yearly["history"]["groups_truncated"], true);
    assert_eq!(yearly["history"]["groups_total"], 2);
    for bucket in yearly["history"]["buckets"].as_array().unwrap() {
        assert!(bucket["groups"].as_array().unwrap().len() <= 1);
    }

    let heat = ok(
        &f,
        "get_income_history",
        json!({ "parts": ["heatmap", "typical_months"], "years": 1, "limit": 1 }),
    )
    .await;
    assert_eq!(heat["heatmap"]["years"].as_array().unwrap().len(), 1);
    assert_eq!(heat["heatmap"]["years_truncated"], true);
    assert_eq!(
        heat["typical_months"]["assets"].as_array().unwrap().len(),
        1
    );
    assert_eq!(heat["typical_months"]["assets_truncated"], true);
}

#[tokio::test]
async fn the_history_of_an_empty_wallet_is_empty_and_bad_arguments_are_refused() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;
    let empty = ok(
        &f,
        "get_income_history",
        json!({ "parts": ["history", "rolling", "heatmap", "typical_months", "yield_on_cost", "goal"] }),
    )
    .await;
    assert_eq!(empty["history"]["buckets"], json!([]));
    assert_eq!(empty["rolling"]["points"], json!([]));
    assert_eq!(empty["heatmap"]["years"], json!([]));
    assert_eq!(empty["typical_months"]["assets"], json!([]));
    assert_eq!(empty["yield_on_cost"]["by_payer"], json!([]));

    for (arguments, expected) in [
        (json!({ "parts": [] }), "parts"),
        (json!({ "parts": ["nope"] }), "inválidos"),
        (json!({ "interval": "week" }), "inválidos"),
        (json!({ "periods": 0 }), "periods"),
        (json!({ "periods": 121 }), "periods"),
        (json!({ "years": 31 }), "years"),
        (json!({ "limit": 101 }), "limit"),
        (json!({ "portfolio": "Outra" }), "não encontrada"),
        (json!({ "extra": 1 }), "inválidos"),
    ] {
        let text = refused(&f, "get_income_history", arguments.clone()).await;
        assert!(text.contains(expected), "{arguments}: {text}");
    }
    let one = ok(&f, "get_portfolio", json!({})).await;
    let name = one["portfolios"][0]["name"].clone();
    let scoped = ok(
        &f,
        "get_income_history",
        json!({ "portfolio": name, "parts": ["goal"] }),
    )
    .await;
    assert_eq!(scoped["scope"]["name"], name);
}

#[tokio::test]
async fn the_projection_is_the_screen_projection_with_the_estimate_warning() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    seed(&db, &f).await;

    let projection = ok(&f, "get_income_projection", json!({})).await;
    let screen = site(&f, "GET", "/api/v1/income/projection", None).await;
    assert_eq!(screen.status, StatusCode::OK, "{}", screen.text);
    assert_eq!(projection["months"], screen.body["months"]);
    assert_eq!(projection["totals"], screen.body["totals"]);
    assert_eq!(projection["groups"], screen.body["groups"]);
    assert_eq!(projection["premises"], screen.body["premises"]);
    assert_eq!(projection["months"].as_array().unwrap().len(), 12);
    assert_eq!(projection["estimate"], true);
    assert!(projection["note"].as_str().unwrap().contains("Estimativa"));
    assert_eq!(projection["scope"], "all");
    assert_eq!(projection["assets_truncated"], false);
    assert_eq!(projection["assets_total"], 2, "{projection}");

    let long = ok(
        &f,
        "get_income_projection",
        json!({ "months": 24, "spread": 4, "cdi": "10.5", "ipca": 4, "limit": 1 }),
    )
    .await;
    let screen = site(
        &f,
        "GET",
        "/api/v1/income/projection?months=24&spread=4&cdi=10.5&ipca=4",
        None,
    )
    .await;
    assert_eq!(long["totals"], screen.body["totals"]);
    assert_eq!(long["months"].as_array().unwrap().len(), 24);
    assert_eq!(long["premises"]["spread_source"], "informed");
    assert_eq!(long["assets"].as_array().unwrap().len(), 1);
    assert_eq!(long["assets_truncated"], true);
    // O ativo que fica é o que mais rende no cenário base.
    let best = screen.body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["totals"]["base"].as_f64().unwrap())
        .fold(f64::MIN, f64::max);
    assert_eq!(long["assets"][0]["totals"]["base"].as_f64().unwrap(), best);
}

#[tokio::test]
async fn the_projection_refuses_bad_arguments() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;
    for (arguments, expected) in [
        (json!({ "months": 13 }), "12 ou 24"),
        (json!({ "spread": 21 }), "spread"),
        (json!({ "cdi": 51 }), "cdi"),
        (json!({ "ipca": -11 }), "ipca"),
        (json!({ "limit": 0 }), "limit"),
        (json!({ "portfolio": "Outra" }), "não encontrada"),
        (json!({ "nope": 1 }), "inválidos"),
    ] {
        let text = refused(&f, "get_income_projection", arguments.clone()).await;
        assert!(text.contains(expected), "{arguments}: {text}");
    }
    let empty = ok(&f, "get_income_projection", json!({})).await;
    assert_eq!(empty["assets"], json!([]));
}
