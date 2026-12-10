//! A lista de estudo dos EUA (proposta de Metas § 6.7, frente G) contra uma
//! SEC falsa (wiremock, no formato real da `company_tickers`, da
//! `submissions` e da `companyfacts`) e um Postgres de verdade: o papel posto
//! na lista é lido pela SEC na volta seguinte e ganha respostas e renda por
//! cota; sem `SEC_USER_AGENT` fica `sec_disabled`, fora da régua, e nada
//! quebra; o limite de 100 (`study_list_full`); tirar da lista não apaga o que
//! é de carteira; e a versão anterior sobe sobre o banco da 0059.
//!
//! Empresas, tickers e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::borrow::Cow;

use axum::http::StatusCode;
use common::*;
use prumo::auto_answers::{etf_subjects, AutoAnswerService};
use prumo::config::Secret;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::asset_class::AssetClass;
use prumo::domain::questionnaire::EtfVenue;
use prumo::quotes::Quote;
use prumo::sec::client::Bases;
use prumo::sec::SecService;
use prumo::store::etf::UsInstrument;
use prumo::store::market_income::IncomeMarket;
use prumo::store::{NewAsset, Store};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};
use uuid::Uuid;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NOW: OffsetDateTime = datetime!(2026-06-30 15:00 UTC);
const UA: &str = "Fulano de Tal contato@exemplo.com";

fn fact(start: Option<String>, end: &str, val: i64, form: &str, filed: &str) -> Value {
    let mut f = json!({ "end": end, "val": val, "accn": format!("0000000001-{filed}"),
                        "form": form, "filed": filed });
    if let Some(start) = start {
        f["start"] = json!(start);
    }
    f
}

/// Uma empresa de calendário de 2021 a 2025, com lucro e receita crescendo.
fn company_facts() -> Value {
    let mut gaap = serde_json::Map::new();
    let mut add = |concept: &str, f: Value| {
        let entry = gaap
            .entry(concept.to_owned())
            .or_insert_with(|| json!({ "label": concept, "units": { "USD": [] } }));
        entry["units"]["USD"].as_array_mut().unwrap().push(f);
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
        ] {
            add(concept, fact(start.clone(), &end, value, "10-K", &filed));
        }
        add(
            "StockholdersEquity",
            fact(None, &end, 1000 * k, "10-K", &filed),
        );
        add(
            "LongTermDebtNoncurrent",
            fact(None, &end, 300, "10-K", &filed),
        );
        add(
            "CashAndCashEquivalentsAtCarryingValue",
            fact(None, &end, 100, "10-K", &filed),
        );
    }
    json!({
        "cik": 1, "entityName": "Exemplo Corp",
        "facts": {
            "dei": { "EntityCommonStockSharesOutstanding": { "units": { "shares": [
                fact(None, "2026-02-10", 100, "10-K", "2026-02-20")
            ] } } },
            "us-gaap": gaap
        }
    })
}

struct FakeSec {
    server: MockServer,
}

impl FakeSec {
    async fn start() -> Self {
        let server = MockServer::start().await;
        let ok = |body: Value| ResponseTemplate::new(200).set_body_json(body);
        Mock::given(method("GET"))
            .and(path("/files/company_tickers.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(json!({
                "0": { "cik_str": 1, "ticker": "XMPL", "title": "Exemplo Corp" }
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/submissions/CIK0000000001.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(json!({
                "cik": "0000000001", "name": "Exemplo Corp", "sic": "3571",
                "sicDescription": "Ficticio", "fiscalYearEnd": "1231", "tickers": ["XMPL"],
                "exchanges": ["NYSE"], "filings": { "recent": { "form": ["10-K"] } }
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/xbrl/companyfacts/CIK0000000001.json"))
            .and(header("user-agent", UA))
            .respond_with(ok(company_facts()))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403))
            .with_priority(10)
            .mount(&server)
            .await;
        Self { server }
    }

    async fn paths(&self) -> Vec<String> {
        self.server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .map(|r| r.url.path().to_owned())
            .collect()
    }

    fn service(&self, store: &Store, user_agent: Option<&str>) -> SecService {
        SecService::new(
            store.clone(),
            reqwest::Client::new(),
            user_agent.map(Secret::new),
            true,
            Bases {
                www: self.server.uri(),
                data: self.server.uri(),
            },
        )
    }
}

fn api(db: &Database, email: &str) -> TestApp {
    app(&db.store, email, FakeQuotes::with_market(), "/nonexistent")
}

async fn quote(store: &Store, symbol: &str, price: Decimal, currency: &str) {
    store
        .upsert_quote(
            &Quote {
                symbol: symbol.to_owned(),
                price,
                currency: currency.to_owned(),
                name: Some(format!("{symbol} ficticio")),
                traded_at: None,
            },
            NOW,
        )
        .await
        .unwrap();
}

/// US$ 0,25 por trimestre desde agosto de 2020: US$ 1,00 em cada janela de
/// 365 dias que termina em 30/06/2026.
async fn quarterly_dividends(store: &Store, symbol: &str) {
    let mut events = Vec::new();
    for year in 2020..=2026 {
        for month in [
            time::Month::February,
            time::Month::May,
            time::Month::August,
            time::Month::November,
        ] {
            let ex_date = Date::from_calendar_date(year, month, 15).unwrap();
            if ex_date >= date!(2020 - 08 - 01) && ex_date <= date!(2026 - 06 - 30) {
                events.push(DividendEvent {
                    ex_date,
                    amount: dec!(0.25),
                });
            }
        }
    }
    store
        .save_dividends(
            symbol,
            &DividendHistory {
                currency: "USD".into(),
                events,
            },
            NOW,
        )
        .await
        .unwrap();
}

async fn us_asset(store: &Store, user: Uuid, symbol: &str) -> Uuid {
    store
        .insert_asset(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            &NewAsset {
                asset_class: AssetClass::IntlStocks,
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
        .unwrap()
        .id
}

fn item<'a>(list: &'a Value, symbol: &str) -> &'a Value {
    find(&list["items"], "symbol", symbol)
}

#[tokio::test]
async fn a_paper_put_on_the_list_is_read_by_the_sec_on_the_next_round_and_gets_answers() {
    let db = database().await;
    let sec = FakeSec::start().await;
    db.store.ensure_user("lista@teste.local").await.unwrap();
    let app = api(&db, "lista@teste.local");

    let empty = get(&app.router, "/api/v1/study-list").await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.text);
    assert_eq!(empty.body["count"], 0);
    assert_eq!(empty.body["limit"], 100);

    let added = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "xmpl", "asset_class": "intl_stocks" }),
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert_eq!(
        added.body,
        json!({ "symbol": "XMPL", "asset_class": "intl_stocks", "created": true })
    );
    // Pôr na lista só grava: nada foi à SEC.
    assert!(sec.paths().await.is_empty());
    let before = get(&app.router, "/api/v1/study-list").await;
    let row = item(&before.body, "XMPL");
    assert_eq!(row["status"], "pending", "{}", before.text);
    assert_eq!(row["kind"], "stock");
    assert_eq!(row["needs_study"], true);
    assert_eq!(row["in_portfolio"], false);
    assert!(row["answers"].is_null());
    assert!(row["income"].is_null());

    // A volta seguinte da SEC lê o papel, que ninguém tem na carteira.
    let report = sec.service(&db.store, Some(UA)).round(NOW).await.unwrap();
    assert_eq!((report.companies, report.failures), (1, 0));
    let paths = sec.paths().await;
    assert!(paths.contains(&"/api/xbrl/companyfacts/CIK0000000001.json".to_owned()));
    // E a tarefa das respostas automáticas o calcula.
    let answers = AutoAnswerService::new(db.store.clone())
        .refresh(NOW)
        .await
        .unwrap();
    assert!(answers.ran);
    assert!(answers.symbols >= 1);

    // A renda por cota: a mesma função da carteira, fator 0,70, em reais.
    quote(&db.store, "XMPL", dec!(150), "USD").await;
    quote(&db.store, "USDBRL=X", dec!(5.50), "BRL").await;
    quarterly_dividends(&db.store, "XMPL").await;
    let rows = prumo::study_list::refresh_income(&db.store, NOW)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    let stored = db
        .store
        .market_income(IncomeMarket::Us, &["XMPL".to_owned()])
        .await
        .unwrap();
    let income = &stored["XMPL"].income;
    assert_eq!(income.net_factor, dec!(0.70));
    assert_eq!(income.count, 5);

    let after = get(&app.router, "/api/v1/study-list").await;
    let row = item(&after.body, "XMPL");
    assert_eq!(row["status"], "ready", "{}", after.text);
    assert_eq!(row["name"], "Exemplo Corp");
    let answers = &row["answers"];
    assert_eq!(answers["checklists"], json!(["stocks"]), "{}", after.text);
    let rules = answers["rules"].as_u64().unwrap();
    assert!(rules > 0);
    let (yes, no, none) = (
        answers["yes"].as_u64().unwrap(),
        answers["no"].as_u64().unwrap(),
        answers["no_data"].as_u64().unwrap(),
    );
    assert_eq!(yes + no + none, rules);
    assert!(yes + no > 0, "a SEC respondeu alguma regra: {answers}");
    // US$ 1,00 × 5,50 × 0,70 = R$ 3,85 por cota; preço US$ 150 × 5,50 = R$ 825.
    let income = &row["income"];
    assert_eq!(income["unit_net"], 3.85, "{}", after.text);
    assert_eq!(income["yield_percent"], 0.47);
    assert_eq!(income["yield_12m_percent"], 0.47);
    assert_eq!(income["years"], 5);
    assert_eq!(income["windows"], json!([5.5, 5.5, 5.5, 5.5, 5.5]));
    assert_eq!(row["price"]["price_brl"], 825.0);
    // Guardada em dólar (US$ 0,70 por cota).
    assert_eq!(stored["XMPL"].income.unit, Some(dec!(0.70)));

    // Conferência C-9: o dólar muda depois da rodada. A renda e o preço usam o
    // câmbio do pedido, e o rendimento não muda (0,70 ÷ 150 = 0,47%).
    quote(&db.store, "USDBRL=X", dec!(6.00), "BRL").await;
    let later = get(&app.router, "/api/v1/study-list").await;
    let row = item(&later.body, "XMPL");
    let income = &row["income"];
    assert_eq!(income["unit_net"], 4.2, "{}", later.text);
    assert_eq!(income["windows"], json!([6.0, 6.0, 6.0, 6.0, 6.0]));
    assert_eq!(income["yield_percent"], 0.47);
    assert_eq!(row["price"]["price_brl"], 900.0);
}

#[tokio::test]
async fn without_the_user_agent_the_list_says_sec_disabled_and_nothing_breaks() {
    let db = database().await;
    let sec = FakeSec::start().await;
    db.store.ensure_user("semsec@teste.local").await.unwrap();
    let app = api(&db, "semsec@teste.local");
    let added = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "XMPL", "asset_class": "intl_stocks" }),
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);

    let report = sec.service(&db.store, None).round(NOW).await.unwrap();
    assert_eq!(report.companies, 0);
    assert!(
        sec.paths().await.is_empty(),
        "sem SEC_USER_AGENT nada vai a SEC"
    );
    // As tarefas seguem: respostas automáticas e renda por cota.
    AutoAnswerService::new(db.store.clone())
        .refresh(NOW)
        .await
        .unwrap();
    prumo::study_list::refresh_income(&db.store, NOW)
        .await
        .unwrap();

    let list = get(&app.router, "/api/v1/study-list").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.body["sec_disabled"], true);
    let row = item(&list.body, "XMPL");
    assert_eq!(row["status"], "sec_disabled");
    assert!(row["answers"].is_null(), "fora da régua: {}", list.text);
}

#[tokio::test]
async fn the_list_holds_one_hundred_and_then_answers_study_list_full() {
    let db = database().await;
    let user = db.store.ensure_user("cheia@teste.local").await.unwrap();
    let app = api(&db, "cheia@teste.local");
    for n in 0..99 {
        db.store
            .add_to_study_list(user, &format!("FIC{n}"), AssetClass::IntlStocks, NOW, None)
            .await
            .unwrap();
    }
    let hundredth = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "XREIT", "asset_class": "us_reits" }),
    )
    .await;
    assert_eq!(hundredth.status, StatusCode::CREATED, "{}", hundredth.text);
    let full = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "XMPL", "asset_class": "intl_stocks" }),
    )
    .await;
    assert_eq!(
        full.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        full.text
    );
    assert_eq!(full.body["code"], "study_list_full");
    // Quem já está pode trocar de classe com a lista cheia.
    let kept = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "FIC1", "asset_class": "us_reits" }),
    )
    .await;
    assert_eq!(kept.status, StatusCode::OK, "{}", kept.text);
    assert_eq!(kept.body["created"], false);
    assert_eq!(kept.body["asset_class"], "us_reits");
    let list = get(&app.router, "/api/v1/study-list").await;
    assert_eq!(list.body["count"], 100);
    assert_eq!(item(&list.body, "FIC1")["asset_class"], "us_reits");
    assert_eq!(item(&list.body, "FIC1")["kind"], "reit");

    // Tirando um, cabe outro.
    let removed = delete(&app.router, "/api/v1/study-list/FIC0").await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let again = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "XMPL", "asset_class": "intl_stocks" }),
    )
    .await;
    assert_eq!(again.status, StatusCode::CREATED, "{}", again.text);

    // O que não cabe na lista.
    for body in [
        json!({ "symbol": "PETR4", "asset_class": "br_stocks" }),
        json!({ "symbol": "1ABC", "asset_class": "intl_stocks" }),
        json!({ "symbol": "ABCDEFGHIJK", "asset_class": "intl_stocks" }),
    ] {
        let reply = post(&app.router, "/api/v1/study-list", body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.text
        );
    }
    // A lista é de cada pessoa.
    let other = api(&db, "outra@teste.local");
    let theirs = get(&other.router, "/api/v1/study-list").await;
    assert_eq!(theirs.body["count"], 0);
}

#[tokio::test]
async fn taking_a_paper_off_the_list_keeps_what_belongs_to_the_portfolio() {
    let db = database().await;
    let sec = FakeSec::start().await;
    let user = db.store.ensure_user("tirar@teste.local").await.unwrap();
    let app = api(&db, "tirar@teste.local");
    let asset = us_asset(&db.store, user, "XMPL").await;
    for (symbol, class) in [("XMPL", "intl_stocks"), ("XONLY", "intl_stocks")] {
        let reply = post(
            &app.router,
            "/api/v1/study-list",
            json!({ "symbol": symbol, "asset_class": class }),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    }
    let list = get(&app.router, "/api/v1/study-list").await;
    let row = item(&list.body, "XMPL");
    assert_eq!(row["in_portfolio"], true);
    assert_eq!(row["asset_id"], asset.to_string());
    assert_eq!(row["needs_study"], false);

    sec.service(&db.store, Some(UA)).round(NOW).await.unwrap();
    AutoAnswerService::new(db.store.clone())
        .refresh(NOW)
        .await
        .unwrap();
    quarterly_dividends(&db.store, "XONLY").await;
    quote(&db.store, "USDBRL=X", dec!(5.50), "BRL").await;
    prumo::study_list::refresh_income(&db.store, NOW)
        .await
        .unwrap();
    let cached = db
        .store
        .auto_answers_for(&["XMPL".to_owned()])
        .await
        .unwrap()
        .len();
    assert!(cached > 0);

    for symbol in ["XMPL", "XONLY"] {
        let removed = delete(&app.router, &format!("/api/v1/study-list/{symbol}")).await;
        assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.text);
    }
    let gone = delete(&app.router, "/api/v1/study-list/XMPL").await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);

    // O ativo, o cache das respostas e as tarefas da carteira continuam.
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    find(&portfolio.body["assets"], "symbol", "XMPL");
    let still = db
        .store
        .auto_answers_for(&["XMPL".to_owned()])
        .await
        .unwrap()
        .len();
    assert_eq!(still, cached);
    let subjects = db.store.us_auto_answer_subjects().await.unwrap();
    assert!(subjects.iter().any(|(s, _)| s == "XMPL"));
    assert!(!subjects.iter().any(|(s, _)| s == "XONLY"));
    let wanted = db.store.sec_wanted_symbols(NOW).await.unwrap();
    assert!(wanted.contains(&"XMPL".to_owned()));
    assert!(!wanted.contains(&"XONLY".to_owned()));
    // A renda por cota de quem saiu de todas as listas sai na rodada seguinte.
    prumo::study_list::refresh_income(&db.store, NOW)
        .await
        .unwrap();
    let left = db
        .store
        .market_income(IncomeMarket::Us, &["XONLY".to_owned()])
        .await
        .unwrap();
    assert!(left.is_empty());
}

#[tokio::test]
async fn the_list_joins_what_the_tasks_already_read_and_an_etf_gets_the_etf_rules() {
    let db = database().await;
    let user = db.store.ensure_user("uniao@teste.local").await.unwrap();
    let app = api(&db, "uniao@teste.local");
    for (symbol, class) in [
        ("XETF", AssetClass::IntlStocks),
        ("XREIT", AssetClass::UsReits),
    ] {
        db.store
            .add_to_study_list(user, symbol, class, NOW, None)
            .await
            .unwrap();
    }
    db.store
        .save_us_instrument(
            "XETF",
            Ok(&UsInstrument {
                instrument_type: Some("ETF".into()),
                first_trade_date: Some(date!(2001 - 05 - 24)),
            }),
            NOW,
        )
        .await
        .unwrap();

    // A SEC, o Yahoo de primeiro pregão, as cotações e a renda.
    let wanted = db.store.sec_wanted_symbols(NOW).await.unwrap();
    assert_eq!(wanted, vec!["XETF".to_owned(), "XREIT".to_owned()]);
    let candidates: Vec<String> = db
        .store
        .us_instrument_candidates()
        .await
        .unwrap()
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    assert_eq!(candidates, vec!["XETF".to_owned(), "XREIT".to_owned()]);
    let tracked = prumo::study_list::tracked(&db.store).await.unwrap();
    assert_eq!(tracked.len(), 2);
    // As respostas automáticas: o REIT pelo questionário de imóveis, o ETF
    // pelas regras de ETF.
    let subjects = db.store.us_auto_answer_subjects().await.unwrap();
    assert!(subjects.contains(&("XREIT".to_owned(), AssetClass::UsReits)));
    let etfs = etf_subjects(&db.store).await.unwrap();
    assert_eq!(etfs, vec![("XETF".to_owned(), EtfVenue::Us)]);
    let papers = prumo::study_list::papers(&db.store).await.unwrap();
    assert_eq!(papers.len(), 2);

    let list = get(&app.router, "/api/v1/study-list").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(item(&list.body, "XETF")["kind"], "etf");
    assert_eq!(item(&list.body, "XETF")["status"], "pending");
    assert_eq!(item(&list.body, "XREIT")["kind"], "reit");
}

/// A versão anterior não conhece a 0059: o migrador dela (até a 0058, sem
/// reclamar da que não conhece) sobe sobre o banco novo com a lista cheia, e
/// o que ela lê dos EUA segue funcionando.
#[tokio::test]
async fn the_previous_version_starts_on_the_0059_database() {
    let db = database().await;
    let user = db.store.ensure_user("anterior@teste.local").await.unwrap();
    db.store
        .add_to_study_list(user, "XMPL", AssetClass::IntlStocks, NOW, None)
        .await
        .unwrap();
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let mut previous = sqlx::migrate!("./migrations");
    previous.migrations = Cow::Owned(
        previous
            .migrations
            .iter()
            .filter(|m| m.version < 59)
            .cloned()
            .collect(),
    );
    previous.ignore_missing = true;
    previous.run(&pool).await.unwrap();

    // O que a versão anterior consulta dos EUA, nas colunas que conhece.
    let (assets,): (i64,) = sqlx::query_as(
        "select count(*) from (
            select symbol from assets where asset_class in ('intl_stocks', 'us_reits')
            union select symbol from sec_requests
            union select symbol from market_follows) w",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(assets, 0);
    sqlx::query("delete from users where id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let (left,): (i64,) = sqlx::query_as("select count(*) from study_list")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "a lista vai junto com a pessoa");
}

/// O Yahoo que não tem papel nenhum (404), contando os pedidos.
struct EmptyYahoo(std::sync::atomic::AtomicUsize);

#[async_trait::async_trait]
impl prumo::dividends::DividendProvider for EmptyYahoo {
    async fn history(
        &self,
        _symbol: &str,
    ) -> Result<DividendHistory, prumo::dividends::DividendError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(prumo::dividends::DividendError::NotFound)
    }
}

/// Conferência T-3: o papel que o Yahoo não tem não fica "ainda não lido"
/// para sempre. A resposta é guardada, a busca não se repete antes de vencer,
/// e a lista diz "sem histórico de proventos na fonte" (sem rendimento).
#[tokio::test]
async fn a_paper_the_provider_does_not_have_is_read_as_without_history() {
    use std::sync::atomic::Ordering;
    let db = database().await;
    let app = api(&db, "sem-historico@teste.local");
    let reply = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "NOPE", "asset_class": "intl_stocks" }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    quote(&db.store, "NOPE", dec!(40), "USD").await;
    quote(&db.store, "USDBRL=X", dec!(5.50), "BRL").await;

    let yahoo = std::sync::Arc::new(EmptyYahoo(std::sync::atomic::AtomicUsize::new(0)));
    let service = prumo::income::IncomeService::new(
        db.store.clone(),
        std::sync::Arc::clone(&yahoo) as std::sync::Arc<dyn prumo::dividends::DividendProvider>,
    );
    assert_eq!(service.fill(&["NOPE".to_owned()], NOW).await, 1);
    assert_eq!(yahoo.0.load(Ordering::SeqCst), 1);
    // Respondido: não pede de novo antes de a leitura vencer.
    let later = NOW + time::Duration::hours(2);
    assert_eq!(service.fill(&["NOPE".to_owned()], later).await, 0);
    assert_eq!(yahoo.0.load(Ordering::SeqCst), 1);

    prumo::study_list::refresh_income(&db.store, NOW)
        .await
        .unwrap();
    let stored = db
        .store
        .market_income(IncomeMarket::Us, &["NOPE".to_owned()])
        .await
        .unwrap();
    assert_eq!(stored["NOPE"].income.unit, None);

    let list = get(&app.router, "/api/v1/study-list").await;
    let income = &item(&list.body, "NOPE")["income"];
    assert_eq!(income["yield_percent"], Value::Null, "{}", list.text);
    assert_eq!(income["yield_12m_percent"], Value::Null);
    assert_eq!(income["years"], 0);
    let marks = income["marks"].as_array().unwrap();
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0]["code"], "no_source_history");

    // O provedor passou a ter o papel: a leitura nova apaga a falta.
    db.store
        .save_dividends(
            "NOPE",
            &DividendHistory {
                currency: "USD".into(),
                events: vec![DividendEvent {
                    ex_date: date!(2026 - 03 - 10),
                    amount: dec!(0.50),
                }],
            },
            later,
        )
        .await
        .unwrap();
    assert!(db
        .store
        .dividend_misses(&["NOPE".to_owned()])
        .await
        .unwrap()
        .is_empty());
}
