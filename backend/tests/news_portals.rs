//! Os portais de ponta a ponta, contra uma rede falsa e um Postgres de verdade: a
//! rodada que lê os feeds, escolhe o que é do mercado, junta a mesma história,
//! casa a manchete do agregador e faz as capas; as três listas de `/news`, em cada
//! carteira e em "Todas"; a rota das capas; e `get_news`, que mostra o mesmo.
//!
//! Portais, papéis, manchetes e imagens são FICTÍCIOS.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use axum::http::{header, HeaderMap, StatusCode};
use common::mcp::*;
use common::*;
use http_body_util::BodyExt;
use prumo::domain::news::Headline;
use prumo::domain::news_portals::{Beat, CoverSource, Portal};
use prumo::fundamentals::download::Validators;
use prumo::news::portals::web::{FeedAnswer, PortalWeb, WebError};
use prumo::news::portals::{
    PortalsReport, PortalsService, MARKET_COVER_KEEP_DAYS, PAPER_COVER_KEEP_DAYS,
};
use prumo::news::{FeedError, NewsFeed, NewsService};
use serde_json::{json, Value};
use sqlx::PgPool;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;

const fn portal(
    id: &'static str,
    outlet: &'static str,
    domain: &'static str,
    feeds: &'static [&'static str],
) -> Portal {
    Portal {
        id,
        outlet,
        aliases: &[],
        domain,
        feeds,
        cover: CoverSource::Feed,
        beat: Beat::General,
        placeholders: &["logotipo"],
        smaller: None,
    }
}

const GAZETA_FEED: &str = "https://gazeta.example/mapa.xml";
const DIARIO_FEED: &str = "https://diario.example/mapa.xml";
const RADAR_FEED: &str = "https://radar.example/mapa.xml";

static PORTALS: [Portal; 3] = [
    portal(
        "gazeta",
        "Gazeta Fictícia",
        "gazeta.example",
        &[GAZETA_FEED],
    ),
    Portal {
        aliases: &["diario"],
        cover: CoverSource::Page,
        ..portal(
            "diario",
            "Diário de Mentira",
            "diario.example",
            &[DIARIO_FEED],
        )
    },
    Portal {
        cover: CoverSource::FeedOnly,
        smaller: Some("w=640"),
        ..portal("radar", "Radar Inventado", "radar.example", &[RADAR_FEED])
    },
];

type Answer<T> = Result<T, WebError>;

/// A rede falsa: o que cada endereço responde, e o que foi pedido.
#[derive(Default)]
struct FakeWeb {
    feeds: Mutex<HashMap<String, Answer<FeedAnswer>>>,
    pages: Mutex<HashMap<String, Answer<Option<String>>>>,
    images: Mutex<HashMap<String, Answer<Vec<u8>>>>,
    asked: Mutex<Vec<String>>,
}

impl FakeWeb {
    fn answer<T: Clone>(&self, from: &Mutex<HashMap<String, Answer<T>>>, url: &str) -> Answer<T> {
        self.asked.lock().unwrap().push(url.to_owned());
        let missing = || Err(WebError::Refused("status 404".to_owned()));
        from.lock()
            .unwrap()
            .get(url)
            .cloned()
            .unwrap_or_else(missing)
    }

    fn feed(&self, url: &str, items: &[Item<'_>]) {
        let version = Validators {
            etag: Some(format!("\"{}\"", items.len())),
            last_modified: None,
        };
        let body = Ok(FeedAnswer::Body(sitemap(items), version));
        self.feeds.lock().unwrap().insert(url.to_owned(), body);
    }

    fn page(&self, url: &str, image: Answer<Option<&str>>) {
        let image = image.map(|image| image.map(str::to_owned));
        self.pages.lock().unwrap().insert(url.to_owned(), image);
    }

    fn image(&self, url: &str, answer: Answer<Vec<u8>>) {
        self.images.lock().unwrap().insert(url.to_owned(), answer);
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

#[async_trait]
impl PortalWeb for FakeWeb {
    async fn feed(&self, url: &str, _known: &Validators) -> Answer<FeedAnswer> {
        self.answer(&self.feeds, url)
    }
    async fn page_image(&self, url: &str, domain: &str) -> Answer<Option<String>> {
        assert!(url.contains(domain), "{url} não é de {domain}");
        self.answer(&self.pages, url)
    }
    async fn image(&self, url: &str) -> Answer<Vec<u8>> {
        self.answer(&self.images, url)
    }
}

struct Item<'a> {
    url: &'a str,
    title: &'a str,
    hours_ago: i64,
    image: Option<&'a str>,
}

fn item<'a>(url: &'a str, title: &'a str, hours_ago: i64) -> Item<'a> {
    Item {
        url,
        title,
        hours_ago,
        image: None,
    }
}

fn hours_ago(hours: i64) -> OffsetDateTime {
    OffsetDateTime::now_utc().replace_nanosecond(0).unwrap() - Duration::hours(hours)
}

/// Um mapa de notícias, que é o que a maioria dos portais publica.
fn sitemap(items: &[Item<'_>]) -> String {
    let urls: String = items
        .iter()
        .map(|item| {
            let image = item.image.map_or_else(String::new, |image| {
                format!("<image:image><image:loc>{image}</image:loc></image:image>")
            });
            format!(
                "<url><loc>{}</loc><news:news><news:publication_date>{}</news:publication_date>\
                 <news:title>{}</news:title></news:news>{image}</url>",
                item.url,
                hours_ago(item.hours_ago).format(&Rfc3339).unwrap(),
                item.title
            )
        })
        .collect();
    format!("<?xml version=\"1.0\"?><urlset>{urls}</urlset>")
}

fn picture(width: u32, height: u32) -> Vec<u8> {
    let pixels = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

fn portals(db: &Database, web: &Arc<FakeWeb>) -> PortalsService {
    PortalsService::new(
        db.store.clone(),
        Arc::clone(web) as Arc<dyn PortalWeb>,
        &PORTALS,
    )
}

async fn screened(pool: &PgPool, papers: &[(&str, &str, &str)]) {
    for (symbol, kind, name) in papers {
        sqlx::query(
            "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date,
                                        sessions, computed_at)
             values ($1, $2, left($1, 4), 'BR' || $1, $3, 10, current_date, 60, now())",
        )
        .bind(symbol)
        .bind(kind)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    }
}

struct World {
    db: Database,
    f: Fixture,
    pool: PgPool,
    web: Arc<FakeWeb>,
}

impl World {
    /// Uma pessoa com FORT3 e um papel dos EUA na carteira 1, GAMA11 em outra, e que
    /// segue BETA3, FORT3 e um papel dos EUA.
    async fn open() -> Self {
        let db = database().await;
        let f = fixture(&db, 30).await;
        switch_on(&f).await;
        let pool = PgPool::connect(&db.url).await.unwrap();
        screened(
            &pool,
            &[
                ("FORT3", "stock", "Fábrica Forte ON"),
                ("BETA3", "stock", "Beta Alimentos ON"),
                ("GAMA11", "fund", "Gama Renda FII"),
                ("NOVA3", "stock", "Nova Energia ON"),
            ],
        )
        .await;
        let asset = |class: &str, symbol: &str| json!({ "asset_class": class, "symbol": symbol, "quantity": 4, "average_price": 20 });
        let mut fort = asset("br_stocks", "FORT3");
        fort["display_name"] = json!("Fábrica Forte ON");
        add_by_app(&f, fort).await;
        add_by_app(&f, asset("intl_stocks", "ACME")).await;
        let name = json!({ "name": "Outra" });
        let other = site(&f, "POST", "/api/v1/portfolios", Some(name)).await;
        assert_eq!(other.status, StatusCode::CREATED, "{}", other.text);
        let other = other.body["id"].as_str().unwrap();
        let uri = format!("/api/v1/portfolios/{other}/assets");
        let added = site(&f, "POST", &uri, Some(asset("br_reits", "GAMA11"))).await;
        assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
        for (table, symbol, class) in [
            ("market_follows", "BETA3", None),
            ("market_follows", "FORT3", None),
            ("study_list", "OTHR", Some("intl_stocks")),
            ("study_list", "ACME", Some("intl_stocks")),
        ] {
            let (columns, values) = match class {
                Some(_) => (", asset_class", ", $3"),
                None => ("", ""),
            };
            let sql = format!(
                "insert into {table} (user_id, symbol, created_at{columns})
                 select id, $1, now(){values} from users where email = $2"
            );
            let query = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(symbol)
                .bind(EMAIL);
            let query = match class {
                Some(class) => query.bind(class),
                None => query,
            };
            query.execute(&pool).await.unwrap();
        }
        let web = Arc::new(FakeWeb::default());
        for portal in &PORTALS {
            web.feed(portal.feeds[0], &[]);
        }
        Self { db, f, pool, web }
    }

    async fn round(&self) -> PortalsReport {
        portals(&self.db, &self.web)
            .round(OffsetDateTime::now_utc())
            .await
    }

    async fn news(&self, uri: &str) -> Value {
        let reply = site(&self.f, "GET", &format!("/api/v1{uri}"), None).await;
        assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
        reply.body
    }

    /// A resposta como o navegador a recebe: a imagem não é JSON.
    async fn raw(&self, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let request = site_request("GET", uri, &self.f.site(), None);
        let response = self.f.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        (parts.status, parts.headers, bytes.to_vec())
    }

    async fn status(&self, uri: &str) -> StatusCode {
        site(&self.f, "GET", &format!("/api/v1{uri}"), None)
            .await
            .status
    }

    async fn google(&self, symbol: &str, headlines: Vec<Headline>) {
        self.db
            .store
            .save_news(symbol, &headlines, OffsetDateTime::now_utc())
            .await
            .unwrap();
    }

    async fn covers(&self) -> i64 {
        sqlx::query_scalar("select count(*) from news_covers")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn headline(id: &str, title: &str, outlet: &str, ago: i64) -> Headline {
    Headline {
        item_id: id.to_owned(),
        title: title.to_owned(),
        outlet: Some(outlet.to_owned()),
        published_at: hours_ago(ago),
        url: format!("https://agregador.example/{id}"),
    }
}

fn titles(body: &Value) -> Vec<&str> {
    let items = body["items"].as_array().unwrap();
    items.iter().map(|i| i["title"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn the_market_list_has_one_headline_per_story_and_only_market_subjects() {
    let w = World::open().await;
    w.web.feed(
        GAZETA_FEED,
        &[
            item(
                "https://gazeta.example/economia/juros",
                "Banco Central mantém juros e fala em inflação menor",
                5,
            ),
            item(
                "https://gazeta.example/politica/viagem",
                "Presidente viaja",
                1,
            ),
            item("https://gazeta.example/loteria/a", "Mega-Sena acumula", 1),
            item(
                "https://gazeta.example/noticias/papeis",
                "NOVA3 e INDX11 sobem; FORT3 cai",
                2,
            ),
        ],
    );
    w.web.feed(
        DIARIO_FEED,
        &[
            item(
                "https://diario.example/juros-hoje",
                "Banco Central mantém os juros e fala em inflação menor no ano",
                4,
            ),
            // A mesma frase dois dias antes é outra história.
            item(
                "https://diario.example/juros-antes",
                "Banco Central mantém os juros e fala em inflação menor",
                60,
            ),
        ],
    );
    let report = w.round().await;
    assert_eq!((report.feeds, report.failed, report.articles), (3, 0, 4));

    let market = w.news("/news?list=market").await;
    assert_eq!(
        titles(&market),
        [
            "NOVA3 e INDX11 sobem; FORT3 cai",
            "Banco Central mantém juros e fala em inflação menor",
            "Banco Central mantém os juros e fala em inflação menor",
        ]
    );
    let first = &market["items"][0];
    // Só quem tem página do ativo vira etiqueta: INDX11 não está no Rastreador.
    assert_eq!(first["symbols"], json!(["FORT3", "NOVA3"]));
    assert_eq!(first["outlet"], "Gazeta Fictícia");
    assert_eq!(first["url"], "https://gazeta.example/noticias/papeis");
    assert_eq!(first["cover"], Value::Null);
    assert_eq!(market["items"][1]["symbols"], json!([]));
    assert_eq!(market["total"], 3);
    assert_eq!(market["by_symbol"], json!([]));
    assert_eq!(market["uncovered"], json!([]));
    assert!(market["updated"].is_string());

    // O mercado é o mesmo em qualquer carteira, e a janela e o corte valem nele.
    assert_eq!(w.news("/portfolios/all/news?list=market").await, market);
    let day = w.news("/news?list=market&days=1&limit=1").await;
    assert_eq!((titles(&day).len(), &day["total"]), (1, &json!(2)));
    let sorted = w.news("/news?list=market&sort=title&direction=desc").await;
    assert_eq!(titles(&sorted)[0], "NOVA3 e INDX11 sobem; FORT3 cai");
    // A matéria do mercado que cita um papel da carteira também é dela.
    let mine = w.news("/news").await;
    assert_eq!(titles(&mine), ["NOVA3 e INDX11 sobem; FORT3 cai"]);
    assert_eq!(mine["items"][0]["symbols"], json!(["FORT3"]));
}

#[tokio::test]
async fn each_list_has_its_papers_and_says_which_ones_no_source_covers() {
    let w = World::open().await;
    for (symbol, title, ago) in [
        ("FORT3", "FORT3 abre fábrica", 1),
        ("BETA3", "BETA3 lança produto", 2),
        ("GAMA11", "GAMA11 compra galpão", 3),
    ] {
        let found = headline(symbol, title, "Veículo Fictício", ago);
        w.google(symbol, vec![found]).await;
    }
    let holdings = w.news("/news?list=holdings").await;
    assert_eq!(titles(&holdings), ["FORT3 abre fábrica"]);
    assert_eq!(holdings["uncovered"], json!(["ACME"]));
    assert_eq!(w.news("/news").await, holdings);
    let all = w.news("/portfolios/all/news").await;
    assert_eq!(titles(&all), ["FORT3 abre fábrica", "GAMA11 compra galpão"]);
    assert_eq!(all["uncovered"], json!(["ACME"]));

    // FORT3 e ACME são seguidos, mas a pessoa os tem.
    let follows = w.news("/news?list=follows").await;
    assert_eq!(titles(&follows), ["BETA3 lança produto"]);
    assert_eq!(follows["uncovered"], json!(["OTHR"]));
    assert_eq!(
        follows["by_symbol"],
        json!([{ "symbol": "BETA3", "count": 1 }])
    );
    assert_eq!(w.news("/portfolios/all/news?list=follows").await, follows);
    // Na outra carteira, os dois são seguidos e ela não os tem.
    let listed = w.news("/portfolios").await;
    let other = find(&listed["portfolios"], "name", "Outra")["id"].clone();
    let other = other.as_str().unwrap();
    let follows = w
        .news(&format!("/portfolios/{other}/news?list=follows"))
        .await;
    assert_eq!(
        titles(&follows),
        ["FORT3 abre fábrica", "BETA3 lança produto"]
    );
    assert_eq!(follows["uncovered"], json!(["ACME", "OTHR"]));

    let one = w.news("/news?symbol=beta3").await;
    assert_eq!(titles(&one), ["BETA3 lança produto"]);
    assert_eq!(one["uncovered"], json!([]));
    for bad in [
        "/news?list=market&symbol=FORT3",
        "/news?list=holdings&symbol=FORT3",
        "/news?list=tudo",
        "/news?per_symbol=0",
        "/news?per_symbol=11",
        "/news?per_symbol=x",
    ] {
        assert_eq!(
            w.status(bad).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn no_paper_takes_the_list_and_the_counts_stay_whole() {
    let w = World::open().await;
    let many = |symbol: &str, count: i64, first: i64| -> Vec<Headline> {
        let one = |n: i64| {
            let id = format!("{symbol}-{n}");
            headline(
                &id,
                &format!("{symbol} notícia {n}"),
                "Veículo Fictício",
                first + n,
            )
        };
        (0..count).map(one).collect()
    };
    w.google("FORT3", many("FORT3", 30, 0)).await;
    w.google("GAMA11", many("GAMA11", 3, 100)).await;
    let all = "/portfolios/all/news";
    let spread = w.news(&format!("{all}?per_symbol=2&limit=4")).await;
    // As de GAMA11 estão depois de trinta de FORT3: a leitura vai até elas.
    assert_eq!(
        titles(&spread),
        [
            "FORT3 notícia 0",
            "FORT3 notícia 1",
            "GAMA11 notícia 0",
            "GAMA11 notícia 1"
        ]
    );
    assert_eq!(spread["total"], 33);
    assert_eq!(
        spread["by_symbol"],
        json!([{ "symbol": "FORT3", "count": 30 }, { "symbol": "GAMA11", "count": 3 }])
    );
    let cut = w
        .news(&format!("{all}?per_symbol=2&limit=3&sort=published_at"))
        .await;
    assert_eq!(titles(&cut), titles(&spread)[..3]);
    let sorted = w
        .news(&format!("{all}?per_symbol=1&sort=title&direction=desc"))
        .await;
    assert_eq!(titles(&sorted), ["GAMA11 notícia 0", "FORT3 notícia 0"]);
}

struct Google(Vec<Headline>);

#[async_trait]
impl NewsFeed for Google {
    async fn headlines(&self, symbol: &str) -> Result<Vec<Headline>, FeedError> {
        let about = |h: &&Headline| h.title.contains(symbol);
        Ok(self.0.iter().filter(about).cloned().collect())
    }
}

#[tokio::test]
async fn a_story_from_both_sides_appears_once_with_the_direct_link() {
    let w = World::open().await;
    let direct = "https://diario.example/fabrica";
    let named = "https://gazeta.example/fabrica-forte";
    w.web.feed(
        DIARIO_FEED,
        &[item(direct, "Fábrica Forte (FORT3) paga dividendos", 3)],
    );
    // Cita quem a pessoa tem pelo nome, e não é do mercado.
    w.web.feed(
        GAZETA_FEED,
        &[item(named, "Fábrica Forte patrocina corrida de rua", 6)],
    );
    let title = "Fábrica Forte (FORT3) paga dividendos";
    let google = Arc::new(Google(vec![
        // O mesmo veículo pelo outro nome, e a pontuação diferente.
        headline(
            "a",
            "Fábrica Forte (FORT3): paga dividendos",
            "diario.com.br",
            4,
        ),
        headline("b", title, "Veículo Fictício", 5),
        headline("c", title, "Diário de Mentira", 24 * 6),
    ]));
    let service = NewsService::new(w.db.store.clone(), google as Arc<dyn NewsFeed>)
        .with_pause(StdDuration::ZERO)
        .with_portals(&PORTALS);
    let expected = |body: &Value| {
        let urls: Vec<&str> = body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["url"].as_str().unwrap())
            .collect();
        // Outro veículo e outra semana não são a mesma matéria.
        let others = ["https://agregador.example/b", "https://agregador.example/c"];
        assert_eq!(urls, [direct, others[0], named, others[1]], "{body}");
        assert_eq!(body["total"], 4);
        assert_eq!(
            body["by_symbol"],
            json!([{ "symbol": "FORT3", "count": 4 }])
        );
    };
    // O portal primeiro, o agregador depois.
    w.round().await;
    service.round(OffsetDateTime::now_utc()).await;
    expected(&w.news("/news").await);
    expected(&w.news("/news?sort=published_at").await);
    // Gravar de novo a manchete não a traz de volta.
    service
        .round(OffsetDateTime::now_utc() + Duration::hours(7))
        .await;
    expected(&w.news("/news").await);

    // O agregador primeiro, o portal depois.
    let w = World::open().await;
    w.google("FORT3", vec![headline("a", title, "diário", 4)])
        .await;
    assert_eq!(
        w.news("/news").await["items"][0]["url"],
        "https://agregador.example/a"
    );
    w.web.feed(DIARIO_FEED, &[item(direct, title, 3)]);
    w.round().await;
    let after = w.news("/news").await;
    assert_eq!(
        (after["items"][0]["url"].as_str(), &after["total"]),
        (Some(direct), &json!(1))
    );
}

#[tokio::test]
async fn a_feed_waits_its_turn_and_a_failure_keeps_what_is_saved() {
    let w = World::open().await;
    let url = "https://gazeta.example/a";
    w.web
        .feed(GAZETA_FEED, &[item(url, "Dólar sobe com juros", 1)]);
    let down = Err(WebError::Failed("status 500".to_owned()));
    w.web
        .feeds
        .lock()
        .unwrap()
        .insert(DIARIO_FEED.to_owned(), down);
    let report = w.round().await;
    assert_eq!((report.feeds, report.failed), (2, 1));
    w.web.asked();
    // Dez minutos depois ninguém é pedido de novo; meia hora depois, todos.
    let service = portals(&w.db, &w.web);
    let now = OffsetDateTime::now_utc();
    service.round(now + Duration::minutes(10)).await;
    let asked = w.web.asked();
    assert!(asked.iter().all(|url| !url.ends_with(".xml")), "{asked:?}");
    let same = Ok(FeedAnswer::NotModified);
    w.web
        .feeds
        .lock()
        .unwrap()
        .insert(GAZETA_FEED.to_owned(), same);
    let report = service.round(now + Duration::minutes(31)).await;
    assert_eq!((report.feeds, report.failed, report.articles), (2, 1, 0));
    assert_eq!(
        titles(&w.news("/news?list=market").await),
        ["Dólar sobe com juros"]
    );
    // O título corrigido pelo portal chega à lista, na mesma matéria.
    w.web
        .feed(GAZETA_FEED, &[item(url, "Dólar cai com juros", 1)]);
    let report = service.round(now + Duration::minutes(62)).await;
    assert_eq!(report.articles, 0);
    assert_eq!(
        titles(&w.news("/news?list=market").await),
        ["Dólar cai com juros"]
    );
    // Depois de 45 dias a matéria sai.
    w.web.feed(GAZETA_FEED, &[]);
    service.round(now + Duration::days(46)).await;
    let kept: i64 = sqlx::query_scalar("select count(*) from news_articles")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(kept, 0);
}

#[tokio::test]
async fn the_cover_is_rewritten_and_served_in_two_sizes() {
    let w = World::open().await;
    let photo = "https://fotos.example/a.jpg";
    let mut items = vec![item("https://gazeta.example/a", "Dólar sobe com juros", 1)];
    items[0].image = Some(photo);
    w.web.feed(GAZETA_FEED, &items);
    let original = picture(1600, 900);
    w.web.image(photo, Ok(original.clone()));
    // A mesma foto na página de outro portal não é buscada de novo.
    let page = "https://diario.example/b";
    w.web
        .feed(DIARIO_FEED, &[item(page, "Bolsa fecha o ano em alta", 2)]);
    w.web.page(page, Ok(Some(photo)));
    let report = w.round().await;
    assert_eq!((report.covers, report.uncovered), (2, 0));
    let asked = w.web.asked();
    assert_eq!(asked.iter().filter(|url| *url == photo).count(), 1);
    assert_eq!(w.covers().await, 1);

    let market = w.news("/news?list=market").await;
    let cover = &market["items"][0]["cover"];
    assert_eq!(market["items"][1]["cover"], *cover);
    assert_eq!(
        (&cover["width"], &cover["height"]),
        (&json!(640), &json!(360))
    );
    let url = cover["url"].as_str().unwrap();
    assert_eq!(cover["thumb_url"], format!("{url}?size=thumb"));
    for (uri, width, height) in [
        (url, 640, 360),
        (cover["thumb_url"].as_str().unwrap(), 240, 135),
    ] {
        let reply = w.raw(uri).await;
        assert_eq!(reply.0, StatusCode::OK, "{uri}");
        let headers = &reply.1;
        assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
        let cache = headers[header::CACHE_CONTROL].to_str().unwrap();
        assert!(cache.starts_with("private, max-age=") && cache.ends_with("immutable"));
        assert!(headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("sandbox"));
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(headers["cross-origin-resource-policy"], "same-origin");
        let read = image::load_from_memory(&reply.2).unwrap();
        assert_eq!((read.width(), read.height()), (width, height));
        assert!(reply.2 != original);
    }
    let unknown = "/news/covers/00000000-0000-4000-8000-000000000000";
    for (uri, status) in [
        (unknown.to_owned(), StatusCode::NOT_FOUND),
        ("/news/covers/a.jpg".to_owned(), StatusCode::NOT_FOUND),
        (
            format!("{unknown}?size=full"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            format!("{unknown}?width=10"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        assert_eq!(w.status(&uri).await, status, "{uri}");
    }
    let missing = w.raw(&format!("/api/v1{unknown}")).await;
    assert_eq!(missing.1[header::CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn the_cover_leaves_before_the_story_and_the_one_of_a_paper_stays_longer() {
    let w = World::open().await;
    let of_market = "https://fotos.example/mercado.jpg";
    let of_paper = "https://fotos.example/fabrica.jpg";
    let of_other = "https://fotos.example/energia.jpg";
    let with = |url, title, image| Item {
        image: Some(image),
        ..item(url, title, 1)
    };
    w.web.feed(
        GAZETA_FEED,
        &[
            with(
                "https://gazeta.example/a",
                "Dólar sobe com juros",
                of_market,
            ),
            with(
                "https://gazeta.example/b",
                "FORT3 anuncia fábrica",
                of_paper,
            ),
            // Tem página, mas ninguém tem nem segue: é do mercado em geral.
            with(
                "https://gazeta.example/c",
                "NOVA3 vende usina antiga",
                of_other,
            ),
        ],
    );
    for photo in [of_market, of_paper, of_other] {
        w.web.image(photo, Ok(picture(800, 450)));
    }
    let service = portals(&w.db, &w.web);
    assert_eq!(service.round(OffsetDateTime::now_utc()).await.covers, 3);
    let after = |days| OffsetDateTime::now_utc() + Duration::days(days);

    service.round(after(MARKET_COVER_KEEP_DAYS + 1)).await;
    let market = w.news("/news?list=market&days=90").await;
    let covered = |body: &Value| -> Vec<(String, bool)> {
        let items = body["items"].as_array().unwrap();
        let mut seen: Vec<(String, bool)> = items
            .iter()
            .map(|item| {
                let title = item["title"].as_str().unwrap().to_owned();
                (title, item["cover"] != Value::Null)
            })
            .collect();
        seen.sort();
        seen
    };
    assert_eq!(
        covered(&market),
        [
            ("Dólar sobe com juros".to_owned(), false),
            ("FORT3 anuncia fábrica".to_owned(), true),
            ("NOVA3 vende usina antiga".to_owned(), false)
        ]
    );
    assert_eq!(covered(&w.news("/news").await).len(), 1);

    service.round(after(PAPER_COVER_KEEP_DAYS + 1)).await;
    assert_eq!(w.covers().await, 0);
    let paper = covered(&w.news("/news").await);
    assert_eq!(paper, [("FORT3 anuncia fábrica".to_owned(), false)]);
}

#[tokio::test]
async fn only_what_a_list_shows_gets_a_cover_and_a_miss_does_not_repeat_forever() {
    let w = World::open().await;
    let with = |url, title, ago, image| Item {
        image: Some(image),
        ..item(url, title, ago)
    };
    let story = "Banco Central mantém juros e fala em inflação menor";
    w.web.feed(
        RADAR_FEED,
        &[
            with(
                "https://radar.example/a",
                story,
                6,
                "https://fotos.example/logotipo.png",
            ),
            with(
                "https://radar.example/b",
                "Bolsa sobe hoje",
                1,
                "https://fotos.example/b.jpg",
            ),
            // Velha demais para ganhar capa.
            with(
                "https://radar.example/c",
                "Bolsa caiu",
                80,
                "https://fotos.example/c.jpg",
            ),
        ],
    );
    let page = "https://diario.example/juros";
    w.web.feed(DIARIO_FEED, &[item(page, story, 5)]);
    let waiting = Err(WebError::Limited("status 429".to_owned()));
    w.web.page(page, waiting);
    w.web
        .image("https://fotos.example/b.jpg?w=640", Ok(b"nada".to_vec()));
    let now = OffsetDateTime::now_utc();
    let service = portals(&w.db, &w.web);
    let report = service.round(now).await;
    // Da história em dois portais, só a primeira que se leu é tentada.
    assert_eq!((report.covers, report.uncovered), (0, 2));
    let asked = w.web.asked();
    let of_covers = |asked: &[String]| -> Vec<String> {
        let mut urls: Vec<String> = asked
            .iter()
            .filter(|url| !url.ends_with(".xml"))
            .cloned()
            .collect();
        urls.sort();
        urls
    };
    assert_eq!(
        of_covers(&asked),
        [page, "https://fotos.example/b.jpg?w=640"]
    );
    // Enquanto ela espera, é a vez da outra, que só tem o logotipo do portal; a
    // página do portal que recusa robô não é pedida. A que ainda pode dar certo é
    // tentada três vezes ao todo.
    for (minutes, expected) in [(10, 0), (20, 0), (131, 1), (252, 1), (373, 0)] {
        service.round(now + Duration::minutes(minutes)).await;
        let pages = of_covers(&w.web.asked());
        assert_eq!(pages.len(), expected, "{minutes}: {pages:?}");
    }
    let states: Vec<(String, String)> =
        sqlx::query_as("select url, cover_state from news_articles order by url")
            .fetch_all(&w.pool)
            .await
            .unwrap();
    let none = |url: &str| (url.to_owned(), "none".to_owned());
    assert_eq!(
        states[..3],
        [
            none(page),
            none("https://radar.example/a"),
            none("https://radar.example/b")
        ]
    );
    assert_eq!(states[3].1, "pending");
}

#[tokio::test]
async fn the_assistant_reads_the_same_lists_without_the_pictures() {
    let w = World::open().await;
    let photo = "https://fotos.example/a.jpg";
    let story = Item {
        image: Some(photo),
        ..item("https://gazeta.example/a", "NOVA3 e BETA3 sobem", 1)
    };
    w.web.feed(GAZETA_FEED, &[story]);
    w.web.image(photo, Ok(picture(640, 360)));
    assert_eq!(w.round().await.covers, 1);
    let market = ok(&w.f, "get_news", json!({ "list": "market" })).await;
    let item = market["items"][0].as_object().unwrap();
    assert_eq!(item["symbols"], json!(["BETA3", "NOVA3"]));
    assert!(!item.contains_key("cover"));
    let follows = ok(
        &w.f,
        "get_news",
        json!({ "list": "follows", "per_symbol": 1 }),
    )
    .await;
    assert_eq!(follows["items"][0]["symbols"], json!(["BETA3"]));
    assert_eq!(follows["uncovered"], json!(["OTHR"]));
    let holdings = ok(&w.f, "get_news", json!({})).await;
    assert_eq!(holdings["items"], json!([]));
    assert_eq!(holdings["uncovered"], json!(["ACME"]));
    for (arguments, expected) in [
        (
            json!({ "list": "market", "symbol": "FORT3" }),
            "um dos dois",
        ),
        (json!({ "list": "outra" }), "inválidos"),
        (json!({ "per_symbol": 11 }), "per_symbol"),
    ] {
        let text = refused(&w.f, "get_news", arguments.clone()).await;
        assert!(text.contains(expected), "{arguments}: {text}");
    }
}

/// O papel parado mostra matéria antiga, e a fila dele não segura a do mercado.
#[tokio::test]
async fn the_covers_alternate_between_the_papers_and_the_market() {
    let w = World::open().await;
    let photo = |name: &str| format!("https://fotos.example/{name}.jpg");
    let stories = [
        ("mercado", "Bolsa sobe hoje", 1),
        ("ontem", "Dólar cai ontem", 20),
        ("recente", "FORT3 anuncia fábrica", 30),
        ("antiga", "BETA3 paga dividendos", 20 * 24),
        ("vencida", "GAMA11 vende um galpão", 31 * 24),
    ];
    let urls: Vec<(String, String)> = stories
        .iter()
        .map(|(name, _, _)| (format!("https://gazeta.example/{name}"), photo(name)))
        .collect();
    let items: Vec<Item<'_>> = stories
        .iter()
        .zip(&urls)
        .map(|((_, title, ago), (url, image))| Item {
            image: Some(image),
            ..item(url, title, *ago)
        })
        .collect();
    w.web.feed(GAZETA_FEED, &items);
    for (_, image) in &urls {
        w.web.image(image, Ok(picture(640, 360)));
    }
    assert_eq!(w.round().await.covers, 4);
    let asked: Vec<String> = w
        .web
        .asked()
        .into_iter()
        .filter(|url| url.ends_with(".jpg"))
        .collect();
    let expected = ["recente", "mercado", "antiga", "ontem"].map(photo);
    assert_eq!(asked, expected);
}
