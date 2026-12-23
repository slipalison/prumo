//! O preço ao vivo no Postgres (migração 0094): o volume do dia que vem junto do
//! preço, os papéis da página aberta (`live_watches`) e o que se sabe de um papel
//! agora. Quem grava o preço e o volume é `Store::apply_ticks`.

use std::collections::HashMap;

use rust_decimal::Decimal;
use sqlx::{FromRow, Postgres, Transaction};
use time::{Date, OffsetDateTime};

use super::{decode_error, Store, StoreError};
use crate::domain::asset_class::{AssetClass, Market};
use crate::live::reading::{LastTrade, LivePaper, Tracking};
use crate::live::DayVolume;

/// O que o pedido de acompanhar um papel fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    /// Já é acompanhado: está numa carteira ou é seguido. Nada a marcar.
    Always,
    /// Acompanhado enquanto a página pedir. `ask`: é a vez de quem perguntou
    /// pedir a cotação dele à fonte (uma vez entre as réplicas).
    Watching { ask: bool },
    /// Já há papéis demais: este espera um vencer.
    Full,
}

/// As regras de [`Store::watch_symbol`].
#[derive(Debug, Clone, Copy)]
pub struct WatchRules {
    /// Quanto vale um pedido: a página pede de novo antes disso.
    pub lasts: time::Duration,
    /// Quantos papéis ao mesmo tempo, somando todas as páginas abertas.
    pub limit: i64,
    /// Depois de quanto tempo sem notícia do papel a cotação dele é pedida de
    /// novo (o papel parado, ou o pedido que falhou).
    pub ask_again: time::Duration,
}

#[derive(FromRow)]
struct PaperRow {
    since: Option<OffsetDateTime>,
    price: Option<Decimal>,
    traded_at: Option<OffsetDateTime>,
    fetched_at: Option<OffsetDateTime>,
    volume_day: Option<Date>,
    day_volume: Option<i64>,
    volume_at: Option<OffsetDateTime>,
    feed_at: Option<OffsetDateTime>,
}

impl PaperRow {
    fn quote(&self) -> Option<LastTrade> {
        let volume = match (self.volume_day, self.day_volume, self.volume_at) {
            (Some(day), Some(shares), Some(at)) => Some(DayVolume { day, shares, at }),
            _ => None,
        };
        Some(LastTrade {
            price: self.price?.normalize(),
            traded_at: self.traded_at,
            fetched_at: self.fetched_at?,
            volume,
        })
    }
}

/// O símbolo do `chart` de um papel da B3.
fn quote_symbol(symbol: &str) -> Result<String, StoreError> {
    Market::B3
        .quote_symbol(symbol)
        .ok_or_else(|| decode_error(symbol).into())
}

/// Se o papel da B3 está em alguma carteira ou é seguido por alguém: é o que a
/// assinatura já tem sem a página.
async fn always_tracked(
    tx: &mut Transaction<'_, Postgres>,
    symbol: &str,
) -> Result<bool, StoreError> {
    let held: Vec<(String, bool, bool)> = sqlx::query_as(
        "select distinct asset_class, listed_on_b3, treasury from assets where symbol = $1",
    )
    .bind(symbol)
    .fetch_all(&mut **tx)
    .await?;
    let on_b3 = held.iter().any(|(class, listed_on_b3, treasury)| {
        AssetClass::parse(class)
            .is_some_and(|c| c.market_of(*listed_on_b3, *treasury) == Market::B3)
    });
    if on_b3 {
        return Ok(true);
    }
    let (followed,): (bool,) =
        sqlx::query_as("select exists(select 1 from market_follows where symbol = $1)")
            .bind(symbol)
            .fetch_one(&mut **tx)
            .await?;
    Ok(followed)
}

impl Store {
    /// O volume acumulado do pregão de `day` de cada símbolo do `chart`
    /// (`FAKE3.SA`), com a hora do negócio que o trouxe. Só tem o papel que o
    /// streamer assina (os das carteiras, os seguidos e o da página aberta,
    /// [`LiveQuotes`]) e que negociou nesse dia: ausência não é volume zero.
    ///
    /// [`LiveQuotes`]: crate::live::LiveQuotes
    pub async fn day_volumes(
        &self,
        symbols: &[String],
        day: Date,
    ) -> Result<HashMap<String, DayVolume>, StoreError> {
        let rows: Vec<(String, i64, OffsetDateTime)> = sqlx::query_as(
            "select symbol, day_volume, volume_at from quotes
              where symbol = any($1) and volume_day = $2",
        )
        .bind(symbols)
        .bind(day)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(symbol, shares, at)| (symbol, DayVolume { day, shares, at }))
            .collect())
    }

    /// Alguém está olhando a página do papel da B3 `symbol`: ele é acompanhado
    /// até `now + rules.lasts`, nas duas réplicas, e sai sozinho se ninguém pedir
    /// de novo. O papel de uma carteira ou seguido não ocupa lugar.
    pub async fn watch_symbol(
        &self,
        symbol: &str,
        now: OffsetDateTime,
        rules: WatchRules,
    ) -> Result<Watch, StoreError> {
        let mut tx = self.pool.begin().await?;
        if always_tracked(&mut tx, symbol).await? {
            return Ok(Watch::Always);
        }
        // Um pedido de cada vez: o limite vale entre as réplicas, e só um deles
        // pede a cotação.
        sqlx::query("select pg_advisory_xact_lock(hashtextextended('live_watches', 0))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("delete from live_watches where until <= $1")
            .bind(now)
            .execute(&mut *tx)
            .await?;
        let watched: Option<(bool,)> = sqlx::query_as(
            "insert into live_watches as w (symbol, since, until)
             select $1, $2, $3
              where (select count(*) from live_watches where symbol <> $1) < $4
             on conflict (symbol) do update set until = greatest(w.until, excluded.until)
             returning (asked_at is null or asked_at <= $5)
                       and coalesce((select q.fetched_at from quotes q where q.symbol = $6)
                                    <= greatest(since, $5), true)",
        )
        .bind(symbol)
        .bind(now)
        .bind(now + rules.lasts)
        .bind(rules.limit)
        .bind(now - rules.ask_again)
        .bind(quote_symbol(symbol)?)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((ask,)) = watched else {
            tx.commit().await?;
            return Ok(Watch::Full);
        };
        if ask {
            sqlx::query("update live_watches set asked_at = $2 where symbol = $1")
                .bind(symbol)
                .bind(now)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(Watch::Watching { ask })
    }

    /// Os papéis da B3 cuja página alguém está olhando em `now`.
    pub async fn watched_symbols(&self, now: OffsetDateTime) -> Result<Vec<String>, StoreError> {
        let rows: Vec<(String,)> =
            sqlx::query_as("select symbol from live_watches where until > $1 order by symbol")
                .bind(now)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|(s,)| s).collect())
    }

    /// O que se sabe agora do papel da B3 `symbol`: se é acompanhado, o último
    /// negócio e até quando o streamer foi ouvido. O estado para a tela é
    /// [`crate::live::reading::reading`].
    pub async fn live_paper(
        &self,
        symbol: &str,
        now: OffsetDateTime,
    ) -> Result<LivePaper, StoreError> {
        let mut tx = self.pool.begin().await?;
        let always = always_tracked(&mut tx, symbol).await?;
        let row: PaperRow = sqlx::query_as(
            "select w.since, q.price, q.traded_at, q.fetched_at, q.volume_day, q.day_volume,
                    q.volume_at,
                    (select max(volume_at) from quotes where symbol like '%.SA') as feed_at
               from (select 1) one
               left join live_watches w on w.symbol = $1 and w.until > $2
               left join quotes q on q.symbol = $3",
        )
        .bind(symbol)
        .bind(now)
        .bind(quote_symbol(symbol)?)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        let tracking = match row.since {
            _ if always => Tracking::Always,
            Some(since) => Tracking::Since(since),
            None => Tracking::No,
        };
        Ok(LivePaper {
            tracking,
            quote: row.quote(),
            feed_at: row.feed_at,
        })
    }
}
