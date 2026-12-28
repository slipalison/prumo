//! As três listas de `GET /news`: os papéis da carteira, os que a pessoa segue e não
//! tem, e o mercado em geral.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use time::OffsetDateTime;
use uuid::Uuid;

use super::{merged, CoverDto, NewsItemDto, NewsList};
use crate::domain::asset_class::Market;
use crate::domain::news::clean_symbol;
use crate::domain::news_market::tickers;
use crate::domain::portfolio::Scope;
use crate::store::news::MarketNews;
use crate::store::{Asset, Store, StoreError};

/// De onde saem as manchetes.
pub(super) enum Source {
    /// Destes papéis da B3.
    Papers(Vec<String>),
    Market,
}

/// Uma lista resolvida: a fonte e os papéis dela que nenhuma fonte cobre.
pub(super) struct Listed {
    pub source: Source,
    pub uncovered: Vec<String>,
}

fn ticker(asset: &Asset) -> Option<String> {
    clean_symbol(asset.symbol.as_deref()?)
}

/// Os papéis da B3 e os de fora (o papel dos EUA e a criptomoeda) entre os ativos do
/// alcance. O Tesouro e o ativo cadastrado à mão não têm código que se procure numa
/// manchete.
fn held(assets: &[Asset]) -> (BTreeSet<String>, BTreeSet<String>) {
    let of = |markets: &[Market]| {
        assets
            .iter()
            .filter(|asset| markets.contains(&asset.market()))
            .filter_map(ticker)
            .collect()
    };
    (of(&[Market::B3]), of(&[Market::Us, Market::Crypto]))
}

impl Listed {
    pub fn one(symbol: String) -> Self {
        Self {
            source: Source::Papers(vec![symbol]),
            uncovered: Vec::new(),
        }
    }

    pub async fn of(
        store: &Store,
        user: Uuid,
        scope: &Scope,
        list: NewsList,
    ) -> Result<Self, StoreError> {
        if list == NewsList::Market {
            return Ok(Self {
                source: Source::Market,
                uncovered: Vec::new(),
            });
        }
        let (b3, abroad) = held(&store.assets(scope).await?);
        let (papers, uncovered) = match list {
            NewsList::Follows => {
                let follows = store.market_follows(user).await?;
                let studied = store.study_list(user).await?;
                let papers = follows.into_iter().map(|(symbol, _)| symbol);
                let others = studied.into_iter().map(|entry| entry.symbol);
                (
                    papers.filter(|symbol| !b3.contains(symbol)).collect(),
                    others.filter(|symbol| !abroad.contains(symbol)).collect(),
                )
            }
            _ => (b3.into_iter().collect(), abroad.into_iter().collect()),
        };
        Ok(Self {
            source: Source::Papers(papers),
            uncovered,
        })
    }
}

impl Source {
    /// As `limit` manchetes mais novas desde `since` (`None`: a janela inteira), da
    /// mais nova para a mais velha.
    pub async fn newest(
        &self,
        store: &Store,
        since: OffsetDateTime,
        limit: Option<i64>,
    ) -> Result<Vec<NewsItemDto>, StoreError> {
        match (self, limit) {
            (Self::Papers(papers), Some(limit)) => Ok(merged(
                &store.newest_headlines(papers, since, None, limit).await?,
            )),
            (Self::Papers(papers), None) => Ok(merged(&store.news_for(papers, since, None).await?)),
            (Self::Market, limit) => market(store, store.market_news(since, limit).await?).await,
        }
    }

    /// As mais novas com no máximo `per_symbol` manchetes de cada papel. Lê o que for
    /// preciso para completar `limit`, e não a janela inteira de saída.
    pub async fn newest_spread(
        &self,
        store: &Store,
        since: OffsetDateTime,
        limit: i64,
        per_symbol: usize,
    ) -> Result<Vec<NewsItemDto>, StoreError> {
        let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut window = limit.saturating_mul(4);
        loop {
            let read = self.newest(store, since, Some(window)).await?;
            let whole = usize::try_from(window).is_ok_and(|window| read.len() < window);
            let mut items = spread(read, per_symbol);
            if whole || items.len() >= wanted {
                items.truncate(wanted);
                return Ok(items);
            }
            window = window.saturating_mul(4);
        }
    }

    /// Quantas manchetes há desde `since` e, por papel, quantas o citam (vazio no
    /// mercado).
    pub async fn counts(
        &self,
        store: &Store,
        since: OffsetDateTime,
    ) -> Result<(i64, BTreeMap<String, i64>), StoreError> {
        match self {
            Self::Papers(papers) => store.news_counts(papers, since).await,
            Self::Market => Ok((store.market_news_count(since).await?, BTreeMap::new())),
        }
    }

    pub async fn updated(&self, store: &Store) -> Result<Option<OffsetDateTime>, StoreError> {
        match self {
            Self::Papers(papers) => store.news_freshness(papers).await,
            Self::Market => store.portals_freshness().await,
        }
    }
}

/// As manchetes do mercado, com os papéis que o título cita pelo código, só os que
/// têm página do ativo. O papel citado pelo nome fica de fora: o Prumo só procura
/// pelo nome os que alguém tem ou segue, e a lista é igual para todos.
async fn market(store: &Store, news: Vec<MarketNews>) -> Result<Vec<NewsItemDto>, StoreError> {
    let cited: Vec<String> = news
        .iter()
        .flat_map(|item| tickers(&item.title))
        .map(str::to_owned)
        .collect();
    let papers = store.screened_symbols(&cited).await?;
    let items = news.into_iter().map(|item| {
        let symbols: BTreeSet<&str> = tickers(&item.title)
            .filter(|symbol| papers.contains(*symbol))
            .collect();
        NewsItemDto {
            symbols: symbols.into_iter().map(str::to_owned).collect(),
            published_at: item.published_at,
            title: item.title,
            outlet: item.outlet,
            url: item.url,
            cover: CoverDto::of(item.cover),
        }
    });
    Ok(items.collect())
}

/// Da primeira para a última, a manchete entra se nenhum papel dela já tem
/// `per_symbol`. A que não cita papel entra sempre.
pub(super) fn spread(items: Vec<NewsItemDto>, per_symbol: usize) -> Vec<NewsItemDto> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    items
        .into_iter()
        .filter(|item| {
            let full = |symbol: &String| counts.get(symbol).is_some_and(|n| *n >= per_symbol);
            if item.symbols.iter().any(full) {
                return false;
            }
            for symbol in &item.symbols {
                *counts.entry(symbol.clone()).or_default() += 1;
            }
            true
        })
        .collect()
}
