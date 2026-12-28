//! As rotas do movimento dos papéis (docs/api.md, "Movimentos"): o papel, o
//! mercado e a carteira, sobre uma rodada de verdade da tarefa. O contrato
//! cobra: quem caiu não sai como euforia, nem quem subiu como pânico; as
//! contagens dos pregões, dos grupos e dos setores são as das linhas; os dias
//! sem leitura e sem negócio aparecem. Papéis e números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use axum::Router;
use common::movement::*;
use common::*;
use prumo::domain::income::today_in_brazil;
use prumo::http::movement::asset_movement_of;
use prumo::live::{DayVolume, Tick};
use prumo::movement::MovementService;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};

const EMAIL: &str = "movimentos@prumo.test";
const LAST: Date = date!(2026 - 12 - 18);
const UNUSUAL: [&str; 5] = ["euphoria", "panic", "backed", "few_trades", "fragile"];

struct World {
    exchange: Exchange,
    app: TestApp,
    db: Database,
    _dir: tempfile_dir::Dir,
}

impl World {
    /// Sem nenhuma rodada ainda.
    async fn closed(sessions: usize) -> Self {
        let db = database().await;
        let exchange = Exchange::open(&db.url, LAST, sessions).await;
        let dir = tempfile_dir::Dir::new();
        let quotes = FakeQuotes::with_market();
        for (symbol, _, _) in PAPERS {
            let quote = (dec!(20), "BRL", "Papel");
            let mut prices = quotes.prices.lock().unwrap();
            prices.insert(format!("{symbol}.SA"), quote);
        }
        let app = app(&db.store, EMAIL, quotes, &dir.path());
        Self {
            exchange,
            app,
            db,
            _dir: dir,
        }
    }

    async fn open(sessions: usize) -> Self {
        let world = Self::closed(sessions).await;
        world.exchange.issue().await;
        let task = MovementService::new(world.db.store.clone());
        task.round(OffsetDateTime::now_utc())
            .await
            .unwrap()
            .unwrap();
        world
    }

    fn router(&self) -> &Router {
        &self.app.router
    }

    async fn read(&self, uri: &str) -> Value {
        let reply = get(self.router(), &format!("/api/v1{uri}")).await;
        assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
        reply.body
    }

    /// O papel às `now`, sem a rota: a hora diz se há pregão em andamento.
    async fn at(&self, symbol: &str, now: OffsetDateTime) -> Value {
        let user = self.db.store.ensure_user(EMAIL).await.unwrap();
        let quotes = &self.app.state.quotes;
        let body = asset_movement_of(&self.db.store, quotes, user, symbol, now).await;
        serde_json::to_value(body.unwrap()).unwrap()
    }

    async fn status(&self, uri: &str) -> StatusCode {
        get(self.router(), &format!("/api/v1{uri}")).await.status
    }

    /// Cadastra o papel numa carteira (`prefix`), e devolve o id do ativo.
    async fn hold(&self, prefix: &str, class: &str, symbol: &str) -> String {
        let body = json!({ "asset_class": class, "symbol": symbol, "quantity": 10 });
        let created = post(self.router(), &format!("/api/v1{prefix}/assets"), body).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        created.body["id"].as_str().unwrap().to_owned()
    }

    /// Espera a cotação que a página pediu à parte chegar ao banco.
    async fn quoted(&self, symbol: &str) {
        let arrived = async {
            while self.exchange.count("quotes").await == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), arrived)
            .await
            .unwrap_or_else(|_| panic!("a cotação de {symbol} não chegou"));
    }

    async fn follow(&self, symbol: &str) {
        sqlx::query(
            "insert into market_follows (user_id, symbol, created_at)
             select id, $1, now() from users where email = $2",
        )
        .bind(symbol)
        .bind(EMAIL)
        .execute(&self.exchange.pool)
        .await
        .unwrap();
    }
}

fn rows(body: &Value) -> &Vec<Value> {
    body["rows"].as_array().unwrap()
}

fn is_unusual(row: &Value) -> bool {
    UNUSUAL.contains(&row["reading"].as_str().unwrap())
}

/// Quantas linhas do pregão passam no filtro.
fn count(rows: &[Value], keep: impl Fn(&Value) -> bool) -> Value {
    json!(rows.iter().filter(|row| keep(row)).count())
}

fn change(row: &Value) -> f64 {
    row["change_percent"].as_f64().unwrap_or_default()
}

/// As contagens de um pregão contra as linhas dele.
fn check_counts(body: &Value) {
    let traded: Vec<Value> = rows(body)
        .iter()
        .filter(|row| row["reading"] != "no_trade")
        .cloned()
        .collect();
    for group in ["stocks", "funds"] {
        let of_group: Vec<Value> = traded
            .iter()
            .filter(|row| row["group"] == group)
            .cloned()
            .collect();
        let read = find(&body["groups"], "group", group);
        assert_eq!(read["papers"], json!(of_group.len()));
        assert_eq!(
            read["with_reading"],
            count(&of_group, |r| r["reading"] != "no_reading")
        );
        let session = find(
            &body["sessions"],
            "session",
            body["session"].as_str().unwrap(),
        );
        let expected = json!({
            "unusual_up": count(&of_group, |r| is_unusual(r) && change(r) > 0.0),
            "unusual_down": count(&of_group, |r| is_unusual(r) && change(r) < 0.0),
            "unusual_flat": count(&of_group, |r| is_unusual(r) && change(r) == 0.0),
            "euphoria": count(&of_group, |r| r["reading"] == "euphoria"),
            "panic": count(&of_group, |r| r["reading"] == "panic"),
        });
        assert_eq!(session[group], expected);
        for sector in body["sectors"].as_array().unwrap() {
            if sector["group"] != group {
                continue;
            }
            let of_sector: Vec<Value> = of_group
                .iter()
                .filter(|row| row["sector"] == sector["name"])
                .cloned()
                .collect();
            assert_eq!(sector["papers"], json!(of_sector.len()));
            assert_eq!(sector["unusual"], count(&of_sector, is_unusual));
        }
    }
}

#[tokio::test]
async fn the_market_day_adds_up_and_never_swaps_the_side() {
    let w = World::open(130).await;
    let last = w.read("/market/movements").await;
    assert_eq!(last["session"], LAST.to_string());
    assert_eq!(last["session_state"]["last_session"], LAST.to_string());
    assert_eq!(last["session_state"]["computing"], Value::Null);
    let sessions = last["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 60);
    assert_eq!(sessions[59]["session"], LAST.to_string());
    // Do pregão, todo papel que negociou; o que não negociou só se for da
    // pessoa.
    assert_eq!(rows(&last).len(), COVERED - 1);
    let fort = find(&last["rows"], "symbol", "FORT3");
    assert_eq!(fort["reading"], "euphoria");
    assert_eq!(fort["kind"], "stock");
    assert_eq!(fort["sector"], INDUSTRY);
    assert_eq!(
        (fort["in_portfolio"].clone(), fort["followed"].clone()),
        (json!(false), json!(false))
    );
    let fragile = find(&last["rows"], "symbol", "BETA3");
    assert_eq!(
        fragile["reasons"],
        json!(["few_trades_under_20", "close_far_from_average"])
    );
    assert_eq!(fragile["volume_ratio"].as_f64().unwrap().round(), 1.0);
    assert_eq!(fragile["periods"]["5"]["gap"], Value::Null);
    let groups = last["groups"].as_array().unwrap();
    let names: Vec<&Value> = groups.iter().map(|g| &g["group"]).collect();
    assert_eq!(names, ["stocks", "funds"]);
    assert!(groups[0]["typical_unusual"].as_f64().is_some());
    assert_eq!(last["sectors"].as_array().unwrap().len(), 1);

    for session in sessions {
        let day = session["session"].as_str().unwrap();
        let body = w.read(&format!("/market/movements?session={day}")).await;
        assert_eq!(body["session"], day);
        check_counts(&body);
        for row in rows(&body) {
            let fell = change(row) < 0.0;
            assert!(!(fell && row["reading"] == "euphoria"), "{day} {row}");
            assert!(
                !(change(row) > 0.0 && row["reading"] == "panic"),
                "{day} {row}"
            );
        }
    }
    // Fora dos 60, data torta e campo desconhecido.
    let old = w.exchange.sessions[69];
    for query in [
        format!("session={old}"),
        "session=ontem".into(),
        "dia=1".into(),
    ] {
        assert_eq!(
            w.status(&format!("/market/movements?{query}")).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{query}"
        );
    }
}

#[tokio::test]
async fn a_paper_shows_its_sixty_sessions() {
    let w = World::open(130).await;
    let beta = w.read("/market/assets/beta3/movement").await;
    assert_eq!(beta["symbol"], "BETA3");
    assert_eq!(beta["coverage"], "covered");
    assert_eq!(
        (&beta["group"], &beta["kind"]),
        (&json!("stocks"), &json!("stock"))
    );
    assert_eq!(beta["share_class"], "ON");
    assert_eq!(beta["sector"], json!({ "name": INDUSTRY, "papers": 8 }));
    assert_eq!(beta["sibling"], json!({ "symbol": "BETA4" }));
    assert_eq!(beta["judicial_recovery"], false);
    assert_eq!(beta["typical_unusual_days"], 0);
    let days = beta["days"].as_array().unwrap();
    assert_eq!(days.len(), 60);
    let day = &days[59];
    assert_eq!(day["session"], LAST.to_string());
    assert_eq!(day["reading"], "fragile");
    assert_eq!(day["trades"], 14.0);
    assert_eq!(day["normal_trades"], 300.0);
    assert_eq!(day["last_trade_session"], days[58]["session"]);
    assert_eq!(day["previous_close"], day["last_trade_price"]);
    assert_eq!(day["previous_close"], days[58]["close"]);
    assert!((day["change_percent"].as_f64().unwrap() + 8.0).abs() < 0.05);
    assert!((day["average_change_percent"].as_f64().unwrap() + 1.0).abs() < 0.05);
    let beyond =
        day["change_percent"].as_f64().unwrap() - day["market_change_percent"].as_f64().unwrap();
    assert!((day["beyond_market_percent"].as_f64().unwrap() - beyond).abs() < 1e-3);
    // Em módulo: o papel caiu.
    assert!(day["times_usual"].as_f64().unwrap() > 2.0);
    assert!(day["market_times_usual"].as_f64().unwrap() >= 0.0);
    assert_eq!(day["sibling"]["reading"], "common");
    assert_eq!(day["sector_papers"], 7);
    // 60 mil títulos de 1 milhão de ordinárias.
    assert_eq!(day["issued_share_percent"], 6.0);
    assert_eq!(day["normal_issued_share_percent"], 10.0);
    assert_eq!(day["issued_gap"], Value::Null);
    assert_eq!(day["notes"], json!([]));

    // Sem negócio: o dia vem, sem números do pregão.
    let quiet = w.read("/market/assets/QUIE3/movement").await;
    let day = &quiet["days"][59];
    assert_eq!(day["reading"], "no_trade");
    for field in [
        "close",
        "previous_close",
        "change_percent",
        "trades",
        "volume_ratio",
    ] {
        assert_eq!(day[field], Value::Null, "{field}");
    }
    assert_eq!(day["sessions_since_trade"], 1);
    assert_eq!(day["issued_gap"], "unknown");
    let unit = w.read("/market/assets/FORT11/movement").await;
    assert_eq!(
        (&unit["kind"], &unit["share_class"]),
        (&json!("unit"), &Value::Null)
    );
    assert_eq!(unit["days"][59]["issued_gap"], "unit");
}

#[tokio::test]
async fn the_day_without_a_reading_says_why() {
    let w = World::closed(130).await;
    // Um provento, um salto sem explicação e a volta depois de um dia parado.
    let sessions = &w.exchange.sessions;
    w.exchange.record_cash("GAMA11", sessions[128], 0.8).await;
    w.exchange.split_prices("XMPL3", sessions[110], 2).await;
    sqlx::query("delete from b3_history_quotes where isin = $1 and trade_date = $2")
        .bind(isin("NADA3"))
        .bind(sessions[100])
        .execute(&w.exchange.pool)
        .await
        .unwrap();
    let task = MovementService::new(w.db.store.clone());
    task.round(OffsetDateTime::now_utc())
        .await
        .unwrap()
        .unwrap();

    let gama = w.read("/market/assets/GAMA11/movement").await;
    assert_eq!(
        gama["days"][59]["notes"],
        json!([{ "type": "ex_income", "amount": 0.8 }])
    );
    let xmpl = w.read("/market/assets/XMPL3/movement").await;
    let jump = find(&xmpl["days"], "session", &sessions[110].to_string());
    assert_eq!(jump["reading"], "no_reading");
    assert_eq!(jump["reasons"], json!(["corporate_event"]));
    assert_eq!(jump["change_percent"], Value::Null);
    let after = find(&xmpl["days"], "session", &sessions[113].to_string());
    assert_eq!(after["periods"]["5"]["gap"], "corporate_event");
    assert_eq!(after["periods"]["5"]["unusual"], Value::Null);
    let nada = w.read("/market/assets/NADA3/movement").await;
    let days = &nada["days"];
    let idle = find(days, "session", &sessions[100].to_string());
    assert_eq!(idle["reading"], "no_trade");
    let back = find(days, "session", &sessions[101].to_string());
    assert_eq!(back["reasons"], json!(["no_prior_trade"]));
    assert_eq!(back["sessions_since_trade"], 2);
}

#[tokio::test]
async fn the_types_without_a_rule_say_what_they_are() {
    let w = World::open(100).await;
    w.hold("", "crypto", "BTC").await;
    for (symbol, coverage) in [
        ("INDX11", "etf"),
        ("PAPL34", "bdr"),
        ("FIAG11", "fiagro"),
        ("BTC", "crypto"),
    ] {
        let body = w.read(&format!("/market/assets/{symbol}/movement")).await;
        assert_eq!(body["coverage"], coverage, "{symbol}");
        assert_eq!(body["days"], json!([]));
        assert_eq!(body["group"], Value::Null);
    }
    for unknown in ["NEXT3", "ETH", "-"] {
        let uri = format!("/market/assets/{unknown}/movement");
        assert_eq!(w.status(&uri).await, StatusCode::NOT_FOUND, "{unknown}");
    }
}

#[tokio::test]
async fn the_persons_papers_are_marked_and_counted() {
    let w = World::open(100).await;
    let fort = w.hold("", "br_stocks", "FORT3").await;
    w.hold("", "br_stocks", "QUIE3").await;
    w.hold("", "br_reits", "GAMA11").await;
    w.hold("", "br_stocks", "INDX11").await;
    w.hold("", "crypto", "BTC").await;
    let second = create_portfolio(w.router(), "Segunda").await;
    let prefix = format!("/portfolios/{second}");
    w.hold(&prefix, "br_stocks", "FORT3").await;
    let beta = w.hold(&prefix, "br_stocks", "BETA3").await;
    w.follow("ZETA3").await;

    // A carteira 1, e a marca do que ela tem.
    let first = w.read("/market/movements").await;
    assert_eq!(
        first["owned"],
        json!({ "covered": 3, "uncovered": [
            { "coverage": "etf", "count": 1 }, { "coverage": "crypto", "count": 1 }
        ] })
    );
    let quiet = find(&first["rows"], "symbol", "QUIE3");
    assert_eq!(
        (&quiet["reading"], &quiet["in_portfolio"]),
        (&json!("no_trade"), &json!(true))
    );
    assert_eq!(find(&first["rows"], "symbol", "ZETA3")["followed"], true);
    assert_eq!(
        find(&first["rows"], "symbol", "BETA3")["in_portfolio"],
        false
    );
    let other = w.read(&format!("{prefix}/market/movements")).await;
    assert_eq!(
        find(&other["rows"], "symbol", "BETA3")["in_portfolio"],
        true
    );
    assert_eq!(rows(&other).len(), COVERED - 1);

    // Na carteira: só os fora do comum, do mais afastado para o menos.
    let mine = w.read("/portfolio/movement").await;
    assert_eq!(mine["session"], LAST.to_string());
    assert_eq!(
        (&mine["covered"], &mine["with_market"]),
        (&json!(3), &json!(0))
    );
    assert_eq!(mine["market"].as_array().unwrap().len(), 2);
    assert_eq!(mine["items"].as_array().unwrap().len(), 1);
    assert_eq!(mine["items"][0]["asset_id"], fort);
    assert_eq!(mine["items"][0]["reading"], "euphoria");
    // Em "Todas", o papel das duas conta uma vez.
    let all = w.read("/portfolios/all/portfolio/movement").await;
    assert_eq!(all["covered"], 4);
    let ids: Vec<&str> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["asset_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(
        ids.contains(&fort.as_str()) && ids.contains(&beta.as_str()),
        "{ids:?}"
    );
    let distances: Vec<f64> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["times_usual"].as_f64().unwrap())
        .collect();
    assert!(distances[0] >= distances[1]);
}

#[tokio::test]
async fn the_asset_page_carries_the_last_reading() {
    let w = World::open(100).await;
    let today = today_in_brazil(OffsetDateTime::now_utc()).to_string();
    common::seal::screened(&w.exchange.pool, "FORT3", "stock", dec!(1000)).await;
    common::seal::screened(&w.exchange.pool, "NEXT3", "stock", dec!(1000)).await;
    let page = w.read("/market/assets/FORT3").await;
    assert_eq!(page["symbol"], "FORT3");
    assert_eq!(
        page["movement"],
        json!({ "session": LAST.to_string(), "reading": "euphoria" })
    );
    assert_eq!(page["session_state"]["today"], today);
    let page = w.read("/market/assets/NEXT3").await;
    assert_eq!(page["movement"], Value::Null);
}

/// Segunda-feira, o pregão seguinte ao último lido.
const TODAY: OffsetDateTime = datetime!(2026-12-21 14:32 -3);

#[tokio::test]
async fn the_session_underway_has_a_price_and_no_reading() {
    let w = World::open(130).await;
    let quotes = &w.app.state.quotes;
    // Fora do pregão não há bloco de hoje, nem ninguém é acompanhado.
    for idle in [
        datetime!(2026-12-19 14:32 -3),
        datetime!(2026-12-21 09:30 -3),
    ] {
        assert_eq!(w.at("BETA3", idle).await["live"], Value::Null);
    }
    assert_eq!(w.exchange.count("live_watches").await, 0);

    // A página abriu no pregão: o papel passa a ser acompanhado.
    let first = w.at("BETA3", TODAY).await;
    assert_eq!(first["session_state"]["state"], "open");
    assert_eq!(first["live"]["status"], "not_tracked");
    assert_eq!(first["live"]["price"], Value::Null);
    assert_eq!(first["live"]["previous_session"], LAST.to_string());
    assert_eq!(first["days"].as_array().unwrap().len(), 60);
    assert_eq!(w.exchange.count("live_watches").await, 1);

    // Seguido e com preço: contra o último fechamento, já sem o provento que
    // saiu do preço na abertura.
    let close = first["live"]["previous_close"].as_f64().unwrap();
    w.quoted("BETA3.SA").await;
    w.follow("BETA3").await;
    w.exchange.record_cash("BETA3", LAST, 1.0).await;
    let tick = Tick {
        symbol: "BETA3.SA".into(),
        price: dec!(18.5),
        traded_at: TODAY,
        volume: DayVolume::new(50_000, TODAY),
    };
    w.db.store.apply_ticks(&[tick], TODAY).await.unwrap();
    quotes.live().connection().set(true);
    let live = &w.at("BETA3", TODAY).await["live"];
    assert_eq!(
        (&live["status"], &live["price"]),
        (&json!("live"), &json!(18.5))
    );
    let expected = ((18.5 + 1.0) / close - 1.0) * 100.0;
    assert!(
        (live["change_percent"].as_f64().unwrap() - expected).abs() < 1e-3,
        "{live}"
    );
    assert_eq!(
        live["notes"],
        json!([{ "type": "ex_income", "amount": 1.0 }])
    );
    // Títulos com títulos: metade de um dia inteiro comum, 5% de 1 milhão.
    assert_eq!(live["quantity"], 50_000.0);
    assert_eq!(live["normal_quantity"], 100_000.0);
    assert_eq!(live["issued_share_percent"], 5.0);
    assert_eq!(live["normal_issued_share_percent"], 10.0);
    assert!(live["usual_move_percent"].as_f64().unwrap() > 0.0);

    // Fechado, o arquivo da B3 ainda não chegou: o preço do fim fica.
    let evening = w.at("BETA3", datetime!(2026-12-21 19:00 -3)).await;
    assert_eq!(evening["session_state"]["state"], "awaiting_file");
    assert_eq!(evening["live"]["status"], "live");
}

#[tokio::test]
async fn before_the_first_round_it_says_how_far_it_is() {
    let w = World::closed(34).await;
    let computing = json!({ "sessions_read": 34, "sessions_needed": 60 });
    w.hold("", "br_stocks", "FORT3").await;
    let market = w.read("/market/movements").await;
    assert_eq!(market["session_state"]["computing"], computing);
    assert_eq!(market["session_state"]["last_session"], Value::Null);
    assert_eq!(
        (&market["session"], &market["rows"]),
        (&Value::Null, &json!([]))
    );
    assert_eq!(market["computed_at"], Value::Null);
    assert_eq!(market["owned"]["covered"], 1);
    let asset = w.read("/market/assets/FORT3/movement").await;
    assert_eq!(
        (&asset["coverage"], &asset["days"]),
        (&json!("covered"), &json!([]))
    );
    let mine = w.read("/portfolio/movement").await;
    assert_eq!((&mine["covered"], &mine["items"]), (&json!(1), &json!([])));
}

/// O código e a variação de cada papel da lista.
fn moves(list: &Value) -> Vec<(String, f64)> {
    let list = list.as_array().unwrap().iter();
    list.map(|row| (row["symbol"].as_str().unwrap().to_owned(), change(row)))
        .collect()
}

#[tokio::test]
async fn the_movers_are_the_extremes_of_the_market_day() {
    let w = World::open(130).await;
    w.hold("", "br_stocks", "DLTA3").await;
    let other = create_portfolio(w.router(), "Outra").await;
    w.hold(&format!("/portfolios/{other}"), "br_stocks", "FORT3")
        .await;
    w.follow("OMGA3").await;
    w.follow("QUIE3").await;
    let market = w.read("/market/movements").await;
    let expected = |min: f64, up: bool, limit: usize| {
        let mut out: Vec<(String, f64)> = rows(&market)
            .iter()
            .filter(|row| row["reading"] != "no_trade")
            .filter(|row| row["normal_volume"].as_f64().is_some_and(|v| v >= min))
            .map(|row| (row["symbol"].as_str().unwrap().to_owned(), change(row)))
            .filter(|(_, change)| if up { *change > 0.0 } else { *change < 0.0 })
            .collect();
        out.sort_by(|a, b| {
            let size = b.1.abs().total_cmp(&a.1.abs());
            size.then_with(|| a.0.cmp(&b.0))
        });
        out.truncate(limit);
        out
    };
    let all = w.read("/market/movers?min_normal_volume=0&limit=10").await;
    assert_eq!(all["session"], LAST.to_string());
    assert_eq!(all["session_state"], market["session_state"]);
    // QUIE3 não negociou: fica fora, mesmo seguido.
    assert_eq!(all["papers"], json!(COVERED - 1));
    assert_eq!(moves(&all["up"]), expected(0.0, true, 10));
    assert_eq!(moves(&all["down"]), expected(0.0, false, 10));
    let short = w.read("/market/movers?min_normal_volume=0").await;
    assert_eq!(short["up"].as_array().unwrap().len(), 3);
    assert_eq!(moves(&short["up"])[0].0, "FORT3");
    assert_eq!(moves(&short["down"])[0].0, "DLTA3");

    // O corte é pelo volume normal, o mesmo número da outra rota.
    let mut volumes: Vec<f64> = rows(&market)
        .iter()
        .filter_map(|row| row["normal_volume"].as_f64())
        .collect();
    volumes.sort_by(f64::total_cmp);
    let middle = volumes[volumes.len() / 2].floor();
    let cut = w
        .read(&format!(
            "/market/movers?limit=10&min_normal_volume={middle}"
        ))
        .await;
    let passed = volumes.iter().filter(|v| **v >= middle).count();
    assert!(passed > 0 && passed <= COVERED);
    assert_eq!(moves(&cut["up"]), expected(middle, true, 10));
    assert_eq!(moves(&cut["down"]), expected(middle, false, 10));
    let none = w.read("/market/movers?min_normal_volume=4000000000").await;
    assert_eq!((&none["papers"], &none["up"]), (&json!(0), &json!([])));
    assert_eq!(
        w.read("/market/movers").await["min_normal_volume"],
        1_000_000
    );

    // O que é da pessoa muda com a carteira do prefixo; o que ela segue, não.
    let marks = |body: &Value, side: &str, symbol: &str| {
        let row = find(&body[side], "symbol", symbol);
        (row["in_portfolio"] == true, row["followed"] == true)
    };
    let query = "market/movers?min_normal_volume=0&limit=10";
    for (prefix, fort, dlta) in [
        (String::new(), false, true),
        (format!("/portfolios/{other}"), true, false),
        ("/portfolios/all".to_owned(), true, true),
    ] {
        let body = w.read(&format!("{prefix}/{query}")).await;
        assert_eq!(marks(&body, "up", "FORT3"), (fort, false), "{prefix}");
        assert_eq!(marks(&body, "down", "DLTA3"), (dlta, false), "{prefix}");
        assert_eq!(marks(&body, "up", "OMGA3"), (false, true), "{prefix}");
    }
}

/// Dois papéis com a mesma variação: na frente, o primeiro pelo código.
#[tokio::test]
async fn the_movers_with_the_same_change_go_by_the_symbol() {
    let w = World::open(130).await;
    let isin_of = |symbol: &str| isin(symbol);
    for symbol in ["ZETA3", "OMGA3", "FORT3"] {
        sqlx::query("update movement_days set change = 0.11 where isin = $1 and trade_date = $2")
            .bind(isin_of(symbol))
            .bind(LAST)
            .execute(&w.exchange.pool)
            .await
            .unwrap();
    }
    let body = w.read("/market/movers?min_normal_volume=0&limit=2").await;
    assert_eq!(
        moves(&body["up"]),
        [("FORT3".to_owned(), 11.0), ("OMGA3".to_owned(), 11.0)]
    );
}

#[tokio::test]
async fn the_movers_without_a_reading_and_with_a_bad_query() {
    let w = World::closed(130).await;
    let body = w.read("/market/movers").await;
    assert_eq!(body["session"], Value::Null);
    assert_eq!(
        body["session_state"],
        w.read("/market/movements").await["session_state"]
    );
    assert_eq!(
        (&body["papers"], &body["up"], &body["down"]),
        (&json!(0), &json!([]), &json!([]))
    );
    for bad in [
        "limit=0",
        "limit=11",
        "min_normal_volume=-1",
        "min_normal_volume=x",
        "session=2026-12-18",
    ] {
        let uri = format!("/market/movers?{bad}");
        assert_eq!(
            w.status(&uri).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{bad}"
        );
    }
}
