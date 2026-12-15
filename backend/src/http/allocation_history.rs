//! `GET /api/v1/history/allocation`: a fatia de cada classe e de cada ativo no
//! fim de cada mês, com a meta que valia no mês. A conta está em
//! `domain::allocation_history`; o método, em `docs/painel.md`. Em "Todas",
//! a soma das carteiras e nenhuma meta (cada carteira tem as suas).

use std::collections::{HashMap, HashSet};

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::decimal_out;
use super::{ApiQuery, AppState};
use crate::domain::allocation::Targets;
use crate::domain::allocation_history::{self, AllocationPoint};
use crate::domain::performance::Period;
use crate::domain::portfolio::Scope;
use crate::error::{ApiError, ApiResult};
use crate::performance::local_date;
use crate::store::{Asset, Store, StoreError};

#[derive(Debug, Deserialize)]
pub struct AllocationQuery {
    period: Option<String>,
    step: Option<String>,
}

/// O período pedido (`month`, `ytd`, `12m`, `2y`, `5y` ou `all`); sem ele, 12
/// meses. A mesma regra na rota e no MCP (`get_composition`).
pub fn parse_period(raw: Option<&str>) -> ApiResult<Period> {
    match raw.map(str::trim) {
        None | Some("") => Ok(Period::TwelveMonths),
        Some(value) => Period::parse(value).ok_or_else(|| {
            ApiError::validation("O periodo precisa ser month, ytd, 12m, 2y, 5y ou all.")
        }),
    }
}

fn period(query: &AllocationQuery) -> ApiResult<Period> {
    parse_period(query.period.as_deref())
}

/// Só há um passo: o fim de cada mês. O parâmetro existe para o contrato poder
/// crescer sem mudar a rota.
fn check_step(query: &AllocationQuery) -> ApiResult<()> {
    match query.step.as_deref().map(str::trim) {
        None | Some("" | "month") => Ok(()),
        Some(_) => Err(ApiError::validation("O passo precisa ser month.")),
    }
}

fn day(date: Date) -> String {
    date.format(format_description!("[year]-[month]-[day]"))
        .unwrap_or_default()
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ClassShareDto {
    asset_class: &'static str,
    /// A fatia da classe na carteira do mês, em % (0–100).
    #[serde(with = "decimal_out")]
    percent: Decimal,
    /// A meta da classe no mês, em %; 0 = sem meta.
    #[serde(with = "decimal_out")]
    target_percent: Decimal,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct AssetShareDto {
    asset_id: Uuid,
    /// A fatia do ativo na carteira do mês, em % (0–100).
    #[serde(with = "decimal_out")]
    percent: Decimal,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PointDto {
    /// O último dia com foto do mês.
    date: String,
    classes: Vec<ClassShareDto>,
    assets: Vec<AssetShareDto>,
}

impl From<&AllocationPoint> for PointDto {
    fn from(point: &AllocationPoint) -> Self {
        Self {
            date: day(point.date),
            classes: point
                .classes
                .iter()
                .map(|c| ClassShareDto {
                    asset_class: c.asset_class.as_str(),
                    percent: c.percent,
                    target_percent: c.target_percent,
                })
                .collect(),
            assets: point
                .assets
                .iter()
                .map(|a| AssetShareDto {
                    asset_id: a.asset_id,
                    percent: a.percent,
                })
                .collect(),
        }
    }
}

/// Quem é cada ativo que aparece nos pontos, pelo cadastro de hoje.
#[derive(Debug, Serialize, PartialEq)]
pub struct HistoryAssetDto {
    asset_id: Uuid,
    /// `null` na renda fixa por valor.
    symbol: Option<String>,
    name: String,
    /// A classe de hoje: a foto não guarda a do dia.
    asset_class: &'static str,
}

#[derive(Debug, Serialize)]
pub struct AllocationHistoryResponse {
    period: &'static str,
    step: &'static str,
    /// Desde quando as metas estão registradas; antes disso, cada mês compara
    /// com a meta de hoje. `null` sem nenhuma meta gravada.
    targets_recorded_from: Option<String>,
    /// `false` em "Todas" com mais de uma carteira: lá não há meta (cada
    /// carteira tem a sua), e `target_percent` vem zero.
    has_targets: bool,
    assets: Vec<HistoryAssetDto>,
    points: Vec<PointDto>,
}

/// A distribuição de cada fim de mês do alcance, como a rota a monta: os
/// pontos, os ativos que aparecem neles (pelo cadastro de hoje), desde quando
/// as metas estão registradas e se o alcance tem meta. O MCP
/// (`get_composition`) lê a mesma conta.
pub struct AllocationHistory {
    /// O primeiro dia em que as metas estão registradas; antes dele, cada mês
    /// compara com a meta de hoje. `None` sem nenhuma meta gravada.
    pub targets_recorded_from: Option<Date>,
    /// `false` em "Todas" com mais de uma carteira: lá não há meta.
    pub has_targets: bool,
    /// Os ativos que aparecem nos pontos, pelo cadastro de hoje.
    pub assets: Vec<Asset>,
    pub points: Vec<AllocationPoint>,
}

/// A distribuição de cada fim de mês do alcance no período que termina em
/// `today`. Em "Todas" com mais de uma carteira não há meta: só a distribuição
/// real.
pub async fn load(
    store: &Store,
    scope: &Scope,
    period: Period,
    today: Date,
) -> Result<AllocationHistory, StoreError> {
    // "Tudo" não tem base; os outros períodos medem do fim do mês da base em diante.
    let from = (period != Period::All).then(|| period.start(today, today));
    let months = store.month_end_positions(scope, from).await?;
    let assets = store.assets(scope).await?;
    let (versions, current) = match scope.single() {
        Some(portfolio) => (
            store.goal_versions(portfolio).await?,
            store.goals(portfolio).await?,
        ),
        None => (Vec::new(), Targets::default()),
    };

    let classes_of: HashMap<_, _> = assets.iter().map(|a| (a.id, a.asset_class)).collect();
    let points = allocation_history::history(&months, &classes_of, &versions, current);
    let shown: HashSet<Uuid> = points
        .iter()
        .flat_map(|p| p.assets.iter().map(|a| a.asset_id))
        .collect();
    Ok(AllocationHistory {
        targets_recorded_from: versions.first().map(|v| v.from),
        has_targets: scope.single().is_some(),
        assets: assets
            .into_iter()
            .filter(|a| shown.contains(&a.id))
            .collect(),
        points,
    })
}

/// A distribuição de cada fim de mês do alcance (`load`).
pub async fn show(
    State(state): State<AppState>,
    scope: Scope,
    ApiQuery(query): ApiQuery<AllocationQuery>,
) -> ApiResult<Json<AllocationHistoryResponse>> {
    let period = period(&query)?;
    check_step(&query)?;
    let today = local_date(OffsetDateTime::now_utc());
    let history = load(&state.store, &scope, period, today).await?;
    let catalog = history
        .assets
        .into_iter()
        .map(|a| HistoryAssetDto {
            asset_id: a.id,
            symbol: a.symbol,
            name: a.display_name,
            asset_class: a.asset_class.as_str(),
        })
        .collect();
    Ok(Json(AllocationHistoryResponse {
        period: period.as_str(),
        step: "month",
        targets_recorded_from: history.targets_recorded_from.map(day),
        has_targets: history.has_targets,
        assets: catalog,
        points: history.points.iter().map(PointDto::from).collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(period: Option<&str>, step: Option<&str>) -> AllocationQuery {
        AllocationQuery {
            period: period.map(str::to_owned),
            step: step.map(str::to_owned),
        }
    }

    #[test]
    fn the_period_defaults_to_twelve_months_and_rejects_unknown_ones() {
        assert_eq!(period(&query(None, None)).unwrap(), Period::TwelveMonths);
        assert_eq!(
            period(&query(Some(" "), None)).unwrap(),
            Period::TwelveMonths
        );
        assert_eq!(period(&query(Some("all"), None)).unwrap(), Period::All);
        assert_eq!(period(&query(Some("2y"), None)).unwrap(), Period::TwoYears);
        assert!(period(&query(Some("7d"), None)).is_err());
    }

    #[test]
    fn the_only_step_is_the_month() {
        assert!(check_step(&query(None, None)).is_ok());
        assert!(check_step(&query(None, Some("month"))).is_ok());
        assert!(check_step(&query(None, Some("week"))).is_err());
    }
}
