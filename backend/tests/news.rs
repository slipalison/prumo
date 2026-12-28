//! Notícias dos ativos contra um feed falso (e, no cliente real, um Google
//! Notícias falso por wiremock) e um Postgres de verdade: a rodada que busca só
//! os tickers da B3 da carteira, a ligação conservadora da manchete ao ativo,
//! o intervalo entre buscas, o pedido de espera da fonte, a falha que não apaga
//! o gravado, as rotas `/news` e `/fii/magic-number`.
//!
//! Tickers, nomes, manchetes e valores são FICTÍCIOS.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::income::today_in_brazil;
use prumo::domain::news::Headline;
use prumo::news::google::GoogleNews;
use prumo::news::{FeedError, NewsFeed, NewsService};
use rust_decimal_macros::dec;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

type Answers = HashMap<String, Result<Vec<Headline>, FeedError>>;

/// O feed falso: o que responder a cada ticker, e quantas vezes cada um foi pedido.
#[derive(Default)]
struct FakeFeed {
    answers: Mutex<Answers>,
    asked: Mutex<Vec<String>>,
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

fn headline(id: &str, title: &str, hours_ago: i64) -> Headline {
    Headline {
        item_id: id.to_owned(),
        title: title.to_owned(),
        outlet: Some("Veículo Fictício".to_owned()),
        published_at: OffsetDateTime::now_utc() - Duration::hours(hours_ago),
        url: format!("https://news.example/rss/articles/{id}"),
    }
}

struct Person {
    app: TestApp,
    _dir: tempfile_dir::Dir,
}

async fn person(db: &Database, email: &str) -> Person {
    let dir = tempfile_dir::Dir::new();
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());
    db.store.ensure_user(email).await.unwrap();
    Person { app, _dir: dir }
}

async fn add_asset(p: &Person, class: &str, symbol: &str, quantity: u32) {
    let reply = post(
        &p.app.router,
        "/api/v1/assets",
        json!({ "asset_class": class, "symbol": symbol, "quantity": quantity }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
}

fn service(db: &Database, feed: &Arc<FakeFeed>) -> NewsService {
    NewsService::new(db.store.clone(), feed.clone() as Arc<dyn NewsFeed>)
        .with_pause(StdDuration::ZERO)
}

#[tokio::test]
async fn a_round_fetches_only_held_b3_tickers_and_links_conservatively() {
    let db = database().await;
    let p = person(&db, "news@example.com").await;
    add_asset(&p, "br_reits", "MXRF11", 10).await;
    add_asset(&p, "br_stocks", "WEGE3", 5).await;
    add_asset(&p, "intl_stocks", "AAPL", 1).await;

    let feed = Arc::new(FakeFeed::default());
    {
        let mut answers = feed.answers.lock().unwrap();
        answers.insert(
            "MXRF11".into(),
            Ok(vec![
                headline("a1", "MXRF11 paga rendimento de novembro", 2),
                // Cita o nome do fundo, não o ticker.
                headline("a2", "Maxi Renda divulga relatório gerencial", 5),
                // Só cita outro ticker: a busca devolveu, mas não é do ativo.
                headline("a3", "KNRI11 e HGLG11 sobem no mês", 3),
                headline("a4", "Mercado fecha em alta", 4),
            ]),
        );
        answers.insert(
            "WEGE3".into(),
            Ok(vec![
                headline("b1", "WEG (WEGE3) abre fábrica nova", 1),
                // O mesmo assunto que cita dois tickers da carteira.
                headline("a1", "MXRF11 paga rendimento de novembro", 2),
            ]),
        );
    }
    let service = service(&db, &feed);
    let report = service.round(OffsetDateTime::now_utc()).await;
    assert_eq!(
        (report.fetched, report.failed, report.limited),
        (2, 0, false)
    );

    // Só a B3 foi pedida (AAPL não), e cada ticker uma vez.
    let mut asked = feed.asked.lock().unwrap().clone();
    asked.sort();
    assert_eq!(asked, vec!["MXRF11", "WEGE3"]);

    let all = get(&p.app.router, "/api/v1/news").await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    let items = all.body["items"].as_array().unwrap();
    let titles: Vec<&str> = items.iter().map(|i| i["title"].as_str().unwrap()).collect();
    assert_eq!(
        titles,
        vec![
            "WEG (WEGE3) abre fábrica nova",
            "MXRF11 paga rendimento de novembro",
            "Maxi Renda divulga relatório gerencial",
        ],
        "{}",
        all.text
    );
    assert_eq!(items[0]["symbols"], json!(["WEGE3"]));
    assert_eq!(items[1]["outlet"], "Veículo Fictício");
    assert!(all.body["updated"].is_string());

    let one = get(&p.app.router, "/api/v1/news?symbol=mxrf11&days=7&limit=1").await;
    assert_eq!(
        one.body["items"].as_array().unwrap().len(),
        1,
        "{}",
        one.text
    );
    assert_eq!(
        one.body["items"][0]["title"],
        "MXRF11 paga rendimento de novembro"
    );

    // Só título, veículo, data, link e capa: nenhum campo de texto da matéria.
    let mut keys: Vec<&str> = items[0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec!["cover", "outlet", "published_at", "symbols", "title", "url"]
    );

    // Outra rodada logo depois não busca de novo (o intervalo por ticker).
    let again = service.round(OffsetDateTime::now_utc()).await;
    assert_eq!(again.fetched, 0);
    assert_eq!(feed.asked.lock().unwrap().len(), 2);
}

/// O que as companhias entregam à CVM (guardado de toda a bolsa para a tela do
/// movimento) não é notícia: a tela mostra as manchetes, e só elas.
#[tokio::test]
async fn what_the_companies_file_is_not_news() {
    let db = database().await;
    let p = person(&db, "fatos@example.com").await;
    add_asset(&p, "br_stocks", "WEGE3", 5).await;
    db.store
        .save_issuer_code(
            "WEGE",
            &prumo::fundamentals::b3::IssuerInfo {
                cvm_code: Some(99_901),
                total_shares: None,
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
    let feed = Arc::new(FakeFeed::default());
    feed.answers.lock().unwrap().insert(
        "WEGE3".into(),
        Ok(vec![headline("b1", "WEG (WEGE3) abre fábrica nova", 1)]),
    );
    service(&db, &feed).round(OffsetDateTime::now_utc()).await;
    let before = get(&p.app.router, "/api/v1/news").await;
    assert_eq!(before.body["items"].as_array().unwrap().len(), 1);

    let today = today_in_brazil(OffsetDateTime::now_utc());
    disclosures::save_disclosures(&db.store, &[99_901, 99_902], today).await;
    let after = get(&p.app.router, "/api/v1/news").await;
    assert_eq!(after.body, before.body);
}

/// Quem é da carteira vem antes de quem só é seguido, e o papel que é as duas coisas
/// é pedido uma vez.
#[tokio::test]
async fn the_followed_papers_come_after_the_held_ones() {
    let db = database().await;
    let email = "segue@example.com";
    let p = person(&db, email).await;
    add_asset(&p, "br_stocks", "WEGE3", 5).await;
    let user = db.store.ensure_user(email).await.unwrap();
    let now = OffsetDateTime::now_utc();
    for symbol in ["WEGE3", "FORT3", "BETA3"] {
        let followed = db.store.follow_symbol(user, symbol, now, 50, None).await;
        followed.unwrap();
    }
    let feed = Arc::new(FakeFeed::default());
    service(&db, &feed).round(now).await;
    let asked = feed.asked.lock().unwrap().clone();
    assert_eq!(asked, ["WEGE3", "BETA3", "FORT3"]);
}

#[tokio::test]
async fn the_routes_validate_the_query() {
    let db = database().await;
    let p = person(&db, "bad@example.com").await;
    for uri in [
        "/api/v1/news?symbol=PETR4.SA",
        "/api/v1/news?days=0",
        "/api/v1/news?days=91",
        "/api/v1/news?limit=201",
        "/api/v1/news?other=1",
        "/api/v1/fii/magic-number?symbol=x",
    ] {
        let reply = get(&p.app.router, uri).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
    }
    // Sem nada na carteira: lista vazia, sem erro.
    let empty = get(&p.app.router, "/api/v1/news").await;
    assert_eq!(empty.status, StatusCode::OK);
    assert_eq!(empty.body["items"], json!([]));
    assert!(empty.body["updated"].is_null());
}

#[tokio::test]
async fn a_failure_keeps_what_is_saved_and_the_source_asking_to_wait_stops_the_round() {
    let db = database().await;
    let p = person(&db, "wait@example.com").await;
    add_asset(&p, "br_reits", "KNRI11", 1).await;
    add_asset(&p, "br_reits", "MXRF11", 1).await;

    let feed = Arc::new(FakeFeed::default());
    feed.answers.lock().unwrap().insert(
        "KNRI11".into(),
        Ok(vec![headline("k1", "KNRI11 anuncia aquisição", 1)]),
    );
    let service = service(&db, &feed);
    let now = OffsetDateTime::now_utc();
    service.round(now).await;
    assert_eq!(
        get(&p.app.router, "/api/v1/news?symbol=KNRI11").await.body["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Seis horas depois a fonte pede para esperar: a rodada pára, o gravado fica.
    feed.answers.lock().unwrap().insert(
        "KNRI11".into(),
        Err(FeedError::Limited("status 429".into())),
    );
    let later = now + Duration::hours(7);
    let report = service.round(later).await;
    assert!(report.limited);
    assert_eq!(report.failed, 1);
    assert_eq!(
        get(&p.app.router, "/api/v1/news?symbol=KNRI11").await.body["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Quieta: nem o outro ticker é pedido enquanto a espera dura.
    let asked_before = feed.asked.lock().unwrap().len();
    let quiet = service.round(later + Duration::hours(1)).await;
    assert_eq!((quiet.fetched, quiet.failed), (0, 0));
    assert_eq!(feed.asked.lock().unwrap().len(), asked_before);
}

#[tokio::test]
async fn an_ordinary_failure_waits_for_the_retry_and_old_news_goes_away() {
    let db = database().await;
    let p = person(&db, "fail@example.com").await;
    add_asset(&p, "br_stocks", "WEGE3", 1).await;
    let feed = Arc::new(FakeFeed::default());
    feed.answers.lock().unwrap().insert(
        "WEGE3".into(),
        Ok(vec![
            headline("w1", "WEGE3 divulga resultado", 1),
            // Publicada há 60 dias: passa da guarda de 45.
            headline("w0", "WEGE3 em 2026", 24 * 60),
        ]),
    );
    let service = service(&db, &feed);
    let start = OffsetDateTime::now_utc();
    service.round(start).await;
    // A velha foi gravada e a poda a levou na mesma rodada.
    let list = get(&p.app.router, "/api/v1/news?symbol=WEGE3&days=90").await;
    assert_eq!(list.body["items"].as_array().unwrap().len(), 1);

    feed.answers
        .lock()
        .unwrap()
        .insert("WEGE3".into(), Err(FeedError::Failed("fora do ar".into())));
    let failed = service.round(start + Duration::hours(7)).await;
    assert_eq!(
        (failed.fetched, failed.failed, failed.limited),
        (0, 1, false)
    );
    // Duas horas depois da falha ainda espera; quatro, tenta de novo.
    let early = service.round(start + Duration::hours(9)).await;
    assert_eq!((early.fetched, early.failed), (0, 0));
    feed.answers.lock().unwrap().insert(
        "WEGE3".into(),
        Ok(vec![headline("w2", "WEGE3 anuncia dividendos", 0)]),
    );
    let retried = service.round(start + Duration::hours(11)).await;
    assert_eq!(retried.fetched, 1);
    let list = get(&p.app.router, "/api/v1/news?symbol=WEGE3").await;
    assert_eq!(list.body["items"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_disabled_service_fetches_nothing() {
    let db = database().await;
    let service = NewsService::disabled(db.store.clone());
    assert!(!service.enabled());
    assert_eq!(
        service.round(OffsetDateTime::now_utc()).await,
        prumo::news::RoundReport::default()
    );
}

#[tokio::test]
async fn the_google_client_asks_only_for_the_ticker() {
    let server = MockServer::start().await;
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel>
<item><title>Cia Ficticia (FICT3) anuncia lucro - Veículo Um</title>
<link>https://news.google.com/rss/articles/AAA?oc=5</link><guid isPermaLink="false">AAA</guid>
<pubDate>Fri, 27 Nov 2026 22:39:57 GMT</pubDate><source url="https://um.example">Veículo Um</source></item>
</channel></rss>"#;
    Mock::given(method("GET"))
        .and(path("/rss/search"))
        .and(query_param("q", "\"FICT3\" when:30d"))
        .and(query_param("hl", "pt-BR"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xml))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rss/search"))
        .and(query_param("q", "\"LIMT3\" when:30d"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rss/search"))
        .and(query_param("q", "\"DOWN3\" when:30d"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let google = GoogleNews::with_base(reqwest::Client::new(), &server.uri());
    let found = google.headlines("FICT3").await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Cia Ficticia (FICT3) anuncia lucro");
    assert_eq!(found[0].outlet.as_deref(), Some("Veículo Um"));
    assert!(matches!(
        google.headlines("LIMT3").await,
        Err(FeedError::Limited(_))
    ));
    assert!(matches!(
        google.headlines("DOWN3").await,
        Err(FeedError::Failed(_))
    ));

    // Nada além da busca saiu: nenhum cabeçalho nem parâmetro da pessoa.
    let requests = server.received_requests().await.unwrap();
    for request in &requests {
        assert!(request.headers.get("cookie").is_none());
        assert!(request.headers.get("authorization").is_none());
        let names: Vec<String> = request
            .url
            .query_pairs()
            .map(|(k, _)| k.into_owned())
            .collect();
        assert_eq!(names, vec!["q", "hl", "gl", "ceid"]);
    }
}

#[tokio::test]
async fn the_magic_number_inputs_come_from_the_stored_quote_and_dividends() {
    let db = database().await;
    let p = person(&db, "magic@example.com").await;
    add_asset(&p, "br_reits", "MXRF11", 120).await;
    let today = today_in_brazil(OffsetDateTime::now_utc());
    db.store
        .save_dividends(
            "MXRF11.SA",
            &DividendHistory {
                currency: "BRL".into(),
                events: vec![
                    DividendEvent {
                        ex_date: today - Duration::days(60),
                        amount: dec!(0.09),
                    },
                    DividendEvent {
                        ex_date: today - Duration::days(30),
                        amount: dec!(0.10),
                    },
                ],
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();

    let reply = get(&p.app.router, "/api/v1/fii/magic-number?symbol=mxrf11").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.body["symbol"], "MXRF11");
    assert_eq!(reply.body["price"], 8.37);
    assert_eq!(reply.body["last_yield"], 0.1);
    assert_eq!(
        reply.body["last_yield_ex_date"],
        (today - Duration::days(30)).to_string()
    );
    assert_eq!(reply.body["owned"], 120.0);
    assert!(reply.body["price_at"].is_string());

    // Um fundo que a pessoa não tem: os números de mercado vêm, a quantidade não.
    let other = get(&p.app.router, "/api/v1/fii/magic-number?symbol=KNRI11").await;
    assert_eq!(other.status, StatusCode::OK);
    assert!(other.body["owned"].is_null());
    assert!(other.body["price"].is_null());
    assert!(other.body["last_yield"].is_null());
}

fn titles(body: &serde_json::Value) -> Vec<String> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["title"].as_str().unwrap().to_owned())
        .collect()
}

/// `GET /news?sort=&direction=`: junta a mesma matéria, ordena a janela
/// inteira e corta no `limit` depois; `total` e `by_symbol` contam a janela
/// inteira e não mudam com a ordem; veículo vazio no fim nos dois sentidos.
#[tokio::test]
async fn the_headlines_sort_over_the_whole_window_before_the_limit() {
    let db = database().await;
    let p = person(&db, "ordem@example.com").await;
    add_asset(&p, "br_reits", "KNRI11", 1).await;
    add_asset(&p, "br_reits", "MXRF11", 1).await;
    let now = OffsetDateTime::now_utc();
    // A mesma matéria nos dois tickers (mesmo link e data): uma manchete só.
    let mut shared = headline("shared", "Alfa: KNRI11 e MXRF11 juntos", 0);
    shared.published_at = now - Duration::minutes(30);
    let mut knri: Vec<Headline> = (1..=100)
        .map(|i| headline(&format!("k{i}"), &format!("KNRI11 nota {i}"), i))
        .collect();
    knri.push(shared.clone());
    // Fora da janela de 30 dias: não conta.
    knri.push(headline("old", "KNRI11 de antes", 24 * 40));
    let mut m1 = headline("m1", "Zeta MXRF11", 200);
    m1.outlet = None;
    let mut m2 = headline("m2", "beta MXRF11", 300);
    m2.outlet = Some("Agência Fictícia".to_owned());
    db.store.save_news("KNRI11", &knri, now).await.unwrap();
    db.store
        .save_news("MXRF11", &[shared, m1, m2], now)
        .await
        .unwrap();
    let news = |query: &'static str| {
        let router = p.app.router.clone();
        async move {
            let reply = get(&router, &format!("/api/v1/news?{query}")).await;
            assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.text);
            reply.body
        }
    };
    let counts = json!([
        { "symbol": "KNRI11", "count": 101 },
        { "symbol": "MXRF11", "count": 3 }
    ]);

    // Sem `sort`, como sempre: o `limit` conta as linhas por ticker (a
    // matéria dos dois conta duas vezes) e junta depois.
    let plain = news("limit=100").await;
    assert_eq!(plain["items"].as_array().unwrap().len(), 99);
    assert_eq!(plain["total"], 103);
    assert_eq!(plain["by_symbol"], counts);
    assert_eq!(plain["items"][0]["symbols"], json!(["KNRI11", "MXRF11"]));

    // Com `sort`, o corte conta manchetes, depois da ordem.
    let newest = news("limit=100&sort=published_at").await;
    assert_eq!(newest["items"].as_array().unwrap().len(), 100);
    // A ordem padrão (da mais nova) corta as manchetes no banco: é o mesmo
    // que juntar a janela inteira, ordenar e cortar. Aqui nenhuma data
    // empata, então a janela inteira da mais velha, ao contrário, é a
    // referência.
    let whole = news("limit=200&sort=published_at&direction=asc").await;
    let mut newest_first: Vec<serde_json::Value> = whole["items"].as_array().unwrap().clone();
    newest_first.reverse();
    assert_eq!(newest_first.len(), 103);
    assert_eq!(newest["items"].as_array().unwrap()[..], newest_first[..100]);
    // A matéria dos dois tickers no corte vem inteira; sem `sort`, o `limit`
    // conta linhas e a corta no meio, como sempre.
    let first = news("limit=1&sort=published_at").await;
    assert_eq!(first["items"], json!([newest_first[0]]));
    assert_eq!(first["items"][0]["symbols"], json!(["KNRI11", "MXRF11"]));
    assert_eq!(
        news("limit=1").await["items"][0]["symbols"],
        json!(["KNRI11"])
    );
    let oldest = news("limit=100&sort=published_at&direction=asc").await;
    let oldest_titles = titles(&oldest);
    assert_eq!(oldest_titles[..2], ["beta MXRF11", "Zeta MXRF11"]);
    assert!(!oldest_titles.contains(&"Alfa: KNRI11 e MXRF11 juntos".to_owned()));
    assert!(!oldest_titles.contains(&"KNRI11 de antes".to_owned()));
    // Título sem acento nem caixa, com o número pelo valor.
    let by_title = titles(&news("limit=100&sort=title").await);
    assert_eq!(
        by_title[..5],
        [
            "Alfa: KNRI11 e MXRF11 juntos",
            "beta MXRF11",
            "KNRI11 nota 1",
            "KNRI11 nota 2",
            "KNRI11 nota 3"
        ]
    );
    assert_eq!(by_title[11], "KNRI11 nota 10");
    assert_eq!(
        titles(&news("limit=1&sort=title&direction=desc").await),
        ["Zeta MXRF11"]
    );
    // Veículo: o vazio no fim nos dois sentidos.
    let outlet = titles(&news("limit=200&sort=outlet").await);
    assert_eq!(outlet[0], "beta MXRF11");
    assert_eq!(outlet[1], "Alfa: KNRI11 e MXRF11 juntos");
    assert_eq!(outlet.last().unwrap(), "Zeta MXRF11");
    let outlet_desc = titles(&news("limit=200&sort=outlet&direction=desc").await);
    assert_eq!(outlet_desc[0], "Alfa: KNRI11 e MXRF11 juntos");
    assert_eq!(outlet_desc[101], "beta MXRF11");
    assert_eq!(outlet_desc.last().unwrap(), "Zeta MXRF11");
    // As contagens são da janela inteira, em qualquer ordem e corte.
    for body in [&newest, &oldest, &whole, &first] {
        assert_eq!(body["total"], 103);
        assert_eq!(body["by_symbol"], counts);
    }

    for (query, detail) in [
        ("sort=preco", "Valor desconhecido em sort: preco."),
        (
            "sort=title&direction=za",
            "Valor desconhecido em direction: za.",
        ),
        ("direction=desc", "direction vai junto com sort."),
    ] {
        let reply = get(&p.app.router, &format!("/api/v1/news?{query}")).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(reply.body["detail"], detail, "{query}");
    }
}

/// `GET /news` na ordem padrão da tela (`sort=published_at`, da mais nova):
/// o banco corta as manchetes e a resposta é a de juntar a janela inteira,
/// ordenar e cortar, até no empate de data (vem antes a manchete de menor
/// primeira linha: `item_id`, depois o ticker). Onde cada linha é uma
/// manchete (um ticker só, ou o corte fora da matéria de dois tickers), o
/// texto é o mesmo de sem `sort`.
#[tokio::test]
async fn the_newest_headlines_are_cut_in_the_database_as_in_the_whole_window() {
    let db = database().await;
    let p = person(&db, "corte@example.com").await;
    add_asset(&p, "br_reits", "KNRI11", 1).await;
    add_asset(&p, "br_reits", "MXRF11", 1).await;
    let now = OffsetDateTime::now_utc();
    let story = |id: &str, link: &str, title: &str| {
        let mut h = headline(id, title, 0);
        h.published_at = now - Duration::minutes(10);
        h.url = format!("https://news.example/rss/articles/{link}");
        h
    };
    // Duas manchetes no mesmo instante. "Um" cita os dois tickers ("x" no
    // MXRF11, "y" no KNRI11); "Dois" é o "x" do KNRI11. A primeira linha de
    // "Dois" é (x, KNRI11) e a de "Um", (x, MXRF11): "Dois" vem antes.
    db.store
        .save_news(
            "KNRI11",
            &[
                story("y", "um", "Um"),
                story("x", "dois", "Dois"),
                headline("k1", "KNRI11 antes", 2),
                headline("k2", "KNRI11 bem antes", 3),
            ],
            now,
        )
        .await
        .unwrap();
    db.store
        .save_news(
            "MXRF11",
            &[story("x", "um", "Um"), headline("m1", "MXRF11 antes", 1)],
            now,
        )
        .await
        .unwrap();
    let news = |query: String| {
        let router = p.app.router.clone();
        async move {
            let reply = get(&router, &format!("/api/v1/news?{query}")).await;
            assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.text);
            reply
        }
    };

    let whole = news("limit=200&sort=published_at".into()).await;
    assert_eq!(
        titles(&whole.body),
        [
            "Dois",
            "Um",
            "MXRF11 antes",
            "KNRI11 antes",
            "KNRI11 bem antes"
        ]
    );
    assert_eq!(whole.body["items"][0]["symbols"], json!(["KNRI11"]));
    assert_eq!(
        whole.body["items"][1]["symbols"],
        json!(["KNRI11", "MXRF11"])
    );
    let items = whole.body["items"].as_array().unwrap();
    for limit in 1..=5 {
        let cut = news(format!("limit={limit}&sort=published_at&direction=desc")).await;
        assert_eq!(
            cut.body["items"].as_array().unwrap()[..],
            items[..limit],
            "{limit}"
        );
        assert_eq!(cut.body["total"], 5);
    }

    // Sem `sort`, o `limit` conta linhas: igual enquanto o corte não cai no
    // meio da matéria dos dois tickers.
    for limit in [1, 200] {
        assert_eq!(
            news(format!("limit={limit}")).await.text,
            news(format!("limit={limit}&sort=published_at&direction=desc"))
                .await
                .text,
            "{limit}"
        );
    }
    let rows = news("limit=2".into()).await;
    assert_eq!(rows.body["items"][1]["symbols"], json!(["MXRF11"]));
    // Um ticker só: cada linha é uma manchete, e o texto é o mesmo.
    for limit in [1, 2, 3, 100] {
        assert_eq!(
            news(format!("symbol=KNRI11&limit={limit}")).await.text,
            news(format!("symbol=KNRI11&limit={limit}&sort=published_at"))
                .await
                .text,
            "{limit}"
        );
    }
}

#[tokio::test]
async fn the_same_story_under_two_codes_is_one_headline() {
    let db = database().await;
    let p = person(&db, "repetida@example.com").await;
    add_asset(&p, "br_reits", "KNRI11", 1).await;
    let now = OffsetDateTime::now_utc();
    let first = headline("k1", "KNRI11 paga rendimento", 10);
    // O mesmo veículo, com o nome no domínio e o título noutra caixa.
    let mut again = headline("k2", "KNRI11 PAGA rendimento!", 4);
    again.outlet = Some("veiculoficticio.com.br".to_owned());
    // Outro veículo com o mesmo título, e o mesmo título uma semana antes: são outras.
    let mut other = headline("k3", "KNRI11 paga rendimento", 3);
    other.outlet = Some("Agência Fictícia".to_owned());
    let monthly = headline("k4", "KNRI11 paga rendimento", 24 * 8);
    // Sem veículo não dá para saber que é a mesma.
    let mut unsigned = headline("k5", "KNRI11 paga rendimento", 2);
    unsigned.outlet = None;
    let feed = [first, again, other, monthly, unsigned];
    // A segunda leitura traz as mesmas: nenhuma volta.
    for _ in 0..2 {
        db.store.save_news("KNRI11", &feed, now).await.unwrap();
        let ids: Vec<String> = db
            .store
            .news_for(&["KNRI11".to_owned()], now - Duration::days(30), None)
            .await
            .unwrap()
            .into_iter()
            .map(|line| line.item_id)
            .collect();
        assert_eq!(ids, ["k5", "k3", "k1", "k4"]);
    }
}
