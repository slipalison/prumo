//! O que saiu perto de um pregão (`GET /market/assets/{symbol}/movement/news`)
//! contra um Postgres de verdade, com as fontes falsas: a rota só lê o banco e
//! pede o que falta às tarefas; manchetes e comunicados do papel e do setor; os
//! FIIs que ninguém tem; os estados de cada lista.
//!
//! Papéis, companhias, manchetes e documentos são FICTÍCIOS.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::agenda::fundos_net::{FundDocument, FundDocuments};
use prumo::agenda::AgendaService;
use prumo::domain::agenda::DocumentCategory;
use prumo::domain::around_session::near;
use prumo::domain::income::today_in_brazil;
use prumo::domain::news::Headline;
use prumo::domain::returns::session_on_or_before;
use prumo::fundamentals::b3::IssuerInfo;
use prumo::fundamentals::download::Validators;
use prumo::news::{FeedError, NewsFeed, NewsService};
use prumo::store::agenda::{FileVersion, IpeReading};
use serde_json::{json, Value};
use time::macros::offset;
use time::{Date, Duration, OffsetDateTime};

const SECTOR: &str = "Bens Ficticios";

/// O último pregão antes de hoje, e a véspera dele.
fn session() -> (Date, Date) {
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let session = session_on_or_before(today.previous_day().unwrap());
    (session, near(session).from)
}

/// Meio-dia de Brasília em `day`.
fn noon(day: Date) -> OffsetDateTime {
    day.with_hms(12, 0, 0).unwrap().assume_offset(offset!(-3))
}

#[derive(Default)]
struct FakeFeed {
    answers: Mutex<HashMap<String, Result<Vec<Headline>, FeedError>>>,
    asked: Mutex<Vec<String>>,
}

impl FakeFeed {
    fn answer(&self, symbol: &str, answer: Result<Vec<Headline>, FeedError>) {
        self.answers
            .lock()
            .unwrap()
            .insert(symbol.to_owned(), answer);
    }

    /// Os papéis pedidos à fonte até aqui, e zera.
    fn taken(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

#[async_trait]
impl NewsFeed for FakeFeed {
    async fn headlines(&self, symbol: &str) -> Result<Vec<Headline>, FeedError> {
        self.asked.lock().unwrap().push(symbol.to_owned());
        self.answers
            .lock()
            .unwrap()
            .get(symbol)
            .cloned()
            .unwrap_or(Ok(Vec::new()))
    }
}

/// O Fundos.NET falso: os documentos de cada CNPJ; CNPJ desconhecido é a fonte
/// fora do ar.
#[derive(Default)]
struct FakeFunds {
    answers: Mutex<HashMap<String, Vec<FundDocument>>>,
}

#[async_trait]
impl FundDocuments for FakeFunds {
    async fn documents(&self, cnpj: &str) -> Result<Vec<FundDocument>, String> {
        self.answers
            .lock()
            .unwrap()
            .get(cnpj)
            .cloned()
            .ok_or_else(|| "fora do ar".to_owned())
    }
}

fn headline(id: &str, title: &str, day: Date) -> Headline {
    Headline {
        item_id: id.to_owned(),
        title: title.to_owned(),
        outlet: Some("Veículo Fictício".to_owned()),
        published_at: noon(day),
        url: format!("https://news.example/rss/articles/{id}"),
    }
}

struct Screen {
    db: Database,
    app: TestApp,
    feed: Arc<FakeFeed>,
    funds: Arc<FakeFunds>,
    news: Arc<NewsService>,
    agenda: Arc<AgendaService>,
    _dir: tempfile_dir::Dir,
}

impl Screen {
    async fn open() -> Self {
        let db = database().await;
        let dir = tempfile_dir::Dir::new();
        let feed = Arc::new(FakeFeed::default());
        let funds = Arc::new(FakeFunds::default());
        let news = Arc::new(
            NewsService::new(db.store.clone(), feed.clone()).with_pause(StdDuration::ZERO),
        );
        let agenda = Arc::new(
            AgendaService::new(db.store.clone(), reqwest::Client::new(), funds.clone())
                .with_pause(StdDuration::ZERO),
        );
        let base = app(
            &db.store,
            "movimento@prumo.test",
            FakeQuotes::with_market(),
            &dir.path(),
        );
        let state = base
            .state
            .clone()
            .with_news_service(Arc::clone(&news))
            .with_agenda_service(Arc::clone(&agenda));
        let app = TestApp {
            router: prumo::http::public_router(state.clone(), &dir.path()),
            ops: base.ops,
            state,
        };
        Self {
            db,
            app,
            feed,
            funds,
            news,
            agenda,
            _dir: dir,
        }
    }

    /// Um papel na tabela do mercado; `liquidity` decide quem é mais negociado.
    async fn paper(&self, symbol: &str, kind: &str, sector: Option<&str>, liquidity: i32) {
        let pool = sqlx::PgPool::connect(&self.db.url).await.unwrap();
        sqlx::query(
            "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date,
                                        sessions, sector, liquidity, computed_at)
             values ($1, $2, left($1, 4), 'BR' || $1, initcap(left($1, 4)) || ' Ficticia', 10,
                     current_date, 30, $3, $4, now())",
        )
        .bind(symbol)
        .bind(kind)
        .bind(sector)
        .bind(liquidity)
        .execute(&pool)
        .await
        .unwrap();
    }

    async fn company(&self, issuer: &str, cvm_code: i32) {
        let info = IssuerInfo {
            cvm_code: Some(cvm_code),
            total_shares: None,
        };
        self.db
            .store
            .save_issuer_code(issuer, &info, OffsetDateTime::now_utc())
            .await
            .unwrap();
    }

    /// O arquivo da CVM lido para as companhias `codes`, até `until`.
    async fn cvm_read(&self, codes: &[i32], until: Date) {
        let codes: BTreeSet<i32> = codes.iter().copied().collect();
        // Os documentos já entraram pelos lotes: aqui só o fecho da leitura, com
        // os números que os testes usam.
        let documents: BTreeSet<u64> = (1..100).collect();
        self.db
            .store
            .finish_ipe(
                FileVersion {
                    key: &format!("documents:{}", until.year()),
                    validators: &Validators::default(),
                    scanned: &codes,
                    now: OffsetDateTime::now_utc(),
                },
                IpeReading {
                    year: until.year(),
                    read: &codes,
                    documents: &documents,
                    covered_until: Some(until),
                    reader_version: 1,
                },
            )
            .await
            .unwrap();
    }

    async fn show(&self, symbol: &str, query: &str) -> Value {
        let reply = get(&self.app.router, &uri(symbol, query)).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
        reply.body
    }
}

fn uri(symbol: &str, query: &str) -> String {
    format!("/api/v1/market/assets/{symbol}/movement/news?{query}")
}

/// Um campo de cada item da lista.
fn column<'a>(list: &'a Value, field: &str) -> Vec<&'a Value> {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| &item[field])
        .collect()
}

#[tokio::test]
async fn the_headlines_of_a_paper_nobody_holds_are_searched_once() {
    let s = Screen::open().await;
    s.paper("BETA3", "stock", Some(SECTOR), 100).await;
    let (day, before) = session();
    let query = format!("session={day}");
    s.feed.answer(
        "BETA3",
        Ok(vec![
            headline("a", "BETA3 abre fábrica", before),
            headline("b", "Beta Ficticia cai forte", day),
            headline("c", "Mercado fecha em alta", day),
            // Fora da janela: três pregões antes.
            headline("d", "BETA3 antes de tudo", before - Duration::days(9)),
        ]),
    );

    // A primeira vez: nada no banco. A rota responde na hora e pede a busca.
    let first = s.show("BETA3", &query).await;
    assert_eq!(first["from"], before.to_string());
    assert_eq!(first["to"], near(day).to.to_string());
    let headlines = &first["headlines"];
    assert_eq!(headlines["status"], "searching");
    assert!(headlines["checked_at"].is_null());
    assert_eq!(headlines["items"], json!([]));
    assert_eq!(headlines["peers"], json!([]));
    let today = today_in_brazil(OffsetDateTime::now_utc());
    assert_eq!(
        headlines["kept_since"],
        (today - Duration::days(45)).to_string()
    );
    assert!(s.feed.taken().is_empty(), "a rota esperou a fonte");
    // Pedir de novo antes de chegar não faz outro pedido.
    s.show("BETA3", &query).await;
    s.news.asked_round(OffsetDateTime::now_utc()).await;
    assert_eq!(s.feed.taken(), ["BETA3"]);

    // Chegou: só o que cita o papel ou o nome dele, do mais perto do dia.
    let ready = s.show("BETA3", &query).await;
    let headlines = &ready["headlines"];
    assert_eq!(headlines["status"], "ready");
    assert!(headlines["checked_at"].is_string());
    assert_eq!(
        column(headlines, "title"),
        ["Beta Ficticia cai forte", "BETA3 abre fábrica"]
    );
    assert_eq!(column(headlines, "sessions_from"), [0, -1]);
    assert_eq!(column(headlines, "symbols")[0], &json!(["BETA3"]));
    assert_eq!(headlines["items"][0]["outlet"], "Veículo Fictício");
    // Em dia: ninguém busca de novo, nem outra réplica com o mesmo banco.
    let replica = NewsService::new(s.db.store.clone(), s.feed.clone());
    replica.ask("BETA3", "Beta Ficticia");
    replica.asked_round(OffsetDateTime::now_utc()).await;
    s.news.asked_round(OffsetDateTime::now_utc()).await;
    assert!(s.feed.taken().is_empty());

    // Nos últimos 30 dias, até hoje, do mais novo para o mais velho.
    let month = s.show("BETA3", &format!("{query}&window=30d")).await;
    assert_eq!(month["to"], today.to_string());
    assert_eq!(month["from"], (today - Duration::days(30)).to_string());
    assert_eq!(
        column(&month["headlines"], "title"),
        [
            "Beta Ficticia cai forte",
            "BETA3 abre fábrica",
            "BETA3 antes de tudo"
        ]
    );
}

#[tokio::test]
async fn a_search_that_failed_says_so_and_keeps_what_there_is() {
    let s = Screen::open().await;
    s.paper("BETA3", "stock", None, 100).await;
    let (day, _) = session();
    let query = format!("session={day}");
    let now = OffsetDateTime::now_utc();
    // Buscado ontem, com uma manchete do dia.
    s.db.store
        .save_news(
            "BETA3",
            &[headline("a", "BETA3 cai", day)],
            now - Duration::hours(20),
        )
        .await
        .unwrap();
    let stale = s.show("BETA3", &query).await;
    assert_eq!(stale["headlines"]["status"], "searching");
    assert_eq!(column(&stale["headlines"], "title"), ["BETA3 cai"]);

    s.feed
        .answer("BETA3", Err(FeedError::Failed("fora do ar".into())));
    assert_eq!(s.news.asked_round(now).await.failed, 1);
    let failed = s.show("BETA3", &query).await;
    assert_eq!(failed["headlines"]["status"], "failed");
    assert_eq!(column(&failed["headlines"], "title"), ["BETA3 cai"]);
    // Só tenta de novo depois do intervalo da falha.
    s.news.asked_round(now + Duration::hours(1)).await;
    assert_eq!(s.feed.taken(), ["BETA3"]);

    // Sem setor não há papéis para o outro lado: listas vazias, sem falha.
    let sector = s.show("BETA3", &format!("{query}&scope=sector")).await;
    assert_eq!(sector["headlines"]["status"], "ready");
    assert_eq!(sector["headlines"]["peers"], json!([]));
    assert_eq!(sector["documents"]["status"], "not_linked");

    // Com a fonte desligada, a busca que não pode sair é falha, não espera.
    let off = s
        .app
        .state
        .clone()
        .with_news_service(Arc::new(NewsService::disabled(s.db.store.clone())));
    s.paper("CURT3", "stock", None, 10).await;
    let router = prumo::http::public_router(off, "static");
    let reply = get(&router, &uri("CURT3", &query)).await;
    assert_eq!(reply.body["headlines"]["status"], "failed");
}

#[tokio::test]
async fn the_sector_is_the_five_most_traded_companies_and_only_facts_and_results() {
    let s = Screen::open().await;
    for (symbol, liquidity) in [
        ("BETA3", 900),
        ("BETA4", 800),
        ("AERF3", 700),
        ("AERF4", 750),
        ("CURT3", 600),
        ("FORT3", 500),
        ("HOLD4", 400),
        ("SOLO3", 300),
        ("NOVA3", 200),
    ] {
        s.paper(symbol, "stock", Some(SECTOR), liquidity).await;
    }
    s.paper("DELT3", "stock", Some("Outro Setor"), 999).await;
    s.paper("FAKE11", "fund", Some(SECTOR), 999).await;
    let (day, before) = session();
    let query = format!("session={day}&scope=sector");

    // As manchetes: um papel por empresa, o mais negociado dela, sem a própria.
    let first = s.show("BETA3", &query).await;
    let peers = json!(["AERF4", "CURT3", "FORT3", "HOLD4", "SOLO3"]);
    assert_eq!(first["headlines"]["status"], "searching");
    assert_eq!(first["headlines"]["peers"], peers);
    s.feed.answer(
        "FORT3",
        Ok(vec![headline(
            "x",
            "FORT3 e AERF4 sobem juntas no setor",
            day,
        )]),
    );
    s.feed.answer(
        "AERF4",
        Ok(vec![headline(
            "x",
            "FORT3 e AERF4 sobem juntas no setor",
            day,
        )]),
    );
    s.feed
        .answer("HOLD4", Err(FeedError::Failed("fora do ar".into())));
    s.news.asked_round(OffsetDateTime::now_utc()).await;
    assert_eq!(s.feed.taken().len(), 5);
    let ready = s.show("BETA3", &query).await;
    assert_eq!(ready["headlines"]["status"], "ready");
    // O que falhou não é dito como consultado; a matéria de dois papéis é uma.
    assert_eq!(
        ready["headlines"]["peers"],
        json!(["AERF4", "CURT3", "FORT3", "SOLO3"])
    );
    assert_eq!(
        column(&ready["headlines"], "symbols"),
        [&json!(["AERF4", "FORT3"])]
    );

    // Os comunicados: o arquivo da CVM ainda não foi lido para elas.
    let codes = [(1, "BETA"), (2, "AERF"), (3, "CURT"), (4, "NOVA")];
    assert_eq!(ready["documents"]["status"], "not_linked");
    for (code, issuer) in codes {
        s.company(issuer, 99_900 + code).await;
    }
    let unread = s.show("BETA3", &query).await;
    assert_eq!(unread["documents"]["status"], "failed");
    let document = |number, code: i32, category, day| {
        disclosures::disclosure(number, 99_900 + code, category, day)
    };
    use DocumentCategory::{MarketNotice, MaterialFact, Meeting, Results};
    let mut clarification = document(10, 1, MarketNotice, day);
    clarification.document.title =
        Some("Esclarecimentos sobre questionamentos da CVM/B3".to_owned());
    let mut translated = document(11, 1, Results, day);
    translated.document.subject = Some("Release de resultados em inglês".to_owned());
    s.db.store
        .save_company_documents(
            &[
                document(1, 1, MaterialFact, before),
                document(2, 1, Meeting, day),
                document(3, 2, MaterialFact, before),
                document(4, 3, Results, day),
                document(5, 3, MarketNotice, day),
                // Fora dos cinco das manchetes, e do setor.
                document(6, 4, MaterialFact, day),
                document(7, 4, MaterialFact, before - Duration::days(12)),
                clarification,
                translated,
            ],
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
    s.cvm_read(&[99_901, 99_902, 99_903, 99_904], day).await;

    let sector = s.show("BETA3", &query).await;
    let documents = &sector["documents"];
    assert_eq!(documents["status"], "ready");
    assert_eq!(documents["source"], "cvm");
    assert_eq!(documents["published_through"], day.to_string());
    // Do dia mais perto, e no mesmo dia do papel mais negociado para o menos.
    assert_eq!(column(documents, "symbol"), ["CURT3", "NOVA3", "AERF4"]);
    assert_eq!(
        column(documents, "type"),
        ["results", "material_fact", "material_fact"]
    );
    assert_eq!(column(documents, "sessions_from"), [0, 0, -1]);
    assert_eq!(documents["items"][2]["issuer"], "Aerf Ficticia");
    assert_eq!(documents["items"][2]["date"], before.to_string());

    // Os do próprio papel: todos os tipos, com o esclarecimento marcado, e sem o
    // resultado repetido em inglês.
    let own = s.show("BETA3", &format!("session={day}")).await;
    let documents = &own["documents"];
    let mut kinds: Vec<(&str, bool)> = documents["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["type"].as_str().unwrap(),
                d["is_clarification"].as_bool().unwrap(),
            )
        })
        .collect();
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        [
            ("market_notice", true),
            ("material_fact", false),
            ("meeting", false)
        ]
    );
    assert!(documents["items"][0]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://www.rad.cvm.gov.br/"));
}

#[tokio::test]
async fn the_documents_of_a_fund_nobody_holds_come_on_demand() {
    let s = Screen::open().await;
    for (symbol, liquidity) in [("FAKE11", 100), ("TIJO11", 90), ("PAPL11", 80)] {
        s.paper(symbol, "fund", Some("Tijolo"), liquidity).await;
    }
    let (day, _) = session();
    let query = format!("session={day}");
    // Sem o CNPJ do fundo não há a quem perguntar.
    let unknown = s.show("FAKE11", &query).await;
    assert_eq!(unknown["documents"]["status"], "not_linked");
    assert_eq!(unknown["documents"]["source"], "fundosnet");

    let pool = sqlx::PgPool::connect(&s.db.url).await.unwrap();
    for (n, issuer) in [(1, "FAKE"), (2, "TIJO")] {
        let cnpj = format!("{n}{n}.111.111/0001-11");
        sqlx::query("insert into b3_fund_cnpj (issuer, cnpj, fetched_at) values ($1, $2, now())")
            .bind(issuer)
            .bind(&cnpj)
            .execute(&pool)
            .await
            .unwrap();
        if issuer == "FAKE" {
            let mut found: Vec<FundDocument> = Vec::new();
            for (id, category) in [
                (1, DocumentCategory::MaterialFact),
                (2, DocumentCategory::ManagementReport),
            ] {
                found.push(FundDocument {
                    document_id: id.to_string(),
                    document: prumo::domain::agenda::Document {
                        source: prumo::domain::agenda::DocumentSource::FundosNet,
                        ..disclosures::disclosure(id, 1, category, day).document
                    },
                });
            }
            s.funds.answers.lock().unwrap().insert(cnpj, found);
        }
    }

    let first = s.show("FAKE11", &query).await;
    assert_eq!(first["documents"]["status"], "searching");
    assert!(first["documents"]["published_through"].is_null());
    let now = OffsetDateTime::now_utc();
    assert_eq!(s.agenda.asked_round(now).await.funds_fetched, 1);
    let ready = s.show("FAKE11", &query).await;
    let documents = &ready["documents"];
    assert_eq!(documents["status"], "ready");
    // O dia da busca não acabou: o último dia inteiro é o anterior.
    assert_eq!(
        documents["published_through"],
        today_in_brazil(now).previous_day().unwrap().to_string()
    );
    // O relatório gerencial não é comunicado.
    assert_eq!(column(documents, "type"), ["material_fact"]);
    assert_eq!(column(documents, "symbol"), ["FAKE11"]);

    // O setor de um FII: os mais negociados do mesmo tipo, um pedido por fundo. O
    // que não tem CNPJ fica de fora; o que falhou não vira lista vazia.
    let sector = s.show("FAKE11", &format!("{query}&scope=sector")).await;
    assert_eq!(sector["documents"]["status"], "searching");
    assert_eq!(s.agenda.asked_round(now).await.funds_failed, 1);
    let failed = s.show("FAKE11", &format!("{query}&scope=sector")).await;
    assert_eq!(failed["documents"]["status"], "failed");
    let other = s.show("TIJO11", &format!("{query}&scope=sector")).await;
    assert_eq!(column(&other["documents"], "symbol"), ["FAKE11"]);
}

#[tokio::test]
async fn the_request_is_validated() {
    let s = Screen::open().await;
    s.paper("BETA3", "stock", None, 100).await;
    let today = today_in_brazil(OffsetDateTime::now_utc());
    // Sem o pregão: o último.
    let latest = s.show("BETA3", "").await;
    assert_eq!(
        latest["from"],
        near(session_on_or_before(today)).from.to_string()
    );
    for symbol in ["CURT3", "nada", "AAPL"] {
        let reply = get(&s.app.router, &uri(symbol, "")).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{symbol}");
    }
    let saturday = (0..7)
        .map(|n| today - Duration::days(n))
        .find(|d| d.weekday() == time::Weekday::Saturday)
        .unwrap();
    let long_ago = format!("{}-06-01", today.year() - 2);
    for query in [
        format!("session={saturday}"),
        format!("session={}", near(session_on_or_before(today)).to),
        format!("session={long_ago}"),
        "session=ontem".to_owned(),
        "scope=market".to_owned(),
        "window=60d".to_owned(),
        "limit=5".to_owned(),
    ] {
        let reply = get(&s.app.router, &uri("BETA3", &query)).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
    }
}
