//! Notícias dos ativos no Postgres (migração 0042): título, veículo, data e
//! link de cada manchete, por ticker, e a vez de cada réplica buscar um ticker. As
//! listas saem de `news_lines` (migração 0095), que junta as do agregador e as dos
//! portais (`store::news_portals`).
//!
//! Tudo é referência compartilhada entre as carteiras. Toda escrita é uma
//! transação curta com `pg_advisory_xact_lock`; nenhuma conexão fica presa
//! durante a rede.

use std::collections::{BTreeMap, HashMap};

use sqlx::{FromRow, PgConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{decode_error, last_fetches, Store, StoreError};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::last_fetch::LastFetch;
use crate::domain::market::Universe;
use crate::domain::news::{clean_symbol, fold, searchable_name, Headline};
use crate::domain::news_portals::compact;

/// Uma notícia guardada, ligada a um ticker.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct StoredNews {
    pub symbol: String,
    pub item_id: String,
    pub title: String,
    pub outlet: Option<String>,
    pub published_at: OffsetDateTime,
    pub url: String,
    #[sqlx(flatten)]
    pub cover: StoredCover,
}

/// A capa de uma notícia, quando há (as três juntas ou nenhuma).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, FromRow)]
pub struct StoredCover {
    pub cover_id: Option<Uuid>,
    pub cover_width: Option<i32>,
    pub cover_height: Option<i32>,
}

/// Uma manchete do mercado em geral: uma por história.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct MarketNews {
    pub title: String,
    pub outlet: Option<String>,
    pub published_at: OffsetDateTime,
    pub url: String,
    #[sqlx(flatten)]
    pub cover: StoredCover,
}

/// Um papel cujas notícias se busca, com os nomes (já tratados) pelos quais uma
/// manchete também o cita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedPaper {
    pub symbol: String,
    pub names: Vec<String>,
}

/// Um papel do Rastreador que responde pela empresa (ou pelo fundo) dele.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct SectorPaper {
    pub symbol: String,
    pub issuer: String,
    pub name: String,
}

#[derive(FromRow)]
struct HeldRow {
    asset_class: String,
    symbol: String,
    listed_on_b3: bool,
    treasury: bool,
    display_name: String,
}

pub(super) fn pg_interval(duration: time::Duration) -> String {
    format!("{} seconds", duration.whole_seconds())
}

impl Store {
    /// Os papéis da B3 de todas as carteiras e, depois deles, os que alguém segue e
    /// ninguém tem.
    pub async fn news_wanted(&self) -> Result<Vec<WantedPaper>, StoreError> {
        let rows: Vec<HeldRow> = sqlx::query_as(
            "select distinct asset_class, symbol, listed_on_b3, treasury, display_name
               from assets where symbol is not null",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut held: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for row in rows {
            let class = AssetClass::parse(&row.asset_class)
                .ok_or_else(|| decode_error(&row.asset_class))?;
            if class.market_of(row.listed_on_b3, row.treasury) != Market::B3 {
                continue;
            }
            let Some(symbol) = clean_symbol(&row.symbol) else {
                continue;
            };
            let names = held.entry(symbol.clone()).or_default();
            if let Some(name) = searchable_name(&row.display_name, &symbol) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        let followed: Vec<(String, Option<String>)> = sqlx::query_as(
            "select distinct f.symbol, m.name
               from market_follows f left join market_screen m on m.symbol = f.symbol
              order by f.symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        let followed: Vec<WantedPaper> = followed
            .into_iter()
            .filter(|(symbol, _)| !held.contains_key(symbol))
            .map(|(symbol, name)| WantedPaper {
                names: name
                    .and_then(|name| searchable_name(&name, &symbol))
                    .into_iter()
                    .collect(),
                symbol,
            })
            .collect();
        let held = held
            .into_iter()
            .map(|(symbol, names)| WantedPaper { symbol, names });
        Ok(held.chain(followed).collect())
    }

    /// A vez de buscar as notícias de um ticker: `true` para quem marcou
    /// primeiro, e só se a última busca venceu (`ttl`), a última falha já
    /// esperou `retry` e ninguém está buscando (`lease`).
    pub async fn claim_news_fetch(
        &self,
        symbol: &str,
        now: OffsetDateTime,
        ttl: time::Duration,
        retry: time::Duration,
        lease: time::Duration,
    ) -> Result<bool, StoreError> {
        let claimed: Option<(String,)> = sqlx::query_as(
            "insert into news_fetches as f (symbol, claimed_until)
             values ($1, $2::timestamptz + $5::interval)
             on conflict (symbol) do update set claimed_until = excluded.claimed_until
              where (f.fetched_at is null or f.fetched_at <= $2::timestamptz - $3::interval)
                and (f.last_error is null or f.attempted_at is null
                     or f.attempted_at <= $2::timestamptz - $4::interval)
                and (f.claimed_until is null or f.claimed_until <= $2::timestamptz)
             returning symbol",
        )
        .bind(symbol)
        .bind(now)
        .bind(pg_interval(ttl))
        .bind(pg_interval(retry))
        .bind(pg_interval(lease))
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.is_some())
    }

    /// Grava as manchetes de um ticker (as que já estavam seguem como estão), sem
    /// repetir a que o agregador manda com dois códigos, e marca a busca como feita.
    pub async fn save_news(
        &self,
        symbol: &str,
        headlines: &[Headline],
        now: OffsetDateTime,
    ) -> Result<usize, StoreError> {
        let ids: Vec<&str> = headlines.iter().map(|h| h.item_id.as_str()).collect();
        let titles: Vec<&str> = headlines.iter().map(|h| h.title.as_str()).collect();
        let outlets: Vec<Option<&str>> = headlines.iter().map(|h| h.outlet.as_deref()).collect();
        let published: Vec<OffsetDateTime> = headlines.iter().map(|h| h.published_at).collect();
        let urls: Vec<&str> = headlines.iter().map(|h| h.url.as_str()).collect();
        // Por onde a manchete casa com a matéria do portal.
        let outlet_keys: Vec<Option<String>> = headlines
            .iter()
            .map(|h| h.outlet.as_deref().map(compact))
            .collect();
        let title_keys: Vec<String> = headlines.iter().map(|h| fold(&h.title)).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("news:{symbol}"))
            .execute(&mut *tx)
            .await?;
        let written = sqlx::query(
            "insert into news_items (symbol, item_id, title, outlet, published_at, url,
                                     fetched_at, outlet_key, title_key)
             select $1, id, title, outlet, published, url, $7, outlet_key, title_key
               from unnest($2::text[], $3::text[], $4::text[], $5::timestamptz[], $6::text[],
                           $8::text[], $9::text[])
                    as d (id, title, outlet, published, url, outlet_key, title_key)
             on conflict (symbol, item_id) do update set
                title = excluded.title, outlet = excluded.outlet,
                published_at = excluded.published_at, url = excluded.url,
                outlet_key = excluded.outlet_key, title_key = excluded.title_key",
        )
        .bind(symbol)
        .bind(&ids)
        .bind(&titles)
        .bind(&outlets)
        .bind(&published)
        .bind(&urls)
        .bind(now)
        .bind(&outlet_keys)
        .bind(&title_keys)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        drop_repeats(&mut tx, symbol).await?;
        sqlx::query(
            "insert into news_fetches (symbol, fetched_at, attempted_at) values ($1, $2, $2)
             on conflict (symbol) do update set
                fetched_at = excluded.fetched_at, attempted_at = excluded.attempted_at,
                last_error = null, claimed_until = null",
        )
        .bind(symbol)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(usize::try_from(written).unwrap_or(usize::MAX))
    }

    /// Uma busca que falhou: o gravado fica, e a próxima tentativa espera.
    pub async fn record_news_failure(
        &self,
        symbol: &str,
        now: OffsetDateTime,
        error: &str,
    ) -> Result<(), StoreError> {
        let error: String = error.chars().take(300).collect();
        sqlx::query(
            "insert into news_fetches (symbol, attempted_at, last_error) values ($1, $2, $3)
             on conflict (symbol) do update set
                attempted_at = excluded.attempted_at, last_error = excluded.last_error,
                claimed_until = null",
        )
        .bind(symbol)
        .bind(now)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Apaga o que foi publicado antes de `before`.
    pub async fn prune_news(&self, before: OffsetDateTime) -> Result<u64, StoreError> {
        let done = sqlx::query("delete from news_items where published_at < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected())
    }

    /// As notícias dos tickers publicadas desde `since`, das mais novas para
    /// as mais velhas (`published_at desc, item_id, symbol`), uma linha por
    /// ticker, até `limit` linhas (`None`: a janela inteira, para quem ordena
    /// por outra chave antes de cortar).
    pub async fn news_for(
        &self,
        symbols: &[String],
        since: OffsetDateTime,
        limit: Option<i64>,
    ) -> Result<Vec<StoredNews>, StoreError> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_as(
            "select symbol, item_id, title, outlet, published_at, url, cover_id, cover_width,
                    cover_height
               from news_lines
              where symbol = any($1) and published_at >= $2
              order by published_at desc, item_id, symbol
              limit $3",
        )
        .bind(symbols)
        .bind(since)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Os outros papéis do setor `sector` entre os do mesmo grupo (`universe`), do
    /// mais negociado para o menos: um por emissor, o mais negociado dele, sem o
    /// emissor `except` (o outro papel da mesma empresa não é o setor).
    pub async fn sector_papers(
        &self,
        sector: &str,
        universe: Universe,
        except: &str,
    ) -> Result<Vec<SectorPaper>, StoreError> {
        Ok(sqlx::query_as(
            "select symbol, issuer, name
               from (select distinct on (issuer) symbol, issuer, name, liquidity
                       from market_screen
                      where sector = $1 and kind = any($2) and issuer <> $3
                      order by issuer, liquidity desc nulls last, symbol) p
              order by liquidity desc nulls last, symbol",
        )
        .bind(sector)
        .bind(universe.kinds())
        .bind(except)
        .fetch_all(&self.pool)
        .await?)
    }

    /// A última busca das manchetes de cada ticker.
    pub async fn news_fetches(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, LastFetch>, StoreError> {
        last_fetches(
            &self.pool,
            "select symbol, fetched_at, attempted_at, last_error is not null
               from news_fetches where symbol = any($1)",
            symbols,
        )
        .await
    }

    /// As linhas das `limit` manchetes mais novas de `since` até antes de `until`
    /// (`None`: até agora), na ordem de [`Store::news_for`]. A manchete é a
    /// matéria (mesmo `url` e `published_at`): a que cita dois tickers conta uma
    /// vez e vem com as linhas dos dois. É o corte de juntar a janela inteira e ficar com as
    /// `limit` primeiras, sem ler a janela: a ordem das manchetes é a da
    /// primeira linha de cada uma (`published_at desc`, depois o menor
    /// `(item_id, symbol)`).
    pub async fn newest_headlines(
        &self,
        symbols: &[String],
        since: OffsetDateTime,
        until: Option<OffsetDateTime>,
        limit: i64,
    ) -> Result<Vec<StoredNews>, StoreError> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_as(
            "with heads as (
                 select url, published_at
                   from news_lines
                  where symbol = any($1) and published_at >= $2
                    and ($4::timestamptz is null or published_at < $4)
                  group by url, published_at
                  order by published_at desc, min(array[item_id, symbol])
                  limit $3
             )
             select n.symbol, n.item_id, n.title, n.outlet, n.published_at, n.url,
                    n.cover_id, n.cover_width, n.cover_height
               from news_lines n
               join heads h on h.url = n.url and h.published_at = n.published_at
              where n.symbol = any($1)
              order by n.published_at desc, n.item_id, n.symbol",
        )
        .bind(symbols)
        .bind(since)
        .bind(limit)
        .bind(until)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Quantas manchetes há desde `since` (a matéria de dois tickers conta
    /// uma vez) e, por ticker, quantas o citam: as contagens da janela
    /// inteira, contadas no banco, sem ler as manchetes.
    pub async fn news_counts(
        &self,
        symbols: &[String],
        since: OffsetDateTime,
    ) -> Result<(i64, BTreeMap<String, i64>), StoreError> {
        if symbols.is_empty() {
            return Ok((0, BTreeMap::new()));
        }
        // `rollup`: uma linha por ticker e a do total (`symbol` nulo), que
        // existe mesmo com a janela vazia.
        let rows: Vec<(Option<String>, i64)> = sqlx::query_as(
            "select symbol, count(distinct (url, published_at))
               from news_lines
              where symbol = any($1) and published_at >= $2
              group by rollup (symbol)",
        )
        .bind(symbols)
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        let mut total = 0;
        let mut by_symbol = BTreeMap::new();
        for (symbol, count) in rows {
            match symbol {
                Some(symbol) => {
                    by_symbol.insert(symbol, count);
                }
                None => total = count,
            }
        }
        Ok((total, by_symbol))
    }

    /// As manchetes do mercado em geral publicadas desde `since`, da mais nova para a
    /// mais velha, uma por história: a que tem capa; na falta, a primeira que contou.
    /// `limit` `None`: a janela inteira.
    pub async fn market_news(
        &self,
        since: OffsetDateTime,
        limit: Option<i64>,
    ) -> Result<Vec<MarketNews>, StoreError> {
        Ok(sqlx::query_as(
            "select title, outlet, published_at, url, cover_id, cover_width, cover_height
               from (select distinct on (a.story_id) a.id, a.title, a.outlet, a.published_at,
                            a.url, c.id as cover_id, c.width as cover_width,
                            c.height as cover_height
                       from news_articles a left join news_covers c on c.id = a.cover_id
                      where a.market and a.published_at >= $1
                      order by a.story_id, (c.id is null), a.published_at, a.id) s
              order by published_at desc, id
              limit $2",
        )
        .bind(since)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Quantas histórias do mercado há desde `since`.
    pub async fn market_news_count(&self, since: OffsetDateTime) -> Result<i64, StoreError> {
        Ok(sqlx::query_scalar(
            "select count(distinct story_id) from news_articles
              where market and published_at >= $1",
        )
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }

    /// A busca mais velha entre os tickers pedidos que já foram buscados: o
    /// "conferido em" da tela.
    pub async fn news_freshness(
        &self,
        symbols: &[String],
    ) -> Result<Option<OffsetDateTime>, StoreError> {
        let (oldest,): (Option<OffsetDateTime>,) =
            sqlx::query_as("select min(fetched_at) from news_fetches where symbol = any($1)")
                .bind(symbols)
                .fetch_one(&self.pool)
                .await?;
        Ok(oldest)
    }
}

/// O agregador manda a mesma matéria com dois códigos: do mesmo veículo e com o mesmo
/// título, publicadas com no máximo três dias de diferença, fica a primeira. É a
/// medida que liga a manchete ao portal (`Store::link_news`).
async fn drop_repeats(tx: &mut PgConnection, symbol: &str) -> Result<(), StoreError> {
    sqlx::query(
        "delete from news_items i
          using news_items k
          where i.symbol = $1 and k.symbol = i.symbol
            and k.outlet_key = i.outlet_key and k.title_key = i.title_key
            and k.published_at >= i.published_at - interval '3 days'
            and (k.published_at, k.item_id) < (i.published_at, i.item_id)",
    )
    .bind(symbol)
    .execute(tx)
    .await?;
    Ok(())
}
