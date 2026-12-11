//! Mercado contra uma B3 falsa e um Postgres de verdade: a rodada que lê os
//! pregões da COTAHIST e as páginas dos emissores e monta a tabela do
//! rastreador; o rastreador pelos critérios da pessoa; a página de qualquer
//! ativo; os seguidos (com o preço ao vivo) e os filtros guardados.
//!
//! Companhias, fundos, tickers e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::domain::fundamentals::{
    Column, Figure, Filing, FilingKind, FundReport, Line, Registration, Scope, Statement, Vacancy,
};
use prumo::domain::income_auto::{CashAnnouncement, StockAnnouncement};
use prumo::domain::sector::{FundComposition, SectorSource};
use prumo::fundamentals::download::Validators;
use prumo::market::b3::{B3Series, B3Supplements, IssuerSource, SessionSource};
use prumo::market::{screen_due, MarketService, CLAIM_FOR};
use prumo::sectors::SectorEntry;
use prumo::store::fundamentals::FundVacancy;
use prumo::store::market::IssuerFacts;
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::json;
use time::macros::{date, datetime};
use time::{Date, Month, OffsetDateTime};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Segunda, 30/11/2026, 20h30 em Brasília: os dois pregões já saíram.
const NOW: OffsetDateTime = datetime!(2026-11-30 23:30 UTC);

// ------------------------------------------------------------ COTAHIST --

struct Paper<'a> {
    bdi: &'a str,
    symbol: &'a str,
    market: &'a str,
    close_cents: i64,
    volume_cents: i64,
    isin: &'a str,
}

fn paper<'a>(symbol: &'a str, isin: &'a str, close_cents: i64, volume_cents: i64) -> Paper<'a> {
    let bdi = if isin.contains("CTF") { "12" } else { "02" };
    Paper {
        bdi,
        symbol,
        market: "010",
        close_cents,
        volume_cents,
        isin,
    }
}

fn line(date: Date, p: &Paper<'_>) -> String {
    let mut s = format!(
        "01{:04}{:02}{:02}{}{:<12}{}{:<12}{:<10}   R$  ",
        date.year(),
        u8::from(date.month()),
        date.day(),
        p.bdi,
        p.symbol,
        p.market,
        "FICTICIA",
        "ON",
    );
    for _ in 0..7 {
        s.push_str(&format!("{:013}", p.close_cents));
    }
    s.push_str(&format!("{:05}{:018}{:018}", 10, 1000, p.volume_cents));
    s.push_str(&format!(
        "{:013}0{}{:07}{:013}{:<12}100",
        0, "99991231", 1, 0, p.isin
    ));
    assert_eq!(s.len(), 245);
    s
}

fn session(date: Date, papers: &[Paper<'_>]) -> Vec<u8> {
    let stamp = format!(
        "{:04}{:02}{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    );
    let mut text = format!("{:<245}\r\n", format!("00COTAHIST.2026BOVESPA {stamp}"));
    for p in papers {
        text.push_str(&line(date, p));
        text.push_str("\r\n");
    }
    text.push_str(&format!(
        "{:<245}\r\n",
        format!("99COTAHIST.2026BOVESPA {stamp}")
    ));
    text.into_bytes()
}

#[derive(Default)]
struct FakeSessions {
    files: Mutex<HashMap<Date, Result<Vec<u8>, String>>>,
    calls: AtomicUsize,
}

#[async_trait]
impl SessionSource for FakeSessions {
    async fn session(&self, date: Date) -> Result<Option<Vec<u8>>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.files.lock().unwrap().get(&date) {
            None => Ok(None),
            Some(Ok(text)) => Ok(Some(text.clone())),
            Some(Err(e)) => Err(e.clone()),
        }
    }
}

#[derive(Default)]
struct FakeIssuers {
    facts: Mutex<HashMap<String, IssuerFacts>>,
    calls: AtomicUsize,
}

#[async_trait]
impl IssuerSource for FakeIssuers {
    async fn issuer(&self, issuer: &str, _venue: &'static str) -> Result<IssuerFacts, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.facts
            .lock()
            .unwrap()
            .get(issuer)
            .cloned()
            .ok_or_else(|| "B3 fora do ar".to_owned())
    }
}

fn cash(issuer: &str, isin: &str, record: Date, rate: Decimal) -> CashAnnouncement {
    CashAnnouncement {
        issuer: issuer.to_owned(),
        isin: isin.to_owned(),
        label: "DIVIDENDO".to_owned(),
        record_date: record,
        rate,
        pay_date: None,
        approved_on: None,
        related_to: None,
    }
}

// --------------------------------------------------------- fundamentos --

fn flow(statement: Statement, year: i32, code: &str, description: &str, value: i64) -> Line {
    Line {
        statement,
        column: Column::Current,
        period_start: Some(Date::from_calendar_date(year, Month::January, 1).unwrap()),
        period_end: Date::from_calendar_date(year, Month::December, 31).unwrap(),
        code: code.to_owned(),
        description: description.to_owned(),
        value: Decimal::from(value),
    }
}

fn balance(statement: Statement, year: i32, code: &str, description: &str, value: i64) -> Line {
    Line {
        period_start: None,
        ..flow(statement, year, code, description, value)
    }
}

/// Um exercício da FORTE (lucro 180, patrimônio 1.000).
fn dfp(year: i32) -> Filing {
    Filing {
        cvm_code: 91001,
        kind: FilingKind::Annual,
        reference_date: Date::from_calendar_date(year, Month::December, 31).unwrap(),
        version: 1,
        scope: Scope::Consolidated,
        company_name: "FORTE SA".to_owned(),
        lines: vec![
            flow(
                Statement::Income,
                year,
                "3.01",
                "Receita de Venda de Bens e/ou Serviços",
                1800,
            ),
            flow(
                Statement::Income,
                year,
                "3.05",
                "Resultado Antes do Resultado Financeiro e dos Tributos",
                270,
            ),
            flow(
                Statement::Income,
                year,
                "3.11",
                "Lucro/Prejuízo Consolidado do Período",
                180,
            ),
            flow(
                Statement::Income,
                year,
                "3.11.01",
                "Atribuído a Sócios da Empresa Controladora",
                180,
            ),
            balance(
                Statement::Liabilities,
                year,
                "2.03",
                "Patrimônio Líquido Consolidado",
                1000,
            ),
        ],
    }
}

async fn seed_fundamentals(store: &Store) {
    let v = Validators::default();
    let scanned: BTreeSet<i32> = [91001].into_iter().collect();
    for year in 2021..=2025 {
        store
            .save_company_filings(&format!("annual:{year}"), &[dfp(year)], &v, &scanned, NOW)
            .await
            .unwrap();
    }
    store
        .save_registry(
            "registry",
            &[Registration {
                cvm_code: 91001,
                cnpj: "00.000.000/0001-00".to_owned(),
                name: "FORTE SA".to_owned(),
                status: "ATIVO".to_owned(),
                issuer_status: Some("FASE OPERACIONAL".to_owned()),
                sector: None,
                constituted_on: None,
                share_control: None,
            }],
            &v,
            NOW,
        )
        .await
        .unwrap();
    store
        .save_fund_reports(
            "fund_monthly:2026",
            &[FundReport {
                cnpj: "11.111.111/0001-11".to_owned(),
                issuer: "FAKE".to_owned(),
                isin: "BRFAKECTF007".to_owned(),
                name: "FUNDO FAKE".to_owned(),
                reference_date: date!(2026 - 10 - 31),
                version: 1,
                net_assets: Some(dec!(1000000)),
                shares: Some(dec!(10000)),
                total_assets: Some(dec!(1100000)),
                liquid_assets: Some(dec!(50000)),
            }],
            &v,
            NOW,
        )
        .await
        .unwrap();
    store
        .save_fund_vacancy(
            "fund_quarterly:2026",
            &[FundVacancy {
                cnpj: "11.111.111/0001-11".to_owned(),
                vacancy: Vacancy {
                    reference_date: date!(2026 - 09 - 30),
                    value: Figure::known(dec!(0.05)),
                    properties: 2,
                },
            }],
            &v,
            NOW,
        )
        .await
        .unwrap();
    store
        .replace_sector_reference(
            SectorSource::B3Stocks,
            &[SectorEntry {
                code: "FORT".into(),
                sector: "Bens Industriais".into(),
                subsector: Some("Máquinas".into()),
                segment: Some("Motores".into()),
                composition: None,
                fund: None,
            }],
            NOW,
        )
        .await
        .unwrap();
    store
        .replace_sector_reference(
            SectorSource::CvmReits,
            &[SectorEntry {
                code: "FAKE".into(),
                sector: "Tijolo".into(),
                subsector: None,
                segment: Some("Logística".into()),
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

/// Dois pregões (27 e 30/11) com três papéis; a B3 conhece FORT e FAKE e
/// está fora do ar para FRAC.
fn sources() -> (Arc<FakeSessions>, Arc<FakeIssuers>) {
    let sessions = Arc::new(FakeSessions::default());
    {
        let mut files = sessions.files.lock().unwrap();
        let friday = date!(2026 - 11 - 27);
        files.insert(
            friday,
            Ok(session(
                friday,
                &[
                    paper("FORT3", "BRFORTACNOR1", 4000, 100_000_000),
                    paper("FRAC3", "BRFRACACNOR2", 1000, 10_000_000),
                    paper("FAKE11", "BRFAKECTF007", 10000, 50_000_000),
                ],
            )),
        );
        let monday = date!(2026 - 11 - 30);
        files.insert(
            monday,
            Ok(session(
                monday,
                &[
                    paper("FORT3", "BRFORTACNOR1", 4200, 200_000_000),
                    paper("FAKE11", "BRFAKECTF007", 9500, 30_000_000),
                ],
            )),
        );
    }
    let issuers = Arc::new(FakeIssuers::default());
    {
        let mut facts = issuers.facts.lock().unwrap();
        facts.insert(
            "FORT".into(),
            IssuerFacts {
                venue: "company",
                trading_name: Some("FORTE".into()),
                total_shares: Some(dec!(100)),
                cvm_code: Some(91001),
                cash: vec![cash(
                    "FORT",
                    "BRFORTACNOR1",
                    date!(2026 - 06 - 01),
                    dec!(2.10),
                )],
                stock: Vec::new(),
            },
        );
        facts.insert(
            "FAKE".into(),
            IssuerFacts {
                venue: "fund",
                trading_name: Some("FII FAKE".into()),
                total_shares: Some(dec!(10000)),
                cvm_code: None,
                cash: (1..=12)
                    .map(|m| {
                        let record = Date::from_calendar_date(
                            if m == 12 { 2025 } else { 2026 },
                            Month::try_from(m).unwrap(),
                            10,
                        )
                        .unwrap();
                        cash("FAKE", "BRFAKECTF007", record, dec!(1))
                    })
                    .collect(),
                stock: Vec::new(),
            },
        );
    }
    (sessions, issuers)
}

fn service(
    store: &Store,
    sessions: &Arc<FakeSessions>,
    issuers: &Arc<FakeIssuers>,
) -> MarketService {
    MarketService::new(
        store.clone(),
        Arc::clone(sessions) as Arc<dyn SessionSource>,
        Arc::clone(issuers) as Arc<dyn IssuerSource>,
    )
    .with_pause(Duration::ZERO)
}

fn number(value: &serde_json::Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("sem numero: {value}"))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

// -------------------------------------------------------------- testes --

#[tokio::test]
async fn a_round_builds_the_screen_and_the_screener_follows_the_criteria() {
    let db = database().await;
    seed_fundamentals(&db.store).await;
    let (sessions, issuers) = sources();
    let report = service(&db.store, &sessions, &issuers).round(NOW).await;
    assert_eq!(report.sessions_read, 2, "{report:?}");
    assert!(report.sessions_absent > 20, "{report:?}");
    assert_eq!(report.issuers_fetched, 2, "{report:?}");
    assert_eq!(report.issuers_failed, 1, "{report:?}");
    assert_eq!(report.screen_rows, Some(3), "{report:?}");
    // A companhia do universo foi para o mesmo caminho dos fundamentos.
    assert_eq!(
        db.store.issuer_codes(&["FORT".to_owned()]).await.unwrap()["FORT"].cvm_code,
        Some(91001)
    );

    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "mercado@teste.local",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let all = post(
        &app.router,
        "/api/v1/market/screen",
        json!({"criteria": {"universe": "stocks"}}),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["total"], 2);
    assert_eq!(all.body["as_of"], "2026-11-30");
    assert_eq!(all.body["facets"]["universe"], 2);
    assert_eq!(all.body["facets"]["sectors"][0]["name"], "Bens Industriais");
    let fort = find(&all.body["rows"], "symbol", "FORT3");
    assert_eq!(fort["name"], "FORTE");
    assert_eq!(fort["kind"], "stock");
    assert!(close(number(&fort["price"]), 42.0));
    assert_eq!(fort["price_date"], "2026-11-30");
    // (1.000.000 + 2.000.000) ÷ 2 pregões.
    assert!(close(number(&fort["liquidity"]), 1_500_000.0));
    // LPA = 180 ÷ 100 ações = 1,80; P/L = 42 ÷ 1,80.
    assert!(close(
        number(&fort["values"]["price_to_earnings"]),
        23.333333
    ));
    assert!(close(number(&fort["values"]["price_to_book"]), 4.2));
    assert!(close(number(&fort["values"]["dividend_yield"]), 0.05));
    assert!(close(number(&fort["values"]["roe"]), 0.18));
    assert!(close(number(&fort["values"]["market_cap"]), 4200.0));
    assert_eq!(fort["sector"], "Bens Industriais");
    assert_eq!(fort["followed"], false);
    // FRAC: a B3 fora do ar e sem balanço — "—" com o motivo, nunca zero.
    let frac = find(&all.body["rows"], "symbol", "FRAC3");
    assert_eq!(frac["gaps"]["dividend_yield"], "no_dividend_data");
    assert_eq!(frac["gaps"]["price_to_earnings"], "pending");
    assert!(frac["values"].get("dividend_yield").is_none());

    // O critério da pessoa: DY de pelo menos 4%. Sem o dado, fora...
    let dy =
        json!({"criteria": {"universe": "stocks", "ranges": {"dividend_yield": {"min": 0.04}}}});
    let filtered = post(&app.router, "/api/v1/market/screen", dy).await;
    assert_eq!(filtered.body["total"], 1);
    assert_eq!(filtered.body["rows"][0]["symbol"], "FORT3");
    // ... a menos que ela queira.
    let with_missing = json!({"criteria": {
        "universe": "stocks",
        "ranges": {"dividend_yield": {"min": 0.04}},
        "include_missing": ["dividend_yield"],
        "sort": "price", "direction": "asc"
    }});
    let both = post(&app.router, "/api/v1/market/screen", with_missing).await;
    assert_eq!(both.body["total"], 2);
    assert_eq!(both.body["rows"][0]["symbol"], "FRAC3");
    // Liquidez mínima, setor e paginação.
    let liquid = json!({"criteria": {"universe": "stocks", "ranges": {"liquidity": {"min": 1000000}}, "sectors": ["Bens Industriais"]}, "page": 1, "page_size": 1});
    let page = post(&app.router, "/api/v1/market/screen", liquid).await;
    assert_eq!(page.body["total"], 1);
    assert_eq!(page.body["page_size"], 1);
    // Sem número vai para o fim, nas duas direções.
    let by_pl = json!({"criteria": {"universe": "stocks", "sort": "price_to_earnings", "direction": "desc"}});
    let sorted = post(&app.router, "/api/v1/market/screen", by_pl).await;
    assert_eq!(sorted.body["rows"][1]["symbol"], "FRAC3");
    // Sem `direction`, a primeira direção do tipo: número do maior, texto
    // de A a Z (o filtro salvo e o MCP leem o critério como sempre).
    for (sort, first) in [
        ("price", "desc"),
        ("dividend_yield", "desc"),
        ("criteria", "desc"),
        ("symbol", "asc"),
        ("name", "asc"),
    ] {
        let open = json!({"criteria": {"universe": "stocks", "sort": sort}});
        let named = json!({"criteria": {"universe": "stocks", "sort": sort, "direction": first}});
        let opened = post(&app.router, "/api/v1/market/screen", open).await;
        assert_eq!(opened.status, StatusCode::OK, "{sort}: {}", opened.text);
        let explicit = post(&app.router, "/api/v1/market/screen", named).await;
        assert_eq!(opened.text, explicit.text, "{sort}");
    }
    // Critério que não existe na tabela, ou faixa invertida: recusado.
    let wrong = json!({"criteria": {"universe": "funds", "ranges": {"roe": {"min": 0.1}}}});
    assert_eq!(
        post(&app.router, "/api/v1/market/screen", wrong)
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let inverted =
        json!({"criteria": {"universe": "stocks", "ranges": {"price": {"min": 2, "max": 1}}}});
    assert_eq!(
        post(&app.router, "/api/v1/market/screen", inverted)
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Os FIIs: P/VP pelo informe da CVM, DY pelos 12 proventos da B3.
    let funds = post(
        &app.router,
        "/api/v1/market/screen",
        json!({"criteria": {"universe": "funds", "sectors": ["Tijolo"]}}),
    )
    .await;
    assert_eq!(funds.body["total"], 1);
    let fake = &funds.body["rows"][0];
    assert_eq!(fake["symbol"], "FAKE11");
    assert_eq!(fake["sector"], "Tijolo");
    assert_eq!(fake["segment"], "Logística");
    assert!(close(number(&fake["values"]["price_to_book"]), 0.95));
    assert!(close(number(&fake["values"]["dividend_yield"]), 0.126316));
    assert!(close(number(&fake["values"]["vacancy"]), 0.05));
    assert!(fake["values"].get("roe").is_none());
}

/// O fundo que desdobrou no meio da janela: a B3 publica cada provento por
/// cota da época, e o DY do rastreador soma na cota de hoje (proposta § 2.3,
/// D2). 6 × R$ 1,00, desdobra 1:10, 6 × R$ 0,10, cota a R$ 10: 12%, não 66%.
#[tokio::test]
async fn a_split_in_the_window_does_not_inflate_the_yield() {
    let db = database().await;
    let sessions = Arc::new(FakeSessions::default());
    let monday = date!(2026 - 11 - 30);
    sessions.files.lock().unwrap().insert(
        monday,
        Ok(session(
            monday,
            &[paper("SPLT11", "BRSPLTCTF004", 1000, 30_000_000)],
        )),
    );
    let issuers = Arc::new(FakeIssuers::default());
    issuers.facts.lock().unwrap().insert(
        "SPLT".into(),
        IssuerFacts {
            venue: "fund",
            trading_name: Some("FII DESDOBRADO".into()),
            total_shares: Some(dec!(100000)),
            cvm_code: None,
            cash: (1..=12)
                .map(|m| {
                    let record = Date::from_calendar_date(
                        if m == 12 { 2025 } else { 2026 },
                        Month::try_from(m).unwrap(),
                        10,
                    )
                    .unwrap();
                    // Dezembro e janeiro a maio: antes do desdobramento.
                    let rate = if m == 12 || m <= 5 {
                        dec!(1.00)
                    } else {
                        dec!(0.10)
                    };
                    cash("SPLT", "BRSPLTCTF004", record, rate)
                })
                .collect(),
            stock: vec![StockAnnouncement {
                issuer: "SPLT".into(),
                isin: "BRSPLTCTF004".into(),
                label: "DESDOBRAMENTO".into(),
                record_date: date!(2026 - 05 - 20),
                factor: dec!(900),
                approved_on: None,
            }],
        },
    );
    let report = service(&db.store, &sessions, &issuers).round(NOW).await;
    assert_eq!(report.issuers_fetched, 1, "{report:?}");
    let stored = db
        .store
        .market_stock_events(&["BRSPLTCTF004".to_owned()])
        .await
        .unwrap();
    assert_eq!(stored["BRSPLTCTF004"].len(), 1);

    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "mercado-desdobra@teste.local",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let funds = post(
        &app.router,
        "/api/v1/market/screen",
        json!({"criteria": {"universe": "funds"}}),
    )
    .await;
    assert_eq!(funds.status, StatusCode::OK, "{}", funds.text);
    let row = find(&funds.body["rows"], "symbol", "SPLT11");
    assert!(close(number(&row["price"]), 10.0));
    assert!(close(number(&row["values"]["dividend_yield"]), 0.12));
}

#[tokio::test]
async fn the_asset_page_follows_and_saved_screens() {
    let db = database().await;
    seed_fundamentals(&db.store).await;
    let (sessions, issuers) = sources();
    service(&db.store, &sessions, &issuers).round(NOW).await;
    let dir = tempfile_dir::Dir::new();
    let quotes = FakeQuotes::with_market();
    quotes
        .prices
        .lock()
        .unwrap()
        .insert("FORT3.SA".into(), (dec!(43), "BRL", "Forte"));
    *quotes.traded_at.lock().unwrap() = Some(datetime!(2026-11-30 19:00 UTC));
    let app = app(&db.store, "seguir@teste.local", quotes, &dir.path());

    // A página de um ativo fora da carteira: o fechamento da B3 e a variação.
    let page = get(&app.router, "/api/v1/market/assets/fort3").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.body["symbol"], "FORT3");
    assert_eq!(page.body["isin"], "BRFORTACNOR1");
    assert_eq!(page.body["now"]["source"], "close");
    assert!(close(number(&page.body["now"]["day_change"]), 0.05));
    assert_eq!(page.body["asset_id"], serde_json::Value::Null);
    assert_eq!(
        get(&app.router, "/api/v1/market/assets/NADA3").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(&app.router, "/api/v1/market/assets/xx").await.status,
        StatusCode::NOT_FOUND
    );

    // Seguir: entra na cotação (e no streamer) e a lista mostra o preço ao vivo.
    let followed = put(&app.router, "/api/v1/market/follows/FORT3", json!({})).await;
    assert_eq!(followed.status, StatusCode::NO_CONTENT, "{}", followed.text);
    assert_eq!(
        db.store.followed_symbols().await.unwrap(),
        vec!["FORT3".to_owned()]
    );
    let again = put(&app.router, "/api/v1/market/follows/fort3", json!({})).await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);
    assert_eq!(db.store.followed_symbols().await.unwrap().len(), 1);
    for symbol in ["NADA3", "x"] {
        let refused = put(
            &app.router,
            &format!("/api/v1/market/follows/{symbol}"),
            json!({}),
        )
        .await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY, "{symbol}");
    }
    let list = get(&app.router, "/api/v1/market/follows").await;
    assert_eq!(list.status, StatusCode::OK);
    let item = &list.body["follows"][0];
    assert_eq!(item["symbol"], "FORT3");
    let now = &item["asset"]["now"];
    assert_eq!(now["source"], "live");
    assert!(close(number(&now["price"]), 43.0));
    // A base do ao vivo de 30/11 é o fechamento de 27/11 (40).
    assert_eq!(now["previous_date"], "2026-11-27");
    assert!(close(number(&now["day_change"]), 0.075));
    // O P/L e o DY seguem o preço ao vivo; o ROE não muda.
    let values = &item["asset"]["values"];
    assert!(close(number(&values["price_to_earnings"]), 43.0 / 1.8));
    assert!(close(number(&values["roe"]), 0.18));
    assert_eq!(item["asset"]["followed"], true);
    let screen = post(
        &app.router,
        "/api/v1/market/screen",
        json!({"criteria": {"universe": "stocks"}}),
    )
    .await;
    assert_eq!(
        find(&screen.body["rows"], "symbol", "FORT3")["followed"],
        true
    );

    // Os fundamentos pelo símbolo, da carteira ou não.
    let company = get(&app.router, "/api/v1/market/assets/FORT3/fundamentals").await;
    assert_eq!(company.status, StatusCode::OK, "{}", company.text);
    assert_eq!(company.body["asset"]["kind"], "company");
    assert_eq!(company.body["asset"]["company"]["name"], "FORTE SA");
    let fund = get(&app.router, "/api/v1/market/assets/FAKE11/fundamentals").await;
    assert_eq!(fund.body["asset"]["kind"], "fund");
    assert!(fund.body["asset"]["fund"]["market"].is_object());
    let outside = get(
        &app.router,
        "/api/v1/market/assets/WEGE3/fundamentals?class=br_stocks",
    )
    .await;
    assert_eq!(outside.body["asset"]["kind"], "unsupported");
    assert_eq!(outside.body["asset"]["reason"], "pending");
    assert_eq!(
        get(&app.router, "/api/v1/market/assets/WEGE3/fundamentals")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(
            &app.router,
            "/api/v1/market/assets/WEGE3/fundamentals?class=crypto"
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Deixar de seguir.
    assert_eq!(
        delete(&app.router, "/api/v1/market/follows/FORT3")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        delete(&app.router, "/api/v1/market/follows/FORT3")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert!(db.store.followed_symbols().await.unwrap().is_empty());

    // Filtros guardados: critérios da pessoa, com nome.
    let criteria = json!({"universe": "funds", "ranges": {"price_to_book": {"max": 1}}, "sort": "dividend_yield", "direction": "desc"});
    let saved = post(
        &app.router,
        "/api/v1/market/screens",
        json!({"name": " Tijolo até o VP ", "criteria": criteria}),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text);
    assert_eq!(saved.body["name"], "Tijolo até o VP");
    assert_eq!(saved.body["criteria"]["ranges"]["price_to_book"]["max"], 1);
    let list = get(&app.router, "/api/v1/market/screens").await;
    assert_eq!(list.body["screens"].as_array().unwrap().len(), 1);
    let duplicate = post(
        &app.router,
        "/api/v1/market/screens",
        json!({"name": "Tijolo até o VP", "criteria": criteria}),
    )
    .await;
    assert_eq!(duplicate.status, StatusCode::CONFLICT);
    assert_eq!(duplicate.body["code"], "screen_name_taken");
    for body in [
        json!({"name": "", "criteria": criteria}),
        json!({"name": "x", "criteria": {"universe": "funds", "ranges": {"roe": {}}}}),
        json!({"name": "x", "criteria": {"universe": "outro"}}),
    ] {
        assert_eq!(
            post(&app.router, "/api/v1/market/screens", body)
                .await
                .status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let id = saved.body["id"].as_str().unwrap();
    // Outra pessoa não vê nem apaga.
    let other = common::app(
        &db.store,
        "outra@teste.local",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    assert_eq!(
        get(&other.router, "/api/v1/market/screens").await.body["screens"],
        json!([])
    );
    assert_eq!(
        delete(&other.router, &format!("/api/v1/market/screens/{id}"))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        delete(&app.router, &format!("/api/v1/market/screens/{id}"))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn a_second_round_reuses_what_it_has_and_a_failure_waits() {
    let db = database().await;
    let (sessions, issuers) = sources();
    let friday = date!(2026 - 11 - 26);
    sessions
        .files
        .lock()
        .unwrap()
        .insert(friday, Err("B3 fora do ar".into()));
    let first = service(&db.store, &sessions, &issuers).round(NOW).await;
    assert_eq!(first.sessions_read, 2);
    assert_eq!(first.sessions_failed, 1);
    assert!(first.screen_rows.is_some());
    let calls = sessions.calls.load(Ordering::SeqCst);
    let issuer_calls = issuers.calls.load(Ordering::SeqCst);

    // Dez minutos depois: nada vence (a falha espera uma hora; a ausência,
    // três; o emissor, três dias) e a tabela não é refeita.
    let later = NOW + time::Duration::minutes(10);
    let second = service(&db.store, &sessions, &issuers).round(later).await;
    assert_eq!(second, prumo::market::RoundReport::default(), "{second:?}");
    assert_eq!(sessions.calls.load(Ordering::SeqCst), calls);
    assert_eq!(issuers.calls.load(Ordering::SeqCst), issuer_calls);

    // Duas horas depois: a falha tenta de novo, e o pregão chega.
    sessions.files.lock().unwrap().insert(
        friday,
        Ok(session(
            friday,
            &[paper("FORT3", "BRFORTACNOR1", 3900, 100_000_000)],
        )),
    );
    let third = service(&db.store, &sessions, &issuers)
        .round(NOW + time::Duration::hours(2))
        .await;
    assert_eq!(third.sessions_read, 1, "{third:?}");
    // Três pregões na média da FORT3 agora.
    let rows = db
        .store
        .market_screen_rows(&["FORT3".to_owned()])
        .await
        .unwrap();
    assert_eq!(rows["FORT3"].sessions, 3);
    assert_eq!(rows["FORT3"].liquidity, Some(dec!(1333333.33)));

    // Um arquivo de outro dia (ou HTML no lugar do texto) é falha, não pregão.
    let wednesday = date!(2026 - 11 - 25);
    sessions
        .files
        .lock()
        .unwrap()
        .insert(wednesday, Ok(session(friday, &[])));
    let fourth = service(&db.store, &sessions, &issuers)
        .round(NOW + time::Duration::minutes(190))
        .await;
    assert_eq!(fourth.sessions_failed, 1, "{fourth:?}");
}

/// A B3 falsa cujo primeiro pedido de pregão faz o papel da outra réplica:
/// grava os outros pregões da janela como conferidos agora (ausentes) e solta
/// as reservas.
struct OtherReplicaSessions {
    inner: Arc<FakeSessions>,
    store: Store,
    calls: Mutex<Vec<Date>>,
}

#[async_trait]
impl SessionSource for OtherReplicaSessions {
    async fn session(&self, date: Date) -> Result<Option<Vec<u8>>, String> {
        let first = {
            let mut calls = self.calls.lock().unwrap();
            calls.push(date);
            calls.len() == 1
        };
        if first {
            for back in 0..=prumo::market::SESSION_WINDOW_DAYS {
                let other = date - time::Duration::days(back);
                if other != date {
                    self.store
                        .record_market_session(other, "absent", None, NOW)
                        .await
                        .unwrap();
                }
            }
        }
        self.inner.session(date).await
    }
}

/// A B3 falsa cujo primeiro pedido de emissor faz o papel da outra réplica:
/// grava os outros emissores como lidos agora e solta as reservas.
struct OtherReplicaIssuers {
    inner: Arc<FakeIssuers>,
    store: Store,
    calls: Mutex<Vec<String>>,
}

#[async_trait]
impl IssuerSource for OtherReplicaIssuers {
    async fn issuer(&self, issuer: &str, venue: &'static str) -> Result<IssuerFacts, String> {
        let first = {
            let mut calls = self.calls.lock().unwrap();
            calls.push(issuer.to_owned());
            calls.len() == 1
        };
        if first {
            let others: Vec<(String, IssuerFacts)> = self
                .inner
                .facts
                .lock()
                .unwrap()
                .iter()
                .filter(|(other, _)| *other != issuer)
                .map(|(other, facts)| (other.clone(), facts.clone()))
                .collect();
            for (other, facts) in others {
                self.store
                    .save_market_issuer(&other, &facts, NOW)
                    .await
                    .unwrap();
            }
        }
        self.inner.issuer(issuer, venue).await
    }
}

#[tokio::test]
async fn a_session_or_issuer_another_replica_just_read_is_not_read_again() {
    let db = database().await;
    let (sessions, issuers) = sources();
    let racing_sessions = Arc::new(OtherReplicaSessions {
        inner: sessions,
        store: db.store.clone(),
        calls: Mutex::default(),
    });
    let racing_issuers = Arc::new(OtherReplicaIssuers {
        inner: issuers,
        store: db.store.clone(),
        calls: Mutex::default(),
    });
    let report = MarketService::new(
        db.store.clone(),
        Arc::clone(&racing_sessions) as Arc<dyn SessionSource>,
        Arc::clone(&racing_issuers) as Arc<dyn IssuerSource>,
    )
    .with_pause(Duration::ZERO)
    .round(NOW)
    .await;

    // A lista lida no começo dizia que os pregões da janela (e os emissores)
    // venceram; a reserva devolve o estado de agora, e o que a outra réplica
    // gravou vale: um pedido de cada.
    assert_eq!(racing_sessions.calls.lock().unwrap().len(), 1, "{report:?}");
    assert_eq!(racing_issuers.calls.lock().unwrap().len(), 1, "{report:?}");
    assert_eq!(report.sessions_read, 1);
    assert_eq!(report.issuers_fetched, 1);
}

#[tokio::test]
async fn the_screen_claim_returns_the_run_it_reserved() {
    let db = database().await;
    let store = &db.store;
    let latest = date!(2026 - 11 - 30);
    // Esta réplica lê a última vez que a tabela foi feita: nunca.
    let stale = store.market_screen_run().await.unwrap();
    assert!(screen_due(false, &stale, latest, NOW));
    // A outra reserva, refaz a tabela e solta nesse meio-tempo.
    store
        .claim_market_screen(NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    store
        .replace_market_screen(&[], Some(latest), NOW)
        .await
        .unwrap();
    // Esta consegue a reserva, mas o que volta com ela diz que a tabela já é
    // a do pregão mais novo: não refaz, e solta.
    let fresh = store
        .claim_market_screen(NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.session, Some(latest));
    assert!(!screen_due(false, &fresh, latest, NOW));
    // A rodada que mudou os dados refaz mesmo assim.
    assert!(screen_due(true, &fresh, latest, NOW));
    store.release_market_screen().await.unwrap();
    assert!(store
        .claim_market_screen(NOW, CLAIM_FOR)
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn the_b3_clients_read_the_series_and_the_issuer_pages() {
    let server = MockServer::start().await;
    let mut zipped = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut zipped);
        writer
            .start_file(
                "COTAHIST_D27112026.TXT",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        writer
            .write_all(&session(
                date!(2026 - 11 - 27),
                &[paper("FORT3", "BRFORTACNOR1", 4000, 100)],
            ))
            .unwrap();
        writer.finish().unwrap();
    }
    Mock::given(method("GET"))
        .and(path("/SerHist/COTAHIST_D27112026.ZIP"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(zipped.into_inner()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/SerHist/COTAHIST_D30112026.ZIP"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let series = B3Series::with_base(
        reqwest::Client::new(),
        &format!("{}/SerHist/", server.uri()),
    );
    let text = series
        .session(date!(2026 - 11 - 27))
        .await
        .unwrap()
        .unwrap();
    assert!(text.starts_with(b"00COTAHIST"));
    assert_eq!(series.session(date!(2026 - 11 - 26)).await, Ok(None));
    assert!(series.session(date!(2026 - 11 - 30)).await.is_err());

    Mock::given(method("GET"))
        .and(path_regex("^/listedCompaniesProxy/CompanyCall/GetListedSupplementCompany/.+$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "tradingName": "FORTE", "codeCVM": "91001", "totalNumberShares": "100",
            "cashDividends": [{"isinCode": "BRFORTACNOR1", "label": "DIVIDENDO", "rate": "2,10", "lastDatePrior": "01/06/2026"}]
        }])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(
            "^/fundsProxy/fundsCall/GetListedSupplementFunds/.+$",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string(""))
        .mount(&server)
        .await;
    let pages = B3Supplements::with_base(reqwest::Client::new(), &server.uri());
    let company = pages.issuer("FORT", "company").await.unwrap();
    assert_eq!(company.cvm_code, Some(91001));
    assert_eq!(company.total_shares, Some(dec!(100)));
    assert_eq!(company.cash.len(), 1);
    let fund = pages.issuer("FAKE", "fund").await.unwrap();
    assert!(fund.cash.is_empty());
    assert_eq!(fund.total_shares, None);
}

#[tokio::test]
async fn a_followed_symbol_joins_the_live_price_without_touching_the_portfolio() {
    let db = database().await;
    let (sessions, issuers) = sources();
    service(&db.store, &sessions, &issuers).round(NOW).await;
    let dir = tempfile_dir::Dir::new();
    let quotes = FakeQuotes::with_market();
    quotes
        .prices
        .lock()
        .unwrap()
        .insert("FORT3.SA".into(), (dec!(43), "BRL", "Forte"));
    let app = app(
        &db.store,
        "aovivo@teste.local",
        Arc::clone(&quotes),
        &dir.path(),
    );
    let live = Arc::clone(app.state.quotes.live());
    let mut symbols = live.symbols();
    let held = json!({"asset_class": "br_reits", "symbol": "KNRI11", "quantity": 1});
    assert_eq!(
        post(&app.router, "/api/v1/assets", held).await.status,
        StatusCode::CREATED
    );
    let follow = put(&app.router, "/api/v1/market/follows/FORT3", json!({})).await;
    assert_eq!(follow.status, StatusCode::NO_CONTENT);
    tokio::time::timeout(
        Duration::from_secs(5),
        symbols.wait_for(|s| s.contains("FORT3.SA") && s.contains("KNRI11.SA")),
    )
    .await
    .expect("assinatura com o seguido")
    .unwrap();
    // A rodada de 15 minutos cota o seguido junto com a carteira.
    let before = *quotes.calls.lock().unwrap();
    let report = app.state.quotes.refresh_all().await;
    assert_eq!(report.refreshed, 2, "{report:?}");
    assert_eq!(*quotes.calls.lock().unwrap(), before + 2);
    // O seguido não entra na carteira.
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    assert_eq!(portfolio.body["assets"].as_array().unwrap().len(), 1);
    // Deixar de seguir tira da assinatura.
    assert_eq!(
        delete(&app.router, "/api/v1/market/follows/FORT3")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    tokio::time::timeout(
        Duration::from_secs(5),
        symbols.wait_for(|s| !s.contains("FORT3.SA")),
    )
    .await
    .expect("assinatura sem o seguido")
    .unwrap();
}

/// O histórico de dividendos de `symbol` no cache do Yahoo: `amount` por ação,
/// `back` dias antes de hoje (a página conta as janelas a partir de hoje).
async fn yahoo_dividends(store: &Store, symbol: &str, events: &[(i64, Decimal)]) {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    store
        .save_dividends(
            symbol,
            &prumo::dividends::DividendHistory {
                currency: "BRL".into(),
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
async fn the_references_of_any_paper_open_the_math() {
    let db = database().await;
    seed_fundamentals(&db.store).await;
    let (sessions, issuers) = sources();
    service(&db.store, &sessions, &issuers).round(NOW).await;
    // Uma unit da FORTE, que a tabela do rastreador já tem.
    sqlx::query(
        "insert into market_screen
            (symbol, kind, issuer, isin, name, price, price_date, sessions, liquidity, computed_at)
         values ('FORT11', 'unit', 'FORT', 'BRFORTCDAM10', 'FORTE UNT', 120, '2026-11-30', 2, 1000, $1)",
    )
    .bind(NOW)
    .execute(&sqlx::PgPool::connect(&db.url).await.unwrap())
    .await
    .unwrap();
    // Três janelas de 12 meses: 3,00, 2,40 e 1,80 (média 2,40); o de 1,20, de
    // quase 4 anos atrás, mostra que a 3ª entra inteira e cai numa 4ª que não
    // entra.
    yahoo_dividends(
        &db.store,
        "FORT3.SA",
        &[
            (100, dec!(3.0)),
            (465, dec!(2.4)),
            (830, dec!(1.8)),
            (1200, dec!(1.2)),
        ],
    )
    .await;
    let dir = tempfile_dir::Dir::new();
    let quotes = FakeQuotes::with_market();
    {
        let mut prices = quotes.prices.lock().unwrap();
        prices.insert("FORT3.SA".into(), (dec!(42), "BRL", "Forte"));
        prices.insert("FORT11.SA".into(), (dec!(120), "BRL", "Forte Unit"));
    }
    let app = app(&db.store, "referencias@teste.local", quotes, &dir.path());

    // Fora da carteira: o preço do rastreador, Bazin e Graham com as entradas.
    let page = get(&app.router, "/api/v1/market/assets/fort3/references").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    let body = &page.body;
    assert_eq!(body["symbol"], "FORT3");
    assert_eq!(
        (body["kind"].as_str(), body["family"].as_str()),
        (Some("stock"), Some("stock"))
    );
    assert_eq!(body["currency"], "BRL");
    assert!(close(number(&body["price"]), 42.0));
    assert!(body["price_as_of"].is_string());
    assert_eq!(body["bazin_yield"], 6.0);
    assert_eq!(body["in_portfolio"], false);
    assert_eq!(body["asset_id"], serde_json::Value::Null);
    assert_eq!(body["ceiling"], serde_json::Value::Null);
    assert_eq!(body["fund"], serde_json::Value::Null);
    assert!(body["market"].is_object());
    let bazin = &body["stock"]["bazin"];
    assert_eq!(bazin["years"], 3, "{bazin}");
    assert!(close(number(&bazin["annual_average"]), 2.4));
    assert_eq!(bazin["value"], 40.0);
    assert_eq!(bazin["target_yield"], 6.0);
    let amounts: Vec<serde_json::Value> = bazin["windows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["amount"].clone())
        .collect();
    assert_eq!(
        amounts,
        vec![json!(3.0), json!(2.4), json!(1.8), json!(null), json!(null)]
    );
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    assert_eq!(bazin["windows"][0]["to"], today.to_string());
    assert_eq!(bazin["windows"].as_array().unwrap().len(), 5);
    // Graham: lucro 180 e patrimônio 1.000 sobre 100 ações; √(22,5 × 1,8 × 10).
    assert_eq!(
        body["stock"]["graham"],
        json!({
            "value": 20.12, "gap": null, "factor": 22.5, "eps": 1.8, "bvps": 10.0,
            "period_end": "2025-12-31", "shares": 100.0
        })
    );
    assert_eq!(
        body["stock"]["combined"],
        json!({ "value": 20.12, "gap": null, "source": "graham" })
    );

    // O FII: VP com o patrimônio e as cotas; sem taxa de mercado, sem Rendimento.
    let fund = get(&app.router, "/api/v1/market/assets/FAKE11/references").await;
    assert_eq!(fund.status, StatusCode::OK, "{}", fund.text);
    assert_eq!(fund.body["family"], "fund");
    assert_eq!(fund.body["stock"], serde_json::Value::Null);
    let block = &fund.body["fund"];
    assert_eq!(block["fund_type"], "brick");
    assert_eq!(
        block["nav"],
        json!({
            "value": 100.0, "gap": null, "net_assets": 1000000.0, "shares": 10000.0,
            "as_of": "2026-10-31", "price_to_book": 0.95
        })
    );
    assert_eq!(block["fund_yield"]["gap"], "no_market_rate");
    assert_eq!(
        block["combined"],
        json!({ "value": 100.0, "gap": null, "source": "nav" })
    );

    // A unit: Graham não vale (o LPA é por ação); o histórico ainda não lido
    // é "pendente", e o provedor sem o papel é "sem dividendos".
    let unit = get(&app.router, "/api/v1/market/assets/FORT11/references").await;
    assert_eq!(unit.status, StatusCode::OK, "{}", unit.text);
    assert_eq!(unit.body["kind"], "unit");
    assert_eq!(unit.body["stock"]["graham"]["gap"], "unit");
    assert_eq!(unit.body["stock"]["graham"]["eps"], 1.8);
    assert_eq!(unit.body["stock"]["bazin"]["gap"], "dividends_pending");
    assert_eq!(unit.body["stock"]["combined"]["gap"], "no_reference");
    db.store
        .save_dividend_miss("FORT11.SA", OffsetDateTime::now_utc())
        .await
        .unwrap();
    let unit = get(&app.router, "/api/v1/market/assets/FORT11/references").await;
    assert_eq!(unit.body["stock"]["bazin"]["gap"], "no_dividends");
    for missing in ["NADA3", "xx"] {
        assert_eq!(
            get(
                &app.router,
                &format!("/api/v1/market/assets/{missing}/references")
            )
            .await
            .status,
            StatusCode::NOT_FOUND,
            "{missing}"
        );
    }

    // Na carteira, com teto pelo Bazin: os mesmos números da Análise e o teto.
    let created = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 10 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap().to_owned();
    let chosen = patch(
        &app.router,
        &format!("/api/v1/assets/{id}"),
        json!({ "ceiling": { "method": "bazin" } }),
    )
    .await;
    assert_eq!(chosen.status, StatusCode::OK, "{}", chosen.text);
    let held = get(&app.router, "/api/v1/market/assets/FORT3/references").await;
    assert_eq!(held.body["in_portfolio"], true);
    assert_eq!(held.body["asset_id"], id.as_str());
    assert_eq!(
        held.body["ceiling"],
        json!({ "method": "bazin", "value": 40.0, "unavailable_reason": null })
    );
    let analysis = get(&app.router, &format!("/api/v1/assets/{id}/references")).await;
    let same = &analysis.body["stocks"][0];
    assert_eq!(same["bazin"]["value"], held.body["stock"]["bazin"]["value"]);
    assert_eq!(
        same["graham"]["value"],
        held.body["stock"]["graham"]["value"]
    );
    assert_eq!(
        same["combined"]["value"],
        held.body["stock"]["combined"]["value"]
    );
    // Em "Todas" o teto é de cada carteira: não vem.
    let all = get(
        &app.router,
        "/api/v1/portfolios/all/market/assets/FORT3/references",
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["in_portfolio"], true);
    assert_eq!(all.body["ceiling"], serde_json::Value::Null);
    // Outra pessoa: o mesmo papel, sem a carteira nem o teto de quem tem.
    let other = common::app(
        &db.store,
        "referencias-outra@teste.local",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let theirs = get(&other.router, "/api/v1/market/assets/FORT3/references").await;
    assert_eq!(theirs.body["in_portfolio"], false);
    assert_eq!(theirs.body["ceiling"], serde_json::Value::Null);
    assert_eq!(theirs.body["stock"]["bazin"]["value"], 40.0);

    the_unit_has_no_graham_anywhere(&db, &app).await;
}

/// A unit na carteira: a mesma regra da página do ativo na Análise, na escolha
/// do teto, na carteira e no plano. Sem Graham, com o motivo `unit`; "pelas
/// duas" é o Bazin; o teto pelo Graham fica sem valor e tira a unit do aporte
/// dizendo por quê.
async fn the_unit_has_no_graham_anywhere(db: &Database, app: &TestApp) {
    // R$ 9,00 nos últimos 12 meses a 6%: Bazin de R$ 150, acima do preço (R$ 120).
    yahoo_dividends(&db.store, "FORT11.SA", &[(100, dec!(9.0))]).await;
    let goals = put(
        &app.router,
        "/api/v1/goals",
        json!({ "targets": { "br_stocks": 100 } }),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    let created = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_stocks", "symbol": "FORT11", "quantity": 0, "score_override": 8 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let unit = created.body["id"].as_str().unwrap().to_owned();
    let no_graham = json!({ "value": null, "gap": "unit" });

    // A Análise e a escolha do teto: sem Graham, e "pelas duas" é o Bazin. O
    // balanço da FORTE está lá (o LPA da página), e mesmo assim não entra.
    let analysis = get(&app.router, "/api/v1/analysis").await;
    assert_eq!(analysis.status, StatusCode::OK, "{}", analysis.text);
    let row = find(&analysis.body["references"]["stocks"], "label", "FORT11");
    assert_eq!(row["graham"], no_graham, "{row}");
    assert_eq!(row["bazin"]["value"], 150.0);
    assert_eq!(row["combined"], json!({ "value": 150.0, "gap": null }));
    let one = get(&app.router, &format!("/api/v1/assets/{unit}/references")).await;
    assert_eq!(one.status, StatusCode::OK, "{}", one.text);
    assert_eq!(one.body["stocks"][0]["graham"], no_graham);
    assert_eq!(one.body["stocks"][0]["combined"]["value"], 150.0);
    let page = get(&app.router, "/api/v1/market/assets/FORT11/references").await;
    assert_eq!(page.body["stock"]["graham"]["gap"], "unit");
    assert_eq!(page.body["stock"]["graham"]["eps"], 1.8);
    assert_eq!(
        page.body["stock"]["combined"],
        json!({ "value": 150.0, "gap": null, "source": "bazin" })
    );

    // Sem teto, o aviso do aporte tem só o Bazin.
    let plan = post(&app.router, "/api/v1/plans", json!({ "amount": 1000 })).await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    let item = find(&plan.body["items"], "symbol", "FORT11");
    assert_eq!(
        item["price_references"],
        json!([{ "method": "bazin", "value": 150.0 }])
    );

    // O teto pelo Graham fica sem valor, com o motivo, e tira a unit do aporte.
    let graham = patch(
        &app.router,
        &format!("/api/v1/assets/{unit}"),
        json!({ "ceiling": { "method": "graham" } }),
    )
    .await;
    assert_eq!(graham.status, StatusCode::OK, "{}", graham.text);
    let unavailable = json!({ "method": "graham", "value": null, "unavailable_reason": "unit" });
    assert_eq!(graham.body["ceiling"], unavailable);
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    assert_eq!(
        find(&portfolio.body["assets"], "symbol", "FORT11")["ceiling"],
        unavailable
    );
    let page = get(&app.router, "/api/v1/market/assets/FORT11/references").await;
    assert_eq!(page.body["ceiling"], unavailable);
    let analysis = get(&app.router, "/api/v1/analysis").await;
    assert_eq!(
        find(&analysis.body["references"]["stocks"], "label", "FORT11")["ceiling"],
        unavailable
    );
    let plan = post(&app.router, "/api/v1/plans", json!({ "amount": 1000 })).await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    assert!(
        plan.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["symbol"] != "FORT11"),
        "{}",
        plan.body
    );
    let notices: Vec<&serde_json::Value> = plan.body["notices"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["code"] == "asset_ceiling_unavailable")
        .collect();
    assert_eq!(notices.len(), 1, "{}", plan.body);
    assert_eq!(
        (
            notices[0]["symbol"].as_str(),
            notices[0]["method"].as_str(),
            notices[0]["reason"].as_str()
        ),
        (Some("FORT11"), Some("graham"), Some("unit"))
    );

    // Pelas duas: o Bazin, e a unit volta ao aporte (R$ 120 até R$ 150).
    let both = patch(
        &app.router,
        &format!("/api/v1/assets/{unit}"),
        json!({ "ceiling": { "method": "combined" } }),
    )
    .await;
    assert_eq!(
        both.body["ceiling"],
        json!({ "method": "combined", "value": 150.0, "unavailable_reason": null })
    );
    let plan = post(&app.router, "/api/v1/plans", json!({ "amount": 1000 })).await;
    assert_eq!(
        find(&plan.body["items"], "symbol", "FORT11")["quantity"],
        8.0
    );
}
