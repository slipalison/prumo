//! A renda de 12 meses mês a mês (a soma móvel da tela) contra o resumo do
//! servidor, e os meses em que o ativo costuma pagar
//! (`GET /api/v1/income/typical-months`), contra um Postgres de verdade, com o
//! histórico de dividendos do Yahoo falso. Carteira, símbolos e valores
//! FICTÍCIOS; as datas andam com o dia de hoje.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::auth::DevAuthenticator;
use prumo::dividends::{DividendError, DividendEvent, DividendHistory, DividendProvider};
use prumo::domain::income::{today_in_brazil, YearMonth};
use prumo::http::{AppState, BuildInfo};
use prumo::income::IncomeService;
use prumo::live::LiveQuotes;
use prumo::quotes::Quote;
use prumo::service::QuoteService;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Month, OffsetDateTime};

/// O histórico do Yahoo por símbolo (`FICT11.SA`).
#[derive(Default)]
struct FakeDividends {
    histories: Mutex<HashMap<String, DividendHistory>>,
}

impl FakeDividends {
    fn set(&self, symbol: &str, currency: &str, events: Vec<DividendEvent>) {
        self.histories.lock().unwrap().insert(
            symbol.to_owned(),
            DividendHistory {
                currency: currency.to_owned(),
                events,
            },
        );
    }
}

#[async_trait]
impl DividendProvider for FakeDividends {
    async fn history(&self, provider_symbol: &str) -> Result<DividendHistory, DividendError> {
        self.histories
            .lock()
            .unwrap()
            .get(provider_symbol)
            .cloned()
            .ok_or(DividendError::NotFound)
    }
}

struct Person {
    router: axum::Router,
    dividends: Arc<FakeDividends>,
    income: Arc<IncomeService>,
}

fn person(db: &Database, email: &str, dir: &tempfile_dir::Dir) -> Person {
    let dividends = Arc::new(FakeDividends::default());
    let quotes = FakeQuotes::with_market();
    {
        let mut prices = quotes.prices.lock().unwrap();
        prices.insert("FICT11.SA".to_owned(), (dec!(100), "BRL", "Fundo Ficticio"));
        prices.insert("SEMI3.SA".to_owned(), (dec!(20), "BRL", "Empresa Ficticia"));
        prices.insert("NOVA3.SA".to_owned(), (dec!(10), "BRL", "Empresa Nova"));
        prices.insert("SEMPAG3.SA".to_owned(), (dec!(10), "BRL", "Nao Paga"));
    }
    let state = AppState::new(
        db.store.clone(),
        Arc::new(DevAuthenticator::new(email)),
        Arc::new(QuoteService::new(
            db.store.clone(),
            quotes,
            LiveQuotes::new(db.store.clone()),
        )),
        BuildInfo {
            version: "9.9.9".into(),
            commit: "abc1234".into(),
        },
        None,
    )
    .with_dividend_provider(dividends.clone());
    Person {
        income: state.income.clone(),
        router: prumo::http::public_router(state, &dir.path()),
        dividends,
    }
}

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

/// O dia `day` do mês `month`.
fn at(month: YearMonth, day: u8) -> Date {
    Date::from_calendar_date(month.year, Month::try_from(month.month).unwrap(), day).unwrap()
}

/// O mês de hoje, `back` meses atrás.
fn months_ago(back: i32) -> YearMonth {
    YearMonth::of(today()).shift(-back)
}

async fn add_asset(p: &Person, body: Value) -> String {
    let reply = post(&p.router, "/api/v1/assets", body).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body["id"].as_str().unwrap().to_owned()
}

async fn fetch(p: &Person, uri: &str) -> Value {
    let reply = get(&p.router, uri).await;
    assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
    reply.body
}

fn event(ex_date: Date, amount: Decimal) -> DividendEvent {
    DividendEvent { ex_date, amount }
}

fn asset_of<'a>(report: &'a Value, symbol: &str) -> &'a Value {
    find(&report["assets"], "symbol", symbol)
}

#[tokio::test]
async fn the_rolling_twelve_months_match_the_summary_totals() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let me = person(&db, "movel@prumo.test", &dir);
    let fii = add_asset(
        &me,
        json!({ "asset_class": "br_reits", "symbol": "FICT11" }),
    )
    .await;
    // 26 meses de rendimento, no dia 10 (o do mês de hoje pode ainda estar por vir).
    let mut cents = 0;
    for back in 0..26 {
        cents += 350;
        let amount = 100.0 + f64::from(cents) / 100.0;
        let month = months_ago(back);
        let reply = post(
            &me.router,
            "/api/v1/income",
            json!({
                "asset_id": fii, "kind": "reit_income",
                "ex_date": at(month, 5).to_string(), "pay_date": at(month, 10).to_string(),
                "amount_per_unit": amount, "quantity": 1
            }),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    }

    let summary = fetch(&me, "/api/v1/income/summary").await;
    let history = fetch(
        &me,
        "/api/v1/income/history?interval=month&basis=payment&group=total&value=net",
    )
    .await;
    let current = YearMonth::of(today()).label();
    let received: Vec<f64> = history["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["start"].as_str().unwrap() <= current.as_str())
        .map(|b| b["received"].as_f64().unwrap())
        .collect();
    assert!(received.len() >= 26, "{}", received.len());
    // A soma móvel de hoje é o `total_12m`; a de 12 meses atrás, o `total_prev_12m`.
    let rolling_at = |last: usize| -> f64 { received[last - 11..=last].iter().sum() };
    let last = received.len() - 1;
    let near = |a: f64, b: f64| (a - b).abs() < 0.005;
    assert!(
        near(rolling_at(last), summary["total_12m"].as_f64().unwrap()),
        "hoje: {} contra {}",
        rolling_at(last),
        summary["total_12m"]
    );
    assert!(
        near(
            rolling_at(last - 12),
            summary["total_prev_12m"].as_f64().unwrap()
        ),
        "12 meses atrás: {} contra {}",
        rolling_at(last - 12),
        summary["total_prev_12m"]
    );
}

#[tokio::test]
async fn typical_months_of_the_portfolio_and_of_a_single_symbol() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let me = person(&db, "tipicos@prumo.test", &dir);

    // FII mensal: um pagamento por mês nos 60 meses fechados (data ex no dia 15).
    me.dividends.set(
        "FICT11.SA",
        "BRL",
        (1..=60)
            .map(|back| event(at(months_ago(back), 15), dec!(0.85)))
            .collect(),
    );
    // Ação semestral: junho e dezembro, de seis anos atrás até o ano que vem.
    let this_year = today().year();
    let semester: Vec<DividendEvent> = (this_year - 6..=this_year + 1)
        .flat_map(|year| {
            [(6, dec!(0.40)), (12, dec!(0.60))]
                .map(|(month, amount)| event(at(YearMonth { year, month }, 15), amount))
        })
        .collect();
    me.dividends.set("SEMI3.SA", "BRL", semester);
    // Ação que começou a pagar há 8 meses e outra que existe mas não paga.
    me.dividends.set(
        "NOVA3.SA",
        "BRL",
        (1..=8)
            .map(|back| event(at(months_ago(back), 15), dec!(0.10)))
            .collect(),
    );
    me.dividends.set("SEMPAG3.SA", "BRL", vec![]);

    for (class, symbol) in [
        ("br_reits", "FICT11"),
        ("br_stocks", "SEMI3"),
        ("br_stocks", "NOVA3"),
        ("br_stocks", "SEMPAG3"),
    ] {
        add_asset(&me, json!({ "asset_class": class, "symbol": symbol })).await;
    }
    // Uma criptomoeda não paga provento: fica de fora da carteira.
    add_asset(&me, json!({ "asset_class": "crypto", "symbol": "BTC" })).await;
    me.income.settle().await;

    let report = fetch(&me, "/api/v1/income/typical-months").await;
    assert_eq!(report["today"], today().to_string());
    assert_eq!(report["window_months"], 60);
    assert_eq!(report["assets"].as_array().unwrap().len(), 4);

    let fii = asset_of(&report, "FICT11");
    assert_eq!(fii["status"], "ok");
    assert_eq!(fii["history_months"], 60);
    assert_eq!(fii["payments"], 60);
    assert!(fii["asset_id"].is_string());
    for month in fii["months"].as_array().unwrap() {
        assert_eq!(month["years_paid"], 5);
        assert_eq!(month["years_observed"], 5);
        assert_eq!(month["typical"], 0.85);
        assert_eq!(month["paid_last_12m"], true);
    }
    assert_eq!(fii["cadence"]["recent_months"], 12);
    assert_eq!(fii["cadence"]["changed"], false);

    let semi = asset_of(&report, "SEMI3");
    assert_eq!(semi["status"], "ok");
    for month in semi["months"].as_array().unwrap() {
        let number = month["month"].as_u64().unwrap();
        let pays = number == 6 || number == 12;
        assert_eq!(
            month["years_paid"],
            if pays { 5 } else { 0 },
            "mês {number}"
        );
        assert_eq!(month["years_observed"], 5);
        assert_eq!(month["typical"].is_null(), !pays);
    }
    assert_eq!(semi["months"][5]["typical"], 0.4);
    assert_eq!(semi["months"][11]["typical"], 0.6);
    // A data com é o pregão antes da data ex: ainda no mesmo mês, antes do dia 15.
    let day = semi["months"][5]["typical_day"].as_u64().unwrap();
    assert!((10..=14).contains(&day), "{day}");
    assert_eq!(semi["cadence"]["recent_months"], 2);

    // O ativo novo diz quantos meses tem.
    let nova = asset_of(&report, "NOVA3");
    assert_eq!(nova["status"], "ok");
    assert_eq!(nova["history_months"], 8);
    assert!(nova["months"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["years_observed"].as_u64().unwrap() <= 1));
    assert!(nova["cadence"].is_null());

    assert_eq!(asset_of(&report, "SEMPAG3")["status"], "no_payments");
    assert!(asset_of(&report, "SEMPAG3")["months"]
        .as_array()
        .unwrap()
        .is_empty());

    // Um ativo qualquer, pelo símbolo e pela classe: o mesmo número, sem asset_id.
    let single = fetch(
        &me,
        "/api/v1/income/typical-months?symbol=fict11&asset_class=br_reits",
    )
    .await;
    assert_eq!(single["assets"].as_array().unwrap().len(), 1);
    assert_eq!(single["assets"][0]["status"], "ok");
    assert_eq!(single["assets"][0]["months"], fii["months"]);
    assert!(single["assets"][0]["asset_id"].is_null());
}

#[tokio::test]
async fn a_symbol_without_history_is_pending_and_a_class_without_dividends_is_unsupported() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let me = person(&db, "pendente@prumo.test", &dir);

    // O provedor tem o histórico, mas o banco ainda não: a primeira resposta é
    // "pendente" e dispara a busca em segundo plano.
    me.dividends.set(
        "CHEGOU3.SA",
        "BRL",
        (1..=24)
            .map(|back| event(at(months_ago(back), 15), dec!(1)))
            .collect(),
    );
    let uri = "/api/v1/income/typical-months?symbol=CHEGOU3&asset_class=br_stocks";
    let first = fetch(&me, uri).await;
    assert_eq!(first["assets"][0]["status"], "pending");
    assert_eq!(first["assets"][0]["months"], json!([]));
    me.income.settle().await;
    let filled = fetch(&me, uri).await;
    assert_eq!(filled["assets"][0]["status"], "ok");
    assert_eq!(filled["assets"][0]["history_months"], 24);

    // O provedor não conhece o símbolo: continua pendente, sem erro.
    let unknown = "/api/v1/income/typical-months?symbol=DESCONH3&asset_class=br_stocks";
    assert_eq!(fetch(&me, unknown).await["assets"][0]["status"], "pending");
    me.income.settle().await;
    assert_eq!(fetch(&me, unknown).await["assets"][0]["status"], "pending");

    let crypto = fetch(
        &me,
        "/api/v1/income/typical-months?symbol=BTC&asset_class=crypto",
    )
    .await;
    assert_eq!(crypto["assets"][0]["status"], "unsupported");
}

#[tokio::test]
async fn a_foreign_asset_is_converted_to_reais_when_the_exchange_rate_is_known() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let me = person(&db, "exterior@prumo.test", &dir);
    me.dividends.set(
        "FORE",
        "USD",
        (1..=12)
            .map(|back| event(at(months_ago(back), 20), dec!(1)))
            .collect(),
    );
    me.income
        .fill(&["FORE".to_owned()], OffsetDateTime::now_utc())
        .await;
    let uri = "/api/v1/income/typical-months?symbol=FORE&asset_class=intl_stocks";
    // Sem a cotação do dólar, a conta espera.
    assert_eq!(fetch(&me, uri).await["assets"][0]["status"], "pending");

    db.store
        .upsert_quote(
            &Quote {
                symbol: "USDBRL=X".to_owned(),
                price: dec!(5),
                currency: "BRL".to_owned(),
                name: None,
                traded_at: None,
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
    let report = fetch(&me, uri).await;
    let asset = &report["assets"][0];
    assert_eq!(asset["status"], "ok");
    assert_eq!(asset["history_months"], 12);
    // US$ 1,00 por pagamento, a R$ 5,00: R$ 5,00 por cota, bruto. A data com dos EUA é a data ex.
    let paid: Vec<&Value> = asset["months"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["years_paid"] == 1)
        .collect();
    assert_eq!(paid.len(), 12);
    assert!(paid
        .iter()
        .all(|m| m["typical"] == 5.0 && m["typical_day"] == 20));
}

#[tokio::test]
async fn the_query_is_validated() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let me = person(&db, "validacao@prumo.test", &dir);
    for uri in [
        "/api/v1/income/typical-months?symbol=FICT11",
        "/api/v1/income/typical-months?symbol=%20&asset_class=br_stocks",
        "/api/v1/income/typical-months?asset_class=nao_existe&symbol=X",
        "/api/v1/income/typical-months?outro=1",
    ] {
        let reply = get(&me.router, uri).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{uri}: {}",
            reply.text
        );
    }
}
