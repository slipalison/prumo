//! Fundamentos dos EUA contra uma SEC falsa (wiremock, JSON no formato real da
//! `company_tickers`, da `submissions` e da `companyfacts`) e um Postgres de
//! verdade: a tarefa sem `SEC_USER_AGENT` (não pede nada, a tela diz por quê),
//! a leitura com o `User-Agent` certo, o GET condicional (304), as rotas da
//! seção Fundamentos, do histórico e dos resultados, o FFO do REIT e a falha
//! que guarda o último bom.
//!
//! Empresas, tickers e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use prumo::config::Secret;
use prumo::domain::asset_class::AssetClass;
use prumo::sec::client::Bases;
use prumo::sec::{tickers_due, SecService, CLAIM_FOR, RETRY_AFTER};
use prumo::store::us_fundamentals::TICKERS_KEY;
use prumo::store::{NewAsset, Store};
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::datetime;
use time::OffsetDateTime;
use uuid::Uuid;
use wiremock::matchers::{header, header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NOW: OffsetDateTime = datetime!(2026-06-30 15:00 UTC);
const UA: &str = "Fulano de Tal contato@exemplo.com";
const MODIFIED: &str = "Tue, 30 Jun 2026 10:00:00 GMT";

fn tickers() -> Value {
    json!({
        "0": { "cik_str": 1, "ticker": "XMPL", "title": "Exemplo Corp" },
        "1": { "cik_str": 2, "ticker": "XREIT", "title": "Exemplo Imoveis Trust" }
    })
}

fn submissions(name: &str, sic: &str, ticker: &str) -> Value {
    json!({
        "cik": "0000000001", "name": name, "sic": sic, "sicDescription": "Ficticio",
        "fiscalYearEnd": "1231", "tickers": [ticker], "exchanges": ["NYSE"],
        "filings": { "recent": { "form": ["10-Q", "10-K"] } }
    })
}

fn fact(start: Option<String>, end: &str, val: Value, form: &str, filed: &str) -> Value {
    let mut f = json!({ "end": end, "val": val, "accn": format!("0000000001-{}", filed), "form": form, "filed": filed });
    if let Some(start) = start {
        f["start"] = json!(start);
    }
    f
}

/// Uma empresa de calendário de 2021 a 2025 (receita 1000 × n, lucro 150 × n...).
fn company_facts() -> Value {
    let mut gaap = serde_json::Map::new();
    let mut add = |concept: &str, unit: &str, f: Value| {
        let entry = gaap
            .entry(concept.to_owned())
            .or_insert_with(|| json!({ "label": concept, "units": {} }));
        entry["units"]
            .as_object_mut()
            .unwrap()
            .entry(unit.to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap()
            .push(f);
    };
    for (i, year) in (2021..=2025).enumerate() {
        let k = i64::try_from(i).unwrap() + 1;
        let start = Some(format!("{year}-01-01"));
        let end = format!("{year}-12-31");
        let filed = format!("{}-02-20", year + 1);
        for (concept, value) in [
            ("Revenues", 1000 * k),
            ("OperatingIncomeLoss", 200 * k),
            ("DepreciationDepletionAndAmortization", 50 * k),
            ("NetIncomeLoss", 150 * k),
            ("NetCashProvidedByUsedInOperatingActivities", 220 * k),
            ("PaymentsToAcquirePropertyPlantAndEquipment", 70 * k),
            ("PaymentsOfDividends", 60 * k),
            ("PaymentsForRepurchaseOfCommonStock", 40 * k),
        ] {
            add(
                concept,
                "USD",
                fact(start.clone(), &end, json!(value), "10-K", &filed),
            );
        }
        add(
            "StockholdersEquity",
            "USD",
            fact(None, &end, json!(1000 * k), "10-K", &filed),
        );
        add(
            "WeightedAverageNumberOfDilutedSharesOutstanding",
            "shares",
            fact(start.clone(), &end, json!(100), "10-K", &filed),
        );
        add(
            "LongTermDebtNoncurrent",
            "USD",
            fact(None, &end, json!(300), "10-K", &filed),
        );
        add(
            "CashAndCashEquivalentsAtCarryingValue",
            "USD",
            fact(None, &end, json!(100), "10-K", &filed),
        );
    }
    // O 10-K seguinte reapresenta o lucro de 2024.
    add(
        "NetIncomeLoss",
        "USD",
        fact(
            Some("2024-01-01".into()),
            "2024-12-31",
            json!(590),
            "10-K",
            "2026-02-20",
        ),
    );
    json!({
        "cik": 1, "entityName": "Exemplo Corp",
        "facts": {
            "dei": { "EntityCommonStockSharesOutstanding": { "units": { "shares": [
                fact(None, "2026-02-10", json!(100), "10-K", "2026-02-20")
            ] } } },
            "us-gaap": gaap
        }
    })
}

fn reit_facts() -> Value {
    let f = |concept: &str, val: i64| {
        (
            concept.to_owned(),
            json!({ "units": { "USD": [
            fact(Some("2025-01-01".into()), "2025-12-31", json!(val), "10-K", "2026-02-25")
        ] } }),
        )
    };
    let gaap: serde_json::Map<String, Value> = [
        f("NetIncomeLoss", 110),
        f("NetIncomeLossAvailableToCommonStockholdersBasic", 100),
        f("DepreciationDepletionAndAmortization", 250),
        f("ImpairmentOfRealEstate", 30),
        f("GainLossOnSaleOfProperties", 20),
        f("PaymentsOfDividendsCommonStock", 270),
        f("Revenues", 600),
    ]
    .into_iter()
    .collect();
    let mut gaap = gaap;
    gaap.insert(
        "WeightedAverageNumberOfDilutedSharesOutstanding".into(),
        json!({ "units": { "shares": [fact(Some("2025-01-01".into()), "2025-12-31", json!(90), "10-K", "2026-02-25")] } }),
    );
    gaap.insert(
        "StockholdersEquity".into(),
        json!({ "units": { "USD": [fact(None, "2025-12-31", json!(2000), "10-K", "2026-02-25")] } }),
    );
    json!({ "cik": 2, "entityName": "Exemplo Imoveis Trust", "facts": {
        "dei": { "EntityCommonStockSharesOutstanding": { "units": { "shares": [
            fact(None, "2026-02-01", json!(100), "10-K", "2026-02-25")
        ] } } },
        "us-gaap": gaap
    } })
}

struct FakeSec {
    server: MockServer,
}

impl FakeSec {
    async fn start() -> Self {
        Self {
            server: MockServer::start().await,
        }
    }

    fn bases(&self) -> Bases {
        Bases {
            www: self.server.uri(),
            data: self.server.uri(),
        }
    }

    async fn standard(&self) {
        let ok = |body: Value| {
            ResponseTemplate::new(200)
                .set_body_json(body)
                .insert_header("last-modified", MODIFIED)
        };
        // Sem o User-Agent certo a SEC falsa recusa (como a de verdade, 403).
        Mock::given(method("GET"))
            .and(path("/files/company_tickers.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(tickers()))
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/submissions/CIK0000000001.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(submissions("Exemplo Corp", "3571", "XMPL")))
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/submissions/CIK0000000002.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(submissions("Exemplo Imoveis Trust", "6798", "XREIT")))
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/xbrl/companyfacts/CIK0000000001.json"))
            .and(header_exists("if-modified-since"))
            .respond_with(ResponseTemplate::new(304))
            .with_priority(1)
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/xbrl/companyfacts/CIK0000000001.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(company_facts()))
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/xbrl/companyfacts/CIK0000000002.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(reit_facts()))
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403))
            .with_priority(10)
            .mount(&self.server)
            .await;
    }

    async fn hits(&self) -> usize {
        self.server
            .received_requests()
            .await
            .unwrap_or_default()
            .len()
    }

    fn service(&self, store: &Store, user_agent: Option<&str>) -> SecService {
        SecService::new(
            store.clone(),
            reqwest::Client::new(),
            user_agent.map(Secret::new),
            true,
            self.bases(),
        )
    }
}

async fn us_asset(store: &Store, user: Uuid, symbol: &str, class: AssetClass) {
    store
        .insert_asset(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            &NewAsset {
                asset_class: class,
                symbol: Some(symbol.to_owned()),
                display_name: symbol.to_owned(),
                quantity: dec!(10),
                manual_price: None,
                score_override: None,
                listed_on_b3: false,
                treasury: false,
                ceiling: prumo::domain::ceiling::CeilingChoice::None,
            },
        )
        .await
        .unwrap();
}

fn api(db: &Database, email: &str) -> TestApp {
    let quotes = FakeQuotes::with_market();
    {
        let mut prices = quotes.prices.lock().unwrap();
        prices.insert("XMPL".into(), (dec!(150), "USD", "Exemplo Corp"));
        prices.insert("XREIT".into(), (dec!(54), "USD", "Exemplo Imoveis Trust"));
    }
    app(&db.store, email, quotes, "/nonexistent")
}

#[tokio::test]
async fn without_the_user_agent_nothing_is_asked_and_the_screen_says_why() {
    let db = database().await;
    let sec = FakeSec::start().await;
    sec.standard().await;
    let user = db.store.ensure_user("secoff@teste.local").await.unwrap();
    us_asset(&db.store, user, "XMPL", AssetClass::IntlStocks).await;

    let report = sec.service(&db.store, None).round(NOW).await.unwrap();
    assert_eq!(report.companies, 0);
    assert_eq!(sec.hits().await, 0, "sem SEC_USER_AGENT nada vai a SEC");

    let app = api(&db, "secoff@teste.local");
    let reply = get(
        &app.router,
        "/api/v1/market/assets/XMPL/fundamentals?class=intl_stocks",
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.body["asset"]["kind"], "unsupported");
    assert_eq!(reply.body["asset"]["reason"], "sec_disabled");
}

#[tokio::test]
async fn a_round_reads_the_sec_with_the_user_agent_and_the_screens_show_it() {
    let db = database().await;
    let sec = FakeSec::start().await;
    sec.standard().await;
    let user = db.store.ensure_user("sec@teste.local").await.unwrap();
    us_asset(&db.store, user, "XMPL", AssetClass::IntlStocks).await;
    let service = sec.service(&db.store, Some(UA));

    let report = service.round(NOW).await.unwrap();
    assert!(report.tickers);
    assert_eq!((report.companies, report.failures), (1, 0));

    let app = api(&db, "sec@teste.local");
    let reply = get(
        &app.router,
        "/api/v1/market/assets/XMPL/fundamentals?class=intl_stocks",
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    let asset = &reply.body["asset"];
    assert_eq!(asset["kind"], "company", "{}", reply.text);
    assert_eq!(asset["company"]["cvm_code"], Value::Null);
    assert_eq!(asset["company"]["name"], "Exemplo Corp");
    assert_eq!(asset["company"]["trailing"]["revenue"]["value"], 5000.0);
    // ROE = 750 / 5000.
    assert_eq!(asset["company"]["trailing"]["roe"]["value"], 0.15);
    // A reapresentação vence: 2024 com 590, não 600.
    let years = asset["company"]["years"].as_array().unwrap();
    assert_eq!(years[3]["figures"]["net_income"]["value"], 590.0);
    let us = &asset["us"];
    assert_eq!(us["currency"], "USD");
    assert_eq!(us["trailing"]["free_cash_flow"]["value"], 750.0);
    assert_eq!(us["trailing"]["net_buyback"]["value"], 200.0);
    assert_eq!(us["trailing"]["stock_issued_reported"], false);
    // 150 × 100 ações; em reais pelo câmbio do falso (5,50).
    assert_eq!(us["market"]["market_cap"]["value"], 15000.0);
    assert_eq!(us["market"]["market_cap_brl"]["value"], 82500.0);
    assert_eq!(us["market"]["price_to_earnings"]["value"], 20.0);
    assert_eq!(us["market"]["shareholder_yield"]["value"], 0.033333);

    // O histórico e os resultados da carteira levam a empresa dos EUA.
    let history = get(
        &app.router,
        "/api/v1/fundamentals/history?symbol=XMPL&class=intl_stocks",
    )
    .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text);
    assert_eq!(history.body["kind"], "company");
    assert_eq!(history.body["company"]["currency"], "USD");
    assert_eq!(
        history.body["company"]["shares_basis"],
        "cover_of_each_year"
    );
    let last = history.body["company"]["years"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last["us"]["free_cash_flow"]["value"], 750.0);
    let results = get(&app.router, "/api/v1/results").await;
    let row = find(&results.body["assets"], "symbol", "XMPL");
    assert_eq!(row["kind"], "company", "{}", results.text);
    assert_eq!(row["company"]["currency"], "USD");

    // No mesmo dia nada é pedido de novo; depois de 20 horas, o GET condicional
    // recebe 304 e o gravado continua.
    let before = sec.hits().await;
    service.round(NOW + time::Duration::hours(1)).await.unwrap();
    assert_eq!(sec.hits().await, before);
    let later = service
        .round(NOW + time::Duration::hours(21))
        .await
        .unwrap();
    assert_eq!((later.companies, later.failures), (1, 0));
    let again = get(
        &app.router,
        "/api/v1/market/assets/XMPL/fundamentals?class=intl_stocks",
    )
    .await;
    assert_eq!(
        again.body["asset"]["company"]["trailing"]["revenue"]["value"],
        5000.0
    );
}

#[tokio::test]
async fn a_reit_shows_the_ffo_and_an_opened_page_asks_for_the_reading() {
    let db = database().await;
    let sec = FakeSec::start().await;
    sec.standard().await;
    db.store.ensure_user("reit@teste.local").await.unwrap();
    let app = api(&db, "reit@teste.local");
    let service = sec.service(&db.store, Some(UA));

    // Ninguém tem o REIT: abrir a página pede a leitura e mostra "pending".
    let first = get(&app.router, "/api/v1/market/us/XREIT").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["reason"], "pending");
    service.round(NOW).await.unwrap();

    let page = get(&app.router, "/api/v1/market/us/XREIT").await;
    assert_eq!(page.body["class"], "us_reits", "{}", page.text);
    assert_eq!(page.body["name"], "Exemplo Imoveis Trust");
    assert_eq!(page.body["now"]["currency"], "USD");
    let reply = get(
        &app.router,
        "/api/v1/market/assets/XREIT/fundamentals?class=us_reits",
    )
    .await;
    let us = &reply.body["asset"]["us"];
    assert_eq!(us["reit"], true, "{}", reply.text);
    // 100 + 250 + 30 − 20.
    assert_eq!(us["trailing"]["ffo"]["value"]["value"], 360.0);
    assert_eq!(us["trailing"]["ffo"]["per_share"]["value"], 4.0);
    assert_eq!(us["trailing"]["ffo"]["affo"]["gap"], "not_computable");
    assert_eq!(us["market"]["price_to_ffo"]["value"], 15.0);
    // Símbolo que não é ticker: 404.
    let junk = get(&app.router, "/api/v1/market/us/%3Bdrop").await;
    assert_eq!(junk.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_failure_keeps_the_last_good_reading() {
    let db = database().await;
    let sec = FakeSec::start().await;
    sec.standard().await;
    let user = db.store.ensure_user("secfalha@teste.local").await.unwrap();
    us_asset(&db.store, user, "XMPL", AssetClass::IntlStocks).await;
    sec.service(&db.store, Some(UA)).round(NOW).await.unwrap();

    // Agora a SEC só responde 503.
    sec.server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&sec.server)
        .await;
    let report = sec
        .service(&db.store, Some(UA))
        .round(NOW + time::Duration::hours(21))
        .await
        .unwrap();
    assert_eq!(report.failures, 2, "a lista e a empresa falham");
    let hits = sec.hits().await;

    // Uma hora depois as duas falhas esperam: nada vai à SEC.
    let failed_at = NOW + time::Duration::hours(21);
    let report = sec
        .service(&db.store, Some(UA))
        .round(failed_at + time::Duration::hours(1))
        .await
        .unwrap();
    assert_eq!(report.failures, 0);
    assert_eq!(sec.hits().await, hits);

    // Passada a espera, a lista e a empresa são pedidas de novo (a reserva
    // não conta como tentativa: senão a empresa que falhou não voltaria mais).
    let report = sec
        .service(&db.store, Some(UA))
        .round(failed_at + RETRY_AFTER + time::Duration::minutes(1))
        .await
        .unwrap();
    assert_eq!(report.failures, 2, "{report:?}");
    let app = api(&db, "secfalha@teste.local");
    let reply = get(
        &app.router,
        "/api/v1/market/assets/XMPL/fundamentals?class=intl_stocks",
    )
    .await;
    assert_eq!(reply.body["asset"]["kind"], "company");
    assert_eq!(reply.body["asset"]["us"]["stale"], true);
}

#[tokio::test]
async fn the_tickers_claim_returns_the_state_it_reserved_and_the_wait_counts_from_the_failure() {
    let db = database().await;
    let store = &db.store;
    // Esta réplica lê o estado: a lista nunca foi lida.
    let stale = store.sec_source(TICKERS_KEY).await.unwrap();
    assert!(tickers_due(&stale, false, NOW));
    // A outra reserva, confere (304) e solta nesse meio-tempo.
    store
        .claim_sec_source(TICKERS_KEY, NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    store
        .record_sec_source_unchanged(TICKERS_KEY, NOW)
        .await
        .unwrap();
    // Esta consegue a reserva, mas o estado que volta com ela diz que não
    // precisa: não lê, e solta.
    let fresh = store
        .claim_sec_source(TICKERS_KEY, NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert!(!tickers_due(&fresh, false, NOW));
    store.release_sec_source(TICKERS_KEY).await.unwrap();

    // Vencida e com falha: a reserva não conta como tentativa.
    let failed_at = NOW + time::Duration::hours(21);
    store
        .claim_sec_source(TICKERS_KEY, failed_at, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    store
        .record_sec_source_failure(TICKERS_KEY, failed_at, "503")
        .await
        .unwrap();
    let soon = failed_at + time::Duration::hours(1);
    let waiting = store
        .claim_sec_source(TICKERS_KEY, soon, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert!(!tickers_due(&waiting, false, soon));
    store.release_sec_source(TICKERS_KEY).await.unwrap();
    let later = failed_at + RETRY_AFTER + time::Duration::minutes(1);
    let retry = store
        .claim_sec_source(TICKERS_KEY, later, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(retry.attempted_at, Some(failed_at));
    assert!(tickers_due(&retry, false, later));
}

/// Os dividendos brutos por ação de `symbol` no cache do Yahoo, em dólar,
/// `back` dias antes de hoje.
async fn usd_dividends(store: &Store, symbol: &str, events: &[(i64, rust_decimal::Decimal)]) {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    store
        .save_dividends(
            symbol,
            &prumo::dividends::DividendHistory {
                currency: "USD".into(),
                events: events
                    .iter()
                    .map(|(back, amount)| prumo::dividends::DividendEvent {
                        ex_date: today - time::Duration::days(*back),
                        amount: *amount,
                    })
                    .collect(),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn the_references_of_a_us_paper_use_their_own_rate_and_the_diluted_eps() {
    let db = database().await;
    let sec = FakeSec::start().await;
    sec.standard().await;
    db.store.ensure_user("refeua@teste.local").await.unwrap();
    let app = api(&db, "refeua@teste.local");
    let service = sec.service(&db.store, Some(UA));
    // 1,50, 1,20 e 0,90 por ação em três janelas (média 1,20); o de 0,60, de
    // quase 4 anos atrás, abre a 3ª janela e não entra.
    usd_dividends(
        &db.store,
        "XMPL",
        &[
            (100, dec!(1.5)),
            (465, dec!(1.2)),
            (830, dec!(0.9)),
            (1200, dec!(0.6)),
        ],
    )
    .await;

    // Antes da SEC: o Bazin já sai (3% ao ano: 1,20 ÷ 3% = 40) e o Graham espera.
    let first = get(&app.router, "/api/v1/market/us/xmpl/references").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["sec_reason"], "pending");
    assert_eq!(first.body["currency"], "USD");
    assert_eq!(first.body["price"], 150.0);
    assert_eq!(first.body["usd_brl"]["rate"], 5.5);
    assert_eq!(first.body["bazin_yield_us"], 3.0);
    assert_eq!(first.body["bazin"]["value"], 40.0, "{}", first.text);
    assert_eq!(first.body["bazin"]["years"], 3);
    assert_eq!(first.body["bazin"]["windows"].as_array().unwrap().len(), 5);
    assert_eq!(first.body["bazin"]["windows"][3]["amount"], Value::Null);
    assert_eq!(first.body["graham"]["gap"], "fundamentals_pending");
    assert_eq!(
        first.body["combined"],
        json!({ "value": 40.0, "gap": null, "source": "bazin" })
    );
    service.round(NOW).await.unwrap();

    // Com a SEC: LPA diluído de 12 meses (750 ÷ 100) e VPA (5.000 ÷ 100).
    let page = get(&app.router, "/api/v1/market/us/XMPL/references").await;
    assert_eq!(page.body["sec_reason"], Value::Null, "{}", page.text);
    assert_eq!(page.body["class"], "intl_stocks");
    assert_eq!(
        page.body["graham"],
        json!({
            "value": 91.86, "gap": null, "factor": 22.5, "eps": 7.5, "eps_basis": "ttm",
            "bvps": 50.0, "period_end": "2025-12-31", "shares": 100.0
        })
    );
    assert_eq!(page.body["combined"]["source"], "bazin");
    assert_eq!(page.body["in_portfolio"], false);
    // A mesma leitura da SEC gravou o cadastro da página do ativo.
    let profile = get(&app.router, "/api/v1/market/us/XMPL/profile").await;
    assert_eq!(profile.status, StatusCode::OK, "{}", profile.text);
    assert_eq!(profile.body["status"], "ready");
    let company = &profile.body["company"];
    assert_eq!(company["cik"], "0000000001");
    assert_eq!(company["legal_name"], "Exemplo Corp");
    assert_eq!(company["sic"], "3571");
    assert_eq!(company["exchanges"], json!(["NYSE"]));
    assert_eq!(company["fiscal_year_end"], "1231");
    assert_eq!(profile.body["sources"][0]["status"], "found");
    assert_eq!(page.body["ceiling"], Value::Null);

    // A taxa dos EUA é própria: mexer nela não mexe na da B3.
    let tuned = put(
        &app.router,
        "/api/v1/analysis/rules",
        json!({ "bazin_yield_us": 4 }),
    )
    .await;
    assert_eq!(tuned.status, StatusCode::OK, "{}", tuned.text);
    let page = get(&app.router, "/api/v1/market/us/XMPL/references").await;
    assert_eq!(page.body["bazin_yield_us"], 4.0);
    assert_eq!(page.body["bazin"]["value"], 30.0);

    // REIT: a linha do Graham fica, com o porquê; "pelas duas" é só o Bazin
    // (aqui sem dividendos lidos ainda).
    let reit = get(&app.router, "/api/v1/market/us/XREIT/references").await;
    assert_eq!(reit.status, StatusCode::OK, "{}", reit.text);
    service.round(NOW).await.unwrap();
    let reit = get(&app.router, "/api/v1/market/us/XREIT/references").await;
    assert_eq!(reit.body["class"], "us_reits", "{}", reit.text);
    assert_eq!(reit.body["graham"]["gap"], "not_for_reit");
    assert_eq!(reit.body["bazin"]["gap"], "dividends_pending");
    assert_eq!(reit.body["combined"]["gap"], "no_reference");

    // Na carteira, com teto de valor próprio; em "Todas" o teto não vem.
    let created = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "intl_stocks", "symbol": "XMPL", "quantity": 1, "listed_on_b3": false }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap().to_owned();
    let chosen = patch(
        &app.router,
        &format!("/api/v1/assets/{id}"),
        json!({ "ceiling": { "method": "manual", "value": 120 } }),
    )
    .await;
    assert_eq!(chosen.status, StatusCode::OK, "{}", chosen.text);
    let held = get(&app.router, "/api/v1/market/us/XMPL/references").await;
    assert_eq!(held.body["in_portfolio"], true);
    assert_eq!(held.body["asset_id"], id.as_str());
    assert_eq!(
        held.body["ceiling"],
        json!({ "method": "manual", "value": 120.0, "unavailable_reason": null })
    );
    let all = get(
        &app.router,
        "/api/v1/portfolios/all/market/us/XMPL/references",
    )
    .await;
    assert_eq!(all.body["in_portfolio"], true);
    assert_eq!(all.body["ceiling"], Value::Null);

    // Sem cotação e sem a SEC: 404; símbolo que não é ticker também.
    for missing in ["ZZZZ", "%3Bdrop"] {
        let reply = get(
            &app.router,
            &format!("/api/v1/market/us/{missing}/references"),
        )
        .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{missing}");
    }
}
