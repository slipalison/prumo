//! As matérias dos portais e as capas no Postgres (migração 0095): a vez de cada
//! feed, a matéria e os papéis que ela cita, a mesma história em vários portais, a
//! ligação com a manchete do agregador e a imagem reduzida.
//!
//! Tudo é dado de mercado, igual para todas as carteiras. Nenhuma conexão fica
//! presa durante a rede nem durante a redução de uma imagem.

use std::collections::{BTreeSet, HashSet};

use sqlx::{FromRow, PgConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::news::pg_interval;
use super::{Store, StoreError};
use crate::domain::news_cover::Cover;
use crate::domain::news_market::{Gist, STORY_SPAN};
use crate::domain::news_portals::{compact, Portal};
use crate::fundamentals::download::Validators;

/// Uma matéria de portal pronta para gravar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewArticle {
    pub url: String,
    pub title: String,
    /// O título como `domain::news::fold` o deixa.
    pub title_key: String,
    pub published_at: OffsetDateTime,
    /// É do mercado em geral.
    pub market: bool,
    pub image_url: Option<String>,
    /// Os papéis que o título cita.
    pub symbols: Vec<String>,
}

/// Uma matéria à espera da capa.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct WaitingCover {
    pub id: Uuid,
    pub portal: String,
    pub url: String,
    pub image_url: Option<String>,
}

/// Qual das duas medidas da capa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverSize {
    Full,
    Thumb,
}

/// A primeira matéria de uma história: as outras se comparam com ela.
#[derive(FromRow)]
struct Lead {
    id: Uuid,
    title: String,
    published_at: OffsetDateTime,
}

struct Story {
    id: Uuid,
    gist: Gist,
    published_at: OffsetDateTime,
}

impl From<Lead> for Story {
    fn from(lead: Lead) -> Self {
        Self {
            id: lead.id,
            gist: Gist::of(&lead.title),
            published_at: lead.published_at,
        }
    }
}

/// As histórias do mercado perto das matérias novas.
async fn stories_near(
    conn: &mut PgConnection,
    articles: &[&NewArticle],
) -> Result<Vec<Story>, StoreError> {
    let days = articles.iter().map(|article| article.published_at);
    let (Some(first), Some(last)) = (days.clone().min(), days.max()) else {
        return Ok(Vec::new());
    };
    let leads: Vec<Lead> = sqlx::query_as(
        "select id, title, published_at from news_articles
          where market and id = story_id and published_at between $1 and $2
          order by published_at, id",
    )
    .bind(first - STORY_SPAN)
    .bind(last + STORY_SPAN)
    .fetch_all(conn)
    .await?;
    Ok(leads.into_iter().map(Story::from).collect())
}

/// A história que a matéria conta: uma das conhecidas, ou ela mesma.
fn story_of(id: Uuid, article: &NewArticle, stories: &mut Vec<Story>) -> Uuid {
    if !article.market {
        return id;
    }
    let gist = Gist::of(&article.title);
    let known = stories.iter().find(|story| {
        (article.published_at - story.published_at).abs() <= STORY_SPAN
            && story.gist.same_story(&gist)
    });
    if let Some(story) = known {
        return story.id;
    }
    stories.push(Story {
        id,
        gist,
        published_at: article.published_at,
    });
    id
}

async fn insert_article(
    conn: &mut PgConnection,
    portal: &Portal,
    article: &NewArticle,
    ids: (Uuid, Uuid),
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    let (id, story) = ids;
    sqlx::query(
        "insert into news_articles
                (id, portal, outlet, url, title, title_key, published_at, market, story_id,
                 image_url, cover_state, fetched_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'pending', $11)
         on conflict (url) do nothing",
    )
    .bind(id)
    .bind(portal.id)
    .bind(portal.outlet)
    .bind(&article.url)
    .bind(&article.title)
    .bind(&article.title_key)
    .bind(article.published_at)
    .bind(article.market)
    .bind(story)
    .bind(&article.image_url)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Regrava o que o portal mudou numa matéria já guardada (o título, quase sempre).
async fn refresh_articles(
    conn: &mut PgConnection,
    articles: &[NewArticle],
) -> Result<(), StoreError> {
    let urls: Vec<&str> = articles.iter().map(|a| a.url.as_str()).collect();
    let titles: Vec<&str> = articles.iter().map(|a| a.title.as_str()).collect();
    let keys: Vec<&str> = articles.iter().map(|a| a.title_key.as_str()).collect();
    let market: Vec<bool> = articles.iter().map(|a| a.market).collect();
    sqlx::query(
        "update news_articles a
            set title = d.title, title_key = d.title_key, market = d.market
           from unnest($1::text[], $2::text[], $3::text[], $4::boolean[])
                as d (url, title, title_key, market)
          where a.url = d.url
            and (a.title, a.market) is distinct from (d.title, d.market)",
    )
    .bind(&urls)
    .bind(&titles)
    .bind(&keys)
    .bind(&market)
    .execute(&mut *conn)
    .await?;
    let cited: Vec<(&str, &str)> = articles
        .iter()
        .flat_map(|a| a.symbols.iter().map(|s| (a.url.as_str(), s.as_str())))
        .collect();
    let (cited_urls, symbols): (Vec<&str>, Vec<&str>) = cited.into_iter().unzip();
    sqlx::query(
        "insert into news_article_symbols (article_id, symbol)
         select a.id, d.symbol
           from unnest($1::text[], $2::text[]) as d (url, symbol)
           join news_articles a on a.url = d.url
         on conflict do nothing",
    )
    .bind(&cited_urls)
    .bind(&symbols)
    .execute(conn)
    .await?;
    Ok(())
}

impl Store {
    /// A vez de ler `source`: quem marca primeiro leva, com a versão que já se tem,
    /// e só se a última tentativa foi há mais de `every` e ninguém está lendo.
    pub async fn claim_news_source(
        &self,
        source: &str,
        now: OffsetDateTime,
        every: time::Duration,
        lease: time::Duration,
    ) -> Result<Option<Validators>, StoreError> {
        let known: Option<(Option<String>, Option<String>)> = sqlx::query_as(
            "insert into news_sources as s (source, claimed_until)
             values ($1, $2::timestamptz + $4::interval)
             on conflict (source) do update set claimed_until = excluded.claimed_until
              where (s.attempted_at is null
                     or s.attempted_at <= $2::timestamptz - $3::interval)
                and (s.claimed_until is null or s.claimed_until <= $2::timestamptz)
             returning etag, last_modified",
        )
        .bind(source)
        .bind(now)
        .bind(pg_interval(every))
        .bind(pg_interval(lease))
        .fetch_optional(&self.pool)
        .await?;
        Ok(known.map(|(etag, last_modified)| Validators {
            etag,
            last_modified,
        }))
    }

    /// `source` foi lido. `version`: a que veio agora; `None`, a mesma de antes.
    pub async fn news_source_read(
        &self,
        source: &str,
        now: OffsetDateTime,
        version: Option<&Validators>,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update news_sources
                set fetched_at = $2, attempted_at = $2, last_error = null, claimed_until = null,
                    etag = case when $3 then $4 else etag end,
                    last_modified = case when $3 then $5 else last_modified end
              where source = $1",
        )
        .bind(source)
        .bind(now)
        .bind(version.is_some())
        .bind(version.and_then(|v| v.etag.as_deref()))
        .bind(version.and_then(|v| v.last_modified.as_deref()))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// `source` não pôde ser lido: o gravado fica, e a próxima vez espera o
    /// intervalo.
    pub async fn news_source_failed(
        &self,
        source: &str,
        now: OffsetDateTime,
        error: &str,
    ) -> Result<(), StoreError> {
        let error: String = error.chars().take(300).collect();
        sqlx::query(
            "update news_sources set attempted_at = $2, last_error = $3, claimed_until = null
              where source = $1",
        )
        .bind(source)
        .bind(now)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Devolve a vez de `source`: a próxima rodada pode começar na hora.
    pub async fn news_source_released(&self, source: &str) -> Result<(), StoreError> {
        sqlx::query("update news_sources set claimed_until = null where source = $1")
            .bind(source)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Quando algum portal foi lido pela última vez: o "conferido em" do mercado.
    pub async fn portals_freshness(&self) -> Result<Option<OffsetDateTime>, StoreError> {
        Ok(
            sqlx::query_scalar("select max(fetched_at) from news_sources")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Dos tickers dados, os que têm página do ativo: os do Rastreador.
    pub async fn screened_symbols(
        &self,
        symbols: &[String],
    ) -> Result<HashSet<String>, StoreError> {
        let rows: Vec<String> =
            sqlx::query_scalar("select symbol from market_screen where symbol = any($1)")
                .bind(symbols)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().collect())
    }

    /// Grava as matérias de um portal e devolve quantas são novas. A que conta a
    /// mesma coisa que outra do mercado entra na história dela
    /// (`domain::news_market::Gist`). A trava é uma só para todos os portais: dois
    /// que gravassem ao mesmo tempo não veriam a história um do outro.
    pub async fn save_articles(
        &self,
        portal: &Portal,
        articles: &[NewArticle],
        now: OffsetDateTime,
    ) -> Result<usize, StoreError> {
        let urls: Vec<&str> = articles.iter().map(|a| a.url.as_str()).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended('news:articles', 0))")
            .execute(&mut *tx)
            .await?;
        let known: Vec<String> =
            sqlx::query_scalar("select url from news_articles where url = any($1)")
                .bind(&urls)
                .fetch_all(&mut *tx)
                .await?;
        let mut seen: BTreeSet<&str> = known.iter().map(String::as_str).collect();
        // Da mais velha à mais nova: a primeira que contou dá nome à história.
        let mut fresh: Vec<&NewArticle> = articles
            .iter()
            .filter(|article| seen.insert(&article.url))
            .collect();
        fresh.sort_by_key(|article| article.published_at);
        let mut stories = stories_near(&mut tx, &fresh).await?;
        for article in &fresh {
            let id = Uuid::new_v4();
            let story = story_of(id, article, &mut stories);
            insert_article(&mut tx, portal, article, (id, story), now).await?;
        }
        refresh_articles(&mut tx, articles).await?;
        tx.commit().await?;
        Ok(fresh.len())
    }

    /// Liga cada manchete do agregador à matéria do portal: o mesmo veículo, o mesmo
    /// título e no máximo três dias entre as duas datas. O papel da manchete passa a
    /// ser da matéria, e a manchete sai das listas (`news_lines`). `symbol`: só as
    /// manchetes de um papel.
    pub async fn link_news(
        &self,
        portals: &[Portal],
        symbol: Option<&str>,
    ) -> Result<u64, StoreError> {
        let (names, ids): (Vec<String>, Vec<&str>) = portals
            .iter()
            .flat_map(|portal| {
                let aliases = portal.aliases.iter().map(|alias| (*alias).to_owned());
                std::iter::once(compact(portal.outlet))
                    .chain(aliases)
                    .map(|name| (name, portal.id))
            })
            .unzip();
        let done = sqlx::query(
            "with pairs as (
                 select distinct on (i.symbol, i.item_id) i.symbol, i.item_id, a.id as article_id
                   from news_items i
                   join unnest($1::text[], $2::text[]) as o (name, portal)
                     on o.name = i.outlet_key
                   join news_articles a on a.title_key = i.title_key and a.portal = o.portal
                    and a.published_at between i.published_at - interval '3 days'
                                           and i.published_at + interval '3 days'
                  where i.article_id is null and ($3::text is null or i.symbol = $3)
                  order by i.symbol, i.item_id, a.published_at desc, a.id
             ), linked as (
                 update news_items i set article_id = p.article_id
                   from pairs p where i.symbol = p.symbol and i.item_id = p.item_id
                 returning i.article_id, i.symbol
             )
             insert into news_article_symbols (article_id, symbol)
             select distinct article_id, symbol from linked
             on conflict do nothing",
        )
        .bind(&names)
        .bind(&ids)
        .bind(symbol)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }

    // ------------------------------------------------------------- capas --

    /// As matérias à espera da capa que alguma lista mostra: as que citam um papel de
    /// `wanted` e as do mercado, uma por história, enquanto nenhuma da história tem
    /// capa. As duas filas se alternam, cada uma da mais nova à mais velha: a da
    /// primeira leitura é longa, e nenhuma lista espera a outra acabar. `since`: desde
    /// quando vale a dos papéis e desde quando vale a do mercado. A que falhou espera
    /// `retry`.
    pub async fn waiting_covers(
        &self,
        wanted: &[String],
        (paper_since, market_since): (OffsetDateTime, OffsetDateTime),
        now: OffsetDateTime,
        retry: time::Duration,
        limit: i64,
    ) -> Result<Vec<WaitingCover>, StoreError> {
        Ok(sqlx::query_as(
            "with waiting as (
                 select id, portal, url, image_url, published_at, story_id, market,
                        exists (select 1 from news_article_symbols s
                                 where s.article_id = a.id and s.symbol = any($1)) as cited
                   from news_articles a
                  where cover_state = 'pending' and published_at >= least($2, $6)
                    and (cover_tried_at is null
                         or cover_tried_at <= $3::timestamptz - $4::interval)
             ), stories as (
                 select distinct on (story_id) id
                   from waiting w
                  where market and published_at >= $2 and not exists (select 1 from news_articles o
                                                where o.story_id = w.story_id
                                                  and o.cover_state = 'ready')
                  order by story_id, (id <> story_id), published_at, id
             ), shown as (
                 select id, portal, url, image_url, published_at,
                        cited and published_at >= $6 as of_paper
                   from waiting
                  where (cited and published_at >= $6) or id in (select id from stories)
             )
             select id, portal, url, image_url from shown
              order by row_number() over (partition by of_paper order by published_at desc, id),
                       of_paper desc
              limit $5",
        )
        .bind(wanted)
        .bind(market_since)
        .bind(now)
        .bind(pg_interval(retry))
        .bind(limit)
        .bind(paper_since)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Usa numa matéria a foto que já se tem de outra; `false`: não se tem.
    pub async fn reuse_cover(
        &self,
        article: Uuid,
        source_url: &str,
        now: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        let done = sqlx::query(
            "update news_articles a
                set cover_id = c.id, cover_state = 'ready', cover_tried_at = $3
               from news_covers c where a.id = $1 and c.source_url = $2",
        )
        .bind(article)
        .bind(source_url)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() > 0)
    }

    /// Grava a capa e a liga à matéria.
    pub async fn save_cover(
        &self,
        article: Uuid,
        source_url: &str,
        cover: &Cover,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "with saved as (
                 insert into news_covers
                        (id, source_url, width, height, image, thumb, created_at)
                 values ($2, $3, $4, $5, $6, $7, $8)
                 on conflict (source_url) do update set source_url = excluded.source_url
                 returning id
             )
             update news_articles a
                set cover_id = saved.id, cover_state = 'ready', cover_tried_at = $8
               from saved where a.id = $1",
        )
        .bind(article)
        .bind(Uuid::new_v4())
        .bind(source_url)
        .bind(i32::try_from(cover.width).unwrap_or(i32::MAX))
        .bind(i32::try_from(cover.height).unwrap_or(i32::MAX))
        .bind(&cover.jpeg)
        .bind(&cover.thumb)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A capa não veio. `last`: não adianta tentar de novo; senão, a matéria desiste
    /// na tentativa `tries`.
    pub async fn cover_failed(
        &self,
        article: Uuid,
        now: OffsetDateTime,
        last: bool,
        tries: i16,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update news_articles
                set cover_tries = cover_tries + 1, cover_tried_at = $2,
                    cover_state = case when $3 or cover_tries + 1 >= $4 then 'none'
                                       else 'pending' end
              where id = $1",
        )
        .bind(article)
        .bind(now)
        .bind(last)
        .bind(tries)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A imagem de uma capa, na medida pedida.
    pub async fn cover_image(
        &self,
        id: Uuid,
        size: CoverSize,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        let sql = match size {
            CoverSize::Full => "select image from news_covers where id = $1",
            CoverSize::Thumb => "select thumb from news_covers where id = $1",
        };
        Ok(sqlx::query_scalar(sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?)
    }

    /// Apaga as matérias publicadas antes de `articles` e as capas que ninguém mais
    /// usa: nem matéria publicada desde `market`, nem matéria que cite um papel de
    /// `wanted` publicada desde `papers`.
    pub async fn prune_portals(
        &self,
        wanted: &[String],
        articles: OffsetDateTime,
        papers: OffsetDateTime,
        market: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query("delete from news_articles where published_at < $1")
            .bind(articles)
            .execute(&self.pool)
            .await?;
        sqlx::query(
            "delete from news_covers c
              where not exists (
                  select 1 from news_articles a
                   where a.cover_id = c.id
                     and (a.published_at >= $1
                          or a.published_at >= $2
                             and exists (select 1 from news_article_symbols s
                                          where s.article_id = a.id
                                            and s.symbol = any($3))))",
        )
        .bind(market)
        .bind(papers)
        .bind(wanted)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
