//! A prova dos portais de verdade (docs/agenda.md, "Portais"): roda a tarefa inteira
//! contra a internet e um Postgres vazio, e conta matérias, capas e bytes por portal.
//! Não roda na esteira, porque depende da rede:
//!
//! ```text
//! PORTAIS_PROVA=<pasta nova> PORTAIS_PAPEIS=PETR4,VALE3 cargo test --release \
//!     --test news_portals_measure -- --ignored --nocapture
//! ```
//!
//! Na pasta ficam as miniaturas (para olhar), a decisão da regra do mercado sobre cada
//! matéria lida e as histórias que juntaram mais de uma. Nada disso entra no
//! repositório.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use common::memory::{mib, peak_resident};
use common::*;
use prumo::domain::news_market::{is_market, Story};
use prumo::domain::news_portals::{Portal, PORTALS};
use prumo::fundamentals::download::Validators;
use prumo::news::portals::feed::parse_items;
use prumo::news::portals::web::{FeedAnswer, HttpWeb, PortalWeb, WebError};
use prumo::news::portals::PortalsService;
use sqlx::PgPool;
use time::OffsetDateTime;

/// A rede de verdade, que anota os feeds lidos e as recusas.
struct Recorder {
    web: HttpWeb,
    feeds: Mutex<Vec<(String, String)>>,
    misses: Mutex<Vec<String>>,
}

impl Recorder {
    fn note<T>(&self, url: &str, answer: Result<T, WebError>) -> Result<T, WebError> {
        if let Err(error) = &answer {
            let line = format!("{error} | {url}");
            self.misses.lock().unwrap().push(line);
        }
        answer
    }
}

#[async_trait]
impl PortalWeb for Recorder {
    async fn feed(&self, url: &str, known: &Validators) -> Result<FeedAnswer, WebError> {
        let answer = self.note(url, self.web.feed(url, known).await)?;
        if let FeedAnswer::Body(text, _) = &answer {
            let read = (url.to_owned(), text.clone());
            self.feeds.lock().unwrap().push(read);
        }
        Ok(answer)
    }
    async fn page_image(&self, url: &str, domain: &str) -> Result<Option<String>, WebError> {
        let answer = self.note(url, self.web.page_image(url, domain).await)?;
        if answer.is_none() {
            let line = format!("pagina sem imagem | {url}");
            self.misses.lock().unwrap().push(line);
        }
        Ok(answer)
    }
    async fn image(&self, url: &str) -> Result<Vec<u8>, WebError> {
        self.note(url, self.web.image(url).await)
    }
}

/// O que a regra do mercado decidiu sobre cada matéria dos feeds lidos.
fn decisions(feeds: &[(String, String)]) -> String {
    let mut out = String::new();
    for (feed, text) in feeds {
        let portal = PORTALS.iter().find(|p| p.feeds.contains(&feed.as_str()));
        let portal = portal.unwrap();
        for item in parse_items(text, Portal::ZONE).unwrap() {
            let market = is_market(&Story {
                url: &item.url,
                title: &item.title,
                categories: &item.categories,
                beat: portal.beat,
            });
            let mark = if market { '+' } else { '-' };
            let tags = item.categories.join(",");
            let _ = writeln!(
                out,
                "{mark}|{}|{}|{tags}|{}",
                portal.id, item.title, item.url
            );
        }
    }
    out
}

async fn report(pool: &PgPool, title: &str, sql: &'static str) {
    let rows: Vec<String> = sqlx::query_scalar(sql).fetch_all(pool).await.unwrap();
    println!("== {title}");
    for row in rows {
        println!("{row}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "rede: os portais de verdade"]
async fn the_real_portals() {
    let out = PathBuf::from(std::env::var("PORTAIS_PROVA").expect("PORTAIS_PROVA"));
    std::fs::create_dir_all(&out).unwrap();
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let user = db.store.ensure_user("prova@prumo.test").await.unwrap();
    let papers = std::env::var("PORTAIS_PAPEIS").unwrap_or_default();
    let now = OffsetDateTime::now_utc();
    for symbol in papers.split(',').filter(|symbol| !symbol.is_empty()) {
        let followed = db.store.follow_symbol(user, symbol, now, 200, None).await;
        followed.unwrap();
    }

    let recorder = Arc::new(Recorder {
        web: HttpWeb::new(prumo::client_builder()).unwrap(),
        feeds: Mutex::default(),
        misses: Mutex::default(),
    });
    let web = Arc::clone(&recorder) as Arc<dyn PortalWeb>;
    let service = PortalsService::new(db.store.clone(), web, &PORTALS);
    let before = peak_resident().unwrap_or_default();
    loop {
        let started = Instant::now();
        let round = service.round(now).await;
        println!("{round:?} em {:.0?}", started.elapsed());
        if round.covers + round.uncovered == 0 {
            break;
        }
    }
    let peak = peak_resident().unwrap_or_default();
    println!(
        "pico de memoria: {:.1} MiB (antes, {:.1})",
        mib(peak),
        mib(before)
    );

    std::fs::write(
        out.join("regra.txt"),
        decisions(&recorder.feeds.lock().unwrap()),
    )
    .unwrap();
    let misses = recorder.misses.lock().unwrap().join("\n");
    std::fs::write(out.join("recusas.txt"), misses).unwrap();
    let stories: Vec<String> = sqlx::query_scalar(
        "select string_agg(portal || '|' || title, e'\n' order by published_at) || e'\n'
           from news_articles where market group by story_id having count(*) > 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    std::fs::write(out.join("historias.txt"), stories.join("\n")).unwrap();
    let thumbs: Vec<(String, Vec<u8>, Vec<u8>)> = sqlx::query_as(
        "select distinct on (a.portal, c.id) a.portal || '-' || left(c.id::text, 8), c.image, c.thumb
           from news_covers c join news_articles a on a.cover_id = c.id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for (name, image, thumb) in thumbs {
        std::fs::write(out.join(format!("{name}-640.jpg")), image).unwrap();
        std::fs::write(out.join(format!("{name}-240.jpg")), thumb).unwrap();
    }

    report(
        &pool,
        "por portal: materias | do mercado | historias | tentadas | com capa | KB por capa",
        "select format('%-17s %4s %4s %4s %4s %4s  %s', a.portal, count(*),
                       count(*) filter (where a.market), count(distinct a.story_id)
                           filter (where a.market),
                       count(*) filter (where a.cover_tried_at is not null),
                       count(a.cover_id),
                       round(avg(octet_length(c.image) + octet_length(c.thumb)) / 1024.0, 1))
           from news_articles a left join news_covers c on c.id = a.cover_id
          group by a.portal order by a.portal",
    )
    .await;
    report(
        &pool,
        "capa por lista nos dois dias dos feeds",
        "select format('mercado %s de %s', count(*) filter (where covered), count(*))
           from (select bool_or(cover_id is not null) as covered from news_articles
                  where market and published_at > now() - interval '3 days'
                  group by story_id) s
         union all
         select format('papeis seguidos %s de %s', count(distinct a.id)
                           filter (where a.cover_id is not null), count(distinct a.id))
           from news_articles a join news_article_symbols s on s.article_id = a.id
           join market_follows f on f.symbol = s.symbol
          where a.published_at > now() - interval '3 days'",
    )
    .await;
    report(
        &pool,
        "tamanho",
        "select format('%s capas; media 640 px %s KB, 240 px %s KB; maior %s KB; tabela %s',
                       count(*), round(avg(octet_length(image)) / 1024.0, 1),
                       round(avg(octet_length(thumb)) / 1024.0, 1),
                       round(max(octet_length(image) + octet_length(thumb)) / 1024.0, 1),
                       pg_size_pretty(pg_total_relation_size('news_covers')))
           from news_covers",
    )
    .await;
    report(
        &pool,
        "servidor das fotos: capas",
        "select format('%-34s %s', split_part(source_url, '/', 3), count(*))
           from news_covers group by split_part(source_url, '/', 3) order by 1",
    )
    .await;
    report(
        &pool,
        "por dia de publicacao: historias do mercado | capas (fotos diferentes) | MB",
        "select format('%s %s %s %s', published_at::date,
                       count(distinct story_id) filter (where market), count(distinct c.id),
                       round(coalesce(sum(distinct octet_length(c.image)
                                              + octet_length(c.thumb)), 0) / 1048576.0, 1))
           from news_articles a left join news_covers c on c.id = a.cover_id
          group by published_at::date order by published_at::date",
    )
    .await;
}
