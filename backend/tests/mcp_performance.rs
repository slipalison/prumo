//! `get_performance`, `get_risk` e `get_analysis` de ponta a ponta pelo MCP,
//! contra um Postgres de verdade: os números são os mesmos das rotas das
//! páginas (`/performance`, `/risk`, `/analysis`), as séries vêm amostradas, as
//! listas cortadas e as recusas claras. Carteira, tickers e preços fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::mcp::{add_by_app, fixture, ok, refused, site, switch_on, Fixture, EMAIL};
use common::{database, Database};
use prumo::domain::performance::Quota;
use prumo::domain::portfolio::PortfolioId;
use prumo::history::{IndexCode, Series};
use prumo::performance::local_date;
use prumo::store::Snapshot;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Duration, OffsetDateTime, Weekday};

fn dec(value: f64) -> Decimal {
    Decimal::from_f64(value).unwrap().round_dp(8)
}

fn weekdays(from: Date, to: Date) -> Vec<Date> {
    let mut out = Vec::new();
    let mut d = from;
    while d <= to {
        if !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday) {
            out.push(d);
        }
        d = d.next_day().unwrap();
    }
    out
}

/// Um passeio fixo e determinístico: sobe e desce em ondas.
fn wave(days: usize, base: f64, amp: f64, phase: f64) -> Vec<f64> {
    (0..days)
        .map(|i| base * (1.0 + amp * ((i as f64) / 9.0 + phase).sin() + 0.0004 * i as f64))
        .collect()
}

fn series(calendar: &[Date], levels: &[f64]) -> Series {
    calendar
        .iter()
        .zip(levels)
        .map(|(d, v)| (*d, dec(*v)))
        .collect()
}

async fn seed(db: &Database, f: &Fixture) {
    for body in [
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 20 }),
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 5 }),
    ] {
        add_by_app(f, body).await;
    }
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let today = local_date(OffsetDateTime::now_utc());
    let calendar = weekdays(today - Duration::days(420), today - Duration::days(1));
    let days = calendar.len();
    db.store
        .upsert_index(
            IndexCode::Ibov,
            &series(&calendar, &wave(days, 120_000.0, 0.03, 0.0)),
        )
        .await
        .unwrap();
    for (symbol, base, phase) in [
        ("WEGE3.SA", 40.0, 0.5),
        ("KNRI11.SA", 150.0, 1.5),
        ("FORT3.SA", 12.0, 2.5),
    ] {
        db.store
            .insert_prices(symbol, &series(&calendar, &wave(days, base, 0.05, phase)))
            .await
            .unwrap();
    }
    // Uma foto por dia corrido, o valor subindo devagar.
    let first = today - Duration::days(400);
    let mut photos = Vec::new();
    let mut date = first;
    let mut level = 1.0;
    while date < today {
        level *= 1.0 + 0.0003 + 0.002 * ((date.ordinal() as f64) / 5.0).sin();
        photos.push(Snapshot {
            date,
            market_value: dec(10_000.0 * level),
            net_flow: if date == first { dec!(10000) } else { dec!(0) },
            income: dec!(0),
            purchase_cost: dec!(0),
            quota: Quota {
                quotas: dec!(10000),
                value: dec(level),
            },
            positions: Vec::new(),
            taken_at: OffsetDateTime::now_utc(),
        });
        date = date.next_day().unwrap();
    }
    db.store
        .replace_snapshots(PortfolioId(user), Some(first), first, &photos)
        .await
        .unwrap();
}

async fn setup() -> (Database, Fixture) {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;
    seed(&db, &f).await;
    (db, f)
}

async fn page(f: &Fixture, uri: &str) -> Value {
    let reply = site(f, "GET", uri, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body
}

fn len(value: &Value) -> usize {
    value.as_array().unwrap_or_else(|| panic!("{value}")).len()
}

#[tokio::test]
async fn performance_matches_the_pages_and_is_sampled() {
    let (_db, f) = setup().await;
    let app = page(&f, "/api/v1/performance?period=all").await;
    let worth_app = page(&f, "/api/v1/history/net-worth?period=all").await;
    let classes_app = page(&f, "/api/v1/performance/classes?period=all").await;
    let share_app = page(&f, "/api/v1/performance/attribution?period=all").await;

    let read = ok(&f, "get_performance", json!({ "period": "all" })).await;
    assert_eq!(read["scope"], "all");
    assert_eq!(read["period"], "all");
    assert_eq!(read["return_percent"], app["return_percent"]);
    assert_eq!(read["window"], app["window"]);
    assert_eq!(read["summary"], app["summary"]);
    assert_eq!(read["benchmarks"], app["benchmarks"]);
    assert_eq!(len(&read["benchmarks"]), 4);
    assert_eq!(read["net_worth"]["summary"], worth_app["summary"]);
    assert_eq!(read["classes"], classes_app["classes"]);
    assert_eq!(read["attribution"]["total_pp"], share_app["total_pp"]);
    assert_eq!(read["attribution"]["classes"], share_app["classes"]);
    assert_eq!(read["attribution"]["assets_truncated"], false);

    // A série do patrimônio vai por mês e termina no mesmo ponto da tela.
    let points = read["net_worth"]["points"].as_array().unwrap();
    assert!(points.len() <= 36 && points.len() > 5, "{}", points.len());
    let months: Vec<&str> = points
        .iter()
        .map(|p| &p["date"].as_str().unwrap()[..7])
        .collect();
    let mut unique = months.clone();
    unique.dedup();
    assert_eq!(months, unique);
    let app_points = worth_app["points"].as_array().unwrap();
    assert!(app_points.len() > points.len());
    assert_eq!(
        points.last().unwrap()["market_value"],
        app_points.last().unwrap()["market_value"]
    );
    assert!(len(&read["years"]) >= 1);
    assert_eq!(read["years_total"], len(&read["years"]));

    // Cortes: poucos pontos, partes escolhidas, índices escolhidos.
    let small = ok(
        &f,
        "get_performance",
        json!({ "period": "all", "net_worth_points": 4, "curve_points": 3,
                "sections": ["curve", "net_worth"], "benchmarks": ["ibov"] }),
    )
    .await;
    // Um ponto só não desenha curva: vale 2, com as duas pontas.
    let one = ok(
        &f,
        "get_performance",
        json!({ "period": "all", "curve_points": 1, "net_worth_points": 1,
                "sections": ["curve", "net_worth"] }),
    )
    .await;
    assert_eq!(len(&one["curve"]), 2);
    assert_eq!(one["curve_sampled"], true);
    assert_eq!(len(&one["net_worth"]["points"]), 2);
    assert_eq!(len(&small["net_worth"]["points"]), 4);
    assert_eq!(small["net_worth"]["points_sampled"], true);
    assert_eq!(len(&small["curve"]), 3);
    assert_eq!(small["curve_sampled"], true);
    assert_eq!(len(&small["benchmarks"]), 1);
    assert!(small.get("classes").is_none() && small.get("years").is_none());
    let no_index = ok(&f, "get_performance", json!({ "benchmarks": [] })).await;
    assert_eq!(len(&no_index["benchmarks"]), 0);
    let first = ok(&f, "get_performance", json!({ "assets_limit": 2 })).await;
    assert!(len(&first["attribution"]["assets"]) <= 2);
}

#[tokio::test]
async fn performance_by_portfolio_and_refusals() {
    let (_db, f) = setup().await;
    let alone = ok(
        &f,
        "get_performance",
        json!({ "portfolio": "minha CARTEIRA" }),
    )
    .await;
    assert_ne!(alone["scope"], "all");
    assert!(refused(&f, "get_performance", json!({ "period": "10y" }))
        .await
        .contains("periodo"));
    assert!(
        refused(&f, "get_performance", json!({ "benchmarks": ["xyz"] }))
            .await
            .contains("Indice desconhecido")
    );
    assert!(refused(&f, "get_performance", json!({ "sections": ["x"] }))
        .await
        .contains("Parte desconhecida"));
    assert!(refused(&f, "get_performance", json!({ "years_limit": 0 }))
        .await
        .contains("years_limit"));
    assert!(
        refused(&f, "get_performance", json!({ "portfolio": "Nenhuma" }))
            .await
            .contains("Nenhuma")
    );
    refused(&f, "get_performance", json!({ "bogus": 1 })).await;
}

#[tokio::test]
async fn risk_matches_the_page_with_limits_and_an_optional_matrix() {
    let (_db, f) = setup().await;
    let app = page(&f, "/api/v1/risk?window=12m").await;
    let together = page(&f, "/api/v1/risk/diversification").await;

    let read = ok(&f, "get_risk", json!({})).await;
    assert_eq!(read["window"], "12m");
    assert_eq!(read["portfolio"], app["portfolio"]);
    assert_eq!(read["benchmark"], app["benchmark"]);
    assert_eq!(read["trading_days"], app["trading_days"]);
    assert_eq!(read["assets_total"], len(&app["assets"]));
    assert_eq!(
        read["correlation_by_window"].as_array().unwrap().len(),
        together["windows"].as_array().unwrap().len()
    );
    assert!(read.get("matrix").is_none());
    assert!(len(&read["drawdown_series"]["points"]) <= 24);
    assert!(read["drawdown_series"]["sampled"].is_boolean());
    // De onde vem: do que mais pesa no risco para o que menos.
    let shares: Vec<f64> = read["assets"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["risk_share_percent"].as_f64())
        .collect();
    assert!(shares.windows(2).all(|w| w[0] >= w[1]), "{shares:?}");

    let wide = ok(
        &f,
        "get_risk",
        json!({ "window": "6m", "include_matrix": true, "matrix_assets": 2,
                "assets_limit": 1, "pairs_limit": 1, "curve_points": 5 }),
    )
    .await;
    assert_eq!(wide["window"], "6m");
    assert_eq!(len(&wide["assets"]), 1);
    assert!(len(&wide["together_pairs"]) <= 1);
    assert!(len(&wide["drawdown_series"]["points"]) <= 5);
    let matrix = &wide["matrix"];
    assert!(len(&matrix["assets"]) <= 2);
    assert_eq!(len(&matrix["values"]), len(&matrix["assets"]));

    assert!(refused(&f, "get_risk", json!({ "window": "5y" }))
        .await
        .contains("janela"));
    assert!(refused(
        &f,
        "get_risk",
        json!({ "include_matrix": true, "matrix_assets": 99 })
    )
    .await
    .contains("matrix_assets"));
    assert!(refused(&f, "get_risk", json!({ "pairs_limit": 6 }))
        .await
        .contains("pairs_limit"));
    refused(&f, "get_risk", json!({ "portfolio": "Nenhuma" })).await;
}

#[tokio::test]
async fn analysis_matches_the_page_without_the_reference_tables() {
    let (_db, f) = setup().await;
    let app = page(&f, "/api/v1/analysis").await;

    let read = ok(&f, "get_analysis", json!({})).await;
    assert_eq!(read["scope"], "all");
    assert_eq!(read["attention_count"], app["attention_count"]);
    assert_eq!(read["total_value"], app["total_value"]);
    // O mesmo da tela, com o total e a marca de corte que a tool acrescenta.
    let mut dimensions = read["dimensions"].clone();
    for rule in dimensions
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|d| d["rules"].as_array_mut().unwrap().iter_mut())
    {
        if let Some(detail) = rule["detail"].as_object_mut() {
            detail.retain(|k, _| !k.ends_with("_total") && !k.ends_with("_truncated"));
        }
    }
    assert_eq!(dimensions, app["dimensions"]);
    let warnings = &read["dimensions"][0]["rules"][0]["detail"];
    assert_eq!(warnings["warnings_total"], len(&warnings["warnings"]));
    assert_eq!(warnings["warnings_truncated"], false);
    assert_eq!(read["profile"], app["profile"]);
    assert!(read.get("references").is_none() && read.get("sources").is_none());
    assert_eq!(
        read["attention"]["items_total"],
        len(&app["attention"]["items"])
    );
    // Os limites em vigor vêm em cada regra.
    let rule = &read["dimensions"][0]["rules"][0];
    assert!(rule.get("threshold").is_some() && rule.get("default_threshold").is_some());

    let cut = ok(
        &f,
        "get_analysis",
        json!({ "attention_limit": 1, "highlights_limit": 1 }),
    )
    .await;
    assert!(len(&cut["attention"]["items"]) <= 1);
    assert!(len(&cut["highlights"]["price_12m"]["best"]) <= 1);
    assert!(
        refused(&f, "get_analysis", json!({ "attention_limit": 101 }))
            .await
            .contains("attention_limit")
    );
    assert!(
        refused(&f, "get_analysis", json!({ "highlights_limit": 4 }))
            .await
            .contains("highlights_limit")
    );
}

#[tokio::test]
async fn an_empty_portfolio_answers_with_empty_lists() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;
    let performance = ok(&f, "get_performance", json!({})).await;
    assert!(performance["return_percent"].is_null());
    assert_eq!(len(&performance["net_worth"]["points"]), 0);
    assert_eq!(len(&performance["classes"]), 0);
    let risk = ok(&f, "get_risk", json!({ "include_matrix": true })).await;
    assert_eq!(risk["assets_total"], 0);
    assert_eq!(len(&risk["matrix"]["assets"]), 0);
    let analysis = ok(&f, "get_analysis", json!({})).await;
    assert_eq!(analysis["attention"]["items_total"], 0);
}
