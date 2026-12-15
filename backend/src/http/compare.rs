//! `GET /api/v1/compare` e `GET /api/v1/compare/returns`: o comparador de
//! ativos (tabela lado a lado e curvas de rentabilidade). A regra está em
//! `domain::compare`; a busca, em `crate::compare`; o contrato, em
//! `docs/api.md`. Texto de tela (rótulos, dicas, motivos) é da tela: aqui só
//! ids e códigos estáveis.

use axum::extract::State;
use axum::Json;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::fundamentals::RatesDto;
use super::references::{CdiDto, RealRateDto};
use super::{ApiQuery, AppState, CurrentUser};
use crate::compare::{self, Column, CompareError, Curve, CurveKind, CurveRequest, Sources};
use crate::domain::asset_class::AssetClass;
use crate::domain::compare::{self as rules, Direction, Family, Group, Mark, Period, Row, Unit};
use crate::domain::portfolio::Scope;
use crate::error::{ApiError, ApiResult};
use crate::history::IndexCode;
use crate::store::Store;

/// Os índices quando a tela não diz quais.
const DEFAULT_BENCHMARKS: [IndexCode; 2] = [IndexCode::Cdi, IndexCode::Ibov];

impl From<CompareError> for ApiError {
    fn from(error: CompareError) -> Self {
        let CompareError::Invalid(message) = error;
        ApiError::validation(message)
    }
}

fn day(date: Date) -> String {
    date.format(format_description!("[year]-[month]-[day]"))
        .unwrap_or_default()
}

fn float(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

#[derive(Debug, Default, Deserialize)]
pub struct TableQuery {
    pub assets: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ReturnsQuery {
    pub assets: Option<String>,
    pub period: Option<String>,
    pub total_return: Option<bool>,
    pub align_start: Option<bool>,
    pub portfolio: Option<bool>,
    pub benchmarks: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AssetDto {
    /// A escolha como a tela mandou (`PETR4`, `KNRI11:br_reits`).
    pub key: String,
    pub symbol: String,
    pub name: String,
    pub asset_class: AssetClass,
    pub in_portfolio: bool,
    pub family: Family,
    pub currency: String,
    pub price: Option<f64>,
}

impl From<&Column> for AssetDto {
    fn from(column: &Column) -> Self {
        let subject = &column.subject;
        Self {
            key: subject.key.clone(),
            symbol: subject.symbol.clone(),
            name: subject.name.clone(),
            asset_class: subject.class,
            in_portfolio: subject.in_portfolio(),
            family: subject.family(),
            currency: column.currency.clone(),
            price: column.price.map(float),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CellDto {
    pub value: Option<f64>,
    pub text: Option<String>,
    /// Por que não há valor: um código que a tela traduz (os motivos dos
    /// fundamentos mais `not_applicable`, `no_price`, `no_price_history`,
    /// `short_history`, `no_dividend_history`, `no_sector`,
    /// `no_sector_source`, `not_tracked`).
    pub reason: Option<&'static str>,
    /// O extremo da linha, entre ativos do mesmo tipo.
    pub mark: Option<Mark>,
}

#[derive(Debug, Serialize)]
pub struct RowDto {
    pub id: Row,
    pub group: Group,
    pub unit: Unit,
    pub direction: Direction,
    /// Uma célula por ativo, na ordem de `assets`.
    pub cells: Vec<CellDto>,
}

#[derive(Debug, Serialize)]
pub struct CompareResponse {
    pub as_of: String,
    pub assets: Vec<AssetDto>,
    pub rows: Vec<RowDto>,
    /// O CDI de 12 meses e o juro real, ao lado do rendimento de 12 meses (só
    /// contexto, sem destaque).
    pub rates: RatesDto,
}

fn sources(state: &AppState) -> Sources<'_> {
    Sources {
        store: &state.store,
        history: state.history.as_ref(),
        income: state.income.as_ref(),
        quotes: state.quotes.as_ref(),
    }
}

async fn subjects(
    store: &Store,
    user: Uuid,
    list: Option<&str>,
) -> ApiResult<Vec<compare::Subject>> {
    let portfolio = store.assets(&store.person_scope(user).await?).await?;
    Ok(compare::resolve(&portfolio, list.unwrap_or_default())?)
}

pub async fn indicators(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiQuery(query): ApiQuery<TableQuery>,
) -> ApiResult<Json<CompareResponse>> {
    let now = OffsetDateTime::now_utc();
    Ok(Json(
        indicators_of(&sources(&state), user.id, &query, now).await?,
    ))
}

/// A tabela lado a lado, como a rota a monta: a conta que a tela e o MCP
/// (`compare_assets`) leem.
pub async fn indicators_of(
    sources: &Sources<'_>,
    user: Uuid,
    query: &TableQuery,
    now: OffsetDateTime,
) -> ApiResult<CompareResponse> {
    let subjects = subjects(sources.store, user, query.assets.as_deref()).await?;
    let table = compare::table(sources, &subjects, now).await?;
    let families: Vec<Family> = table.columns.iter().map(|c| c.subject.family()).collect();
    let rows = Row::ALL
        .iter()
        .filter(|row| {
            table
                .columns
                .iter()
                .any(|c| c.cells.get(row).is_some_and(compare::Cell::applies))
        })
        .map(|row| {
            let values: Vec<(Family, Option<Decimal>)> = table
                .columns
                .iter()
                .zip(&families)
                .map(|(column, family)| (*family, column.cells.get(row).and_then(|c| c.value)))
                .collect();
            let marks = rules::marks(&values, row.direction());
            let cells = table
                .columns
                .iter()
                .zip(marks)
                .map(|(column, mark)| {
                    let cell = column.cells.get(row);
                    CellDto {
                        value: cell.and_then(|c| c.value).map(float),
                        text: cell.and_then(|c| c.text.clone()),
                        reason: cell.and_then(|c| c.reason),
                        mark,
                    }
                })
                .collect();
            RowDto {
                id: *row,
                group: row.group(),
                unit: row.unit(),
                direction: row.direction(),
                cells,
            }
        })
        .collect();
    let rates = RatesDto {
        cdi_12m: sources.store.cdi_12m(table.as_of).await?.map(CdiDto::from),
        real_rate: sources.store.real_rate().await?.map(RealRateDto::from),
    };
    Ok(CompareResponse {
        as_of: day(table.as_of),
        assets: table.columns.iter().map(AssetDto::from).collect(),
        rows,
        rates,
    })
}

#[derive(Debug, Serialize)]
pub struct CurveDto {
    pub key: String,
    pub kind: &'static str,
    pub name: String,
    /// Em %, uma por data de `dates`; `null` antes de a curva existir.
    pub values: Vec<Option<f64>>,
    pub return_percent: Option<f64>,
    /// Onde a curva abre em 0%.
    pub starts_on: Option<String>,
    /// Por que não há curva: `no_price_history`, `no_series`, `no_index_data`.
    pub reason: Option<&'static str>,
    /// Os proventos entram na conta desta curva.
    pub includes_income: bool,
    /// O preço foi levado a reais pelo câmbio de cada dia.
    pub converted_to_brl: bool,
}

impl From<&Curve> for CurveDto {
    fn from(curve: &Curve) -> Self {
        Self {
            key: curve.key.clone(),
            kind: match curve.kind {
                CurveKind::Asset => "asset",
                CurveKind::Portfolio => "portfolio",
                CurveKind::Index => "index",
            },
            name: curve.name.clone(),
            values: curve.values.clone(),
            return_percent: curve.return_percent,
            starts_on: curve.starts_on.map(day),
            reason: curve.reason,
            includes_income: curve.includes_income,
            converted_to_brl: curve.converted,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ReturnsResponse {
    pub period: &'static str,
    pub total_return: bool,
    pub align_start: bool,
    pub from: String,
    pub to: String,
    pub dates: Vec<String>,
    pub series: Vec<CurveDto>,
}

fn benchmarks(list: Option<&str>) -> ApiResult<Vec<IndexCode>> {
    let Some(list) = list else {
        return Ok(DEFAULT_BENCHMARKS.to_vec());
    };
    let mut codes: Vec<IndexCode> = Vec::new();
    for item in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let code = match IndexCode::parse(item) {
            Some(code @ (IndexCode::Cdi | IndexCode::Ibov)) => code,
            _ => {
                return Err(ApiError::validation(format!(
                    "Indice desconhecido: {item}. Use cdi ou ibov."
                )))
            }
        };
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    Ok(codes)
}

impl ReturnsQuery {
    /// O pedido das curvas, com os padrões da tela: 12 meses, sem proventos,
    /// sem igualar o início, com a carteira e com o CDI e o Ibovespa.
    pub fn curve_request(&self) -> ApiResult<CurveRequest> {
        let period = match self.period.as_deref().map(str::trim) {
            None | Some("") => Period::TwelveMonths,
            Some(value) => Period::parse(value).ok_or_else(|| {
                ApiError::validation("O periodo precisa ser 1m, 3m, 6m, ytd, 12m, 3y, 5y ou max.")
            })?,
        };
        Ok(CurveRequest {
            period,
            total_return: self.total_return.unwrap_or(false),
            align_start: self.align_start.unwrap_or(false),
            portfolio: self.portfolio.unwrap_or(true),
            benchmarks: benchmarks(self.benchmarks.as_deref())?,
        })
    }
}

pub async fn returns(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<ReturnsQuery>,
) -> ApiResult<Json<ReturnsResponse>> {
    let now = OffsetDateTime::now_utc();
    Ok(Json(
        returns_of(&sources(&state), user.id, &scope, &query, now).await?,
    ))
}

/// As curvas de rentabilidade, como a rota as monta: a conta que a tela e o
/// MCP (`compare_assets`) leem. A carteira das curvas é a do alcance.
pub async fn returns_of(
    sources: &Sources<'_>,
    user: Uuid,
    scope: &Scope,
    query: &ReturnsQuery,
    now: OffsetDateTime,
) -> ApiResult<ReturnsResponse> {
    let request = query.curve_request()?;
    let subjects = subjects(sources.store, user, query.assets.as_deref()).await?;
    let curves = compare::curves(sources, scope, &subjects, &request, now).await?;
    Ok(ReturnsResponse {
        period: curves.period.as_str(),
        total_return: request.total_return,
        align_start: request.align_start,
        from: day(curves.from),
        to: day(curves.to),
        dates: curves.dates.iter().map(|d| day(*d)).collect(),
        series: curves.curves.iter().map(CurveDto::from).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmarks_default_to_cdi_and_ibov() {
        assert_eq!(benchmarks(None).unwrap(), DEFAULT_BENCHMARKS);
        assert_eq!(
            benchmarks(Some("ibov, cdi,cdi,")).unwrap(),
            vec![IndexCode::Ibov, IndexCode::Cdi]
        );
        assert!(benchmarks(Some("")).unwrap().is_empty());
        assert!(benchmarks(Some("ipca")).is_err());
        assert!(benchmarks(Some("ifix")).is_err());
    }
}
