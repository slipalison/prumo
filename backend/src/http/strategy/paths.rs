//! `POST /plans/paths`: o mesmo valor em cada caminho, numa chamada só (o
//! painel "O mesmo valor em cada caminho" do Aportar). Cada caminho é o
//! plano de sempre do motor, por aquela estratégia, com o efeito na meta da
//! carteira e na renda; nada é gravado.

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::super::dto::{decimal, decimal_out};
use super::super::handlers::non_negative;
use super::super::portfolios::WritablePortfolio;
use super::super::{ApiJson, AppState, CurrentUser};
use super::board::path_list;
use super::{bought, checked_shares, goal_effect, GoalEffectDto, ShareRequest, StrategyDto};
use crate::domain::portfolio::Scope;
use crate::error::ApiResult;

/// O valor e, se a pessoa montou, o direcionado sob medida.
#[derive(Debug, Deserialize)]
pub struct PathsRequest {
    #[serde(deserialize_with = "decimal")]
    pub amount: Decimal,
    #[serde(default)]
    pub mix: Option<Vec<ShareRequest>>,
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
    /// por classe com meta ou valor e o sob medida.
    paths: Vec<PathPlanDto>,
}

pub async fn paths(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<PathsRequest>,
) -> ApiResult<Json<PathsDto>> {
    let amount = non_negative("O valor do aporte", body.amount)?;
    let mix = body.mix.map(checked_shares).transpose()?;
    let now = time::OffsetDateTime::now_utc();
    let loaded = crate::strategy::load(&state.store, user.id, &Scope::One(portfolio), now).await?;
    let book = &loaded.book;
    let paths = path_list(book, &[], mix, None)
        .into_iter()
        .map(|(strategy, custom)| {
            let plan = book.plan(&strategy, amount);
            let once = bought(book, &plan);
            PathPlanDto {
                strategy: StrategyDto::of(&strategy, None),
                custom,
                goal_effect: goal_effect(&loaded, &strategy, &once, plan.unallocated),
            }
        })
        .collect();
    Ok(Json(PathsDto { amount, paths }))
}
