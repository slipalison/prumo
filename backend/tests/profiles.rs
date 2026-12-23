//! O cadastro de qualquer papel (página do ativo) contra fontes falsas e um
//! Postgres de verdade: os clientes da B3 (`GetDetail`) e do Yahoo (cookie +
//! crumb) contra servidores falsos, e a tarefa com as rotas: o pedido que a
//! página aberta deixa, a volta que atende, a companhia, o FII, o papel dos
//! EUA, a falha que não apaga nada e a fonte desligada.
//!
//! Companhias, fundos, tickers, CNPJs e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::domain::fundamentals::{FundReport, Registration};
use prumo::domain::sector::{FundComposition, SectorSource};
use prumo::fundamentals::download::Validators;
use prumo::profiles::b3::{B3Company, B3Details, CompanyDetailSource};
use prumo::profiles::cvm_funds::{FundRegistry, FundRegistrySource};
use prumo::profiles::yahoo::{AssetProfileSource, YahooProfile, YahooProfiles};
use prumo::profiles::ProfileService;
use prumo::sectors::SectorEntry;
use prumo::store::market::IssuerFacts;
use prumo::store::Store;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::date;
use time::OffsetDateTime;
use wiremock::matchers::{header, method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

// ------------------------------------------------------------- clientes --

#[tokio::test]
async fn the_yahoo_client_takes_a_cookie_and_a_crumb_and_renews_them_when_refused() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/"))
        .respond_with(ResponseTemplate::new(404).insert_header(
            "set-cookie",
            "A3=biscoito; Domain=.exemplo.test; Path=/; Secure",
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/test/getcrumb"))
        .and(header("cookie", "A3=biscoito"))
        .respond_with(ResponseTemplate::new(200).set_body_string("migalha1"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v10/finance/quoteSummary/XMPL"))
        .and(query_param("modules", "assetProfile"))
        .and(query_param("crumb", "migalha1"))
        .and(header("cookie", "A3=biscoito"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "quoteSummary": { "result": [{ "assetProfile": {
                "website": "https://www.exemplo.test", "fullTimeEmployees": 1200,
                "longBusinessSummary": "Exemplo Corp makes fictitious things."
            } }], "error": null }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v10/finance/quoteSummary/NADA"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let client = YahooProfiles::with_bases(reqwest::Client::new(), &server.uri(), &server.uri());
    let found = client.profile("XMPL").await.unwrap().unwrap();
    assert_eq!(found.employees, Some(1200));
    assert_eq!(found.website.as_deref(), Some("https://www.exemplo.test"));
    assert_eq!(client.profile("NADA").await.unwrap(), None);
    // O par é reaproveitado: um cookie e um crumb para três pedidos.
    let crumbs = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path() == "/v1/test/getcrumb")
        .count();
    assert_eq!(crumbs, 1);
    // Símbolo fora do formato: nem pede.
    assert_eq!(client.profile("A;B").await.unwrap(), None);

    // O Yahoo recusa o par: refaz uma vez e, recusado de novo, é falha.
    let refusing = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/"))
        .respond_with(ResponseTemplate::new(404).insert_header("set-cookie", "A3=velho; Path=/"))
        .mount(&refusing)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/test/getcrumb"))
        .respond_with(ResponseTemplate::new(200).set_body_string("migalha"))
        .mount(&refusing)
        .await;
    Mock::given(method("GET"))
        .and(path_regex("^/v10/finance/quoteSummary/"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&refusing)
        .await;
    let client =
        YahooProfiles::with_bases(reqwest::Client::new(), &refusing.uri(), &refusing.uri());
    assert!(client.profile("XMPL").await.is_err());
    let cookies = refusing
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path() == "/")
        .count();
    assert_eq!(cookies, 2, "refez o par uma vez");

    // Sem cookie na resposta: falha, sem pedir o crumb.
    let bare = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&bare)
        .await;
    let client = YahooProfiles::with_bases(reqwest::Client::new(), &bare.uri(), &bare.uri());
    assert!(client.profile("XMPL").await.is_err());
}

#[tokio::test]
async fn the_b3_client_asks_the_detail_by_the_cvm_code() {
    let server = MockServer::start().await;
    // {"codeCVM":"99901","language":"pt-br"} em base64.
    let encoded = base64_of(r#"{"codeCVM":"99901","language":"pt-br"}"#);
    Mock::given(method("GET"))
        .and(path(format!(
            "/listedCompaniesProxy/CompanyCall/GetDetail/{encoded}"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuingCompany": "FORT", "companyName": "FORTE INDUSTRIA S.A.",
            "tradingName": "FORTE IND", "cnpj": "12345678000190", "codeCVM": "99901",
            "market": "NOVO MERCADO", "website": "forteindustria.test"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex("^/listedCompaniesProxy/CompanyCall/GetDetail/"))
        .respond_with(ResponseTemplate::new(200).set_body_string(""))
        .with_priority(10)
        .mount(&server)
        .await;
    let client = B3Details::with_base(reqwest::Client::new(), &server.uri());
    let found = client.detail(99901).await.unwrap().unwrap();
    assert_eq!(found.legal_name.as_deref(), Some("FORTE INDUSTRIA S.A."));
    assert_eq!(
        found.website.as_deref(),
        Some("https://forteindustria.test")
    );
    assert_eq!(client.detail(12345).await.unwrap(), None);

    let down = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&down)
        .await;
    let client = B3Details::with_base(reqwest::Client::new(), &down.uri());
    assert!(client.detail(99901).await.is_err());
}

fn base64_of(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

// --------------------------------------------------------- fontes falsas --

#[derive(Default)]
struct FakeB3 {
    calls: AtomicUsize,
    fail: Mutex<bool>,
}

#[async_trait]
impl CompanyDetailSource for FakeB3 {
    async fn detail(&self, cvm_code: i32) -> Result<Option<B3Company>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if *self.fail.lock().unwrap() {
            return Err("B3 fora do ar".to_owned());
        }
        if cvm_code != 99901 {
            return Ok(None);
        }
        let page = json!({
            "companyName": "FORTE INDÃšSTRIA S.A.", "tradingName": "FORTE IND",
            "cnpj": "12345678000190", "codeCVM": "99901",
            "industryClassification": "Bens Industriais / Máquinas e Equipamentos / Motores . Compressores e Outros",
            "activity": "Fabricação de motores. compressores e equipamentos.",
            "website": "www.forteindustria.test", "market": "NOVO MERCADO",
            "institutionCommon": "BANCO FICTÍCIO S.A.", "institutionPreferred": "BANCO FICTÍCIO S.A.",
            "otherCodes": [
                { "code": "FORT3", "isin": "BRFORTACNOR1" },
                { "code": "FORT4", "isin": "BRFORTACNPR1" }
            ],
            "dateQuotation": "20/04/2006"
        });
        Ok(prumo::profiles::b3::parse_detail(&page))
    }
}

#[derive(Default)]
struct FakeYahoo {
    fail: Mutex<bool>,
}

#[async_trait]
impl AssetProfileSource for FakeYahoo {
    async fn profile(&self, symbol: &str) -> Result<Option<YahooProfile>, String> {
        if *self.fail.lock().unwrap() {
            return Err("yahoo: status 500".to_owned());
        }
        Ok((symbol == "XMPL").then(|| YahooProfile {
            website: Some("https://www.exemplo.test".into()),
            employees: Some(1200),
            description: Some("Exemplo Corp makes fictitious things.".into()),
        }))
    }
}

struct FakeFunds;

#[async_trait]
impl FundRegistrySource for FakeFunds {
    async fn registry(&self) -> Result<Vec<(String, FundRegistry)>, String> {
        Ok(vec![(
            "11.111.111/0001-11".to_owned(),
            FundRegistry {
                name: Some("FII TIJOLO FICTÍCIO".into()),
                reference_date: Some(date!(2026 - 10 - 01)),
                operating_since: Some(date!(2012 - 03 - 15)),
                audience: Some("INVESTIDORES EM GERAL".into()),
                shares: Some(dec!(10000)),
                mandate: None,
                declared_segment: Some("Lajes Corporativas".into()),
                management: Some("Ativa".into()),
                duration: Some("Indeterminado".into()),
                duration_until: None,
                administrator_name: Some("FICTÍCIA DTVM S.A.".into()),
                administrator_cnpj: Some("00.000.000/0001-91".into()),
                website: Some("https://www.fiifict.test".into()),
            },
        )])
    }
}

const NOW: OffsetDateTime = time::macros::datetime!(2026-12-09 15:00 UTC);

/// O universo com uma companhia (FORT3) e um FII (FICT11), o código CVM da
/// FORTE, o cadastro dela na CVM e o informe mensal do FII.
async fn seed(db: &Database) {
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    for (symbol, kind, issuer) in [("FORT3", "stock", "FORT"), ("FICT11", "fund", "FICT")] {
        sqlx::query(
            "insert into market_screen
                (symbol, kind, issuer, isin, name, price, price_date, sessions, liquidity, computed_at)
             values ($1, $2, $3, 'BR' || $3 || 'ACNOR1', $1, 10, '2026-12-08', 20, 1000, $4)",
        )
        .bind(symbol)
        .bind(kind)
        .bind(issuer)
        .bind(NOW)
        .execute(&pool)
        .await
        .unwrap();
    }
    let facts = |venue: &'static str, name: &str, code: Option<i32>| IssuerFacts {
        venue,
        trading_name: Some(name.to_owned()),
        total_shares: Some(dec!(100)),
        cvm_code: code,
        cash: Vec::new(),
        stock: Vec::new(),
    };
    db.store
        .save_market_issuer("FORT", &facts("company", "FORTE", Some(99901)), NOW)
        .await
        .unwrap();
    db.store
        .save_market_issuer("FICT", &facts("fund", "FII FICT", None), NOW)
        .await
        .unwrap();
    let v = Validators::default();
    db.store
        .save_registry(
            "registry",
            &[Registration {
                cvm_code: 99901,
                cnpj: "12.345.678/0001-90".to_owned(),
                name: "FORTE INDUSTRIA SA".to_owned(),
                status: "ATIVO".to_owned(),
                issuer_status: Some("FASE OPERACIONAL".to_owned()),
                sector: None,
                constituted_on: Some(date!(1953 - 10 - 03)),
                share_control: Some("PRIVADO".to_owned()),
                category: None,
                market: None,
            }],
            &v,
            NOW,
        )
        .await
        .unwrap();
    db.store
        .save_fund_reports(
            "fund_monthly:2026",
            &[FundReport {
                cnpj: "11.111.111/0001-11".to_owned(),
                issuer: "FICT".to_owned(),
                isin: "BRFICTCTF000".to_owned(),
                name: "FII TIJOLO FICTICIO".to_owned(),
                reference_date: date!(2026 - 10 - 31),
                version: 1,
                net_assets: Some(dec!(1000000)),
                shares: Some(dec!(10000)),
                total_assets: Some(dec!(1100000)),
                liquid_assets: Some(dec!(50000)),
                debts: Default::default(),
            }],
            &v,
            NOW,
        )
        .await
        .unwrap();
    db.store
        .replace_sector_reference(
            SectorSource::CvmReits,
            &[SectorEntry {
                code: "FICT".into(),
                sector: "Tijolo".into(),
                subsector: None,
                segment: Some("Lajes".into()),
                composition: FundComposition::from_shares(dec!(0.9), dec!(0.1), dec!(0)),
                fund: Some(prumo::domain::fund_issuer::FundClaim {
                    cnpj: "11.111.111/0001-11".into(),
                    first_reported: date!(2025 - 01 - 31),
                    last_reported: date!(2026 - 10 - 31),
                }),
            }],
            NOW,
        )
        .await
        .unwrap();
}

fn service(store: &Store, b3: &Arc<FakeB3>, yahoo: &Arc<FakeYahoo>) -> ProfileService {
    ProfileService::new(store.clone())
        .with_b3(Arc::clone(b3) as Arc<dyn CompanyDetailSource>)
        .with_yahoo(Arc::clone(yahoo) as Arc<dyn AssetProfileSource>)
        .with_funds(Arc::new(FakeFunds))
        .with_pause(Duration::ZERO)
}

fn source<'a>(body: &'a Value, name: &str) -> &'a Value {
    body["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("sem a fonte {name}: {body}"))
}

#[tokio::test]
async fn an_opened_page_asks_for_the_profile_and_the_round_brings_it() {
    let db = database().await;
    seed(&db).await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "cadastro@teste.local",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let b3 = Arc::new(FakeB3::default());
    let yahoo = Arc::new(FakeYahoo::default());

    // A companhia antes da B3: o que a CVM tem, e a leitura pedida.
    let first = get(&app.router, "/api/v1/market/assets/fort3/profile").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["kind"], "company");
    assert_eq!(first.body["status"], "pending");
    assert_eq!(source(&first.body, "b3")["status"], "pending");
    assert_eq!(source(&first.body, "cvm")["status"], "found");
    let company = &first.body["company"];
    assert_eq!(company["legal_name"], "FORTE INDUSTRIA SA");
    assert_eq!(company["situation"], "operational");
    assert_eq!(company["share_control"]["kind"], "private");
    assert_eq!(company["constituted_on"], "1953-10-03");
    assert_eq!(first.body["fund"], Value::Null);

    let report = service(&db.store, &b3, &yahoo).round(NOW).await.unwrap();
    assert_eq!(report.failures, 0, "{report:?}");
    assert_eq!(b3.calls.load(Ordering::SeqCst), 1);
    let page = get(&app.router, "/api/v1/market/assets/FORT3/profile").await;
    assert_eq!(page.body["status"], "ready", "{}", page.text);
    let company = &page.body["company"];
    assert_eq!(company["legal_name"], "FORTE INDÚSTRIA S.A.");
    assert_eq!(company["cnpj"], "12.345.678/0001-90");
    assert_eq!(company["cvm_code"], 99901);
    assert_eq!(
        company["activity"],
        "Fabricação de motores, compressores e equipamentos."
    );
    assert_eq!(
        company["classification"]["segment"],
        "Motores, Compressores e Outros"
    );
    assert_eq!(
        company["listing_segment"],
        json!({ "code": "novo_mercado", "label": "Novo Mercado", "source_text": "NOVO MERCADO" })
    );
    assert_eq!(company["registrar"]["same"], true);
    assert_eq!(company["trading_since"], "2006-04-20");
    assert_eq!(company["website"], "https://www.forteindustria.test");
    assert_eq!(
        company["other_codes"],
        json!([{ "ticker": "FORT4", "isin": "BRFORTACNPR1" }])
    );
    assert_eq!(source(&page.body, "b3")["status"], "found");
    assert!(source(&page.body, "b3")["as_of"].is_string());

    // Lido e fresco: a página não pede de novo, e a volta não vai à B3.
    service(&db.store, &b3, &yahoo).round(NOW).await.unwrap();
    assert_eq!(b3.calls.load(Ordering::SeqCst), 1);

    // O FII: o informe da CVM (cadastro) e a B3 (nome de pregão), sem pedido.
    let fund = get(&app.router, "/api/v1/market/assets/FICT11/profile").await;
    assert_eq!(fund.status, StatusCode::OK, "{}", fund.text);
    assert_eq!(fund.body["kind"], "fund");
    assert_eq!(fund.body["status"], "ready");
    let block = &fund.body["fund"];
    assert_eq!(block["cnpj"], "11.111.111/0001-11");
    assert_eq!(block["trading_name"], "FII FICT");
    assert_eq!(block["type_by_balance"], "brick");
    assert_eq!(block["declared_segment"], "Lajes Corporativas");
    assert_eq!(block["management"]["code"], "active");
    assert_eq!(block["audience"]["code"], "general");
    assert_eq!(
        block["administrator"],
        json!({ "name": "FICTÍCIA DTVM S.A.", "cnpj": "00.000.000/0001-91" })
    );
    assert_eq!(block["manager"], Value::Null);
    assert_eq!(
        block["shares"],
        json!({ "count": 10000.0, "as_of": "2026-10-31" })
    );
    assert_eq!(
        block["duration"],
        json!({ "indefinite": true, "until": null })
    );
    assert_eq!(block["operating_since"], "2012-03-15");
    assert_eq!(block["website"], "https://www.fiifict.test");
    assert_eq!(source(&fund.body, "cvm_fund")["status"], "found");

    // Os EUA: sem SEC lida, o Yahoo traz descrição, site e funcionários.
    let us = get(&app.router, "/api/v1/market/us/xmpl/profile").await;
    assert_eq!(us.status, StatusCode::OK, "{}", us.text);
    assert_eq!(us.body["status"], "pending");
    assert_eq!(us.body["company"], Value::Null);
    service(&db.store, &b3, &yahoo).round(NOW).await.unwrap();
    let us = get(&app.router, "/api/v1/market/us/XMPL/profile").await;
    assert_eq!(source(&us.body, "yahoo")["status"], "found", "{}", us.text);
    assert_eq!(source(&us.body, "sec")["status"], "pending");
    let company = &us.body["company"];
    assert_eq!(company["description"]["source"], "yahoo");
    assert_eq!(company["description"]["language"], "en");
    assert_eq!(company["employees"]["count"], 1200);
    assert_eq!(company["website"]["source"], "yahoo");
    assert_eq!(company["cik"], Value::Null);

    for missing in [
        "/api/v1/market/assets/NADA3/profile",
        "/api/v1/market/us/%3Bdrop/profile",
    ] {
        assert_eq!(
            get(&app.router, missing).await.status,
            StatusCode::NOT_FOUND,
            "{missing}"
        );
    }
}

#[tokio::test]
async fn a_failure_keeps_what_was_read_and_a_disabled_source_says_so() {
    let db = database().await;
    seed(&db).await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "falha@teste.local",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let b3 = Arc::new(FakeB3::default());
    let yahoo = Arc::new(FakeYahoo::default());

    // A primeira tentativa falha: "failed", e a página continua de pé.
    *b3.fail.lock().unwrap() = true;
    *yahoo.fail.lock().unwrap() = true;
    get(&app.router, "/api/v1/market/assets/FORT3/profile").await;
    get(&app.router, "/api/v1/market/us/XMPL/profile").await;
    let report = service(&db.store, &b3, &yahoo).round(NOW).await.unwrap();
    assert_eq!(report.failures, 2, "{report:?}");
    let page = get(&app.router, "/api/v1/market/assets/FORT3/profile").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(source(&page.body, "b3")["status"], "failed");
    // O que a CVM tem continua.
    assert_eq!(page.body["company"]["legal_name"], "FORTE INDUSTRIA SA");
    assert_eq!(page.body["status"], "ready");
    let us = get(&app.router, "/api/v1/market/us/XMPL/profile").await;
    assert_eq!(us.status, StatusCode::OK);
    assert_eq!(source(&us.body, "yahoo")["status"], "failed");

    // Depois do prazo, a B3 volta: lida. Uma falha depois não apaga.
    *b3.fail.lock().unwrap() = false;
    let later = NOW + time::Duration::hours(2);
    get(&app.router, "/api/v1/market/assets/FORT3/profile").await;
    service(&db.store, &b3, &yahoo).round(later).await.unwrap();
    *b3.fail.lock().unwrap() = true;
    let much_later = later + time::Duration::days(31);
    service(&db.store, &b3, &yahoo)
        .round(much_later)
        .await
        .unwrap();
    let page = get(&app.router, "/api/v1/market/assets/FORT3/profile").await;
    assert_eq!(source(&page.body, "b3")["status"], "found", "{}", page.text);
    assert_eq!(page.body["company"]["legal_name"], "FORTE INDÚSTRIA S.A.");

    // Sem fonte nenhuma (FUNDAMENTALS_ENABLED e QUOTES_ENABLED desligados).
    let off = database().await;
    ProfileService::new(off.store.clone())
        .round(NOW)
        .await
        .unwrap();
    seed(&off).await;
    let app = common::app(
        &off.store,
        "desligado@teste.local",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let page = get(&app.router, "/api/v1/market/assets/FORT3/profile").await;
    assert_eq!(
        source(&page.body, "b3")["status"],
        "disabled",
        "{}",
        page.text
    );
    assert_eq!(page.body["status"], "ready");
    let us = get(&app.router, "/api/v1/market/us/XMPL/profile").await;
    assert_eq!(source(&us.body, "yahoo")["status"], "disabled");
}
