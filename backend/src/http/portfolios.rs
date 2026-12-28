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
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::dto::patch_value;
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::portfolio::{split_prefix, PortfolioId, Scope, Selector};
use crate::error::{ApiError, ApiResult};
use crate::store::assistant_changes::NewChange;
use crate::store::portfolios::{Portfolio, PortfolioChanges, PortfolioRefusal, MAX_PORTFOLIOS};
use crate::store::Store;

/// Rotas da pessoa (ou do mercado): não aceitam prefixo de carteira. As que
/// marcam "está na carteira" olham a união das carteiras da pessoa. Caminho
/// como o roteador o registra, sem `/api/v1`.
pub const PERSON_ROUTES: &[&str] = &[
    "/info",
    "/me",
    "/portfolios",
    "/portfolios/{id}",
    "/symbols",
    "/quotes/refresh",
    "/checklists/{checklist}/questions",
    "/checklists/{checklist}/reset",
    "/checklist-questions/{id}",
    "/auto-rules",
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
    "/market/us/{symbol}",
    // O que saiu perto de um pregão, do papel e do setor, é do mercado.
    "/market/assets/{symbol}/movement/news",
    // O cadastro de qualquer papel é do mercado.
    "/market/assets/{symbol}/profile",
    "/market/us/{symbol}/profile",
    // Os 60 pregões de um papel são do mercado.
    "/market/assets/{symbol}/movement",
    "/market/follows",
    "/market/follows/{symbol}",
    "/market/screens",
    "/market/screens/{id}",
    // A lista de estudo dos EUA é da pessoa, como os seguidos.
    "/study-list",
    "/study-list/{symbol}",
    "/market/assets/{symbol}/criteria",
    "/market/us/{symbol}/criteria",
    // As respostas de estudo, o histórico e os assistentes são da pessoa.
    "/market/assets/{symbol}/answers",
    "/market/us/{symbol}/answers",
    "/market/assets/{symbol}/answers/{question_id}",
    "/market/us/{symbol}/answers/{question_id}",
    "/market/assets/{symbol}/answers/clear",
    "/market/us/{symbol}/answers/clear",
    "/market/assets/{symbol}/answers/events",
    "/market/us/{symbol}/answers/events",
    "/market/answers/undo",
    "/checklists/{checklist}/reset-preview",
    "/settings/assistants",
    "/settings/assistants/clients/{id}",
    "/assistants/activity",
    "/assistants/changes",
    "/assistants/changes/{id}/undo",
    // Os números da cesta são da pessoa.
    "/settings/strategy",
    // Os limites e as notas do Selo Prumo valem para a pessoa inteira.
    "/seal/settings",
    "/seals",
    "/seals/{symbol}",
    "/icons",
    "/icons/{symbol}",
    "/news/covers/{id}",
    // A corretora → carteira da importação da B3 é da pessoa (o extrato é do CPF).
    "/imports/b3/institutions",
    "/taxpayers",
    "/taxpayers/{id}",
    // A consulta do título pelo CUSIP (a prévia do cadastro) é do mercado.
    "/us-treasuries/{cusip}",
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
    ("GET", "/portfolio/movement"),
    // A lista do mercado marca os que estão na carteira.
    ("GET", "/market/movements"),
    ("GET", "/market/movers"),
    ("GET", "/assets/{id}/references"),
    ("GET", "/assets/{id}/us-treasury"),
    // As referências de qualquer papel: em "Todas" vêm sem o teto (o teto é
    // de cada carteira) e "na carteira" é estar em alguma delas.
    ("GET", "/market/assets/{symbol}/references"),
    ("GET", "/market/us/{symbol}/references"),
    ("GET", "/contributions"),
    ("GET", "/contributions/overview"),
    ("GET", "/contributions/days"),
    ("GET", "/contributions/entries"),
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
    ("GET", "/objectives/{id}/need"),
    // A régua da cesta em "Todas": "na carteira" é estar em alguma delas.
    ("GET", "/strategies/candidates"),
    ("GET", "/benchmark-objectives"),
    ("POST", "/benchmark-objectives"),
    ("GET", "/benchmark-objectives/{id}"),
    ("PATCH", "/benchmark-objectives/{id}"),
    ("DELETE", "/benchmark-objectives/{id}"),
    ("GET", "/tax/months"),
    ("GET", "/tax/irpf/{year}"),
    ("GET", "/tax/irpf/{year}/program"),
    ("GET", "/tax/abroad/{year}"),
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
        extensions: Vec::new(),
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

impl PortfolioDto {
    fn of(user: Uuid, p: Portfolio) -> Self {
        Self {
            id: p.id.as_uuid(),
            first: p.id.is_first_of(user),
            name: p.name,
            position: p.position,
            taxpayer_id: p.taxpayer_id,
            archived: p.archived_at.is_some(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PortfoliosResponse {
    pub portfolios: Vec<PortfolioDto>,
    /// `POST /portfolios` aceita mais uma (abaixo do limite de carteiras).
    pub can_create: bool,
}

/// `POST /portfolios`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePortfolioRequest {
    pub name: String,
}

/// `PATCH /portfolios/{id}`: só o que veio muda; `taxpayer_id: null` tira a
/// carteira do IR.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePortfolioRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub position: Option<i16>,
    #[serde(default, deserialize_with = "patch_value")]
    pub taxpayer_id: Option<Option<Uuid>>,
    #[serde(default)]
    pub archived: Option<bool>,
}

/// Tamanho do nome da carteira (o mesmo da tabela).
const NAME_LIMIT: usize = 60;

fn clean_name(name: &str) -> ApiResult<String> {
    let name = name.trim();
    let length = name.chars().count();
    if length == 0 {
        return Err(ApiError::validation(
            "O nome da carteira nao pode ficar vazio.",
        ));
    }
    if length > NAME_LIMIT {
        return Err(ApiError::validation(format!(
            "O nome da carteira vai ate {NAME_LIMIT} caracteres."
        )));
    }
    Ok(name.to_owned())
}

fn refused(refusal: PortfolioRefusal) -> ApiError {
    match refusal {
        PortfolioRefusal::NotFound => ApiError::not_found(),
        PortfolioRefusal::NameTaken => ApiError {
            status: StatusCode::CONFLICT,
            code: "portfolio_name_taken",
            title: "Carteira com esse nome ja existe",
            detail: "Ja ha uma carteira com esse nome. Escolha outro.".to_owned(),
            extensions: Vec::new(),
        },
        PortfolioRefusal::FirstNotArchived => ApiError {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "first_portfolio_not_archivable",
            title: "A primeira carteira nao e arquivada",
            detail: "A primeira carteira e a das telas sem carteira escolhida; ela nao pode ser arquivada."
                .to_owned(),
            extensions: Vec::new(),
        },
        PortfolioRefusal::UnknownTaxpayer => ApiError::validation("Esse titular nao existe."),
        PortfolioRefusal::Limit => ApiError {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "portfolio_limit",
            title: "Limite de carteiras",
            detail: format!("Cada pessoa tem ate {MAX_PORTFOLIOS} carteiras, arquivadas inclusive."),
            extensions: Vec::new(),
        },
    }
}

/// `GET /portfolios`: as carteiras da pessoa, arquivadas inclusive.
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<PortfoliosResponse>> {
    let portfolios: Vec<PortfolioDto> = state
        .store
        .portfolios(user.id)
        .await?
        .into_iter()
        .map(|p| PortfolioDto::of(user.id, p))
        .collect();
    Ok(Json(PortfoliosResponse {
        can_create: portfolios.len() < MAX_PORTFOLIOS,
        portfolios,
    }))
}

/// Cria uma carteira pela regra da tela (o nome, o limite de carteiras, o
/// titular da pessoa). `taxpayer`: `None`, o "Eu". Com `change`, a ação do
/// assistente entra no histórico na mesma transação (`create_portfolio`).
pub(crate) async fn create_in(
    store: &Store,
    user: Uuid,
    name: &str,
    taxpayer: Option<Option<Uuid>>,
    change: Option<&NewChange<'_>>,
) -> ApiResult<Portfolio> {
    let name = clean_name(name)?;
    store
        .create_portfolio(user, &name, taxpayer, change)
        .await?
        .map_err(refused)
}

/// Muda a carteira pela regra da tela. Com `change`, a ação do assistente
/// entra no histórico na mesma transação (`update_portfolio`).
pub(crate) async fn update_in(
    store: &Store,
    user: Uuid,
    id: PortfolioId,
    body: &UpdatePortfolioRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<Portfolio> {
    let changes = PortfolioChanges {
        name: body.name.as_deref().map(clean_name).transpose()?,
        position: match body.position {
            Some(p) if p < 1 => {
                return Err(ApiError::validation("A posicao comeca em 1."));
            }
            p => p,
        },
        taxpayer_id: body.taxpayer_id,
        archived: body.archived,
    };
    store
        .update_portfolio(user, id, &changes, change)
        .await?
        .map_err(refused)
}

/// `POST /portfolios`: uma carteira nova, no fim da ordem e no IR do "Eu".
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreatePortfolioRequest>,
) -> ApiResult<(StatusCode, Json<PortfolioDto>)> {
    let created = create_in(&state.store, user.id, &body.name, None, None).await?;
    Ok((
        StatusCode::CREATED,
        Json(PortfolioDto::of(user.id, created)),
    ))
}

/// `PATCH /portfolios/{id}`: nome, posição, titular do IR e arquivar.
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePortfolioRequest>,
) -> ApiResult<Json<PortfolioDto>> {
    let updated = update_in(&state.store, user.id, PortfolioId(id), &body, None).await?;
    Ok(Json(PortfolioDto::of(user.id, updated)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    /// Rotas de uma carteira só, em todo método: com `all`, 422.
    const ONE_PORTFOLIO_ROUTES: &[&str] = &[
        "/assets",
        "/assets/{id}",
        "/assets/{id}/questionnaire-preview",
        "/auto-answers/adopt",
        "/goals",
        "/health/rules",
        "/imports/b3/commit",
        "/imports/b3/preview",
        "/income/entitlement",
        "/income/{id}",
        "/objectives/{id}/strategies",
        "/objectives/{id}/strategy",
        "/plans",
        "/plans/paths",
        "/settings/allocation",
        "/tax/taxpayer",
        "/transactions/{id}",
        "/transfers",
        "/us-treasuries",
    ];

    /// O que `public_router` registra fora de `/api/v1`.
    const OUTSIDE_THE_API: &[&str] = &["/api", "/api/{*rest}", "/healthz", "/readyz", "/metrics"];

    /// Os arquivos `.rs` de `dir` e das pastas dele.
    fn sources(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .flat_map(|path| {
                if path.is_dir() {
                    return sources(&path);
                }
                // A porta interna (`ops.rs`) não é da API.
                if path.ends_with("ops.rs") {
                    return Vec::new();
                }
                vec![std::fs::read_to_string(&path).unwrap()]
            })
            .collect()
    }

    /// Os caminhos dos `.route("…"` de um arquivo, sem o módulo de testes.
    fn routes_in(source: &str) -> Vec<String> {
        let code = source.split("#[cfg(test)]").next().unwrap_or_default();
        code.split(".route(")
            .skip(1)
            .map(|after| {
                let literal = after.trim_start().strip_prefix('"');
                let path = literal.and_then(|text| text.split('"').next());
                path.expect("o caminho da rota é um texto fixo").to_owned()
            })
            .collect()
    }

    /// As rotas da API, como o roteador as registra, sem `/api/v1`.
    fn registered() -> BTreeSet<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/http");
        sources(&dir)
            .iter()
            .flat_map(|source| routes_in(source))
            .filter(|route| !OUTSIDE_THE_API.contains(&route.as_str()))
            .map(|route| route.trim_start_matches("/api/v1").to_owned())
            .collect()
    }

    /// Rota nova sem lugar numa das listas passaria pelo prefixo como se fosse
    /// de uma carteira, sem ninguém ter decidido isso. O roteador do axum não
    /// diz as rotas que tem: a varredura é no código.
    #[test]
    fn every_route_says_whose_it_is() {
        let registered = registered();
        assert!(registered.len() > 100, "a varredura não achou as rotas");
        let of_all: BTreeSet<&str> = ALL_ROUTES.iter().map(|(_, route)| *route).collect();
        for route in &registered {
            let lists = [
                PERSON_ROUTES.contains(&route.as_str()),
                of_all.contains(route.as_str()),
                ONE_PORTFOLIO_ROUTES.contains(&route.as_str()),
            ];
            assert_eq!(
                lists.into_iter().filter(|listed| *listed).count(),
                1,
                "{route}: ponha em PERSON_ROUTES (da pessoa), em ALL_ROUTES (vale em \"Todas\") \
                 ou em ONE_PORTFOLIO_ROUTES (só de uma carteira), e só numa"
            );
        }
        let listed = PERSON_ROUTES.iter().chain(&of_all);
        for route in listed.chain(ONE_PORTFOLIO_ROUTES) {
            assert!(registered.contains(*route), "{route} não existe mais");
        }
    }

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
        assert!(allowed_in_all(&Method::GET, "/objectives/{id}/need"));
    }

    #[test]
    fn portfolio_required_is_422() {
        let error = portfolio_required();
        assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error.code, "portfolio_required");
    }
}
