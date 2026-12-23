//! Os movimentos pelo assistente (docs/mcp.md, docs/movimento.md):
//! `get_movements` filtra, ordena e corta o pregão que a tela mostra, e
//! `get_asset_movement` lê um pregão de um papel, com o que saiu perto dele.
//! Papéis, manchetes e números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::disclosures::save_disclosures;
use common::mcp::*;
use common::movement::*;
use common::*;
use prumo::domain::income::today_in_brazil;
use prumo::domain::news::Headline;
use prumo::domain::returns::session_on_or_before;
use prumo::movement::MovementService;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::offset;
use time::{Date, OffsetDateTime};

struct World {
    f: Fixture,
    exchange: Exchange,
    last: Date,
}

/// A bolsa inventada até o último pregão antes de hoje, com a rodada feita, e
/// uma carteira com FORT3 e BTC.
async fn started(db: &Database) -> World {
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let last = session_on_or_before(today.previous_day().unwrap());
    let exchange = Exchange::open(&db.url, last, 100).await;
    exchange.issue().await;
    let task = MovementService::new(db.store.clone());
    task.round(OffsetDateTime::now_utc())
        .await
        .unwrap()
        .unwrap();
    let f = fixture(db, 30).await;
    switch_on(&f).await;
    for (class, symbol) in [("br_stocks", "FORT3"), ("crypto", "BTC")] {
        let body = json!({ "asset_class": class, "symbol": symbol, "quantity": 1 });
        add_by_app(&f, body).await;
    }
    World { f, exchange, last }
}

fn symbols(out: &Value) -> Vec<&str> {
    let rows = out["rows"].as_array().unwrap();
    rows.iter().map(|r| r["symbol"].as_str().unwrap()).collect()
}

fn sorted(mut symbols: Vec<&str>) -> Vec<&str> {
    symbols.sort_unstable();
    symbols
}

#[tokio::test]
async fn the_assistant_lists_the_session_with_filters() {
    let db = database().await;
    let w = started(&db).await;
    let f = &w.f;

    // Sem filtro: os cinco fora do comum, do mais afastado para o menos.
    let out = ok(f, "get_movements", json!({})).await;
    assert_eq!(out["session"], w.last.to_string());
    assert_eq!(out["sessions"]["to"], w.last.to_string());
    assert_eq!(out["scope"], "all");
    assert_eq!(
        sorted(symbols(&out)),
        ["BETA3", "DLTA3", "FORT3", "OMGA3", "ZETA3"]
    );
    let times: Vec<f64> = out["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["times_usual"].as_f64().unwrap())
        .collect();
    assert!(times.windows(2).all(|w| w[0] >= w[1]), "{times:?}");
    assert_eq!(
        (&out["rows_total"], &out["truncated"]),
        (&json!(5), &json!(false))
    );
    let fort = find(&out["rows"], "symbol", "FORT3");
    assert_eq!(fort["in_portfolio"], true);
    assert_eq!(fort.get("periods"), None);
    assert_eq!(
        out["owned"],
        json!({ "covered": 1, "uncovered": [{ "coverage": "crypto", "count": 1 }] })
    );
    let stocks = find(&out["groups"], "group", "stocks");
    assert_eq!(
        (&stocks["euphoria"], &stocks["unusual_down"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(out["sectors"].as_array().unwrap().len(), 1);
    assert!(out["note"].as_str().unwrap().contains("não é previsão"));

    // Os mesmos números da tela.
    let screen = site(f, "GET", "/api/v1/market/movements", None).await;
    let theirs = find(&screen.body["rows"], "symbol", "FORT3");
    assert_eq!(fort["change_percent"], theirs["change_percent"]);
    assert_eq!(fort["issued_gap"], theirs["issued_gap"]);

    for (arguments, expected) in [
        (json!({ "side": "down" }), vec!["BETA3", "DLTA3"]),
        (json!({ "readings": ["panic", "no_trade"] }), vec!["DLTA3"]),
        (json!({ "only_mine": true }), vec!["FORT3"]),
        (json!({ "group": "funds" }), vec![]),
        (
            json!({ "sector": " bens industriais ", "side": "up" }),
            vec!["FORT3", "OMGA3", "ZETA3"],
        ),
        (json!({ "sort": "change", "limit": 1 }), vec!["FORT3"]),
        (
            json!({ "sort": "change", "direction": "asc", "limit": 1 }),
            vec!["DLTA3"],
        ),
        (
            json!({ "sort": "trades", "direction": "asc", "limit": 1 }),
            vec!["BETA3"],
        ),
        (json!({ "sort": "volume_ratio", "limit": 1 }), vec!["DLTA3"]),
    ] {
        let out = ok(f, "get_movements", arguments.clone()).await;
        assert_eq!(sorted(symbols(&out)), expected, "{arguments}");
    }
    // Só a BETA3 tem os títulos emitidos: os outros ficam no fim.
    let share = json!({ "sort": "issued_share", "direction": "asc" });
    let out = ok(f, "get_movements", share).await;
    assert_eq!(symbols(&out)[0], "BETA3");
    let before = w.exchange.sessions[98].to_string();
    let out = ok(f, "get_movements", json!({ "session": before })).await;
    assert_eq!(
        (&out["session"], &out["rows"]),
        (&json!(before), &json!([]))
    );

    for (arguments, says) in [
        (json!({ "session": "2001-01-02" }), "últimos 60"),
        (json!({ "session": "ontem" }), "AAAA-MM-DD"),
        (json!({ "readings": ["calm"] }), "euphoria, panic"),
        (json!({ "readings": [] }), "lista vazia"),
        (json!({ "group": "etfs" }), "stocks, funds"),
        (json!({ "sector": "Lua" }), INDUSTRY),
        (json!({ "limit": 101 }), "1 a 100"),
        (json!({ "period": "7" }), "day"),
        (json!({ "portfolio": "Nenhuma" }), "Nenhuma"),
    ] {
        let text = refused(f, "get_movements", arguments.clone()).await;
        assert!(text.contains(says), "{arguments}: {text}");
    }
}

#[tokio::test]
async fn a_period_asks_who_left_the_common_in_it() {
    let db = database().await;
    let w = started(&db).await;
    let out = ok(&w.f, "get_movements", json!({ "period": "5" })).await;
    let rows = out["rows"].as_array().unwrap();
    assert!(!rows.is_empty());
    for row in rows {
        assert_eq!(row["period"]["unusual"], true, "{row}");
        assert_eq!(row.get("periods"), None);
    }
    // A leitura do dia filtra junto.
    let euphoria = json!({ "period": "5", "readings": ["euphoria"], "sort": "volume_ratio" });
    let out = ok(&w.f, "get_movements", euphoria).await;
    assert_eq!(symbols(&out), ["FORT3"]);
    assert_eq!(out["rows"][0]["period"]["gap"], Value::Null);
}

#[tokio::test]
async fn the_assistant_reads_one_session_of_a_paper() {
    let db = database().await;
    let w = started(&db).await;
    let f = &w.f;
    let screen = site(f, "GET", "/api/v1/market/assets/BETA3/movement", None).await;

    let out = ok(f, "get_asset_movement", json!({ "symbol": "beta3" })).await;
    assert_eq!(
        (&out["symbol"], &out["coverage"]),
        (&json!("BETA3"), &json!("covered"))
    );
    assert_eq!(out["day"], screen.body["days"][59]);
    assert_eq!(out["day"]["reading"], "fragile");
    assert_eq!(out["sibling"], json!({ "symbol": "BETA4" }));
    assert_eq!((out.get("days"), out.get("news")), (None, None));
    let history = &out["history"];
    assert_eq!(history["sessions"], 60);
    assert_eq!(
        history["readings"],
        json!({ "common": 39, "fragile": 1, "no_reading": 20 })
    );
    assert_eq!(history["unusual_days"][0]["session"], w.last.to_string());

    let before = w.exchange.sessions[98].to_string();
    let asked = json!({ "symbol": "BETA3", "session": before });
    let out = ok(f, "get_asset_movement", asked).await;
    assert_eq!(out["day"]["session"], before);

    // Tipo sem leitura: responde, com as notícias pedidas e sem falhar.
    let etf = json!({ "symbol": "INDX11", "news": "asset" });
    let out = ok(f, "get_asset_movement", etf).await;
    assert_eq!(
        (&out["coverage"], &out["day"]),
        (&json!("etf"), &Value::Null)
    );
    assert_eq!(out["history"]["sessions"], 0);

    for (arguments, says) in [
        (json!({ "symbol": "NEXT3" }), "não encontrou"),
        (
            json!({ "symbol": "BETA3", "session": "2001-01-02" }),
            "pregão de",
        ),
        (json!({ "symbol": "BETA3", "news": "all" }), "asset"),
        (json!({ "symbol": "BETA3", "news_window": "30d" }), "news"),
        (json!({}), "symbol"),
    ] {
        let text = refused(f, "get_asset_movement", arguments.clone()).await;
        assert!(text.contains(says), "{arguments}: {text}");
    }
}

#[tokio::test]
async fn the_news_near_the_session_come_when_asked() {
    let db = database().await;
    let w = started(&db).await;
    let f = &w.f;
    let ask = json!({ "symbol": "BETA3", "news": "asset" });
    // Fora da tabela do mercado: a leitura vem, sem notícias.
    let out = ok(f, "get_asset_movement", ask.clone()).await;
    assert_eq!(
        (&out["day"]["reading"], &out["news"]),
        (&json!("fragile"), &Value::Null)
    );

    seal::screened(&w.exchange.pool, "BETA3", "stock", dec!(1000)).await;
    let noon = w
        .last
        .with_hms(12, 0, 0)
        .unwrap()
        .assume_offset(offset!(-3));
    let headline = |n: usize, title: String, url: &str| Headline {
        item_id: n.to_string(),
        title,
        outlet: Some("Veículo Fictício".to_owned()),
        published_at: noon,
        url: url.to_owned(),
    };
    let long = format!("BETA3 cai\n{}", "muito ".repeat(60));
    let mut headlines = vec![headline(0, long, "https://news.example/a b")];
    headlines.extend((1..40).map(|n| {
        headline(
            n,
            format!("BETA3 em pauta {n}"),
            &format!("https://news.example/{n}"),
        )
    }));
    let now = OffsetDateTime::now_utc();
    db.store.save_news("BETA3", &headlines, now).await.unwrap();
    save_disclosures(&db.store, &[1], w.last).await;

    let out = ok(f, "get_asset_movement", ask).await;
    let headlines = &out["news"]["headlines"];
    assert_eq!(
        (&headlines["status"], &headlines["total"]),
        (&json!("ready"), &json!(40))
    );
    let items = headlines["items"].as_array().unwrap();
    assert_eq!(items.len(), 30);
    for item in items {
        let title = item["title"].as_str().unwrap();
        assert!(!title.contains('\n') && title.chars().count() <= 160);
        let url = &item["url"];
        assert!(url.is_null() == title.starts_with("BETA3 cai"), "{item}");
    }
    let documents = &out["news"]["documents"];
    assert_eq!(documents["total"], 2);
    assert_eq!(documents["items"][0]["sessions_from"], 0);
    // A janela maior, e a do setor, que este papel não tem na tabela.
    let month = json!({ "symbol": "BETA3", "news": "sector", "news_window": "30d" });
    let out = ok(f, "get_asset_movement", month).await;
    assert_eq!(out["news"]["headlines"]["items"], json!([]));
}
