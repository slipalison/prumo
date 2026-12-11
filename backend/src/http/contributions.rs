//! `GET /api/v1/contributions`: o histórico de aportes do alcance, do mais
//! novo para o mais velho, ou na ordem pedida (`sort` e `direction`), sempre
//! ordenado antes do teto de [`CONTRIBUTIONS_SHOWN`]. O registro do aporte
//! (`POST`) mora em `handlers`.

use std::collections::HashMap;

use axum::extract::State;
use axum::Json;
use serde::Deserialize;

use super::dto::ContributionDto;
use super::{ApiQuery, AppState, CurrentUser};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::sorting::{lookup, sorted, Direction, KeyEntry, Order, TextKey};
use crate::error::ApiResult;
use crate::store::{Contribution, CONTRIBUTIONS_SHOWN};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContributionsQuery {
    /// `created_at`, `invested` ou `portfolio`.
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

/// Por onde o histórico ordena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContributionSort {
    CreatedAt,
    /// A soma dos itens (o `invested` da resposta).
    Invested,
    /// O nome da carteira do aporte.
    Portfolio,
}

const CONTRIBUTION_KEYS: [KeyEntry<ContributionSort>; 3] = [
    ("created_at", ContributionSort::CreatedAt, Direction::Desc),
    ("invested", ContributionSort::Invested, Direction::Desc),
    ("portfolio", ContributionSort::Portfolio, Direction::Asc),
];

/// Os aportes na ordem pedida; o empate fica na ordem em que vieram (do
/// mais novo, `created_at desc, id`).
fn sorted_contributions(
    list: Vec<Contribution>,
    order: Order<ContributionSort>,
    names: &HashMap<PortfolioId, String>,
) -> Vec<Contribution> {
    let direction = order.direction;
    match order.key {
        ContributionSort::CreatedAt => sorted(list, direction, |c| Some(c.created_at)),
        ContributionSort::Invested => sorted(list, direction, |c| {
            Some(
                c.items
                    .iter()
                    .map(|i| i.value)
                    .sum::<rust_decimal::Decimal>(),
            )
        }),
        ContributionSort::Portfolio => sorted(list, direction, |c| {
            names
                .get(&c.portfolio_id)
                .and_then(|name| TextKey::of(name))
        }),
    }
}

/// `GET /contributions?sort=&direction=`.
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<ContributionsQuery>,
) -> ApiResult<Json<Vec<ContributionDto>>> {
    let order =
        super::sorting::requested(query.sort.as_deref(), query.direction.as_deref(), |key| {
            lookup(&CONTRIBUTION_KEYS, key)
        })?;
    let list = match order {
        None => {
            state
                .store
                .contributions(&scope, Some(CONTRIBUTIONS_SHOWN))
                .await?
        }
        Some(order) => {
            let names: HashMap<PortfolioId, String> = if order.key == ContributionSort::Portfolio {
                state
                    .store
                    .portfolios(user.id)
                    .await?
                    .into_iter()
                    .map(|p| (p.id, p.name))
                    .collect()
            } else {
                HashMap::new()
            };
            let all = state.store.contributions(&scope, None).await?;
            let mut list = sorted_contributions(all, order, &names);
            list.truncate(usize::try_from(CONTRIBUTIONS_SHOWN).unwrap_or(usize::MAX));
            list
        }
    };
    Ok(Json(list.iter().map(ContributionDto::from).collect()))
}
