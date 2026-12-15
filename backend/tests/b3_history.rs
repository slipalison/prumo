//! O histórico diário da B3 desde 1995 contra uma B3 falsa e um Postgres de
//! verdade: a carga do arquivo anual (os dois tipos de zip, em fluxo), a
//! retomada depois da falha, o pregão do dia pela tarefa do mercado, o
//! pregão que faltou, os eventos de cada emissor e a leitura ajustada.
//!
//! Companhias, fundos, tickers, ISINs e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use common::database;
use common::market::{paper, session, FakeIssuers, FakeSessions};
use prumo::b3_history::annual::B3Annuals;
use prumo::b3_history::events::{B3Events, CashPage, CashRecord, CompanyPage, EventSource};
use prumo::b3_history::read::{price_history, resolve, HistoryKey, HistoryQuery};
use prumo::b3_history::{save_session, HistoryService};
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::b3_history::{Adjust, AppliedEvent, HistoryKind, IssueKind, StockSource};
use prumo::domain::income_auto::StockAnnouncement;
use prumo::history::yahoo::YahooHistory;
use prumo::income_auto::EMPTY_ANSWER;
use prumo::market::b3::{IssuerSource, SessionSource};
use prumo::market::MarketService;
use prumo::store::market::IssuerFacts;
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::json;
use sqlx::PgPool;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};
use wiremock::matchers::{header, method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

// ------------------------------------------------------ a B3 falsa --

/// Um registro da COTAHIST de 245 posições (papel inventado).
struct Line {
    day: Date,
    bdi: &'static str,
    symbol: &'static str,
    market: &'static str,
    code: &'static str,
    close_cents: i64,
    factor: i32,
    volume: i64,
}

fn record(line: Line) -> String {
    let Line {
        day,
        bdi,
        symbol,
        market,
        code,
        close_cents,
        factor,
        volume,
    } = line;
    let mut s = format!(
        "01{:04}{:02}{:02}{bdi}{symbol:<12}{market}{:<12}{:<10}   R$  ",
        day.year(),
        u8::from(day.month()),
        day.day(),
        "FICTICIA",
        "PN"
    );
    for _ in 0..7 {
        s.push_str(&format!("{close_cents:013}"));
    }
    s.push_str(&format!("{:05}{:018}{volume:018}", 7, 1000));
    s.push_str(&format!(
        "{:013}0{}{factor:07}{:013}{code:<12}100",
        0, "99991231", 0
    ));
    assert_eq!(s.len(), 245);
    s
}

/// O texto de um arquivo anual: cabeçalho, registros e rodapé (com o total
/// de registros `01`, como nos arquivos novos, ou mais 2, como nos velhos).
fn annual_text(year: i32, records: &[String], old_trailer: bool) -> Vec<u8> {
    let mut text = format!(
        "{:<245}\r\n",
        format!("00COTAHIST.{year}BOVESPA {year}1230")
    );
    for r in records {
        text.push_str(r);
        text.push_str("\r\n");
    }
    let total = records.len() + if old_trailer { 2 } else { 0 };
    text.push_str(&format!(
        "{:<245}\r\n",
        format!("99COTAHIST.{year}BOVESPA {year}1230{total:011}")
    ));
    text.into_bytes()
}

/// O zip do arquivo anual: com o tamanho no cabeçalho (até 2024) ou gravado
/// em fluxo (o tamanho só depois dos dados, de 2025 em diante).
fn zipped(year: i32, text: &[u8], streamed: bool) -> Vec<u8> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let name = format!("COTAHIST_A{year}.TXT");
    if streamed {
        let mut out = Vec::new();
        {
            let mut writer = zip::ZipWriter::new_stream(&mut out);
            writer.start_file(name, options).unwrap();
            writer.write_all(text).unwrap();
            writer.finish().unwrap();
        }
        out
    } else {
        let mut out = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut out);
            writer.start_file(name, options).unwrap();
            writer.write_all(text).unwrap();
            writer.finish().unwrap();
        }
        out.into_inner()
    }
}

fn annual_path(year: i32) -> String {
    format!("/COTAHIST_A{year}.ZIP")
}

/// Os eventos dos emissores em memória; emissor sem página é a B3 que não o
/// conhece; `fail_cash` faz a página de proventos falhar; `silent_company`, a
/// página do emissor voltar sem corpo (a B3 sem responder).
#[derive(Default)]
struct FakeEvents {
    companies: Mutex<HashMap<String, CompanyPage>>,
    cash: Mutex<HashMap<String, Vec<CashRecord>>>,
    fail_cash: Mutex<bool>,
    silent_company: Mutex<bool>,
    calls: AtomicUsize,
}

#[async_trait]
impl EventSource for FakeEvents {
    async fn company(&self, issuer: &str) -> Result<Option<CompanyPage>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if *self.silent_company.lock().unwrap() {
            return Err(EMPTY_ANSWER.to_owned());
        }
        Ok(self.companies.lock().unwrap().get(issuer).cloned())
    }

    async fn cash_page(&self, trading_name: &str, page: u32) -> Result<CashPage, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if *self.fail_cash.lock().unwrap() {
            return Err("B3 fora do ar".to_owned());
        }
        let all = self
            .cash
            .lock()
            .unwrap()
            .get(trading_name)
            .cloned()
            .unwrap_or_default();
        // Duas linhas por página, como a paginação da B3.
        let pages = u32::try_from(all.len().div_ceil(2)).unwrap();
        let from = usize::try_from((page - 1) * 2).unwrap();
        Ok(CashPage {
            total_records: u32::try_from(all.len()).unwrap(),
            total_pages: pages,
            rows: all.iter().skip(from).take(2).cloned().collect(),
            skipped: 0,
        })
    }
}

fn cash_record(type_stock: &str, record_date: Date, rate: Decimal) -> CashRecord {
    CashRecord {
        type_stock: type_stock.to_owned(),
        label: "DIVIDENDO".to_owned(),
        record_date,
        rate,
        approved_on: None,
    }
}

fn stock(
    issuer: &str,
    isin: &str,
    label: &str,
    record_date: Date,
    factor: Decimal,
) -> StockAnnouncement {
    StockAnnouncement {
        issuer: issuer.to_owned(),
        isin: isin.to_owned(),
        label: label.to_owned(),
        record_date,
        factor,
        approved_on: None,
    }
}

struct Setup {
    store: Store,
    pool: PgPool,
    server: MockServer,
    sessions: Arc<FakeSessions>,
    events: Arc<FakeEvents>,
}

impl Setup {
    fn service(&self) -> HistoryService {
        HistoryService::new(
            self.store.clone(),
            Arc::new(B3Annuals::with_base(
                reqwest::Client::new(),
                &self.server.uri(),
            )),
            Arc::clone(&self.sessions) as Arc<dyn SessionSource>,
            Arc::clone(&self.events) as Arc<dyn EventSource>,
        )
        .without_pauses()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }
}

async fn setup(db: &common::Database) -> Setup {
    Setup {
        store: db.store.clone(),
        pool: PgPool::connect(&db.url).await.unwrap(),
        server: MockServer::start().await,
        sessions: Arc::new(FakeSessions::default()),
        events: Arc::new(FakeEvents::default()),
    }
}

/// O ano de 1995 inventado: a FICT com o código antigo até maio (preço do
/// lote de mil) e o ISIN a partir de junho (o mesmo ticker), um FII, uma
/// opção e um fracionário (fora).
fn year_1995() -> Vec<String> {
    vec![
        record(Line {
            day: date!(1995 - 05 - 29),
            bdi: "02",
            symbol: "FIC 4",
            market: "010",
            code: "FICTACPN",
            close_cents: 10_500,
            factor: 1000,
            volume: 900_000,
        }),
        record(Line {
            day: date!(1995 - 05 - 30),
            bdi: "02",
            symbol: "FIC 4",
            market: "010",
            code: "FICTACPN",
            close_cents: 10_600,
            factor: 1000,
            volume: 900_000,
        }),
        record(Line {
            day: date!(1995 - 05 - 30),
            bdi: "02",
            symbol: "FIC 4",
            market: "020",
            code: "FICTACPN",
            close_cents: 11,
            factor: 1,
            volume: 100,
        }),
        record(Line {
            day: date!(1995 - 05 - 30),
            bdi: "78",
            symbol: "FICTA1",
            market: "070",
            code: "BRFICTACNPR1",
            close_cents: 50,
            factor: 1,
            volume: 100,
        }),
        record(Line {
            day: date!(1995 - 06 - 01),
            bdi: "02",
            symbol: "FIC 4",
            market: "010",
            code: "BRFICTACNPR1",
            close_cents: 11_000,
            factor: 1000,
            volume: 800_000,
        }),
        record(Line {
            day: date!(1995 - 06 - 02),
            bdi: "02",
            symbol: "FIC 4",
            market: "010",
            code: "BRFICTACNPR1",
            close_cents: 11_200,
            factor: 1000,
            volume: 800_000,
        }),
        record(Line {
            day: date!(1995 - 06 - 02),
            bdi: "12",
            symbol: "FAKE11",
            market: "010",
            code: "BRFAKECTF001",
            close_cents: 10_000,
            factor: 1,
            volume: 50_000,
        }),
    ]
}

/// 1º/02/1996, meio-dia em Brasília: 1995 acabou; o arquivo de 1996 ainda
/// não saiu.
const IN_1996: OffsetDateTime = datetime!(1996-02-01 15:00 UTC);

#[tokio::test]
async fn the_annual_file_is_loaded_once_with_the_old_codes_linked() {
    let db = database().await;
    let s = setup(&db).await;
    let zip = zipped(1995, &annual_text(1995, &year_1995(), true), false);
    Mock::given(method("GET"))
        .and(path(annual_path(1995)))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(zip)
                .insert_header("ETag", "\"v1\""),
        )
        .expect(1)
        .mount(&s.server)
        .await;
    Mock::given(method("GET"))
        .and(path(annual_path(1996)))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&s.server)
        .await;

    let report = s.service().round(IN_1996).await;
    assert_eq!((report.years_loaded, report.years_failed), (1, 0));

    // As linhas: 5 da FICT (o fracionário e a opção ficam fora), 1 do FII.
    assert_eq!(s.count("select count(*) from b3_history_quotes").await, 5);
    assert_eq!(
        s.count("select count(*) from b3_history_quotes where isin = 'BRFICTACNPR1'")
            .await,
        4
    );
    // O preço por ação: R$ 105,00 o lote de mil.
    let close: Decimal = sqlx::query_scalar(
        "select close_price from b3_history_quotes where isin = 'BRFICTACNPR1' and trade_date = '1995-05-29'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(close, dec!(0.105));
    let link: (String, String) = sqlx::query_as("select code, isin from b3_history_links")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(link, ("FICTACPN".to_owned(), "BRFICTACNPR1".to_owned()));
    let year: (String, i32, i32, bool, Option<String>) = sqlx::query_as(
        "select status, rows, sessions, complete, etag from b3_history_years where year = 1995",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        year,
        ("loaded".to_owned(), 5, 4, true, Some("\"v1\"".to_owned()))
    );
    let absent: String =
        sqlx::query_scalar("select status from b3_history_years where year = 1996")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(absent, "absent");
    assert_eq!(s.count("select count(*) from b3_history_staging").await, 0);
    assert_eq!(
        s.count("select count(*) from b3_history_sessions where source = 'annual'")
            .await,
        4
    );
    let asset = s
        .store
        .b3_history_asset("BRFICTACNPR1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(asset.kind, HistoryKind::Stock);
    assert_eq!(
        (asset.first_date, asset.last_date),
        (date!(1995 - 05 - 29), date!(1995 - 06 - 02))
    );
    let fund = s
        .store
        .b3_history_asset("BRFAKECTF001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (fund.kind, fund.issuer.as_str()),
        (HistoryKind::Fii, "FAKE")
    );

    // Pelo ticker: o ISIN que negociou com ele.
    let isin = resolve(&s.store, &HistoryKey::Symbol("fic 4.sa".into()), None)
        .await
        .unwrap();
    assert_eq!(isin.as_deref(), Some("BRFICTACNPR1"));

    // O andamento, para quem lê (o MCP mostra a cobertura).
    let status = s.store.b3_history_status().await.unwrap();
    assert_eq!((status.sessions, status.assets), (4, 2));
    assert_eq!(
        (status.first_session, status.last_session),
        (Some(date!(1995 - 05 - 29)), Some(date!(1995 - 06 - 02)))
    );
    assert_eq!(status.years.len(), 2);

    // A rodada seguinte não baixa nada: 1995 completo, 1996 espera 12 horas.
    let again = s.service().round(IN_1996 + time::Duration::hours(1)).await;
    assert_eq!((again.years_loaded, again.years_unchanged), (0, 0));

    // Passar de novo o mesmo arquivo não troca nenhuma linha.
    let rows: Vec<prumo::domain::b3_history::HistoryRow> =
        prumo::domain::b3_history::parse_history_text(
            record(Line {
                day: date!(1995 - 06 - 02),
                bdi: "12",
                symbol: "FAKE11",
                market: "010",
                code: "BRFAKECTF001",
                close_cents: 10_000,
                factor: 1,
                volume: 50_000,
            })
            .as_bytes(),
            date!(1995 - 06 - 02),
        )
        .unwrap();
    s.store.stage_b3_history("A1995", &rows).await.unwrap();
    // Com linhas na passagem, ela não é esvaziada.
    assert!(!s.store.shrink_b3_history_staging().await.unwrap());
    let merged = s
        .store
        .merge_b3_history("A1995", "annual", IN_1996)
        .await
        .unwrap();
    assert_eq!(merged.rows, 0);
    assert_eq!(merged.sessions, 1);
    assert!(s.store.shrink_b3_history_staging().await.unwrap());
}

#[tokio::test]
async fn a_cut_file_fails_and_the_year_is_read_again_later() {
    let db = database().await;
    let s = setup(&db).await;
    let text = annual_text(1995, &year_1995(), false);
    let good = zipped(1995, &text, true);
    let cut = good[..good.len() / 2].to_vec();
    Mock::given(method("GET"))
        .and(path(annual_path(1996)))
        .respond_with(ResponseTemplate::new(404))
        .mount(&s.server)
        .await;
    let first = Mock::given(method("GET"))
        .and(path(annual_path(1995)))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(cut))
        .expect(1)
        .mount_as_scoped(&s.server)
        .await;

    let report = s.service().round(IN_1996).await;
    assert_eq!(report.years_failed, 1);
    let failed: (String, Option<String>) =
        sqlx::query_as("select status, error from b3_history_years where year = 1995")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(failed.0, "failed");
    assert!(failed.1.is_some());
    // Nada pela metade: nem no histórico, nem na passagem.
    assert_eq!(s.count("select count(*) from b3_history_quotes").await, 0);
    assert_eq!(s.count("select count(*) from b3_history_staging").await, 0);
    drop(first);

    // Antes de uma hora, espera; depois, lê de novo (o zip em fluxo, como o
    // de 2025 em diante).
    Mock::given(method("GET"))
        .and(path(annual_path(1995)))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(good))
        .expect(1)
        .mount(&s.server)
        .await;
    let early = s
        .service()
        .round(IN_1996 + time::Duration::minutes(30))
        .await;
    assert_eq!(early.years_loaded, 0);
    let later = s.service().round(IN_1996 + time::Duration::hours(2)).await;
    assert_eq!(later.years_loaded, 1);
    assert_eq!(s.count("select count(*) from b3_history_quotes").await, 5);

    // A B3 fora do ar: o ano que falha anota o motivo.
    let other = setup(&db).await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&other.server)
        .await;
    let report = other.service().round(datetime!(1997-02-01 15:00 UTC)).await;
    assert_eq!(report.years_failed, 2);
}

#[tokio::test]
async fn the_current_year_is_read_once_and_checked_after_it_ends() {
    let db = database().await;
    let s = setup(&db).await;
    let records = vec![
        record(Line {
            day: date!(1995 - 03 - 01),
            bdi: "02",
            symbol: "FICT4",
            market: "010",
            code: "BRFICTACNPR1",
            close_cents: 1_000,
            factor: 1,
            volume: 10_000,
        }),
        record(Line {
            day: date!(1995 - 03 - 02),
            bdi: "02",
            symbol: "FICT4",
            market: "010",
            code: "BRFICTACNPR1",
            close_cents: 1_010,
            factor: 1,
            volume: 10_000,
        }),
    ];
    Mock::given(method("GET"))
        .and(path(annual_path(1995)))
        .and(header("If-None-Match", "\"v1\""))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1)
        .expect(1)
        .mount(&s.server)
        .await;
    Mock::given(method("GET"))
        .and(path(annual_path(1995)))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(zipped(1995, &annual_text(1995, &records, false), true))
                .insert_header("ETag", "\"v1\""),
        )
        .expect(1)
        .mount(&s.server)
        .await;
    Mock::given(method("GET"))
        .and(path(annual_path(1996)))
        .respond_with(ResponseTemplate::new(404))
        .mount(&s.server)
        .await;

    // Em março de 1995: lido, incompleto; a rodada seguinte não volta nele.
    let march = datetime!(1995-03-03 15:00 UTC);
    assert_eq!(s.service().round(march).await.years_loaded, 1);
    assert_eq!(
        s.service()
            .round(march + time::Duration::days(3))
            .await
            .years_loaded,
        0
    );
    let complete: bool =
        sqlx::query_scalar("select complete from b3_history_years where year = 1995")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(!complete);

    // O pregão que o mercado leu e o histórico não tem vem pelo arquivo do
    // dia.
    sqlx::query(
        "insert into market_sessions (trade_date, status, rows, attempted_at)
         values ('1995-03-06', 'read', 1, now()), ('1994-12-29', 'read', 1, now())",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    s.sessions.files.lock().unwrap().insert(
        date!(1995 - 03 - 06),
        Ok(session(
            date!(1995 - 03 - 06),
            &[paper("FICT4", "BRFICTACNPR1", 1_020, 10_000)],
        )),
    );
    let filled = s.service().round(march + time::Duration::days(4)).await;
    assert_eq!(filled.sessions_loaded, 1);
    let source: String = sqlx::query_scalar(
        "select source from b3_history_sessions where trade_date = '1995-03-06'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(source, "daily");

    // Em 1996, conferido uma vez com a versão lida: não mudou, completo.
    let after = s.service().round(IN_1996).await;
    assert_eq!(after.years_unchanged, 1);
    let complete: bool =
        sqlx::query_scalar("select complete from b3_history_years where year = 1995")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(complete);
}

#[tokio::test]
async fn the_market_round_writes_the_new_session_to_the_history() {
    let db = database().await;
    let s = setup(&db).await;
    let day = date!(2026 - 11 - 30);
    s.sessions.files.lock().unwrap().insert(
        day,
        Ok(session(
            day,
            &[
                paper("FICT3", "BRFICTACNOR4", 2_510, 90_000_000),
                paper("FAKE11", "BRFAKECTF001", 9_800, 40_000_000),
            ],
        )),
    );
    let issuers = Arc::new(FakeIssuers::default());
    MarketService::new(
        s.store.clone(),
        Arc::clone(&s.sessions) as Arc<dyn SessionSource>,
        Arc::clone(&issuers) as Arc<dyn IssuerSource>,
    )
    .with_pause(Duration::ZERO)
    .with_backfill(0)
    .round(datetime!(2026-11-30 23:30 UTC))
    .await;

    let close: Decimal = sqlx::query_scalar(
        "select close_price from b3_history_quotes where isin = 'BRFICTACNOR4' and trade_date = '2026-11-30'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(close, dec!(25.1));
    assert_eq!(s.count("select count(*) from b3_history_quotes").await, 2);

    // O arquivo de outro dia não entra (nem pela metade).
    let wrong = save_session(
        &s.store,
        date!(2026 - 11 - 27),
        &session(day, &[paper("FICT3", "BRFICTACNOR4", 1, 1)]),
        datetime!(2026-11-30 23:30 UTC),
    )
    .await;
    assert!(wrong.is_err());
    let empty = save_session(
        &s.store,
        day,
        &session(day, &[]),
        datetime!(2026-11-30 23:30 UTC),
    )
    .await;
    assert!(empty.is_err());
    assert_eq!(s.count("select count(*) from b3_history_staging").await, 0);
}

// ------------------------------------------------ os emissores --

/// O histórico de 2001 de uma companhia inventada (FICT): R$ 100; data com
/// do desdobramento de 1 para 2 em 10/01 (49 depois); dividendo de R$ 1
/// (data com 17/01; 48 depois); um salto que nenhum evento explica em 24/01
/// (20 depois).
async fn company_history(s: &Setup) {
    let closes = [
        (date!(2001 - 01 - 09), 10_000),
        (date!(2001 - 01 - 10), 10_000),
        (date!(2001 - 01 - 11), 4_900),
        (date!(2001 - 01 - 17), 4_900),
        (date!(2001 - 01 - 18), 4_800),
        (date!(2001 - 01 - 24), 4_800),
        (date!(2001 - 01 - 25), 2_000),
        (date!(2001 - 01 - 26), 2_100),
    ];
    for (day, cents) in closes {
        let text = session(day, &[paper("FICT4", "BRFICTACNPR1", cents, 1_000_000)]);
        save_session(&s.store, day, &text, IN_1996).await.unwrap();
    }
}

#[tokio::test]
async fn the_issuer_events_are_read_whole_or_not_at_all() {
    let db = database().await;
    let s = setup(&db).await;
    company_history(&s).await;
    s.events.companies.lock().unwrap().insert(
        "FICT".into(),
        CompanyPage {
            trading_name: Some("FICTICIA".into()),
            stock: vec![stock(
                "FICT",
                "BRFICTACNPR1",
                "DESDOBRAMENTO",
                date!(2001 - 01 - 10),
                dec!(100),
            )],
            recent_cash: 0,
        },
    );
    s.events.cash.lock().unwrap().insert(
        "FICTICIA".into(),
        vec![
            cash_record("PN", date!(2001 - 01 - 17), dec!(0.5)),
            // Duas parcelas iguais: as duas contam.
            cash_record("PN", date!(2001 - 01 - 17), dec!(0.25)),
            cash_record("PN", date!(2001 - 01 - 17), dec!(0.25)),
            cash_record("ON", date!(2000 - 05 - 02), dec!(0.9)),
        ],
    );
    let now = datetime!(2001-02-01 15:00 UTC);
    let report = s.service().round(now).await;
    assert_eq!((report.issuers_read, report.issuers_failed), (1, 0));
    // A página e as duas páginas de proventos.
    assert_eq!(s.events.calls.load(Ordering::SeqCst), 3);
    assert_eq!(s.count("select count(*) from b3_history_cash").await, 4);
    assert_eq!(
        s.count("select count(*) from b3_history_cash where seq = 1")
            .await,
        1
    );
    let issuer = s.store.b3_history_issuer("FICT").await.unwrap().unwrap();
    assert_eq!(issuer.cash_since, Some(date!(2000 - 05 - 02)));
    assert_eq!(issuer.trading_name.as_deref(), Some("FICTICIA"));

    // Lido há pouco: a rodada seguinte não volta nele.
    s.events.calls.store(0, Ordering::SeqCst);
    s.service().round(now + time::Duration::days(1)).await;
    assert_eq!(s.events.calls.load(Ordering::SeqCst), 0);

    // Depois de 180 dias (o emissor parou de negociar), lido de novo; a
    // página de proventos falha: o que estava gravado fica.
    *s.events.fail_cash.lock().unwrap() = true;
    let failed = s.service().round(now + time::Duration::days(181)).await;
    assert_eq!(failed.issuers_failed, 1);
    assert_eq!(s.count("select count(*) from b3_history_cash").await, 4);
    let status: (String, Option<String>) =
        sqlx::query_as("select status, error from b3_history_issuers where issuer = 'FICT'")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(status.0, "read");
    assert!(status.1.is_some());

    // A B3 devolve o histórico sem linha nenhuma: com proventos guardados,
    // é falha, e os guardados ficam.
    *s.events.fail_cash.lock().unwrap() = false;
    let listed = s.events.cash.lock().unwrap().remove("FICTICIA").unwrap();
    let empty = s.service().round(now + time::Duration::days(361)).await;
    assert_eq!(empty.issuers_failed, 1);
    assert_eq!(s.count("select count(*) from b3_history_cash").await, 4);
    s.events
        .cash
        .lock()
        .unwrap()
        .insert("FICTICIA".into(), listed);

    // A B3 que não conhece o emissor.
    s.events.companies.lock().unwrap().clear();
    s.service().round(now + time::Duration::days(545)).await;
    let absent: String =
        sqlx::query_scalar("select status from b3_history_issuers where issuer = 'FICT'")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(absent, "absent");
}

#[tokio::test]
async fn the_history_is_found_by_the_compact_name_when_the_written_one_finds_none() {
    let db = database().await;
    let s = setup(&db).await;
    company_history(&s).await;
    s.events.companies.lock().unwrap().insert(
        "FICT".into(),
        CompanyPage {
            trading_name: Some("FICTICIA S/A".into()),
            stock: Vec::new(),
            recent_cash: 1,
        },
    );
    // A B3 guarda os proventos da FICTICIA S/A como FICTICIASA.
    s.events.cash.lock().unwrap().insert(
        "FICTICIASA".into(),
        vec![cash_record("PN", date!(2001 - 01 - 17), dec!(0.5))],
    );
    let report = s.service().round(datetime!(2001-02-01 15:00 UTC)).await;
    assert_eq!((report.issuers_read, report.issuers_failed), (1, 0));
    assert_eq!(fict_cash_rows(&s).await, 1);
    // A página do emissor e o histórico pelas duas grafias.
    assert_eq!(s.events.calls.load(Ordering::SeqCst), 3);
}

async fn fict_cash_rows(s: &Setup) -> i64 {
    s.count("select count(*) from b3_history_cash where issuer = 'FICT'")
        .await
}

#[tokio::test]
async fn an_empty_dividend_history_stands_only_when_the_page_lists_none() {
    let db = database().await;
    let s = setup(&db).await;
    company_history(&s).await;
    let page = |recent_cash: usize| CompanyPage {
        trading_name: Some("FICTICIA".into()),
        stock: Vec::new(),
        recent_cash,
    };
    // A companhia que não paga: a página não lista provento, o histórico
    // vem vazio, e é isso mesmo.
    s.events
        .companies
        .lock()
        .unwrap()
        .insert("FICT".into(), page(0));
    let now = datetime!(2001-02-01 15:00 UTC);
    let report = s.service().round(now).await;
    assert_eq!((report.issuers_read, report.issuers_failed), (1, 0));
    assert_eq!(fict_cash_rows(&s).await, 0);

    // A página lista dois proventos e o histórico vem vazio: a B3 falhou.
    s.events
        .companies
        .lock()
        .unwrap()
        .insert("FICT".into(), page(2));
    let report = s.service().round(now + time::Duration::days(7)).await;
    assert_eq!((report.issuers_read, report.issuers_failed), (0, 1));
    let error: Option<String> =
        sqlx::query_scalar("select error from b3_history_issuers where issuer = 'FICT'")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(
        error.unwrap().contains("lista 2"),
        "o motivo diz a contraprova"
    );

    // O histórico volta: lido.
    s.events.cash.lock().unwrap().insert(
        "FICTICIA".into(),
        vec![cash_record("PN", date!(2001 - 01 - 17), dec!(0.5))],
    );
    let report = s.service().round(now + time::Duration::days(14)).await;
    assert_eq!((report.issuers_read, report.issuers_failed), (1, 0));
    assert_eq!(fict_cash_rows(&s).await, 1);
}

/// A falha do emissor: o estado gravado (status, falhas seguidas, motivo).
async fn issuer_state(s: &Setup) -> (String, i32, Option<String>) {
    sqlx::query_as("select status, failures, error from b3_history_issuers where issuer = 'FICT'")
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_issuer_the_b3_does_not_answer_is_tried_again_later_each_time() {
    let db = database().await;
    let s = setup(&db).await;
    company_history(&s).await;
    // A página do emissor volta sem corpo: falha, nunca "a B3 não conhece".
    *s.events.silent_company.lock().unwrap() = true;
    let now = datetime!(2001-02-01 15:00 UTC);
    let report = s.service().round(now).await;
    assert_eq!((report.issuers_read, report.issuers_failed), (0, 1));
    assert_eq!(
        issuer_state(&s).await,
        ("failed".to_owned(), 1, Some(EMPTY_ANSWER.to_owned()))
    );

    // 6 horas depois da primeira falha; 12 depois da segunda.
    let hours = |h: i64| now + time::Duration::hours(h);
    let calls = |s: &Setup| s.events.calls.swap(0, Ordering::SeqCst);
    s.events.calls.store(0, Ordering::SeqCst);
    s.service().round(hours(5)).await;
    assert_eq!(calls(&s), 0);
    s.service().round(hours(6)).await;
    assert_eq!(calls(&s), 1);
    assert_eq!(issuer_state(&s).await.1, 2);
    s.service().round(hours(6 + 11)).await;
    assert_eq!(calls(&s), 0);
    s.service().round(hours(6 + 12)).await;
    assert_eq!(calls(&s), 1);
    assert_eq!(issuer_state(&s).await.1, 3);

    // A espera para em 30 dias.
    sqlx::query("update b3_history_issuers set failures = 40 where issuer = 'FICT'")
        .execute(&s.pool)
        .await
        .unwrap();
    s.service().round(hours(18 + 30 * 24 - 1)).await;
    assert_eq!(calls(&s), 0);

    // A B3 volta: lido, e a contagem recomeça.
    *s.events.silent_company.lock().unwrap() = false;
    s.events.companies.lock().unwrap().insert(
        "FICT".into(),
        CompanyPage {
            trading_name: None,
            stock: Vec::new(),
            recent_cash: 0,
        },
    );
    let report = s.service().round(hours(18 + 30 * 24)).await;
    assert_eq!((report.issuers_read, report.issuers_failed), (1, 0));
    assert_eq!(issuer_state(&s).await, ("read".to_owned(), 0, None));
}

#[tokio::test]
async fn the_series_comes_raw_split_adjusted_or_as_total_return() {
    let db = database().await;
    let s = setup(&db).await;
    company_history(&s).await;
    s.store
        .save_b3_history_issuer(
            "FICT",
            Some("FICTICIA"),
            &[
                cash_record("PN", date!(2001 - 01 - 17), dec!(1)),
                cash_record("ON", date!(2000 - 05 - 02), dec!(0.9)),
            ],
            &[stock(
                "FICT",
                "BRFICTACNPR1",
                "DESDOBRAMENTO",
                date!(2001 - 01 - 10),
                dec!(100),
            )],
            datetime!(2001-02-01 15:00 UTC),
        )
        .await
        .unwrap();
    let query = |adjust, from, to| HistoryQuery {
        key: HistoryKey::Symbol("FICT4".into()),
        from,
        to,
        adjust,
    };

    let raw = price_history(&s.store, &query(Adjust::None, None, None))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw.bars.len(), 8);
    assert_eq!(raw.bars[0].close, dec!(100));
    assert!(raw.reliable);

    // Até 18/01: o desdobramento some, o dividendo entra no retorno total.
    let to = Some(date!(2001 - 01 - 18));
    let splits = price_history(&s.store, &query(Adjust::Splits, None, to))
        .await
        .unwrap()
        .unwrap();
    let closes: Vec<Decimal> = splits.bars.iter().map(|b| b.close).collect();
    assert_eq!(
        closes,
        vec![dec!(50), dec!(50), dec!(49), dec!(49), dec!(48)]
    );
    assert!(splits.reliable);
    let total = price_history(&s.store, &query(Adjust::TotalReturn, None, to))
        .await
        .unwrap()
        .unwrap();
    // Do dia 17 ao 18 o retorno total é zero (48 + 1 = 49).
    assert_eq!(total.bars[3].close, total.bars[4].close);
    assert!(total.reliable);
    // O histórico da B3 começa no provento mais velho do emissor.
    assert_eq!(total.coverage.dividends_from, Some(date!(2000 - 05 - 02)));

    // A série inteira passa pelo salto de 24/01: incerta, e diz onde.
    let whole = price_history(&s.store, &query(Adjust::Splits, None, None))
        .await
        .unwrap()
        .unwrap();
    assert!(!whole.reliable);
    assert_eq!(whole.reliable_from, Some(date!(2001 - 01 - 25)));
    let jump = &whole.coverage.issues[0];
    assert_eq!(
        (jump.kind, jump.date),
        (IssueKind::UnexplainedJump, date!(2001 - 01 - 25))
    );

    // Pelo ISIN, e o papel que o histórico não tem.
    let by_isin = HistoryQuery {
        key: HistoryKey::Isin("brfictacnpr1".into()),
        ..query(Adjust::None, Some(date!(2001 - 01 - 25)), None)
    };
    assert_eq!(
        price_history(&s.store, &by_isin)
            .await
            .unwrap()
            .unwrap()
            .bars
            .len(),
        2
    );
    let unknown = HistoryQuery {
        key: HistoryKey::Symbol("NADA3".into()),
        ..query(Adjust::None, None, None)
    };
    assert!(price_history(&s.store, &unknown).await.unwrap().is_none());

    // Sem a leitura do emissor: só o que o mercado acumula, e o retorno
    // total não é confiável.
    let fresh = database().await;
    let lone = setup(&fresh).await;
    company_history(&lone).await;
    let alone = price_history(&lone.store, &query(Adjust::TotalReturn, None, to))
        .await
        .unwrap()
        .unwrap();
    assert!(!alone.reliable);
    assert_eq!(alone.coverage.dividends_from, None);
}

#[tokio::test]
async fn a_fund_uses_the_market_dividends_and_the_yahoo_history_before_them() {
    let db = database().await;
    let s = setup(&db).await;
    let days = [
        (date!(2024 - 06 - 03), 10_000),
        (date!(2024 - 06 - 04), 9_900),
        (date!(2026 - 02 - 02), 10_000),
        (date!(2026 - 02 - 03), 9_900),
    ];
    for (day, cents) in days {
        let text = session(day, &[paper("FAKE11", "BRFAKECTF001", cents, 1_000_000)]);
        save_session(&s.store, day, &text, IN_1996).await.unwrap();
    }
    // A B3 lista o rendimento de fevereiro de 2026 (e cobre os 12 meses
    // antes da leitura); o de junho de 2024 só o Yahoo tem. O Yahoo também
    // tem o de fevereiro: conta uma vez só.
    s.store
        .save_market_issuer(
            "FAKE",
            &IssuerFacts {
                venue: "fund",
                trading_name: Some("FAKE FII".into()),
                total_shares: None,
                cvm_code: None,
                cash: vec![common::market::cash(
                    "FAKE",
                    "BRFAKECTF001",
                    date!(2026 - 02 - 02),
                    dec!(1),
                )],
                stock: vec![],
            },
            datetime!(2026-02-04 12:00 UTC),
        )
        .await
        .unwrap();
    s.store
        .save_dividends(
            "FAKE11.SA",
            &DividendHistory {
                currency: "BRL".into(),
                events: vec![
                    DividendEvent {
                        ex_date: date!(2024 - 06 - 04),
                        amount: dec!(1),
                    },
                    DividendEvent {
                        ex_date: date!(2026 - 02 - 03),
                        amount: dec!(1),
                    },
                ],
            },
            datetime!(2026-02-04 12:00 UTC),
        )
        .await
        .unwrap();
    let total = price_history(
        &s.store,
        &HistoryQuery {
            key: HistoryKey::Symbol("FAKE11".into()),
            from: None,
            to: None,
            adjust: Adjust::TotalReturn,
        },
    )
    .await
    .unwrap()
    .unwrap();
    // Cada rendimento de R$ 1 cobre a queda de 100 para 99: o retorno total
    // de cada passo com data ex é zero.
    assert_eq!(total.bars[0].close, total.bars[1].close);
    assert_eq!(total.bars[2].close, total.bars[3].close);
    assert!(total.reliable);
    assert!(total.coverage.dividends_from.unwrap() < date!(2024 - 06 - 03));
    assert_eq!(total.coverage.dividends_until, None);
    assert_eq!(total.kind, HistoryKind::Fii);

    // Sem a leitura da B3, só o Yahoo: a lista para no dia em que foi
    // baixado.
    let fresh = database().await;
    let lone = setup(&fresh).await;
    for (day, cents) in days {
        let text = session(day, &[paper("FAKE11", "BRFAKECTF001", cents, 1_000_000)]);
        save_session(&lone.store, day, &text, IN_1996)
            .await
            .unwrap();
    }
    lone.store
        .save_dividends(
            "FAKE11.SA",
            &DividendHistory {
                currency: "BRL".into(),
                events: vec![DividendEvent {
                    ex_date: date!(2024 - 06 - 04),
                    amount: dec!(1),
                }],
            },
            datetime!(2025-01-10 12:00 UTC),
        )
        .await
        .unwrap();
    let yahoo_only = price_history(
        &lone.store,
        &HistoryQuery {
            key: HistoryKey::Isin("BRFAKECTF001".into()),
            from: None,
            to: None,
            adjust: Adjust::TotalReturn,
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        yahoo_only.coverage.dividends_until,
        Some(date!(2025 - 01 - 10))
    );
    assert!(!yahoo_only.reliable);
    assert_eq!(yahoo_only.bars[0].close, yahoo_only.bars[1].close);

    // Com a lista de desdobramentos do Yahoo lida, o provento dele volta à
    // base da época pelos eventos do próprio Yahoo (o 1 para 2 de dezembro
    // de 2024: o R$ 1 de hoje eram R$ 2), e o desdobramento que o preço não
    // mostra (de 99 para 100) fica fora do ajuste, marcado.
    lone.store
        .save_b3_history_yahoo(
            "BRFAKECTF001",
            "FAKE11",
            &[(date!(2024 - 12 - 02), dec!(2))],
            datetime!(2025-01-10 12:00 UTC),
        )
        .await
        .unwrap();
    let rebased = price_history(
        &lone.store,
        &HistoryQuery {
            key: HistoryKey::Isin("BRFAKECTF001".into()),
            from: None,
            to: None,
            adjust: Adjust::TotalReturn,
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        (rebased.bars[1].close / rebased.bars[0].close).round_dp(6),
        dec!(1.01)
    );
    let denied = &rebased.coverage.issues[0];
    assert_eq!(
        (denied.kind, denied.date, denied.label.as_deref()),
        (
            IssueKind::UnconfirmedEvent,
            date!(2026 - 02 - 02),
            Some("YAHOO 2")
        )
    );
    assert!(rebased.coverage.stock_events.is_empty());
    assert_eq!(
        rebased.coverage.yahoo_checked_on,
        Some(date!(2025 - 01 - 10))
    );
}

/// O `chart` do Yahoo com só os desdobramentos (`[data, numerador,
/// denominador]`).
fn yahoo_chart(splits: &[(i64, u32, u32)]) -> serde_json::Value {
    let events: serde_json::Map<String, serde_json::Value> = splits
        .iter()
        .map(|(at, numerator, denominator)| {
            (
                at.to_string(),
                json!({"date": at, "numerator": numerator, "denominator": denominator}),
            )
        })
        .collect();
    json!({"chart": {"result": [{
        "meta": {"gmtoffset": -10800, "currency": "BRL"},
        "timestamp": [],
        "indicators": {"quote": [{}]},
        "events": {"splits": events}
    }], "error": null}})
}

#[tokio::test]
async fn yahoo_splits_fill_the_gaps_the_price_confirms() {
    let db = database().await;
    let s = setup(&db).await;
    // FICT3 caiu de 80 para 10 no dia 03/03 (o Yahoo diz 1 para 8; a B3 não
    // lista) e ficou parada no dia 05/03 (o Yahoo diz bonificação de 10%).
    let days = [
        (date!(2026 - 03 - 02), 8_000),
        (date!(2026 - 03 - 03), 1_000),
        (date!(2026 - 03 - 04), 1_000),
        (date!(2026 - 03 - 05), 1_000),
        (date!(2026 - 03 - 06), 1_010),
    ];
    for (day, cents) in days {
        let text = session(
            day,
            &[
                paper("FICT3", "BRFICTACNOR4", cents, 1_000_000),
                paper("NOVO3", "BRNOVOACNOR5", 500, 1_000_000),
                paper("ERRO3", "BRERROACNOR6", 500, 1_000_000),
            ],
        );
        save_session(&s.store, day, &text, IN_1996).await.unwrap();
    }
    // Fora da bolsa há mais de 45 dias: o Yahoo não é consultado.
    let gone = date!(2025 - 06 - 02);
    let text = session(gone, &[paper("OLDY3", "BROLDYACNOR1", 700, 1_000_000)]);
    save_session(&s.store, gone, &text, IN_1996).await.unwrap();

    let yahoo = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v8/finance/chart/FICT3.SA"))
        .and(query_param("interval", "1mo"))
        .and(query_param("events", "split"))
        .respond_with(ResponseTemplate::new(200).set_body_json(yahoo_chart(&[
            (1_772_542_800, 8, 1),
            (1_772_715_600, 11, 10),
        ])))
        .mount(&yahoo)
        .await;
    Mock::given(method("GET"))
        .and(path("/v8/finance/chart/NOVO3.SA"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({"chart": {"result": null, "error": {"code": "Not Found"}}})),
        )
        .mount(&yahoo)
        .await;
    Mock::given(method("GET"))
        .and(path("/v8/finance/chart/ERRO3.SA"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&yahoo)
        .await;
    let service = || {
        s.service().with_yahoo(Arc::new(YahooHistory::with_base(
            reqwest::Client::new(),
            &yahoo.uri(),
        )))
    };
    let asked = |symbol: &'static str| {
        let yahoo = &yahoo;
        async move {
            yahoo
                .received_requests()
                .await
                .unwrap()
                .iter()
                .filter(|r| r.url.path().contains(symbol))
                .count()
        }
    };

    let now = datetime!(2026-03-07 15:00 UTC);
    let report = service().round(now).await;
    assert_eq!((report.yahoo_read, report.yahoo_failed), (1, 1));
    assert_eq!(
        s.count("select count(*) from price_splits where symbol = 'FICT3.SA'")
            .await,
        2
    );
    let states: Vec<(String, String, Option<i32>)> =
        sqlx::query_as("select symbol, status, splits from b3_history_yahoo order by symbol")
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(
        states,
        vec![
            ("ERRO3".into(), "failed".into(), None),
            ("FICT3".into(), "read".into(), Some(2)),
            ("NOVO3".into(), "absent".into(), None),
        ]
    );
    assert_eq!(asked("OLDY3").await, 0);
    assert_eq!(s.store.b3_history_status().await.unwrap().yahoo_read, 1);

    // Uma hora depois nada vai ao Yahoo; sete horas depois, só o que falhou.
    service().round(now + time::Duration::hours(1)).await;
    assert_eq!(
        (
            asked("FICT3").await,
            asked("NOVO3").await,
            asked("ERRO3").await
        ),
        (1, 1, 1)
    );
    service().round(now + time::Duration::hours(7)).await;
    assert_eq!(
        (
            asked("FICT3").await,
            asked("NOVO3").await,
            asked("ERRO3").await
        ),
        (1, 1, 2)
    );

    // A leitura: o 1 para 8 que o preço confirma entra (fonte: Yahoo); a
    // bonificação que o preço não mostra fica fora e marca a data.
    let series = price_history(
        &s.store,
        &HistoryQuery {
            key: HistoryKey::Symbol("FICT3".into()),
            from: None,
            to: None,
            adjust: Adjust::Splits,
        },
    )
    .await
    .unwrap()
    .unwrap();
    let closes: Vec<Decimal> = series.bars.iter().map(|b| b.close).collect();
    assert_eq!(
        closes,
        vec![dec!(10), dec!(10), dec!(10), dec!(10), dec!(10.10)]
    );
    assert_eq!(
        series.coverage.stock_events,
        vec![AppliedEvent {
            date: date!(2026 - 03 - 03),
            record_date: date!(2026 - 03 - 02),
            multiplier: dec!(8),
            source: StockSource::Yahoo,
            label: "YAHOO 8".into(),
        }]
    );
    let issue = &series.coverage.issues[0];
    assert_eq!(
        (issue.kind, issue.date, issue.ratio),
        (
            IssueKind::UnconfirmedEvent,
            date!(2026 - 03 - 05),
            Some(dec!(1))
        )
    );
    assert!(!series.reliable);
    assert_eq!(series.reliable_from, Some(date!(2026 - 03 - 05)));
    assert_eq!(
        series.coverage.yahoo_checked_on,
        Some(date!(2026 - 03 - 07))
    );
    // O papel fora da bolsa fica só com a B3, e a cobertura diz.
    let old = price_history(
        &s.store,
        &HistoryQuery {
            key: HistoryKey::Symbol("OLDY3".into()),
            from: None,
            to: None,
            adjust: Adjust::Splits,
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(old.coverage.yahoo_checked_on, None);

    // A releitura que falha não apaga a lista lida; o ticker trocado, sim.
    let later = now + time::Duration::days(31);
    s.store
        .record_b3_history_yahoo("BRFICTACNOR4", "FICT3", "failed", Some("tempo"), later)
        .await
        .unwrap();
    assert!(s
        .store
        .b3_history_yahoo_splits("BRFICTACNOR4")
        .await
        .unwrap()
        .is_some());
    s.store
        .record_b3_history_yahoo("BRFICTACNOR4", "FICX3", "absent", None, later)
        .await
        .unwrap();
    assert!(s
        .store
        .b3_history_yahoo_splits("BRFICTACNOR4")
        .await
        .unwrap()
        .is_none());
}

// ------------------------------------------------ a B3 de verdade --

fn decoded(request: &Request) -> serde_json::Value {
    let last = request.url.path().rsplit('/').next().unwrap();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(last)
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn the_b3_pages_are_asked_with_the_query_in_the_path() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path_regex(
            "^/listedCompaniesProxy/CompanyCall/GetListedSupplementCompany/.+$",
        ))
        .respond_with(|request: &Request| {
            let query = decoded(request);
            if query["issuingCompany"] == "FICT" {
                ResponseTemplate::new(200).set_body_json(json!([{
                    "code": "FICT", "tradingName": "FICTICIA S/A   ",
                    "stockDividends": [{"isinCode": "BRFICTACNPR1", "label": "DESDOBRAMENTO",
                        "factor": "100,00000000000", "lastDatePrior": "10/01/2001"}]
                }]))
            } else if query["issuingCompany"] == "NADA" {
                ResponseTemplate::new(200).set_body_json(json!([]))
            } else {
                ResponseTemplate::new(200).set_body_string("")
            }
        })
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex("^/listedCompaniesProxy/CompanyCall/GetListedCashDividends/.+$"))
        .respond_with(|request: &Request| {
            let query = decoded(request);
            assert_eq!(query["tradingName"], "FICTICIA S/A");
            let page = query["pageNumber"].as_u64().unwrap();
            ResponseTemplate::new(200).set_body_json(json!({
                "page": {"pageNumber": page, "pageSize": 120, "totalRecords": 2, "totalPages": 2},
                "results": [{"typeStock": "PN", "valueCash": format!("{page},00"), "quotedPerShares": "1000",
                    "corporateAction": "DIVIDENDO", "lastDatePriorEx": "17/01/2001"}]
            }))
        })
        .mount(&server)
        .await;
    let events = B3Events::with_base(reqwest::Client::new(), &server.uri());
    let page = events.company("FICT").await.unwrap().unwrap();
    assert_eq!(page.trading_name.as_deref(), Some("FICTICIA S/A"));
    assert_eq!(page.stock.len(), 1);
    assert!(events.company("NADA").await.unwrap().is_none());
    // Sem corpo: a B3 não respondeu (não quer dizer que não conhece).
    assert_eq!(events.company("VAZI").await, Err(EMPTY_ANSWER.to_owned()));
    let second = events.cash_page("FICTICIA S/A", 2).await.unwrap();
    assert_eq!(second.total_pages, 2);
    assert_eq!(second.rows[0].rate, dec!(0.002));

    // A B3 fora do ar.
    let down = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&down)
        .await;
    let events = B3Events::with_base(reqwest::Client::new(), &down.uri());
    assert!(events.company("FICT").await.is_err());
    assert!(events.cash_page("FICTICIA", 1).await.is_err());
}
