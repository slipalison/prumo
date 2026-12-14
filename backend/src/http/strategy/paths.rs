//! `POST /plans/paths`: o mesmo valor em cada caminho, numa chamada só (o
//! painel "O mesmo valor em cada caminho" do Aportar). Cada caminho é o
//! plano de sempre do motor, por aquela estratégia, com o efeito na meta da
//! carteira e na renda; nada é gravado. A cesta pelos seus critérios entra
//! como um caminho (antes do sob medida, como no quadro de Estratégias): só
//! os membros que já estão na carteira recebem.

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::super::dto::{decimal, decimal_out};
use super::super::handlers::non_negative;
use super::super::portfolios::WritablePortfolio;
use super::super::{ApiJson, AppState, CurrentUser};
use super::basket;
use super::board::{default_basket, path_list};
use super::{
    bought, checked_shares, goal_effect, income_flag, objective_in_reach, GoalEffectDto,
    ShareRequest, StrategyDto,
};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::strategy::{Book, Strategy};
use crate::error::{ApiError, ApiResult};
use crate::store::Store;
use crate::strategy::Loaded;

/// O valor e, se a pessoa montou, o direcionado sob medida, as classes da
/// cesta (sem elas, as que servem à cesta e têm meta ou valor, pela meta) e
/// o objetivo do aporte (num objetivo de renda, quem não paga provento fica
/// fora de todo caminho e da cesta).
#[derive(Debug, Deserialize)]
pub struct PathsRequest {
    #[serde(deserialize_with = "decimal")]
    pub amount: Decimal,
    #[serde(default)]
    pub mix: Option<Vec<ShareRequest>>,
    #[serde(default)]
    pub basket: Option<Vec<ShareRequest>>,
    #[serde(default)]
    pub objective_id: Option<Uuid>,
}

/// O plano de um caminho para o valor.
#[derive(Debug, Serialize)]
pub struct PathPlanDto {
    strategy: StrategyDto,
    /// O sob medida (`mix`).
    custom: bool,
    goal_effect: GoalEffectDto,
}

#[derive(Debug, Serialize)]
pub struct PathsDto {
    #[serde(with = "decimal_out")]
    amount: Decimal,
    /// Na ordem fixa do quadro de Estratégias: o balanceado, um direcionado
    /// por classe com meta ou valor, a cesta e o sob medida.
    paths: Vec<PathPlanDto>,
}

/// O plano de `strategy` no `book` (o da cesta tem os membros de fora, com
/// valor zero e fora do motor), lido contra a carteira de verdade.
fn path_plan(
    loaded: &Loaded,
    book: &Book,
    strategy: &Strategy,
    custom: bool,
    amount: Decimal,
) -> PathPlanDto {
    let plan = book.plan(strategy, amount);
    let once = bought(&loaded.book, &plan);
    PathPlanDto {
        strategy: StrategyDto::of(strategy, None),
        custom,
        goal_effect: goal_effect(loaded, strategy, &once, plan.unallocated),
    }
}

pub async fn paths(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<PathsRequest>,
) -> ApiResult<Json<PathsDto>> {
    Ok(Json(
        same_amount(&state.store, user.id, portfolio, body).await?,
    ))
}

/// O mesmo valor em cada caminho de uma carteira: a conta da rota, que o
/// assistente também usa pelo MCP (`compare_paths`).
pub async fn same_amount(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    body: PathsRequest,
) -> ApiResult<PathsDto> {
    let amount = non_negative("O valor do aporte", body.amount)?;
    let mix = body.mix.map(checked_shares).transpose()?;
    let chosen_basket = body.basket.map(checked_shares).transpose()?;
    if let Some(id) = body.objective_id {
        if !objective_in_reach(store, user, portfolio, id).await? {
            return Err(ApiError::not_found());
        }
    }
    let now = time::OffsetDateTime::now_utc();
    let loaded = crate::strategy::load(store, user, &Scope::One(portfolio), now).await?;
    // No objetivo de renda, quem não paga provento fica fora de todo caminho.
    let income = income_flag(store, user, portfolio, body.objective_id).await?;
    let loaded = if income { loaded.for_income() } else { loaded };
    let book = &loaded.book;
    let mut paths: Vec<PathPlanDto> = path_list(book, &[], mix, None)
        .into_iter()
        .map(|(strategy, custom)| path_plan(&loaded, book, &strategy, custom, amount))
        .collect();
    if let Some(shares) = chosen_basket.or_else(|| default_basket(book)) {
        let resolved =
            basket::resolve(store, user, &loaded, basket::unresolved(shares), income).await?;
        let entry = path_plan(
            &loaded,
            resolved.book(&loaded),
            &resolved.strategy,
            false,
            amount,
        );
        let at = paths.iter().position(|p| p.custom).unwrap_or(paths.len());
        paths.insert(at, entry);
    }
    Ok(PathsDto { amount, paths })
}
