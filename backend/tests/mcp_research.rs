//! `get_composition`, `get_results`, `compare_assets` e o acréscimo de
//! `get_asset_profile` (referências de preço e cadastro) de ponta a ponta pelo
//! MCP, contra um Postgres de verdade: cada número confere com a rota da tela
//! sobre os mesmos dados; as recusas (argumento inválido, carteira que não
//! existe, ativo fora do universo, limite fora da faixa); a lista vazia e o
//! corte. Ativos, preços e carteira são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use common::database;
use common::mcp::{
    add_by_app, fixture, fixture_with_history, ok, refused, site, switch_on, Fixture,
};
use prumo::config::Secret;
use prumo::domain::fundamentals::{
    Column, Filing, FilingKind, Line, Position as HoldingPosition, Registration,
    Scope as FilingScope, ShareKind, Statement,
};
use prumo::domain::performance::{Position, Quota};
use prumo::domain::portfolio::PortfolioId;
use prumo::fundamentals::b3::IssuerInfo;
use prumo::fundamentals::download::Validators;
use prumo::fundamentals::reference::{
    CapitalRow, DeclaredStake, HolderPosition, ReferenceForm, TickerRow,
};
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::quotes::Quote;
use prumo::sec::client::Bases;
use prumo::sec::SecService;
use prumo::store::Snapshot;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Um papel no universo da B3 (o rastreador), como o resto dos testes do MCP.
async fn screen(url: &str, symbol: &str, kind: &str) {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
         values ($1, $2, substr($1, 1, 4), 'BR' || $1, 'Empresa Ficticia', 10, current_date, 30, now())",
    )
    .bind(symbol)
    .bind(kind)
    .execute(&pool)
    .await
    .unwrap();
}

/// A cotação guardada de um papel da B3 (o que a carteira lê).
async fn quote(db: &common::Database, symbol: &str, price: Decimal) {
    db.store
        .upsert_quote(
            &Quote {
                symbol: format!("{symbol}.SA"),
                price,
                currency: "BRL".into(),
                name: Some("Empresa Ficticia".into()),
                traded_at: Some(OffsetDateTime::now_utc()),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

fn num(value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(s) => s.parse().unwrap(),
        other => panic!("não é número: {other}"),
    }
}

fn close(a: &Value, b: &Value) -> bool {
    (num(a) - num(b)).abs() < 1e-6
}

fn find<'a>(list: &'a Value, key: &str, value: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|item| item[key] == value)
        .unwrap_or_else(|| panic!("{value} não está em {list}"))
}

async fn screen_get(f: &Fixture, uri: &str) -> Value {
    let reply = site(f, "GET", uri, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
    reply.body
}

/// O último dia do mês anterior ao de hoje (uma foto de fim de mês dentro dos
/// 12 meses da tela).
fn last_month_end() -> Date {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    today.replace_day(1).unwrap() - Duration::days(1)
}

fn snapshot(date: Date, positions: Vec<Position>) -> Snapshot {
    let market_value: Decimal = positions.iter().map(Position::value).sum();
    Snapshot {
        date,
        market_value,
        net_flow: Decimal::ZERO,
        income: Decimal::ZERO,
        purchase_cost: Decimal::ZERO,
        quota: Quota {
            quotas: market_value,
            value: Decimal::ONE,
        },
        positions,
        taken_at: OffsetDateTime::now_utc(),
    }
}

fn quoted(asset_id: &str, quantity: Decimal, price: Decimal) -> Position {
    Position {
        asset_id: Uuid::parse_str(asset_id).unwrap(),
        by_value: false,
        quantity,
        unit_price: Some(price),
    }
}

#[tokio::test]
async fn composition_reads_the_same_numbers_as_the_screen() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;

    // Carteira vazia: nada para contar, sem erro.
    let empty = ok(&f, "get_composition", json!({})).await;
    assert_eq!(empty["scope"], "all");
    assert_eq!(empty["assets"], json!([]));
    assert_eq!(empty["assets_total"], 0);
    assert_eq!(empty["truncated"], false);
    assert_eq!(empty["concentration"]["count"], 0);
    assert_eq!(empty["positions"]["measured"], 0);
    assert_eq!(empty["goal_history"]["months"], json!([]));

    let goals = site(
        &f,
        "PUT",
        "/api/v1/goals",
        Some(json!({ "targets": { "br_stocks": 60, "br_reits": 40 } })),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    let limit = site(
        &f,
        "PUT",
        "/api/v1/settings/allocation",
        Some(json!({ "max_asset_percent": 40 })),
    )
    .await;
    assert_eq!(limit.status, StatusCode::OK, "{}", limit.text);
    for (symbol, kind) in [
        ("FORT3", "stock"),
        ("BETA3", "stock"),
        ("GAMA3", "stock"),
        ("FAKE11", "fund"),
    ] {
        screen(&db.url, symbol, kind).await;
    }
    let fort = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 10, "average_price": 8 }),
    )
    .await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "BETA3", "quantity": 5, "average_price": 12 }),
    )
    .await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "GAMA3", "quantity": 3, "average_price": 10 }),
    )
    .await;
    let fake = add_by_app(
        &f,
        json!({ "asset_class": "br_reits", "symbol": "FAKE11", "quantity": 10, "average_price": 100 }),
    )
    .await;
    // Cadastrado sem quantidade: abre a classe na tela, mas não é ativo que a
    // pessoa tem, e a Composição não o conta.
    screen(&db.url, "DELT3", "stock").await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "DELT3", "quantity": 0 }),
    )
    .await;
    quote(&db, "FORT3", dec!(10)).await;
    quote(&db, "BETA3", dec!(10)).await;
    quote(&db, "FAKE11", dec!(95)).await;

    let tool = ok(&f, "get_composition", json!({})).await;
    let portfolio = screen_get(&f, "/api/v1/portfolio").await;

    // O retrato de hoje: o mesmo total e as mesmas classes da tela.
    assert!(close(&tool["total_value"], &portfolio["total_value"]));
    assert!(close(&tool["total_value"], &json!(1100)));
    assert_eq!(tool["has_targets"], true);
    for class in portfolio["classes"].as_array().unwrap() {
        if class["asset_count"] == 0 && num(&class["target_percent"]) == 0.0 {
            continue;
        }
        let mine = find(
            &tool["classes"],
            "asset_class",
            class["asset_class"].as_str().unwrap(),
        );
        for key in ["current_value", "current_percent", "target_percent"] {
            assert!(close(&mine[key], &class[key]), "{key}: {mine} × {class}");
        }
        let registered_only = u64::from(class["asset_class"] == "br_stocks");
        assert_eq!(
            mine["asset_count"].as_u64().unwrap() + registered_only,
            class["asset_count"].as_u64().unwrap(),
            "{mine} × {class}"
        );
    }
    let stocks = find(&tool["classes"], "asset_class", "br_stocks");
    assert!(close(
        &stocks["gap_percent"],
        &json!(num(&stocks["current_percent"]) - 60.0)
    ));
    assert_eq!(stocks["sectors_total"], 1);
    assert_eq!(stocks["sectors_truncated"], false);
    let sectors = stocks["sectors"].as_array().unwrap();
    let in_sectors: usize = sectors
        .iter()
        .map(|s| s["assets"].as_array().unwrap().len())
        .sum();
    assert_eq!(
        in_sectors, 2,
        "GAMA3 sem cotação não entra nos setores: {sectors:?}"
    );
    assert_eq!(stocks["asset_count"], 3, "DELT3 sem quantidade não conta");

    // Os ativos pelo peso, a concentração com o limite da pessoa.
    assert_eq!(tool["assets"][0]["symbol"], "FAKE11");
    assert!(close(&tool["assets"][0]["percent"], &json!(86.36)));
    assert_eq!(tool["assets_total"], 3);
    let concentration = &tool["concentration"];
    assert_eq!(concentration["largest"], "FAKE11");
    assert!(close(&concentration["largest_percent"], &json!(86.36)));
    assert!(close(&concentration["max_asset_percent"], &json!(40)));
    assert_eq!(concentration["above_limit"][0]["symbol"], "FAKE11");
    assert_eq!(concentration["above_limit"].as_array().unwrap().len(), 1);

    // Lucro e prejuízo desde o preço médio, com o sem-cotação à parte.
    assert_eq!(
        tool["positions"]["counts"],
        json!({ "profit": 1, "loss": 2, "flat": 0, "no_cost": 0, "no_price": 1 })
    );
    assert_eq!(tool["positions"]["largest_gains"][0]["symbol"], "FORT3");
    assert!(close(
        &tool["positions"]["largest_gains"][0]["return_percent"],
        &json!(25)
    ));
    assert!(close(
        &tool["positions"]["largest_gains"][0]["unrealized_gain"],
        &json!(20)
    ));
    assert_eq!(tool["positions"]["largest_losses"][0]["symbol"], "BETA3");
    let screen_fort = find(&portfolio["assets"], "symbol", "FORT3");
    assert!(close(&screen_fort["return_percent"], &json!(25)));

    // A distância da meta mês a mês, como `/history/allocation`.
    let id = tool["portfolios"][0]["id"].as_str().unwrap();
    let month = last_month_end();
    db.store
        .replace_snapshots(
            PortfolioId(Uuid::parse_str(id).unwrap()),
            None,
            month - Duration::days(40),
            &[snapshot(
                month,
                vec![
                    quoted(&fort, dec!(10), dec!(9)),
                    quoted(&fake, dec!(1), dec!(10)),
                ],
            )],
        )
        .await
        .unwrap();
    let tool = ok(&f, "get_composition", json!({ "period": "12m" })).await;
    let history = screen_get(&f, "/api/v1/history/allocation?period=12m").await;
    let months = tool["goal_history"]["months"].as_array().unwrap();
    let points = history["points"].as_array().unwrap();
    assert_eq!(months.len(), points.len());
    assert_eq!(months.len(), 1);
    assert_eq!(months[0]["date"], points[0]["date"]);
    assert_eq!(months[0]["date"], month.to_string());
    for class in points[0]["classes"].as_array().unwrap() {
        let mine = find(
            &months[0]["classes"],
            "asset_class",
            class["asset_class"].as_str().unwrap(),
        );
        assert!(close(&mine["percent"], &class["percent"]));
        assert!(close(&mine["target_percent"], &class["target_percent"]));
    }
    assert!(
        close(&months[0]["classes"][0]["percent"], &json!(90))
            || close(&months[0]["classes"][1]["percent"], &json!(90))
    );
    assert!(close(&months[0]["summed_distance"], &json!(30)));
    assert_eq!(tool["goal_history"]["has_targets"], history["has_targets"]);

    // Pela carteira com o nome, e o corte da lista.
    let name = tool["portfolios"][0]["name"]
        .as_str()
        .unwrap()
        .to_lowercase();
    let named = ok(
        &f,
        "get_composition",
        json!({ "portfolio": name, "limit": 1 }),
    )
    .await;
    assert_eq!(named["scope"]["id"], id);
    assert_eq!(named["assets"].as_array().unwrap().len(), 1);
    assert_eq!(named["truncated"], true);
    assert!(close(&named["total_value"], &tool["total_value"]));

    for bad in [
        json!({ "limit": 0 }),
        json!({ "limit": 101 }),
        json!({ "period": "10y" }),
        json!({ "portfolio": "Carteira que não existe" }),
        json!({ "extra": 1 }),
    ] {
        refused(&f, "get_composition", bad).await;
    }

    // Duas carteiras: em "Todas" não há meta nem distância, como no histórico.
    let second = site(
        &f,
        "POST",
        "/api/v1/portfolios",
        Some(json!({ "name": "Segunda fictícia" })),
    )
    .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text);
    let all = ok(&f, "get_composition", json!({})).await;
    assert_eq!(all["has_targets"], false);
    assert_eq!(all["concentration"]["max_asset_percent"], Value::Null);
    for class in all["classes"].as_array().unwrap() {
        assert_eq!(class["target_percent"], Value::Null, "{class}");
        assert_eq!(class["gap_percent"], Value::Null, "{class}");
    }
    let one = ok(&f, "get_composition", json!({ "portfolio": id })).await;
    let stocks = find(&one["classes"], "asset_class", "br_stocks");
    assert!(close(&stocks["target_percent"], &json!(60)));
    assert!(!stocks["gap_percent"].is_null());
}

#[tokio::test]
async fn results_read_the_same_list_and_history_as_the_screen() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;

    let empty = ok(&f, "get_results", json!({})).await;
    assert_eq!(empty["assets"], json!([]));
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["truncated"], false);

    for (symbol, kind) in [("FORT3", "stock"), ("FAKE11", "fund"), ("LONG3", "stock")] {
        screen(&db.url, symbol, kind).await;
    }
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 10, "average_price": 8 }),
    )
    .await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_reits", "symbol": "FAKE11", "quantity": 10, "average_price": 100 }),
    )
    .await;
    quote(&db, "FORT3", dec!(10)).await;
    quote(&db, "FAKE11", dec!(95)).await;

    // A lista: um item por ativo da carteira, como a tela.
    let tool = ok(&f, "get_results", json!({})).await;
    let page = screen_get(&f, "/api/v1/results").await;
    let mine = tool["assets"].as_array().unwrap();
    let theirs = page["assets"].as_array().unwrap();
    assert_eq!(mine.len(), theirs.len());
    assert_eq!(tool["total"], theirs.len());
    for (a, b) in mine.iter().zip(theirs) {
        assert_eq!(a["symbol"], b["symbol"]);
        assert_eq!(a["kind"], b["kind"]);
        assert_eq!(a["reason"], b["reason"]);
        assert_eq!(a["weight"].is_null(), b["weight"].is_null());
        if !a["weight"].is_null() {
            assert!(close(&a["weight"], &b["weight"]));
        }
    }
    let cut = ok(&f, "get_results", json!({ "limit": 1 })).await;
    assert_eq!(cut["assets"].as_array().unwrap().len(), 1);
    assert_eq!(cut["truncated"], true);

    // Um ativo da carteira: o histórico da rota da Página do ativo.
    let fort = ok(&f, "get_results", json!({ "symbol": "fort3" })).await;
    let history = screen_get(
        &f,
        "/api/v1/fundamentals/history?symbol=FORT3&class=br_stocks",
    )
    .await;
    assert_eq!(fort["symbol"], "FORT3");
    assert_eq!(fort["market"], "b3");
    assert_eq!(fort["asset_class"], "br_stocks");
    assert_eq!(fort["in_portfolio"], true);
    assert_eq!(fort["quarterly"]["symbol"], "FORT3");
    assert_eq!(fort["history_kind"], history["kind"]);
    assert_eq!(fort["history"]["reason"], history["reason"]);
    assert_eq!(fort["properties"], Value::Null);

    // Um FII: os imóveis pela rota, ou null quando ela ainda não tem.
    let fund = ok(&f, "get_results", json!({ "symbol": "FAKE11" })).await;
    assert_eq!(fund["asset_class"], "br_reits");
    let properties = site(&f, "GET", "/api/v1/funds/FAKE11/properties", None).await;
    if properties.status == StatusCode::NOT_FOUND {
        assert_eq!(fund["properties"], Value::Null);
    } else {
        assert_eq!(fund["properties"]["status"], properties.body["status"]);
    }
    assert!(!fund.to_string().contains("cnpj"));

    // Fora da carteira, mas no universo.
    let outside = ok(&f, "get_results", json!({ "symbol": "LONG3" })).await;
    assert_eq!(outside["in_portfolio"], false);
    assert_eq!(outside["quarterly"], Value::Null);

    assert!(refused(&f, "get_results", json!({ "symbol": "ZZZZ3" }))
        .await
        .contains("universo"));
    for bad in [
        json!({ "limit": 0 }),
        json!({ "limit": 61 }),
        json!({ "symbol": "FORT3", "years": 0 }),
        json!({ "symbol": "FORT3", "years": 21 }),
        json!({ "symbol": "FORT3", "market": "lua" }),
        json!({ "portfolio": "Carteira que não existe" }),
    ] {
        refused(&f, "get_results", bad).await;
    }
}

/// Séries em memória para o comparador.
#[derive(Default)]
struct FakeHistory {
    closes: Mutex<HashMap<String, Series>>,
    indexes: Mutex<HashMap<IndexCode, Series>>,
}

fn window(series: Option<&Series>, from: Date, to: Date) -> Series {
    series
        .map(|s| {
            s.iter()
                .filter(|(d, _)| *d >= from && *d <= to)
                .copied()
                .collect()
        })
        .unwrap_or_default()
}

#[async_trait]
impl HistoryProvider for FakeHistory {
    async fn index(&self, code: IndexCode, from: Date, to: Date) -> Result<Series, HistoryError> {
        Ok(window(self.indexes.lock().unwrap().get(&code), from, to))
    }

    async fn closes(&self, symbol: &str, from: Date, to: Date) -> Result<Series, HistoryError> {
        Ok(window(self.closes.lock().unwrap().get(symbol), from, to))
    }
}

/// Um pregão por dia útil nos últimos 400 dias, subindo `step` por dia.
fn rising(start: Decimal, step: Decimal) -> Series {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    (0..400i64)
        .rev()
        .map(|back| today - Duration::days(back))
        .filter(|d| d.weekday().number_from_monday() <= 5)
        .enumerate()
        .map(|(i, d)| (d, start + step * Decimal::from(i)))
        .collect()
}

#[tokio::test]
async fn compare_assets_reads_the_same_table_and_curves_as_the_screen() {
    let db = database().await;
    let history = Arc::new(FakeHistory::default());
    {
        let mut closes = history.closes.lock().unwrap();
        closes.insert("FORT3.SA".into(), rising(dec!(10), dec!(0.01)));
        closes.insert("BETA3.SA".into(), rising(dec!(20), dec!(-0.01)));
        let mut indexes = history.indexes.lock().unwrap();
        indexes.insert(IndexCode::Ibov, rising(dec!(100000), dec!(10)));
    }
    let f = fixture_with_history(&db, history.clone()).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3", "stock").await;
    screen(&db.url, "BETA3", "stock").await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 10, "average_price": 8 }),
    )
    .await;
    quote(&db, "FORT3", dec!(13.5)).await;

    let tool = ok(
        &f,
        "compare_assets",
        json!({ "assets": ["FORT3", "BETA3"], "points": 5 }),
    )
    .await;
    let table = screen_get(&f, "/api/v1/compare?assets=FORT3,BETA3").await;
    let curves = screen_get(&f, "/api/v1/compare/returns?assets=FORT3,BETA3").await;

    // A tabela: as mesmas linhas, na mesma ordem, com os mesmos números.
    let symbols: Vec<&Value> = tool["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["symbol"])
        .collect();
    assert_eq!(symbols, vec!["FORT3", "BETA3"]);
    assert_eq!(
        tool["assets"][0]["in_portfolio"],
        table["assets"][0]["in_portfolio"]
    );
    let rows = tool["indicators"].as_array().unwrap();
    let screen_rows = table["rows"].as_array().unwrap();
    assert_eq!(rows.len(), screen_rows.len());
    for (mine, theirs) in rows.iter().zip(screen_rows) {
        assert_eq!(mine["id"], theirs["id"]);
        assert_eq!(mine["unit"], theirs["unit"]);
        for (cell, other) in mine["cells"]
            .as_array()
            .unwrap()
            .iter()
            .zip(theirs["cells"].as_array().unwrap())
        {
            assert_eq!(cell["value"], other["value"], "{}", mine["id"]);
            assert_eq!(cell["mark"], other["mark"], "{}", mine["id"]);
            assert_eq!(cell["reason"], other["reason"], "{}", mine["id"]);
        }
    }

    // As curvas: o mesmo retorno de cada uma, e só alguns pontos.
    let returns = &tool["returns"];
    assert_eq!(returns["period"], curves["period"]);
    assert_eq!(
        returns["dates_total"],
        curves["dates"].as_array().unwrap().len()
    );
    let series = returns["series"].as_array().unwrap();
    let screen_series = curves["series"].as_array().unwrap();
    assert_eq!(series.len(), screen_series.len());
    for (mine, theirs) in series.iter().zip(screen_series) {
        assert_eq!(mine["key"], theirs["key"]);
        assert_eq!(mine["return_percent"], theirs["return_percent"]);
        assert_eq!(mine["reason"], theirs["reason"]);
        let points = mine["points"].as_array().unwrap();
        assert!(points.len() <= 5);
        if let Some(first) = points.first() {
            assert_eq!(first["date"], curves["dates"][0]);
            assert_eq!(first["value"], theirs["values"][0]);
        }
    }
    let fort = find(&returns["series"], "key", "FORT3");
    assert!(num(&fort["return_percent"]) > 0.0);
    assert_eq!(fort["points"].as_array().unwrap().len(), 5);

    // Sem a carteira e sem índices: só os ativos.
    let alone = ok(
        &f,
        "compare_assets",
        json!({ "assets": ["FORT3"], "include_portfolio": false, "benchmarks": [], "period": "6m" }),
    )
    .await;
    assert_eq!(alone["returns"]["period"], "6m");
    // Um ponto só não desenha a curva: vale como dois (as duas pontas).
    let two = ok(
        &f,
        "compare_assets",
        json!({ "assets": ["FORT3"], "points": 1 }),
    )
    .await;
    assert_eq!(
        find(&two["returns"]["series"], "key", "FORT3")["points"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(alone["returns"]["series"].as_array().unwrap().len(), 1);

    for bad in [
        json!({ "assets": [] }),
        json!({ "assets": ["A1", "B1", "C1", "D1", "E1", "F1"] }),
        json!({ "assets": ["FORT3,BETA3"] }),
        json!({ "assets": ["FORT3"], "period": "2w" }),
        json!({ "assets": ["FORT3"], "benchmarks": ["selic"] }),
        json!({ "assets": ["FORT3"], "points": 61 }),
        json!({ "assets": ["FORT3"], "portfolio": "Carteira que não existe" }),
        json!({}),
    ] {
        refused(&f, "compare_assets", bad).await;
    }
}

#[tokio::test]
async fn the_asset_profile_brings_the_price_references_and_the_registry() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3", "stock").await;
    screen(&db.url, "FAKE11", "fund").await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 10, "average_price": 8,
                "ceiling": { "method": "manual", "value": 12 } }),
    )
    .await;

    for symbol in ["FORT3", "FAKE11"] {
        let profile = ok(&f, "get_asset_profile", json!({ "symbol": symbol })).await;
        let references =
            screen_get(&f, &format!("/api/v1/market/assets/{symbol}/references")).await;
        let refs = &profile["price_references"];
        assert!(refs.is_object(), "{profile}");
        for key in [
            "kind",
            "family",
            "currency",
            "price",
            "bazin_yield",
            "stock",
            "fund",
        ] {
            assert_eq!(refs[key], references[key], "{symbol}: {key}");
        }
        // Nada da carteira nas referências: o teto e o id ficam na tela.
        for key in ["ceiling", "asset_id", "in_portfolio"] {
            assert!(refs.get(key).is_none(), "{symbol}: {key}");
        }
        let registry = site(
            &f,
            "GET",
            &format!("/api/v1/market/assets/{symbol}/profile"),
            None,
        )
        .await;
        let company = &profile["company_profile"];
        if registry.status == StatusCode::NOT_FOUND {
            assert_eq!(*company, Value::Null);
            assert_eq!(profile["company_profile_reason"], "not_found");
        } else {
            assert_eq!(company["status"], registry.body["status"]);
            assert_eq!(company["kind"], registry.body["kind"]);
            assert_eq!(profile["company_profile_reason"], Value::Null);
        }
        assert_eq!(profile["price_references_reason"], Value::Null);
        assert!(!profile.to_string().contains("cnpj"));
        // Os campos de antes continuam.
        assert_eq!(profile["symbol"], symbol);
    }
    let fort = ok(&f, "get_asset_profile", json!({ "symbol": "FORT3" })).await;
    assert_eq!(fort["in_portfolio"], true);
    assert_eq!(fort["price_references"]["kind"], "stock");
    let fund = ok(&f, "get_asset_profile", json!({ "symbol": "FAKE11" })).await;
    assert_eq!(fund["price_references"]["kind"], "fund");
}

// ------------------------------------------------------- EUA: SEC falsa --

const UA: &str = "Fulano de Tal contato@exemplo.com";

fn sec_fact(start: Option<&str>, end: &str, val: i64) -> Value {
    let mut f = json!({ "end": end, "val": val, "accn": "0000000001-26", "form": "10-K", "filed": "2026-02-25" });
    if let Some(start) = start {
        f["start"] = json!(start);
    }
    f
}

/// Um 10-K de 2025 de uma empresa fictícia (a SEC no formato real da
/// `companyfacts`).
fn sec_facts(cik: u32, name: &str) -> Value {
    let flow =
        |val: i64| json!({ "units": { "USD": [sec_fact(Some("2025-01-01"), "2025-12-31", val)] } });
    json!({ "cik": cik, "entityName": name, "facts": {
        "dei": { "EntityCommonStockSharesOutstanding": { "units": { "shares": [
            sec_fact(None, "2026-02-01", 100)
        ] } } },
        "us-gaap": {
            "Revenues": flow(600),
            "NetIncomeLoss": flow(110),
            "NetIncomeLossAvailableToCommonStockholdersBasic": flow(100),
            "DepreciationDepletionAndAmortization": flow(250),
            "PaymentsOfDividendsCommonStock": flow(270),
            "WeightedAverageNumberOfDilutedSharesOutstanding": { "units": { "shares": [
                sec_fact(Some("2025-01-01"), "2025-12-31", 90)
            ] } },
            "StockholdersEquity": { "units": { "USD": [sec_fact(None, "2025-12-31", 2000)] } }
        }
    } })
}

/// A SEC falsa: uma empresa (XMPL, SIC 3571) e um REIT (XREIT, SIC 6798).
async fn fake_sec() -> MockServer {
    let server = MockServer::start().await;
    let reply = |body: Value| ResponseTemplate::new(200).set_body_json(body);
    let routes = [
        (
            "/files/company_tickers.json".to_owned(),
            json!({
                "0": { "cik_str": 1, "ticker": "XMPL", "title": "Exemplo Corp" },
                "1": { "cik_str": 2, "ticker": "XREIT", "title": "Exemplo Imoveis Trust" }
            }),
        ),
        (
            "/submissions/CIK0000000001.json".to_owned(),
            json!({ "cik": "0000000001", "name": "Exemplo Corp", "sic": "3571",
                    "sicDescription": "Ficticio", "fiscalYearEnd": "1231", "tickers": ["XMPL"],
                    "exchanges": ["NYSE"], "filings": { "recent": { "form": ["10-K"] } } }),
        ),
        (
            "/submissions/CIK0000000002.json".to_owned(),
            json!({ "cik": "0000000002", "name": "Exemplo Imoveis Trust", "sic": "6798",
                    "sicDescription": "Ficticio", "fiscalYearEnd": "1231", "tickers": ["XREIT"],
                    "exchanges": ["NYSE"], "filings": { "recent": { "form": ["10-K"] } } }),
        ),
        (
            "/api/xbrl/companyfacts/CIK0000000001.json".to_owned(),
            sec_facts(1, "Exemplo Corp"),
        ),
        (
            "/api/xbrl/companyfacts/CIK0000000002.json".to_owned(),
            sec_facts(2, "Exemplo Imoveis Trust"),
        ),
    ];
    for (route, body) in routes {
        Mock::given(method("GET"))
            .and(path(route))
            .and(header("user-agent", UA))
            .respond_with(reply(body))
            .mount(&server)
            .await;
    }
    server
}

/// A cotação guardada de um papel dos EUA, em dólar.
async fn us_quote(db: &common::Database, symbol: &str, price: Decimal) {
    db.store
        .upsert_quote(
            &Quote {
                symbol: symbol.to_owned(),
                price,
                currency: "USD".into(),
                name: Some("Exemplo".into()),
                traded_at: Some(OffsetDateTime::now_utc()),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn us_papers_read_the_class_references_and_registry_from_the_sec() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;
    let sec = fake_sec().await;
    let service = SecService::new(
        db.store.clone(),
        reqwest::Client::new(),
        Some(Secret::new(UA)),
        true,
        Bases {
            www: sec.uri(),
            data: sec.uri(),
        },
    );
    us_quote(&db, "XMPL", dec!(150)).await;
    us_quote(&db, "XREIT", dec!(54)).await;
    add_by_app(
        &f,
        json!({ "asset_class": "intl_stocks", "symbol": "XMPL", "quantity": 1, "listed_on_b3": false }),
    )
    .await;

    // Antes da SEC: o REIT de fora ainda é ação, e o perfil pede a leitura.
    let before = ok(
        &f,
        "get_results",
        json!({ "symbol": "XREIT", "market": "us" }),
    )
    .await;
    assert_eq!(before["asset_class"], "intl_stocks");
    assert_eq!(before["history"]["reason"], "pending", "{before}");
    let profile = ok(
        &f,
        "get_asset_profile",
        json!({ "symbol": "XMPL", "market": "us" }),
    )
    .await;
    assert_eq!(
        profile["price_references"]["sec_reason"], "pending",
        "{profile}"
    );
    assert_eq!(profile["price_references_reason"], Value::Null);
    ok(
        &f,
        "get_asset_profile",
        json!({ "symbol": "XREIT", "market": "us" }),
    )
    .await;

    service.round(OffsetDateTime::now_utc()).await.unwrap();

    // Depois: a SEC diz que é REIT, como a rota do histórico.
    let reit = ok(
        &f,
        "get_results",
        json!({ "symbol": "xreit", "market": "us", "years": 1 }),
    )
    .await;
    let route = screen_get(
        &f,
        "/api/v1/fundamentals/history?symbol=XREIT&class=us_reits",
    )
    .await;
    assert_eq!(reit["asset_class"], "us_reits", "{reit}");
    assert_eq!(reit["in_portfolio"], false);
    assert_eq!(reit["history_kind"], route["kind"]);
    assert_eq!(reit["history"]["company"]["reit"], true);
    assert_eq!(reit["history"]["company"]["name"], route["company"]["name"]);
    assert_eq!(reit["holding_discount"], Value::Null);
    assert_eq!(reit["properties"], Value::Null);

    // Da carteira: a classe da carteira e o item da lista.
    let held = ok(
        &f,
        "get_results",
        json!({ "symbol": "XMPL", "market": "us" }),
    )
    .await;
    assert_eq!(held["asset_class"], "intl_stocks");
    assert_eq!(held["in_portfolio"], true);
    assert_eq!(held["quarterly"]["symbol"], "XMPL");

    // O perfil: as referências como a rota dos EUA e o cadastro sem o CIK.
    for symbol in ["XMPL", "XREIT"] {
        let profile = ok(
            &f,
            "get_asset_profile",
            json!({ "symbol": symbol, "market": "us" }),
        )
        .await;
        let refs = &profile["price_references"];
        let page = screen_get(&f, &format!("/api/v1/market/us/{symbol}/references")).await;
        for key in [
            "class",
            "currency",
            "price",
            "sec_reason",
            "bazin",
            "graham",
            "combined",
        ] {
            assert_eq!(refs[key], page[key], "{symbol}: {key}");
        }
        // O dólar é buscado na hora em cada leitura: a mesma taxa, outra hora.
        assert_eq!(refs["usd_brl"]["rate"], page["usd_brl"]["rate"], "{symbol}");
        for key in ["ceiling", "asset_id", "in_portfolio", "symbol"] {
            assert!(refs.get(key).is_none(), "{symbol}: {key}");
        }
        let registry = screen_get(&f, &format!("/api/v1/market/us/{symbol}/profile")).await;
        let company = &profile["company_profile"];
        assert_eq!(company["status"], registry["status"], "{symbol}");
        assert_eq!(company["kind"], "company");
        assert_eq!(
            company["company"]["legal_name"],
            registry["company"]["legal_name"]
        );
        assert_eq!(company["company"]["exchanges"], json!(["NYSE"]));
        assert!(company["company"].get("cik").is_none());
        assert!(!profile.to_string().contains("0000000001"), "{symbol}");
        assert_eq!(profile["company_profile_reason"], Value::Null);
    }
    let reit_refs = ok(
        &f,
        "get_asset_profile",
        json!({ "symbol": "XREIT", "market": "us" }),
    )
    .await;
    assert_eq!(reit_refs["price_references"]["class"], "us_reits");
    assert_eq!(
        reit_refs["price_references"]["graham"]["gap"],
        "not_for_reit"
    );

    // Sem cotação e sem a SEC: a rota não tem o papel, o resto do perfil sai.
    let missing = ok(
        &f,
        "get_asset_profile",
        json!({ "symbol": "ZZZZ", "market": "us" }),
    )
    .await;
    assert_eq!(missing["symbol"], "ZZZZ");
    assert_eq!(missing["price_references"], Value::Null);
    assert_eq!(missing["price_references_reason"], "not_found");
}

// ------------------------------------------------------------- holding --

const HOLDER: &str = "22222222000122";
const BANK: &str = "33333333000133";
const PRIVATE: &str = "44444444000144";
const FORM: (Date, i32) = (date!(2026 - 12 - 31), 2);
const LOADED: OffsetDateTime = datetime!(2026-11-26 15:00 UTC);

fn line(statement: Statement, code: &str, desc: &str, value: Decimal) -> Line {
    let flow = statement == Statement::Income;
    Line {
        statement,
        column: Column::Current,
        period_start: flow.then_some(date!(2024 - 01 - 01)),
        period_end: date!(2024 - 12 - 31),
        code: code.to_owned(),
        description: desc.to_owned(),
        value,
    }
}

/// A DFP de 2024 de uma holding fictícia: lucro 135, 120 da equivalência.
fn holding_dfp() -> Filing {
    Filing {
        cvm_code: 99932,
        kind: FilingKind::Annual,
        reference_date: date!(2024 - 12 - 31),
        version: 1,
        scope: FilingScope::Consolidated,
        company_name: "HOLDING FICTICIA SA".into(),
        lines: vec![
            line(
                Statement::Income,
                "3.01",
                "Receita de Venda de Bens e/ou Serviços",
                dec!(1000),
            ),
            line(
                Statement::Income,
                "3.04.06",
                "Resultado de Equivalência Patrimonial",
                dec!(120),
            ),
            line(
                Statement::Income,
                "3.11",
                "Lucro/Prejuízo Consolidado do Período",
                dec!(135),
            ),
            line(
                Statement::Liabilities,
                "2.03",
                "Patrimônio Líquido Consolidado",
                dec!(1000),
            ),
        ],
    }
}

/// A holding (HOLD3) com 50% de um banco listado e 100% de uma fechada, pelo
/// Formulário de Referência e pelo Cadastral fictícios.
async fn holding_company(store: &prumo::store::Store) {
    store
        .save_registry(
            "registry",
            &[Registration {
                cvm_code: 99932,
                cnpj: "22.222.222/0001-22".into(),
                name: "HOLDING FICTICIA S.A.".into(),
                status: "ATIVO".into(),
                issuer_status: Some("FASE OPERACIONAL".into()),
                sector: Some("Emp. Adm. Part. - Sem Setor Principal".into()),
                constituted_on: None,
                share_control: None,
                category: None,
                market: None,
            }],
            &Validators::default(),
            LOADED,
        )
        .await
        .unwrap();
    store
        .save_issuer_code(
            "HOLD",
            &IssuerInfo {
                cvm_code: Some(99932),
                total_shares: Some(dec!(300)),
            },
            LOADED,
        )
        .await
        .unwrap();
    store
        .save_company_filings(
            "annual:2024",
            &[holding_dfp()],
            &Validators::default(),
            &BTreeSet::from([99932]),
            LOADED,
        )
        .await
        .unwrap();
    let stake = |investee: &str, name: &str, percent: Decimal| DeclaredStake {
        holder_cnpj: HOLDER.into(),
        investee_cnpj: investee.into(),
        investee_name: name.into(),
        percent: Some(percent),
        form: FORM,
    };
    let capital = |cnpj: &str, common: Decimal, preferred: Decimal| CapitalRow {
        cnpj: cnpj.into(),
        common,
        preferred,
        approved_on: Some(date!(2025 - 12 - 15)),
        form: FORM,
    };
    let form = ReferenceForm {
        stakes: vec![
            stake(BANK, "BANCO FICTICIO S.A.", dec!(50)),
            stake(PRIVATE, "FECHADA\nFICTICIA   S.A.", dec!(100)),
        ],
        investees: vec![(BANK.into(), FORM)],
        positions: vec![HolderPosition {
            holder_cnpj: HOLDER.into(),
            investee_cnpj: BANK.into(),
            position: HoldingPosition {
                common: dec!(400),
                preferred: dec!(100),
                via: vec!["INTERMEDIARIA\tFICTICIA S.A.".into()],
                changed_on: Some(date!(2026 - 05 - 19)),
            },
            form: FORM,
        }],
        capital: vec![
            capital(HOLDER, dec!(100), dec!(200)),
            capital(BANK, dec!(600), dec!(400)),
        ],
    };
    store
        .save_reference_form(
            "reference_form:2026",
            &form,
            &Validators::default(),
            &BTreeSet::from([99932]),
            1,
            LOADED,
        )
        .await
        .unwrap();
    let ticker = |cnpj: &str, code: &str, kind: ShareKind| TickerRow {
        cnpj: cnpj.into(),
        ticker: code.into(),
        kind,
        preferred_class: String::new(),
        trading_since: None,
        listed_since: None,
        form: (date!(2026 - 01 - 01), 1),
    };
    store
        .save_registration_form(
            "registration_form:2026",
            &[
                ticker(HOLDER, "HOLD3", ShareKind::Common),
                ticker(HOLDER, "HOLD4", ShareKind::Preferred),
                ticker(BANK, "BANC3", ShareKind::Common),
                ticker(BANK, "BANC4", ShareKind::Preferred),
            ],
            &Validators::default(),
            LOADED,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_holding_brings_the_discount_like_the_screen_without_documents() {
    let db = database().await;
    let f = fixture(&db, 30).await;
    switch_on(&f).await;
    holding_company(&db.store).await;
    screen(&db.url, "HOLD3", "stock").await;
    for (symbol, price) in [
        ("BANC3", dec!(10)),
        ("BANC4", dec!(12)),
        ("HOLD3", dec!(9)),
        ("HOLD4", dec!(10)),
    ] {
        quote(&db, symbol, price).await;
    }

    let tool = ok(&f, "get_results", json!({ "symbol": "HOLD3" })).await;
    let route = screen_get(&f, "/api/v1/fundamentals/holding?symbol=HOLD3").await;
    assert_eq!(tool["history"]["company"]["holding"], true, "{tool}");
    let discount = &tool["holding_discount"];
    assert_eq!(discount["kind"], route["kind"]);
    assert_eq!(discount["kind"], "holding");
    let (mine, theirs) = (&discount["holding"], &route["holding"]);
    for key in ["holding_value", "stakes_value", "discount", "gap"] {
        assert_eq!(mine[key], theirs[key], "{key}");
    }
    assert_eq!(
        mine["counted_total"],
        theirs["counted"].as_array().unwrap().len()
    );
    assert_eq!(
        mine["outside_total"],
        theirs["outside"].as_array().unwrap().len()
    );
    assert_eq!(mine["counted_truncated"], false);
    let counted = &mine["counted"][0];
    assert_eq!(counted["name"], theirs["counted"][0]["name"]);
    assert_eq!(counted["via"], json!(["INTERMEDIARIA FICTICIA S.A."]));
    assert_eq!(counted["via_truncated"], false);
    assert_eq!(mine["outside"][0]["name"], "FECHADA FICTICIA S.A.");
    let text = tool.to_string();
    assert!(
        !text.contains("investee_cnpj") && !text.contains("cnpj"),
        "{text}"
    );
    assert!(!text.contains(BANK) && !text.contains(PRIVATE));
}
