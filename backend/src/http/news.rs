//! `GET /api/v1/news`: as manchetes dos papéis da carteira, dos que a pessoa segue ou
//! do mercado em geral ([`lists`]), com título, veículo, data, link e capa
//! ([`covers`]), e `GET /api/v1/fii/magic-number`: os números de mercado que a conta do
//! "número mágico" do FII precisa (preço, último rendimento por cota e quantas
//! cotas a pessoa tem). Os dois olham a carteira do prefixo (em "Todas", a
//! união; sem prefixo, a carteira 1). Só leem o banco: nenhuma requisição espera a fonte. A
//! regra de ligar a manchete ao ativo está em `domain::news`; o contrato, em
//! `docs/api.md`.

pub mod covers;
mod lists;

use std::collections::{BTreeMap, HashMap};

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use self::lists::{spread, Listed, Source};
use super::dto::decimal_out;
use super::{ApiQuery, AppState, CurrentUser};
use crate::domain::asset_class::Market;
use crate::domain::news::clean_symbol;
use crate::domain::portfolio::Scope;
use crate::domain::sorting::{lookup, sorted, Direction, KeyEntry, Order, TextKey};
use crate::error::{ApiError, ApiResult};
use crate::store::news::StoredCover;
use crate::store::{Store, StoreError, StoredNews};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// Sem `days` na consulta: os últimos 30 dias.
const DEFAULT_DAYS: i64 = 30;
const MAX_DAYS: i64 = 90;
const DEFAULT_LIMIT: i64 = 100;
const MAX_LIMIT: i64 = 200;
pub(crate) const MAX_PER_SYMBOL: usize = 10;

/// De quem são as manchetes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewsList {
    /// Os papéis da B3 da carteira (em "Todas", de todas).
    #[default]
    Holdings,
    /// Os papéis da B3 que a pessoa segue e não tem na carteira.
    Follows,
    /// O mercado em geral, dos portais.
    Market,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsQuery {
    pub list: Option<NewsList>,
    /// Um ticker, no lugar de uma lista.
    pub symbol: Option<String>,
    /// No máximo tantas manchetes por papel.
    pub per_symbol: Option<usize>,
    pub days: Option<i64>,
    pub limit: Option<i64>,
    /// `published_at`, `title` ou `outlet`.
    pub sort: Option<String>,
    pub direction: Option<String>,
}

/// Por onde as manchetes ordenam (depois de juntar a mesma matéria).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NewsSort {
    PublishedAt,
    Title,
    Outlet,
}

const NEWS_KEYS: [KeyEntry<NewsSort>; 3] = [
    ("published_at", NewsSort::PublishedAt, Direction::Desc),
    ("title", NewsSort::Title, Direction::Asc),
    ("outlet", NewsSort::Outlet, Direction::Asc),
];

/// A ordem padrão da tela: da mais nova (`published_at desc, item_id`).
const NEWEST: Order<NewsSort> = Order {
    key: NewsSort::PublishedAt,
    direction: Direction::Desc,
};

/// Como `GET /news` lê o banco. Só uma ordem que não é a do banco lê a
/// janela inteira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NewsReading {
    /// Sem `sort`, como sempre foi: as `limit` linhas por ticker mais novas
    /// (cortadas no banco), juntadas depois.
    Rows(i64),
    /// A ordem padrão pedida por nome: as `limit` manchetes mais novas,
    /// cortadas no banco. É o mesmo corte de juntar a janela inteira, ordenar
    /// da mais nova e cortar (a ordenação é estável sobre a ordem do banco).
    NewestHeadlines(i64),
    /// Outra ordem: a janela inteira, juntada, ordenada e cortada depois.
    Window(Order<NewsSort>, i64),
}

impl NewsReading {
    fn of(order: Option<Order<NewsSort>>, limit: i64) -> Self {
        match order {
            None => Self::Rows(limit),
            Some(order) if order == NEWEST => Self::NewestHeadlines(limit),
            Some(order) => Self::Window(order, limit),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct NewsItemDto {
    #[serde(with = "time::serde::rfc3339")]
    pub published_at: OffsetDateTime,
    /// A manchete, sem o nome do veículo.
    pub title: String,
    pub outlet: Option<String>,
    /// A matéria, em outro site: abre fora do app. O link é o do portal; sem ele, o
    /// do agregador.
    pub url: String,
    /// Os papéis da lista que a manchete cita. No mercado, os que têm página do ativo.
    pub symbols: Vec<String>,
    pub cover: Option<CoverDto>,
}

/// A capa, servida por [`covers`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CoverDto {
    pub url: String,
    /// A mesma imagem com 240 px de largura.
    pub thumb_url: String,
    /// A medida da maior.
    pub width: i32,
    pub height: i32,
}

impl CoverDto {
    fn of(cover: StoredCover) -> Option<Self> {
        let url = format!("/api/v1/news/covers/{}", cover.cover_id?);
        Some(Self {
            thumb_url: format!("{url}?size=thumb"),
            url,
            width: cover.cover_width?,
            height: cover.cover_height?,
        })
    }
}

/// Quantas manchetes da janela citam um ticker.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SymbolCountDto {
    pub symbol: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct NewsDto {
    pub days: i64,
    /// A busca mais velha entre os tickers (quando a fonte foi conferida); no
    /// mercado, a última leitura de um portal. `null` se nunca houve.
    #[serde(with = "time::serde::rfc3339::option")]
    pub updated: Option<OffsetDateTime>,
    pub items: Vec<NewsItemDto>,
    /// Quantas manchetes há na janela inteira, antes do `limit`.
    pub total: usize,
    /// Por ticker, sobre a janela inteira: de quem aparece mais para quem
    /// aparece menos (o empate pelo ticker). Vazio no mercado.
    pub by_symbol: Vec<SymbolCountDto>,
    /// Os papéis da lista que nenhuma fonte de notícia cobre: os de fora da B3.
    pub uncovered: Vec<String>,
}

/// Junta as linhas da mesma matéria (mesmo `url` e `published_at`) numa
/// manchete só, com os tickers dela, na ordem em que a primeira linha veio.
pub(super) fn merged<'a>(rows: impl IntoIterator<Item = &'a StoredNews>) -> Vec<NewsItemDto> {
    let mut items: Vec<NewsItemDto> = Vec::new();
    let mut seen: HashMap<(&'a str, OffsetDateTime), usize> = HashMap::new();
    for row in rows {
        match seen.get(&(row.url.as_str(), row.published_at)) {
            Some(&at) => items[at].symbols.push(row.symbol.clone()),
            None => {
                seen.insert((row.url.as_str(), row.published_at), items.len());
                items.push(NewsItemDto {
                    published_at: row.published_at,
                    title: row.title.clone(),
                    outlet: row.outlet.clone(),
                    url: row.url.clone(),
                    symbols: vec![row.symbol.clone()],
                    cover: CoverDto::of(row.cover),
                });
            }
        }
    }
    for item in &mut items {
        item.symbols.sort();
    }
    items
}

/// As manchetes por ticker (contadas no banco), de quem aparece mais.
fn by_symbol(counts: BTreeMap<String, i64>) -> Vec<SymbolCountDto> {
    let mut out: Vec<SymbolCountDto> = counts
        .into_iter()
        .map(|(symbol, count)| SymbolCountDto {
            symbol,
            count: usize::try_from(count).unwrap_or(0),
        })
        .collect();
    // Estável: no empate, a ordem do ticker que o `BTreeMap` já deu.
    out.sort_by_key(|s| std::cmp::Reverse(s.count));
    out
}

/// As manchetes na ordem pedida; o empate fica na de hoje (`published_at
/// desc, item_id`).
fn sorted_items(items: Vec<NewsItemDto>, order: Order<NewsSort>) -> Vec<NewsItemDto> {
    let direction = order.direction;
    match order.key {
        NewsSort::PublishedAt => sorted(items, direction, |i| Some(i.published_at)),
        NewsSort::Title => sorted(items, direction, |i| TextKey::of(&i.title)),
        NewsSort::Outlet => sorted(items, direction, |i| {
            i.outlet.as_deref().and_then(TextKey::of)
        }),
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<NewsQuery>,
) -> ApiResult<Json<NewsDto>> {
    let now = OffsetDateTime::now_utc();
    Ok(Json(
        news_dto(&state.store, user.id, &scope, &query, now).await?,
    ))
}

/// A fonte das manchetes pedidas: a de um papel ou a de uma lista.
async fn listed(store: &Store, user: Uuid, scope: &Scope, query: &NewsQuery) -> ApiResult<Listed> {
    let Some(symbol) = &query.symbol else {
        let list = query.list.unwrap_or_default();
        return Ok(Listed::of(store, user, scope, list).await?);
    };
    if query.list.is_some() {
        return Err(ApiError::validation(
            "Peca list ou symbol, um dos dois: symbol ja diz de quem sao as noticias.",
        ));
    }
    let symbol = clean_symbol(symbol)
        .ok_or_else(|| ApiError::validation("symbol precisa ser um ticker (letras e digitos)."))?;
    Ok(Listed::one(symbol))
}

/// As manchetes da fonte, na ordem e no corte pedidos.
async fn read(
    store: &Store,
    source: &Source,
    since: OffsetDateTime,
    reading: NewsReading,
    per_symbol: Option<usize>,
) -> Result<Vec<NewsItemDto>, StoreError> {
    match (reading, per_symbol) {
        (NewsReading::Rows(limit) | NewsReading::NewestHeadlines(limit), Some(per_symbol)) => {
            source.newest_spread(store, since, limit, per_symbol).await
        }
        (NewsReading::Rows(limit), None) => match source {
            // A mesma matéria que cita dois tickers é uma linha só, com os dois.
            Source::Papers(papers) => {
                Ok(merged(&store.news_for(papers, since, Some(limit)).await?))
            }
            Source::Market => source.newest(store, since, Some(limit)).await,
        },
        (NewsReading::NewestHeadlines(limit), None) => {
            source.newest(store, since, Some(limit)).await
        }
        (NewsReading::Window(order, limit), per_symbol) => {
            let window = source.newest(store, since, None).await?;
            let window = match per_symbol {
                Some(per_symbol) => spread(window, per_symbol),
                None => window,
            };
            let mut items = sorted_items(window, order);
            items.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
            Ok(items)
        }
    }
}

/// O corpo de `GET /news`; o assistente lê o mesmo pelo MCP (`get_news`).
pub(crate) async fn news_dto(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    query: &NewsQuery,
    now: OffsetDateTime,
) -> ApiResult<NewsDto> {
    let days = query.days.unwrap_or(DEFAULT_DAYS);
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_DAYS).contains(&days) || !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::validation(format!(
            "days vai de 1 a {MAX_DAYS} e limit, de 1 a {MAX_LIMIT}."
        )));
    }
    if query
        .per_symbol
        .is_some_and(|n| !(1..=MAX_PER_SYMBOL).contains(&n))
    {
        return Err(ApiError::validation(format!(
            "per_symbol vai de 1 a {MAX_PER_SYMBOL}."
        )));
    }
    let order =
        super::sorting::requested(query.sort.as_deref(), query.direction.as_deref(), |key| {
            lookup(&NEWS_KEYS, key)
        })?;
    let Listed { source, uncovered } = listed(store, user, scope, query).await?;
    let since = now - Duration::days(days);
    let reading = NewsReading::of(order, limit);
    let items = read(store, &source, since, reading, query.per_symbol).await?;
    // As contagens são da janela inteira e não dependem da ordem nem do
    // corte: o banco conta, sem devolver a janela.
    let (total, counts) = source.counts(store, since).await?;
    Ok(NewsDto {
        days,
        updated: source.updated(store).await?,
        items,
        total: usize::try_from(total).unwrap_or(0),
        by_symbol: by_symbol(counts),
        uncovered,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MagicQuery {
    pub symbol: String,
}

#[derive(Debug, Serialize)]
pub struct MagicNumberDto {
    pub symbol: String,
    /// A última cotação guardada, em reais; `null` sem cotação.
    #[serde(with = "decimal_out::option")]
    pub price: Option<Decimal>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub price_at: Option<OffsetDateTime>,
    /// O último rendimento por cota que o histórico de proventos tem (bruto,
    /// em reais); `null` sem histórico.
    #[serde(with = "decimal_out::option")]
    pub last_yield: Option<Decimal>,
    /// A data ex desse rendimento.
    #[serde(with = "iso_date::option")]
    pub last_yield_ex_date: Option<Date>,
    /// Quantas cotas a carteira tem (em "Todas", a soma); `null` se o ativo
    /// não está nela.
    #[serde(with = "decimal_out::option")]
    pub owned: Option<Decimal>,
}

pub async fn magic_number(
    State(state): State<AppState>,
    scope: Scope,
    ApiQuery(query): ApiQuery<MagicQuery>,
) -> ApiResult<Json<MagicNumberDto>> {
    Ok(Json(
        magic_inputs(&state.store, &scope, &query.symbol).await?,
    ))
}

/// A conta de `GET /fii/magic-number`: a rota e o assistente (`calculate`,
/// número mágico) chamam esta mesma função. Só lê o banco.
pub async fn magic_inputs(store: &Store, scope: &Scope, symbol: &str) -> ApiResult<MagicNumberDto> {
    let symbol = clean_symbol(symbol)
        .ok_or_else(|| ApiError::validation("symbol precisa ser um ticker (letras e digitos)."))?;
    let quoted = Market::B3
        .quote_symbol(&symbol)
        .ok_or_else(|| ApiError::validation("symbol sem cotacao."))?;
    let pair = [quoted.clone()];
    let quote = store.quotes(&pair).await?.remove(&quoted);
    let dividends = store.dividend_cache(&pair).await?.remove(&quoted);
    let last = dividends
        .filter(|d| d.currency == "BRL")
        .and_then(|d| d.events.into_iter().max_by_key(|e| e.ex_date))
        .filter(|e| e.amount > Decimal::ZERO);
    let owned = store
        .assets(scope)
        .await?
        .into_iter()
        .filter(|a| a.market() == Market::B3)
        .filter(|a| a.symbol.as_deref().and_then(clean_symbol).as_deref() == Some(symbol.as_str()))
        .map(|a| a.quantity)
        .reduce(|a, b| a + b);
    Ok(MagicNumberDto {
        symbol,
        price: quote
            .as_ref()
            .filter(|q| q.currency == "BRL")
            .map(|q| q.price),
        price_at: quote.as_ref().map(|q| q.traded_at.unwrap_or(q.fetched_at)),
        last_yield: last.as_ref().map(|e| e.amount),
        last_yield_ex_date: last.map(|e| e.ex_date),
        owned,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    fn row(
        symbol: &str,
        item: &str,
        title: &str,
        outlet: Option<&str>,
        at: OffsetDateTime,
    ) -> StoredNews {
        StoredNews {
            symbol: symbol.to_owned(),
            item_id: item.to_owned(),
            title: title.to_owned(),
            outlet: outlet.map(str::to_owned),
            published_at: at,
            url: format!("https://example.test/{item}"),
            cover: StoredCover::default(),
        }
    }

    fn rows() -> Vec<StoredNews> {
        vec![
            row(
                "FICT3",
                "a",
                "Zeta sobe",
                Some("Veiculo B"),
                datetime!(2026-12-09 10:00 UTC),
            ),
            row(
                "FUND11",
                "a",
                "Zeta sobe",
                Some("Veiculo B"),
                datetime!(2026-12-09 10:00 UTC),
            ),
            row(
                "FICT3",
                "b",
                "Ação cai",
                None,
                datetime!(2026-12-08 10:00 UTC),
            ),
            row(
                "FUND11",
                "c",
                "beta estável",
                Some("Veiculo A"),
                datetime!(2026-12-07 10:00 UTC),
            ),
            row(
                "FUND11",
                "d",
                "Alfa paga",
                Some("Veiculo A"),
                datetime!(2026-12-06 10:00 UTC),
            ),
        ]
    }

    fn titles(items: &[NewsItemDto]) -> Vec<&str> {
        items.iter().map(|i| i.title.as_str()).collect()
    }

    #[test]
    fn the_same_story_is_one_headline() {
        let rows = rows();
        let window = merged(&rows);
        assert_eq!(window.len(), 4);
        assert_eq!(window[0].symbols, ["FICT3", "FUND11"]);
        // Sem `sort`, o `limit` conta linhas por ticker, como sempre.
        assert_eq!(titles(&merged(rows.iter().take(2))), ["Zeta sobe"]);
    }

    #[test]
    fn no_paper_takes_the_whole_list() {
        let rows = rows();
        let kept = |per_symbol| spread(merged(&rows), per_symbol);
        // "Zeta sobe" cita os dois: conta para os dois.
        assert_eq!(titles(&kept(1)), ["Zeta sobe"]);
        assert_eq!(titles(&kept(2)), ["Zeta sobe", "Ação cai", "beta estável"]);
        assert_eq!(kept(3).len(), 4);
        let mut market = merged(&rows);
        for item in &mut market {
            item.symbols.clear();
        }
        // A que não cita papel não toma a vez de ninguém.
        assert_eq!(spread(market, 1).len(), 4);
    }

    #[test]
    fn the_cover_is_whole_or_absent() {
        let id = Uuid::from_u128(7);
        let stored = StoredCover {
            cover_id: Some(id),
            cover_width: Some(640),
            cover_height: Some(360),
        };
        let cover = CoverDto::of(stored).unwrap();
        assert_eq!(cover.url, format!("/api/v1/news/covers/{id}"));
        assert_eq!(cover.thumb_url, format!("{}?size=thumb", cover.url));
        assert_eq!((cover.width, cover.height), (640, 360));
        assert_eq!(CoverDto::of(StoredCover::default()), None);
    }

    #[test]
    fn who_appears_most_comes_first_and_the_tie_goes_by_the_ticker() {
        let counts = BTreeMap::from([
            ("FUND11".to_owned(), 3),
            ("FICT3".to_owned(), 2),
            ("BETA4".to_owned(), 2),
        ]);
        let symbols: Vec<(String, usize)> = by_symbol(counts)
            .into_iter()
            .map(|s| (s.symbol, s.count))
            .collect();
        assert_eq!(
            symbols,
            [
                ("FUND11".to_owned(), 3),
                ("BETA4".to_owned(), 2),
                ("FICT3".to_owned(), 2)
            ]
        );
    }

    #[test]
    fn only_an_order_other_than_the_newest_reads_the_whole_window() {
        let order = |key, direction| Some(Order { key, direction });
        assert_eq!(NewsReading::of(None, 6), NewsReading::Rows(6));
        // A ordem padrão da tela: o corte (por manchete) fica no banco.
        assert_eq!(
            NewsReading::of(order(NewsSort::PublishedAt, Direction::Desc), 100),
            NewsReading::NewestHeadlines(100)
        );
        for (key, direction) in [
            (NewsSort::PublishedAt, Direction::Asc),
            (NewsSort::Title, Direction::Asc),
            (NewsSort::Outlet, Direction::Desc),
        ] {
            assert_eq!(
                NewsReading::of(order(key, direction), 100),
                NewsReading::Window(Order { key, direction }, 100)
            );
        }
    }

    #[test]
    fn the_headlines_sort_with_the_empty_outlet_last() {
        let window = merged(&rows());
        let by = |key: NewsSort, direction: Direction| {
            titles(&sorted_items(merged(&rows()), Order { key, direction }))
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(window.len(), 4);
        assert_eq!(
            by(NewsSort::Title, Direction::Asc),
            ["Ação cai", "Alfa paga", "beta estável", "Zeta sobe"]
        );
        assert_eq!(
            by(NewsSort::Outlet, Direction::Asc),
            ["beta estável", "Alfa paga", "Zeta sobe", "Ação cai"]
        );
        assert_eq!(
            by(NewsSort::Outlet, Direction::Desc),
            ["Zeta sobe", "beta estável", "Alfa paga", "Ação cai"]
        );
        assert_eq!(
            by(NewsSort::PublishedAt, Direction::Asc),
            ["Alfa paga", "beta estável", "Ação cai", "Zeta sobe"]
        );
    }
}
