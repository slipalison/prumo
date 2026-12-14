//! IR do exterior (Lei 14.754/2023) contra um Postgres de verdade, com uma
//! carteira fictícia: o livro em dólar convertido pela PTAX guardada, o
//! dividendo com o crédito dos 30% limitado aos 15%, o prejuízo de antes do
//! Prumo, dois titulares com apurações separadas, a apuração da B3 igual com
//! e sem os ativos dos EUA, e a busca da PTAX no SGS.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use prumo::domain::tax::abroad::Ptax;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use sqlx::PgPool;
use time::macros::date;
use uuid::Uuid;

async fn asset(
    pool: &PgPool,
    user: Uuid,
    portfolio: Uuid,
    class: &str,
    symbol: &str,
    b3: bool,
) -> Uuid {
    let id = Uuid::new_v4();
    let instrument = if b3 { "stock" } else { "unsupported" };
    sqlx::query(
        "insert into assets (id, user_id, portfolio_id, asset_class, symbol, display_name, quantity, listed_on_b3, tax_instrument)
         values ($1, $2, $3, $4, $5, $5 || ' Inc.', 0, $6, $7)",
    )
    .bind(id)
    .bind(user)
    .bind(portfolio)
    .bind(class)
    .bind(symbol)
    .bind(b3)
    .bind(instrument)
    .execute(pool)
    .await
    .unwrap();
    id
}

/// Um negócio: em dólar com o câmbio do Yahoo (que a conta troca pela PTAX),
/// ou em reais.
async fn trade(
    pool: &PgPool,
    asset: Uuid,
    kind: &str,
    date: &str,
    quantity: i64,
    price: Decimal,
    usd: bool,
) {
    sqlx::query(
        "insert into transactions (id, user_id, portfolio_id, asset_id, symbol, asset_class, display_name, kind,
                                   trade_date, quantity, unit_price, currency, fx_rate)
         select gen_random_uuid(), a.user_id, a.portfolio_id, a.id, a.symbol, a.asset_class, a.display_name,
                $2, $3::date, $4, $5, $6, $7
           from assets a where a.id = $1",
    )
    .bind(asset)
    .bind(kind)
    .bind(date)
    .bind(Decimal::from(quantity))
    .bind(price)
    .bind(if usd { "USD" } else { "BRL" })
    .bind(usd.then_some(dec!(9.99)))
    .execute(pool)
    .await
    .unwrap();
}

async fn dividend(
    pool: &PgPool,
    asset: Uuid,
    kind: &str,
    date: &str,
    gross: Decimal,
    withheld: Decimal,
) {
    sqlx::query(
        "insert into income_events (id, user_id, portfolio_id, asset_id, symbol, display_name, kind, pay_date,
                                    amount_per_unit, quantity, gross, withholding, net, source)
         select gen_random_uuid(), a.user_id, a.portfolio_id, a.id, a.symbol, a.display_name, $2, $3::date,
                $4, 1, $4, $5, $4 - $5, 'manual'
           from assets a where a.id = $1",
    )
    .bind(asset)
    .bind(kind)
    .bind(date)
    .bind(gross)
    .bind(withheld)
    .execute(pool)
    .await
    .unwrap();
}

fn ptax(day: time::Date, buy: Decimal, sell: Decimal) -> (time::Date, Ptax) {
    (day, Ptax { buy, sell })
}

#[tokio::test]
async fn the_abroad_block_follows_the_law_per_taxpayer() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "exterior@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let user = db.store.ensure_user("exterior@prumo.test").await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();
    let family = create_portfolio(&app.router, "Da Ana").await;
    let created = post(&app.router, "/api/v1/taxpayers", json!({ "name": "Ana" })).await;
    let ana: Uuid = created.body["id"].as_str().unwrap().parse().unwrap();
    let linked = put(
        &app.router,
        &format!("/api/v1/portfolios/{family}/tax/taxpayer"),
        json!({ "taxpayer_id": ana }),
    )
    .await;
    assert_eq!(linked.status, StatusCode::OK, "{}", linked.text);

    // A apuração da B3 do "Eu" antes de qualquer ativo dos EUA.
    let wege = asset(&pool, user, user, "br_stocks", "XMPL3", true).await;
    trade(&pool, wege, "buy", "2025-03-03", 2000, dec!(10), false).await;
    trade(&pool, wege, "sell", "2025-03-20", 2000, dec!(15), false).await;
    let b3_before = get(&app.router, "/api/v1/tax/months?year=2025").await;
    assert_eq!(b3_before.status, StatusCode::OK, "{}", b3_before.text);
    let irpf_before = get(&app.router, "/api/v1/tax/irpf/2025").await;

    db.store
        .upsert_tax_ptax(&[
            ptax(date!(2025 - 03 - 10), dec!(4.99), dec!(5.00)),
            ptax(date!(2025 - 06 - 13), dec!(5.39), dec!(5.40)),
            ptax(date!(2025 - 09 - 15), dec!(5.49), dec!(5.50)),
            ptax(date!(2025 - 04 - 01), dec!(5.79), dec!(5.80)),
            ptax(date!(2025 - 10 - 01), dec!(5.29), dec!(5.30)),
        ])
        .await
        .unwrap();

    // "Eu": compra 10 a US$ 100 (PTAX 5,00), vende 10 a US$ 120 (PTAX 5,50):
    // ganho de R$ 1.600; dividendo de R$ 540 com R$ 162 retidos (30%), pago
    // num sábado (14/06): vale a PTAX de sexta.
    let xmpl = asset(&pool, user, user, "intl_stocks", "XMPL", false).await;
    trade(&pool, xmpl, "buy", "2025-03-10", 10, dec!(100), true).await;
    trade(&pool, xmpl, "sell", "2025-09-15", 10, dec!(120), true).await;
    dividend(&pool, xmpl, "dividend", "2025-06-14", dec!(540), dec!(162)).await;
    // Um REIT que fica em carteira, sem venda.
    let rlty = asset(&pool, user, user, "us_reits", "RLTY", false).await;
    trade(&pool, rlty, "buy", "2025-09-15", 4, dec!(50), true).await;

    // Ana: compra 10 a US$ 100 (PTAX 5,80) e vende a US$ 90 (5,30): perda.
    let hers = asset(&pool, user, family, "intl_stocks", "XMPL", false).await;
    trade(&pool, hers, "buy", "2025-04-01", 10, dec!(100), true).await;
    trade(&pool, hers, "sell", "2025-10-01", 10, dec!(90), true).await;

    // A apuração da B3 não muda nada (fora os ativos dos EUA, que não são
    // mais "não calculado" ali).
    let b3_after = get(&app.router, "/api/v1/tax/months?year=2025").await;
    assert_eq!(b3_after.body["months"], b3_before.body["months"]);
    assert_eq!(b3_after.body["closing"], b3_before.body["closing"]);
    assert_eq!(b3_after.body["skipped"], json!([]), "{}", b3_after.text);
    let irpf_after = get(&app.router, "/api/v1/tax/irpf/2025").await;
    assert_eq!(irpf_after.body["assets"], irpf_before.body["assets"]);
    assert_eq!(
        irpf_after.body["exempt_income"],
        irpf_before.body["exempt_income"]
    );
    assert_eq!(
        irpf_after.body["exclusive_income"],
        irpf_before.body["exclusive_income"]
    );

    // --- o exterior do "Eu" -----------------------------------------------
    let mine = get(&app.router, "/api/v1/tax/abroad/2025").await;
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.text);
    let body = &mine.body;
    assert_eq!(body["taxpayer"]["is_self"], true);
    assert_eq!(body["covered_years"], json!([2024, 2025, 2026]));
    let sale = &body["realizations"][0];
    assert_eq!(sale["symbol"], "XMPL");
    assert_eq!(sale["cost"], 5000.0);
    assert_eq!(sale["proceeds"], 6600.0);
    assert_eq!(sale["result"], 1600.0);
    assert_eq!(sale["ptax"]["day"], "2025-09-15");
    let income = &body["incomes"][0];
    assert_eq!(income["income"], "stock_dividend");
    assert_eq!(income["credit_limit"], 81.0);
    assert_eq!(income["ptax"]["day"], "2025-06-13");
    let s = &body["summary"];
    assert_eq!(s["base"], 2140.0);
    assert_eq!(s["tax_before_credit"], 321.0);
    assert_eq!(s["foreign_tax_paid"], 162.0);
    assert_eq!(s["credit"], 81.0);
    assert_eq!(s["tax_due"], 240.0);
    let doubts = body["doubts"].as_array().unwrap();
    assert!(
        doubts.contains(&json!("abroad_ptax_previous_day")),
        "{doubts:?}"
    );
    assert!(doubts.contains(&json!("abroad_foreign_tax_field")));
    assert!(body["notices"]
        .as_array()
        .unwrap()
        .contains(&json!("payment_in_reais")));
    let reit = find(&body["assets"], "symbol", "RLTY");
    assert_eq!(reit["kind"], "reit");
    assert_eq!(reit["country_code"], "249");
    assert_eq!(reit["current"]["cost"], 1100.0);
    assert_eq!(reit["current"]["foreign_cost"], 200.0);
    assert_eq!(reit["previous"]["quantity"], 0.0);
    let xmpl_sheet = find(&body["assets"], "symbol", "XMPL");
    assert_eq!(xmpl_sheet["result"], 2140.0);
    assert_eq!(xmpl_sheet["foreign_tax"], 162.0);
    assert_eq!(xmpl_sheet["foreign_tax_deductible"], 81.0);
    assert_eq!(body["ptax_through"], "2025-10-01");
    // "Todas" apura o "Eu", como o resto de /tax/*.
    let all = get(&app.router, "/api/v1/portfolios/all/tax/abroad/2025").await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["summary"], body["summary"]);

    // --- a Ana, à parte ---------------------------------------------------
    let hers = get(
        &app.router,
        &format!("/api/v1/portfolios/{family}/tax/abroad/2025"),
    )
    .await;
    assert_eq!(hers.status, StatusCode::OK, "{}", hers.text);
    assert_eq!(hers.body["taxpayer"]["name"], "Ana");
    let s = &hers.body["summary"];
    // 10 × 100 × 5,80 = R$ 5.800; 10 × 90 × 5,30 = R$ 4.770.
    assert_eq!(s["losses"], 1030.0);
    assert_eq!(s["tax_due"], 0.0);
    assert_eq!(s["carried_out"], 1030.0);
    // Em 2026 a perda dela entra como prejuízo de anos anteriores.
    let next = get(
        &app.router,
        &format!("/api/v1/portfolios/{family}/tax/abroad/2026"),
    )
    .await;
    assert_eq!(next.body["summary"]["carried_in"], 1030.0);

    // O prejuízo de antes do Prumo do "Eu" entra na conta dele.
    let saved = put(
        &app.router,
        "/api/v1/tax/carryforward",
        json!({ "year": 2025, "abroad_loss": 140 }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["abroad_loss"], 140.0);
    let with_balance = get(&app.router, "/api/v1/tax/abroad/2025").await;
    assert_eq!(with_balance.body["summary"]["carried_in"], 140.0);
    assert_eq!(with_balance.body["summary"]["base"], 2000.0);
    assert_eq!(with_balance.body["since_year"], 2025);
    let before_law = get(&app.router, "/api/v1/tax/abroad/2023").await;
    assert_eq!(before_law.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(before_law.body["code"], "tax_year_not_covered");
}

#[tokio::test]
async fn a_missing_ptax_leaves_the_asset_pending() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "semptax@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let user = db.store.ensure_user("semptax@prumo.test").await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();
    let xmpl = asset(&pool, user, user, "intl_stocks", "XMPL", false).await;
    trade(&pool, xmpl, "buy", "2025-03-10", 1, dec!(100), true).await;
    let reply = get(&app.router, "/api/v1/tax/abroad/2025").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.body["skipped"][0]["reason"], "missing_ptax");
    assert_eq!(reply.body["skipped"][0]["date"], "2025-03-10");
    assert_eq!(reply.body["ptax_through"], Value::Null);
    assert_eq!(reply.body["assets"], json!([]));
}

#[tokio::test]
async fn ptax_sync_joins_the_two_series_and_revisits_the_last_week() {
    use prumo::tax_ptax::TaxPtaxSync;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    // Como o SGS respondeu em 02/12/2026 (séries 1 e 10813), o 31/12 repete
    // a PTAX do dia 30.
    let sell = r#"[{"data":"30/12/2025","valor":"5.5024"},{"data":"31/12/2025","valor":"5.5024"},{"data":"02/01/2026","valor":"5.4372"}]"#;
    let buy = r#"[{"data":"30/12/2025","valor":"5.5018"},{"data":"31/12/2025","valor":"5.5018"},{"data":"02/01/2026","valor":"5.4366"}]"#;
    Mock::given(method("GET"))
        .and(path("/dados/serie/bcdata.sgs.1/dados"))
        .and(query_param("dataInicial", "25/12/2025"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(sell, "application/json"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/dados/serie/bcdata.sgs.10813/dados"))
        .and(query_param("dataInicial", "25/12/2025"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(buy, "application/json"))
        .expect(1)
        .mount(&server)
        .await;
    let db = database().await;
    // Já guardado até 01/01/2026 (de uma rodada anterior): volta uma semana.
    db.store
        .upsert_tax_ptax(&[ptax(date!(2026 - 01 - 01), dec!(5.5018), dec!(5.5024))])
        .await
        .unwrap();
    let sync = TaxPtaxSync::with_base(db.store.clone(), reqwest::Client::new(), &server.uri());
    assert_eq!(sync.run_once(date!(2026 - 01 - 02)).await.unwrap(), 3);
    let stored = db
        .store
        .tax_ptax(date!(2025 - 12 - 01), date!(2026 - 01 - 31))
        .await
        .unwrap();
    assert_eq!(stored[&date!(2026 - 01 - 02)].sell, dec!(5.4372));
    assert_eq!(stored[&date!(2025 - 12 - 31)].buy, dec!(5.5018));
    // Em dia: nem vai à rede (cada mock espera uma chamada só).
    assert_eq!(sync.run_once(date!(2026 - 01 - 02)).await.unwrap(), 0);

    // Fonte fora do ar: erro, e o guardado continua.
    let down = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&down)
        .await;
    let failing = TaxPtaxSync::with_base(db.store.clone(), reqwest::Client::new(), &down.uri());
    assert!(failing.run_once(date!(2026 - 01 - 10)).await.is_err());
    assert_eq!(
        db.store.tax_ptax_span().await.unwrap().unwrap().1,
        date!(2026 - 01 - 02)
    );
}

/// A PTAX passou a começar em 1995 (a simulação em dólar): o banco que já
/// tinha a série desde 2000 recebe o que falta antes, uma vez só.
#[tokio::test]
async fn ptax_sync_fills_the_years_before_the_first_stored_day() {
    use prumo::tax_ptax::{TaxPtaxSync, FIRST_DAY};
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    assert_eq!(FIRST_DAY, date!(1995 - 01 - 01));
    let server = MockServer::start().await;
    // Como o SGS respondeu em 14/12/2026 (séries 1 e 10813, janeiro de 1995).
    let sell = r#"[{"data":"02/01/1995","valor":"0.8450"},{"data":"03/01/1995","valor":"0.8460"}]"#;
    let buy = r#"[{"data":"02/01/1995","valor":"0.8430"},{"data":"03/01/1995","valor":"0.8440"}]"#;
    for (series, body) in [("1", sell), ("10813", buy)] {
        Mock::given(method("GET"))
            .and(path(format!("/dados/serie/bcdata.sgs.{series}/dados")))
            .and(query_param("dataInicial", "01/01/1995"))
            .and(query_param("dataFinal", "02/01/2000"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
            .expect(1)
            .mount(&server)
            .await;
    }
    let db = database().await;
    db.store
        .upsert_tax_ptax(&[
            ptax(date!(2000 - 01 - 03), dec!(1.8003), dec!(1.8011)),
            ptax(date!(2026 - 01 - 02), dec!(5.4366), dec!(5.4372)),
        ])
        .await
        .unwrap();
    let sync = TaxPtaxSync::with_base(db.store.clone(), reqwest::Client::new(), &server.uri());
    assert_eq!(sync.run_once(date!(2026 - 01 - 02)).await.unwrap(), 2);
    let early = db
        .store
        .tax_ptax(date!(1995 - 01 - 01), date!(1995 - 01 - 31))
        .await
        .unwrap();
    assert_eq!(early[&date!(1995 - 01 - 02)].sell, dec!(0.8450));
    assert_eq!(early[&date!(1995 - 01 - 03)].buy, dec!(0.8440));
    // Completa: a rodada seguinte não pede o começo de novo (cada mock espera
    // uma chamada só).
    assert_eq!(sync.run_once(date!(2026 - 01 - 02)).await.unwrap(), 0);
}
