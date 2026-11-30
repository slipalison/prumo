//! `GET /api/v1/news`: as manchetes dos ativos (título, veículo, data e link),
//! e `GET /api/v1/fii/magic-number`: os números de mercado que a conta do
//! "número mágico" do FII precisa (preço, último rendimento por cota e quantas
//! cotas a pessoa tem). Os dois olham a carteira do prefixo (em "Todas", a
//! união; sem prefixo, a carteira 1). Só leem o banco: nenhuma requisição espera a fonte. A
//! regra de ligar a manchete ao ativo está em `domain::news`; o contrato, em
//! `docs/api.md`.

use std::collections::BTreeSet;

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, Duration, OffsetDateTime};

use super::dto::decimal_out;
use super::{ApiQuery, AppState};
use crate::domain::asset_class::Market;
use crate::domain::news::clean_symbol;
use crate::domain::portfolio::Scope;
use crate::error::{ApiError, ApiResult};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// Sem `days` na consulta: os últimos 30 dias.
const DEFAULT_DAYS: i64 = 30;
const MAX_DAYS: i64 = 90;
const DEFAULT_LIMIT: i64 = 100;
const MAX_LIMIT: i64 = 200;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsQuery {
    /// Um ticker; sem ele, os de todos os ativos da B3 da carteira (em
    /// "Todas", de todas).
    pub symbol: Option<String>,
    pub days: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct NewsItemDto {
    #[serde(with = "time::serde::rfc3339")]
    pub published_at: OffsetDateTime,
    /// A manchete, sem o nome do veículo.
    pub title: String,
    pub outlet: Option<String>,
    /// A matéria, em outro site: abre fora do app.
    pub url: String,
    /// Os tickers da consulta que a manchete cita.
    pub symbols: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct NewsDto {
    pub days: i64,
    /// A busca mais velha entre os tickers (quando a fonte foi conferida);
    /// `null` se nunca foi.
    #[serde(with = "time::serde::rfc3339::option")]
    pub updated: Option<OffsetDateTime>,
    pub items: Vec<NewsItemDto>,
}

pub async fn list(
    State(state): State<AppState>,
    scope: Scope,
    ApiQuery(query): ApiQuery<NewsQuery>,
) -> ApiResult<Json<NewsDto>> {
    let days = query.days.unwrap_or(DEFAULT_DAYS);
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_DAYS).contains(&days) || !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::validation(format!(
            "days vai de 1 a {MAX_DAYS} e limit, de 1 a {MAX_LIMIT}."
        )));
    }
    let symbols: Vec<String> = match &query.symbol {
        Some(symbol) => vec![clean_symbol(symbol).ok_or_else(|| {
            ApiError::validation("symbol precisa ser um ticker (letras e digitos).")
        })?],
        None => {
            let held: BTreeSet<String> = state
                .store
                .assets(&scope)
                .await?
                .iter()
                .filter(|a| a.market() == Market::B3)
                .filter_map(|a| clean_symbol(a.symbol.as_deref()?))
                .collect();
            held.into_iter().collect()
        }
    };
    let now = OffsetDateTime::now_utc();
    let rows = state
        .store
        .news_for(&symbols, now - Duration::days(days), limit)
        .await?;
    // A mesma matéria que cita dois tickers é uma linha só, com os dois.
    let mut items: Vec<NewsItemDto> = Vec::new();
    for row in rows {
        match items
            .iter_mut()
            .find(|i| i.url == row.url && i.published_at == row.published_at)
        {
            Some(existing) => existing.symbols.push(row.symbol),
            None => items.push(NewsItemDto {
                published_at: row.published_at,
                title: row.title,
                outlet: row.outlet,
                url: row.url,
                symbols: vec![row.symbol],
            }),
        }
    }
    for item in &mut items {
        item.symbols.sort();
    }
    let updated = state.store.news_freshness(&symbols).await?;
    Ok(Json(NewsDto {
        days,
        updated,
        items,
    }))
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
    let symbol = clean_symbol(&query.symbol)
        .ok_or_else(|| ApiError::validation("symbol precisa ser um ticker (letras e digitos)."))?;
    let quoted = Market::B3
        .quote_symbol(&symbol)
        .ok_or_else(|| ApiError::validation("symbol sem cotacao."))?;
    let pair = [quoted.clone()];
    let quote = state.store.quotes(&pair).await?.remove(&quoted);
    let dividends = state.store.dividend_cache(&pair).await?.remove(&quoted);
    let last = dividends
        .filter(|d| d.currency == "BRL")
        .and_then(|d| d.events.into_iter().max_by_key(|e| e.ex_date))
        .filter(|e| e.amount > Decimal::ZERO);
    let owned = state
        .store
        .assets(&scope)
        .await?
        .into_iter()
        .filter(|a| a.market() == Market::B3)
        .filter(|a| a.symbol.as_deref().and_then(clean_symbol).as_deref() == Some(symbol.as_str()))
        .map(|a| a.quantity)
        .reduce(|a, b| a + b);
    Ok(Json(MagicNumberDto {
        symbol,
        price: quote
            .as_ref()
            .filter(|q| q.currency == "BRL")
            .map(|q| q.price),
        price_at: quote.as_ref().map(|q| q.traded_at.unwrap_or(q.fetched_at)),
        last_yield: last.as_ref().map(|e| e.amount),
        last_yield_ex_date: last.map(|e| e.ex_date),
        owned,
    }))
}
