//! Carteiras: o prefixo `/api/v1/portfolios/{pid|all}/…`, os extratores
//! [`Scope`] e [`WritablePortfolio`] e a lista `GET /portfolios`. Contrato em
//! `docs/api.md`, "Carteiras".
//!
//! Duas peças:
//! - [`rewrite_prefix`], ANTES do roteamento: tira o prefixo do caminho e
//!   guarda o [`Selector`] nas extensions. Nenhuma rota muda (`nest` quebraria
//!   os extratores de caminho) e a rota sem prefixo é a carteira 1, para sempre.
//! - [`guard`], DEPOIS do roteamento (sabe a rota pelo `MatchedPath`): rota da
//!   pessoa com prefixo é 404; carteira de outra pessoa é 404; `all` fora das
//!   rotas de leitura de "Todas" é 422 `portfolio_required`. Passando, põe o
//!   [`Scope`] (e a pessoa) nas extensions. Vale para todo handler, inclusive o
//!   que ainda filtra `user_id`: nenhum prefixo chega a ele sem ser conferido.

use axum::extract::{FromRequestParts, MatchedPath, OriginalUri, Request, State};
use axum::http::request::Parts;
use axum::http::uri::PathAndQuery;
use axum::http::{Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde::Serialize;
use uuid::Uuid;

use super::{AppState, CurrentUser};
use crate::domain::portfolio::{split_prefix, PortfolioId, Scope, Selector};
use crate::error::{ApiError, ApiResult};

/// Rotas da pessoa (ou do mercado): não aceitam prefixo de carteira. As que
/// marcam "está na carteira" olham a união das carteiras da pessoa. Caminho
/// como o roteador o registra, sem `/api/v1`.
pub const PERSON_ROUTES: &[&str] = &[
    "/info",
    "/me",
    "/portfolios",
    "/symbols",
    "/quotes/refresh",
    "/checklists/{checklist}/questions",
    "/checklists/{checklist}/reset",
    "/checklist-questions/{id}",
    "/income/auto",
    "/alerts",
    "/alerts/telegram",
    "/alerts/test",
    "/fundamentals",
    "/fundamentals/history",
    "/fundamentals/holding",
    "/funds/{symbol}/properties",
    "/compare",
    "/market/screen",
    "/market/assets/{symbol}",
    "/market/assets/{symbol}/fundamentals",
    "/market/follows",
    "/market/follows/{symbol}",
    "/market/screens",
    "/market/screens/{id}",
    "/icons",
    "/icons/{symbol}",
    // A corretora → carteira da importação da B3 é da pessoa (o extrato é do CPF).
    "/imports/b3/institutions",
    "/taxpayers",
    "/taxpayers/{id}",
];

/// O que "Todas" aceita (método, rota): a leitura da soma das carteiras, os
/// objetivos de "Todas" (resposta 5 do dono: `portfolio_id` nulo) e o IR, que
/// em `all` é o do titular "Eu". O resto, com `all`, é 422
/// `portfolio_required`. `HEAD` vale como `GET`.
pub const ALL_ROUTES: &[(&str, &str)] = &[
    ("GET", "/portfolio"),
    ("GET", "/portfolio/stream"),
    ("GET", "/portfolio/month"),
    ("GET", "/portfolio/day-reference"),
    ("GET", "/assets/{id}/references"),
    ("GET", "/contributions"),
    ("GET", "/transactions"),
    ("GET", "/income"),
    ("GET", "/income/summary"),
    ("GET", "/income/yield-on-cost"),
    ("GET", "/income/projection"),
    ("GET", "/income/history"),
    ("GET", "/income/typical-months"),
    ("GET", "/income/heatmap"),
    ("GET", "/income/goal"),
    ("PUT", "/income/goal"),
    ("DELETE", "/income/goal"),
    ("GET", "/cash"),
    ("GET", "/analysis"),
    // As regras de "Todas" são as da carteira 1; em "Todas" o `PUT` só muda o
    // Bazin e os prêmios dos FIIs, que são da pessoa (regra é 422).
    ("GET", "/analysis/rules"),
    ("PUT", "/analysis/rules"),
    ("GET", "/health"),
    ("GET", "/history/net-worth"),
    ("GET", "/history/allocation"),
    ("GET", "/performance"),
    ("GET", "/performance/classes"),
    ("GET", "/performance/attribution"),
    ("GET", "/risk"),
    ("GET", "/risk/diversification"),
    ("GET", "/agenda"),
    ("GET", "/agenda/unusual-income"),
    ("GET", "/results"),
    ("GET", "/compare/returns"),
    // Sem símbolo: as notícias dos papéis do alcance (em "Todas", a união).
    ("GET", "/news"),
    ("GET", "/fii/magic-number"),
    ("GET", "/objectives"),
    ("POST", "/objectives"),
    ("POST", "/objectives/impact"),
    ("PATCH", "/objectives/{id}"),
    ("DELETE", "/objectives/{id}"),
    ("GET", "/tax/months"),
    ("GET", "/tax/irpf/{year}"),
    ("GET", "/tax/irpf/{year}/program"),
    ("POST", "/tax/darfs/{year}/{month}/paid"),
    ("DELETE", "/tax/darfs/{year}/{month}/paid"),
    ("GET", "/tax/darfs/{year}/{month}/late"),
    ("PUT", "/tax/withholding/{year}/{month}"),
    ("DELETE", "/tax/withholding/{year}/{month}"),
    ("GET", "/tax/rules/{year}"),
    ("GET", "/tax/carryforward"),
    ("PUT", "/tax/carryforward"),
];

/// `all` numa rota que precisa de uma carteira só.
pub fn portfolio_required() -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "portfolio_required",
        title: "Escolha uma carteira",
        detail: "Esta operacao vale para uma carteira so, nao para todas.".to_owned(),
    }
}

/// O prefixo que veio no caminho, guardado pelo [`rewrite_prefix`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortfolioPrefix(pub Selector);

/// Tira `/api/v1/portfolios/{pid}` do caminho antes do roteamento. `pid` que
/// não é `all` nem uuid é 404 aqui mesmo.
pub async fn rewrite_prefix(mut request: Request, next: Next) -> Response {
    let Some(split) = split_prefix(request.uri().path()) else {
        return next.run(request).await;
    };
    let Ok((selector, path)) = split else {
        return ApiError::not_found().into_response();
    };
    let original = request.uri().clone();
    let path_and_query = match original.query() {
        Some(query) => format!("{path}?{query}"),
        None => path,
    };
    let mut parts = original.clone().into_parts();
    parts.path_and_query = match PathAndQuery::try_from(path_and_query) {
        Ok(pq) => Some(pq),
        Err(_) => return ApiError::not_found().into_response(),
    };
    let Ok(uri) = Uri::from_parts(parts) else {
        return ApiError::not_found().into_response();
    };
    *request.uri_mut() = uri;
    request.extensions_mut().insert(OriginalUri(original));
    request.extensions_mut().insert(PortfolioPrefix(selector));
    next.run(request).await
}

/// Confere o prefixo depois do roteamento e põe o [`Scope`] nas extensions.
pub async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let Some(PortfolioPrefix(selector)) = request.extensions().get::<PortfolioPrefix>().copied()
    else {
        return next.run(request).await;
    };
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .and_then(|matched| matched.as_str().strip_prefix("/api/v1"))
        .filter(|route| !route.contains("{*"))
        .map(str::to_owned);
    // Rota que não existe: o 404 de sempre.
    let Some(route) = route else {
        return next.run(request).await;
    };
    if PERSON_ROUTES.contains(&route.as_str()) {
        return ApiError::not_found().into_response();
    }
    let (mut parts, body) = request.into_parts();
    let user = match CurrentUser::from_request_parts(&mut parts, &state).await {
        Ok(user) => user,
        Err(error) => return error.into_response(),
    };
    let scope = match selector {
        Selector::All => {
            if !allowed_in_all(&parts.method, &route) {
                return portfolio_required().into_response();
            }
            match state.store.active_portfolio_ids(user.id).await {
                Ok(ids) => Scope::All { user: user.id, ids },
                Err(error) => return store_failure(&error),
            }
        }
        Selector::One(id) => match state.store.portfolio(user.id, id).await {
            Ok(Some(_)) => Scope::One(id),
            Ok(None) => return ApiError::not_found().into_response(),
            Err(error) => return store_failure(&error),
        },
    };
    parts.extensions.insert(user);
    parts.extensions.insert(scope);
    next.run(Request::from_parts(parts, body)).await
}

fn store_failure(error: &crate::store::StoreError) -> Response {
    tracing::error!(error = %error, "carteira nao conferida");
    ApiError::internal().into_response()
}

/// `true` se "Todas" aceita o método nesta rota.
pub fn allowed_in_all(method: &Method, route: &str) -> bool {
    let method = if method == Method::HEAD {
        "GET"
    } else {
        method.as_str()
    };
    ALL_ROUTES.iter().any(|(m, r)| *m == method && *r == route)
}

/// Monta o prefixo em volta de um roteador: o [`guard`] depois do roteamento
/// e o [`rewrite_prefix`] antes. `public_router` faz o mesmo com as camadas
/// dele no meio; os testes usam esta para montar rotas de prova.
pub fn scoped(routes: Router<AppState>, state: AppState) -> Router {
    with_prefix(
        routes
            .layer(middleware::from_fn_with_state(state.clone(), guard))
            .with_state(state),
    )
}

/// O [`rewrite_prefix`] por fora do roteador inteiro: camada de `Router`
/// roda depois do roteamento, tarde demais para trocar o caminho.
pub fn with_prefix(app: Router) -> Router {
    Router::new().fallback_service(
        tower::ServiceBuilder::new()
            .layer(middleware::from_fn(rewrite_prefix))
            .service(app),
    )
}

impl FromRequestParts<AppState> for Scope {
    type Rejection = ApiError;

    /// O alcance que o [`guard`] conferiu; sem prefixo, a carteira 1.
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(scope) = parts.extensions.get::<Scope>() {
            return Ok(scope.clone());
        }
        let user = CurrentUser::from_request_parts(parts, state).await?;
        Ok(Scope::One(PortfolioId::first_of(user.id)))
    }
}

/// A carteira em que se grava: uma só. "Todas" é 422 `portfolio_required`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WritablePortfolio(pub PortfolioId);

impl FromRequestParts<AppState> for WritablePortfolio {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Scope::from_request_parts(parts, state)
            .await?
            .one()
            .map(WritablePortfolio)
            .ok_or_else(portfolio_required)
    }
}

#[derive(Debug, Serialize)]
pub struct PortfolioDto {
    pub id: Uuid,
    pub name: String,
    pub position: i16,
    /// A carteira 1: a das rotas sem prefixo.
    pub first: bool,
    /// O titular do IR; nulo = fora do IR.
    pub taxpayer_id: Option<Uuid>,
    pub archived: bool,
}

#[derive(Debug, Serialize)]
pub struct PortfoliosResponse {
    pub portfolios: Vec<PortfolioDto>,
}

/// `GET /portfolios`: as carteiras da pessoa, arquivadas inclusive.
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<PortfoliosResponse>> {
    let portfolios = state
        .store
        .portfolios(user.id)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "carteiras nao lidas");
            ApiError::internal()
        })?
        .into_iter()
        .map(|p| PortfolioDto {
            id: p.id.as_uuid(),
            first: p.id.is_first_of(user.id),
            name: p.name,
            position: p.position,
            taxpayer_id: p.taxpayer_id,
            archived: p.archived_at.is_some(),
        })
        .collect();
    Ok(Json(PortfoliosResponse { portfolios }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_reads_but_does_not_write_the_book() {
        assert!(allowed_in_all(&Method::GET, "/portfolio"));
        assert!(allowed_in_all(&Method::HEAD, "/portfolio"));
        assert!(allowed_in_all(&Method::GET, "/transactions"));
        assert!(!allowed_in_all(&Method::POST, "/transactions"));
        assert!(!allowed_in_all(&Method::PUT, "/goals"));
        assert!(!allowed_in_all(&Method::POST, "/plans"));
        assert!(!allowed_in_all(&Method::GET, "/income/entitlement"));
        assert!(!allowed_in_all(&Method::GET, "/settings/allocation"));
        assert!(allowed_in_all(&Method::POST, "/objectives"));
    }

    #[test]
    fn a_route_is_of_the_person_or_of_the_portfolio_never_both() {
        for (_, route) in ALL_ROUTES {
            assert!(!PERSON_ROUTES.contains(route), "{route} nas duas listas");
        }
    }

    #[test]
    fn portfolio_required_is_422() {
        let error = portfolio_required();
        assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error.code, "portfolio_required");
    }
}
