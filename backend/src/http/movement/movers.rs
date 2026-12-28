//! `GET /market/movers`: as maiores altas e baixas do último pregão com leitura. A
//! leitura e o momento do dia são os de `GET /market/movements`; aqui só se escolhe
//! e se ordena.
//!
//! O corte é pelo volume **normal** do papel, não pelo do dia: sem ele, a lista seria
//! de papéis de poucos negócios, em que um só muda o preço.

use std::cmp::Ordering;
use std::collections::HashSet;

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use super::{iso_date, moment, owned, percent, SessionStateDto};
use crate::domain::portfolio::Scope;
use crate::error::{ApiError, ApiResult};
use crate::http::{ApiQuery, AppState, CurrentUser};
use crate::store::movement::read::MoverRow;

const DEFAULT_LIMIT: usize = 3;
const MAX_LIMIT: usize = 10;
/// O volume normal de um papel que muita gente negocia, em reais por pregão.
const DEFAULT_VOLUME: u32 = 1_000_000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoversQuery {
    /// Quantos de cada lado.
    pub limit: Option<usize>,
    pub min_normal_volume: Option<u32>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MoverDto {
    pub symbol: String,
    pub name: String,
    pub kind: String,
    pub change_percent: f64,
    pub normal_volume: f64,
    pub in_portfolio: bool,
    pub followed: bool,
}

#[derive(Debug, Serialize)]
pub struct MoversDto {
    /// `null` antes da primeira leitura.
    #[serde(with = "iso_date::option")]
    pub session: Option<Date>,
    pub session_state: SessionStateDto,
    pub min_normal_volume: u32,
    /// Quantos papéis negociaram no pregão e passaram no corte.
    pub papers: usize,
    /// Da maior alta para a menor, e da maior baixa para a menor.
    pub up: Vec<MoverDto>,
    pub down: Vec<MoverDto>,
}

/// As `limit` maiores altas e as `limit` maiores baixas; o empate, pelo código. Quem
/// ficou no zero não é nem uma coisa nem outra.
fn extremes(rows: Vec<MoverDto>, limit: usize) -> (Vec<MoverDto>, Vec<MoverDto>) {
    let (mut up, rest): (Vec<_>, Vec<_>) =
        rows.into_iter().partition(|row| row.change_percent > 0.0);
    let mut down: Vec<_> = rest
        .into_iter()
        .filter(|row| row.change_percent < 0.0)
        .collect();
    let largest = |a: &MoverDto, b: &MoverDto| -> Ordering {
        let size = |row: &MoverDto| row.change_percent.abs();
        size(b)
            .total_cmp(&size(a))
            .then_with(|| a.symbol.cmp(&b.symbol))
    };
    up.sort_by(largest);
    down.sort_by(largest);
    up.truncate(limit);
    down.truncate(limit);
    (up, down)
}

pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<MoversQuery>,
) -> ApiResult<Json<MoversDto>> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::validation(format!(
            "limit vai de 1 a {MAX_LIMIT}."
        )));
    }
    let store = &state.store;
    let (session_state, _) = moment(store, OffsetDateTime::now_utc()).await?;
    let mut out = MoversDto {
        session: session_state.last_session,
        session_state,
        min_normal_volume: query.min_normal_volume.unwrap_or(DEFAULT_VOLUME),
        papers: 0,
        up: Vec::new(),
        down: Vec::new(),
    };
    let Some(session) = out.session else {
        return Ok(Json(out));
    };
    let rows = store
        .movement_movers(session, f64::from(out.min_normal_volume))
        .await?;
    out.papers = rows.len();
    let held = owned(store, &scope).await?.covered;
    let follows = store.market_follows(user.id).await?;
    let followed: HashSet<String> = follows.into_iter().map(|(symbol, _)| symbol).collect();
    let mover = |row: MoverRow| {
        Some(MoverDto {
            change_percent: percent(row.change)?,
            normal_volume: row.usual_value,
            in_portfolio: held.contains_key(&row.symbol),
            followed: followed.contains(&row.symbol),
            symbol: row.symbol,
            name: row.name,
            kind: row.kind,
        })
    };
    let rows = rows.into_iter().filter_map(mover).collect();
    (out.up, out.down) = extremes(rows, limit);
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_of_each_side_and_the_tie_by_the_symbol() {
        let row = |symbol: &str, change_percent| MoverDto {
            symbol: symbol.to_owned(),
            name: symbol.to_owned(),
            kind: "stock".to_owned(),
            change_percent,
            normal_volume: 2e6,
            in_portfolio: false,
            followed: false,
        };
        let rows = vec![
            row("NOVA3", 2.5),
            row("BETA3", 2.5),
            row("FORT3", 9.0),
            row("DELT3", 0.0),
            row("FAKE11", -1.0),
            row("GAMA11", -4.0),
        ];
        let symbols = |list: &[MoverDto]| {
            let symbols = list.iter().map(|row| row.symbol.clone());
            symbols.collect::<Vec<_>>()
        };
        let (up, down) = extremes(rows.clone(), 2);
        assert_eq!(symbols(&up), ["FORT3", "BETA3"]);
        assert_eq!(symbols(&down), ["GAMA11", "FAKE11"]);
        let (up, down) = extremes(rows, 10);
        assert_eq!(symbols(&up), ["FORT3", "BETA3", "NOVA3"]);
        assert_eq!(down.len(), 2);
        assert_eq!(extremes(Vec::new(), 3), (Vec::new(), Vec::new()));
    }
}
