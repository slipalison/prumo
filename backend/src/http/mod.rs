//! Rotas, estado e extratores.

pub(crate) mod agenda;
pub(crate) mod alerts;
pub(crate) mod allocation;
pub(crate) mod allocation_history;
pub(crate) mod analysis;
mod answers;
pub(crate) mod assistants;
pub(crate) mod auto_answers;
pub(crate) mod b3_import;
pub(crate) mod benchmark_objectives;
pub(crate) mod cash;
pub(crate) mod compare;
pub(crate) mod contribution_days;
mod contributions;
pub(crate) mod criteria;
pub mod dto;
pub(crate) mod fund_properties;
pub(crate) mod fundamentals;
pub(crate) mod fundamentals_history;
pub(crate) mod handlers;
pub(crate) mod health;
mod icons;
pub(crate) mod income;
pub(crate) mod income_auto;
pub(crate) mod income_history;
pub(crate) mod ledger;
mod live;
pub(crate) mod market;
pub(crate) mod market_references;
mod mcp;
pub mod movement;
pub(crate) mod movement_news;
pub(crate) mod news;
pub(crate) mod objective_need;
pub(crate) mod objectives;
mod ops;
pub(crate) mod panel;
pub(crate) mod performance;
pub mod portfolios;
mod price_references;
pub(crate) mod profile;
mod profit;
pub(crate) mod projection;
mod questionnaire;
pub(crate) mod references;
pub(crate) mod results;
pub(crate) mod risk;
pub(crate) mod seal;
mod sorting;
pub(crate) mod strategy;
mod study_list;
pub(crate) mod tax;
pub(crate) mod tax_abroad;
pub(crate) mod tax_program;
pub(crate) mod taxpayers;
mod treasury;
pub(crate) mod typical_months;
mod us_fundamentals;
pub(crate) mod us_treasury;
mod yoc;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRequest, FromRequestParts, MatchedPath, Request};
use axum::http::request::Parts;
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::Router;
use metrics_exporter_prometheus::PrometheusHandle;
use time::OffsetDateTime;
use tokio::sync::{watch, Mutex, RwLock};
use tower_http::compression::CompressionLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

use crate::agenda::AgendaService;
use crate::alerts::AlertService;
use crate::auth::Authenticator;
use crate::dividends::DividendProvider;
use crate::error::ApiError;
use crate::fundamentals::FundamentalsService;
use crate::history::on_demand::OnDemandHistory;
use crate::history::{DisabledHistory, HistoryProvider};
use crate::icons::IconService;
use crate::income::IncomeService;
use crate::news::NewsService;
use crate::service::QuoteService;
use crate::store::Store;
use crate::us_treasury::UsTreasuryService;

/// Versão e commit, para `/api/v1/info`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    pub version: String,
    pub commit: String,
}

#[derive(Clone)]
pub struct AppState {
    pub store: Store,
    pub auth: Arc<dyn Authenticator>,
    pub quotes: Arc<QuoteService>,
    pub income: Arc<IncomeService>,
    pub alerts: Arc<AlertService>,
    pub icons: Arc<IconService>,
    pub fundamentals: Arc<FundamentalsService>,
    /// As séries públicas que o comparador busca sob demanda.
    pub history: Arc<dyn HistoryProvider>,
    /// O histórico de um símbolo dos EUA ou cripto buscado na hora, para a
    /// simulação (`OnDemandHistory::ensure_history`), sobre o mesmo `history`.
    pub on_demand: Arc<OnDemandHistory>,
    /// O Treasury americano: a consulta pelo CUSIP, o preço e os cupons.
    pub us_treasury: Arc<UsTreasuryService>,
    /// Os documentos das companhias e dos fundos: a página de um FII pede os dele.
    pub agenda: Arc<AgendaService>,
    /// As manchetes: a página de um papel pede as dele e as do setor.
    pub news: Arc<NewsService>,
    pub info: Arc<BuildInfo>,
    pub metrics: Option<PrometheusHandle>,
    /// O servidor MCP em `/mcp` (desligado por padrão).
    pub mcp: Arc<crate::mcp::McpSettings>,
    users: Arc<RwLock<HashMap<String, Uuid>>>,
    refreshes: Arc<Mutex<HashMap<Uuid, Instant>>>,
    stop: Arc<watch::Sender<bool>>,
}

/// Intervalo mínimo entre duas atualizações manuais de cotação da mesma pessoa.
pub const MANUAL_REFRESH_COOLDOWN: Duration = Duration::from_secs(60);

impl AppState {
    pub fn new(
        store: Store,
        auth: Arc<dyn Authenticator>,
        quotes: Arc<QuoteService>,
        info: BuildInfo,
        metrics: Option<PrometheusHandle>,
    ) -> Self {
        Self {
            income: Arc::new(IncomeService::disabled(store.clone())),
            alerts: Arc::new(AlertService::disabled(store.clone())),
            icons: Arc::new(IconService::disabled(store.clone())),
            fundamentals: Arc::new(FundamentalsService::disabled(store.clone())),
            history: Arc::new(DisabledHistory),
            on_demand: Arc::new(OnDemandHistory::new(
                store.clone(),
                Arc::new(DisabledHistory),
            )),
            us_treasury: Arc::new(UsTreasuryService::disabled(store.clone())),
            agenda: Arc::new(AgendaService::disabled(store.clone())),
            news: Arc::new(NewsService::disabled(store.clone())),
            store,
            auth,
            quotes,
            info: Arc::new(info),
            metrics,
            mcp: Arc::new(crate::mcp::McpSettings::disabled(Vec::new())),
            users: Arc::default(),
            refreshes: Arc::default(),
            stop: Arc::new(watch::channel(false).0),
        }
    }

    /// Liga a estimativa de renda a um provedor de histórico de dividendos
    /// (sem ele, só vale o que já está no cache).
    pub fn with_dividend_provider(self, provider: Arc<dyn DividendProvider>) -> Self {
        let income = Arc::new(IncomeService::new(self.store.clone(), provider));
        self.with_income_service(income)
    }

    /// Usa um serviço de renda já montado (o `run` o guarda para a tarefa
    /// periódica que enche o cache).
    pub fn with_income_service(mut self, income: Arc<IncomeService>) -> Self {
        self.income = income;
        self
    }

    /// Usa o serviço de alertas já montado (o `run` o guarda para as tarefas de
    /// leitura do Telegram e de resumo diário).
    pub fn with_alerts_service(mut self, alerts: Arc<AlertService>) -> Self {
        self.alerts = alerts;
        self
    }

    /// Usa o serviço de logos já montado (o `run` o guarda para a tarefa
    /// periódica e para a busca de ativo novo).
    pub fn with_icon_service(mut self, icons: Arc<IconService>) -> Self {
        self.icons = icons;
        self
    }

    /// Usa o serviço de fundamentos já montado (o `run` o guarda para a
    /// tarefa diária e para a busca de ativo novo).
    pub fn with_fundamentals_service(mut self, fundamentals: Arc<FundamentalsService>) -> Self {
        self.fundamentals = fundamentals;
        self
    }

    /// Usa a fonte de séries históricas (o comparador busca o preço de um
    /// ativo fora da carteira na hora; sem ela, só vale o que está no cache).
    pub fn with_history_provider(mut self, history: Arc<dyn HistoryProvider>) -> Self {
        self.on_demand = Arc::new(OnDemandHistory::new(
            self.store.clone(),
            Arc::clone(&history),
        ));
        self.history = history;
        self
    }

    /// Usa o serviço do Treasury americano já montado (o `run` o guarda para a
    /// rodada de hora em hora).
    pub fn with_us_treasury_service(mut self, service: Arc<UsTreasuryService>) -> Self {
        self.us_treasury = service;
        self
    }

    /// Usa o serviço das notícias já montado (o `run` o guarda para a rodada, que
    /// também busca as manchetes do papel cuja página alguém abriu).
    pub fn with_news_service(mut self, news: Arc<NewsService>) -> Self {
        self.news = news;
        self
    }

    /// Usa o serviço da Agenda já montado (o `run` o guarda para a rodada de hora
    /// em hora, que também busca os documentos do FII cuja página alguém abriu).
    pub fn with_agenda_service(mut self, agenda: Arc<AgendaService>) -> Self {
        self.agenda = agenda;
        self
    }

    /// Liga o servidor MCP (`/mcp`) com o que o `run` montou.
    pub fn with_mcp(mut self, settings: crate::mcp::McpSettings) -> Self {
        self.mcp = Arc::new(settings);
        self
    }

    /// O id da pessoa do e-mail (criada na primeira vez), pelo cache.
    pub(crate) async fn user_id(&self, email: &str) -> Result<Uuid, ApiError> {
        if let Some(id) = self.users.read().await.get(email) {
            return Ok(*id);
        }
        let id = self.store.ensure_user(email).await.map_err(|error| {
            tracing::error!(error = %error, "nao foi possivel garantir a carteira");
            ApiError::internal()
        })?;
        self.users.write().await.insert(email.to_owned(), id);
        Ok(id)
    }

    /// Começa o encerramento: os servidores param de aceitar conexão e as
    /// conexões longas (o stream da carteira) terminam, para o desligamento
    /// gracioso não esperar por elas.
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }

    /// `true` a partir do [`AppState::stop`].
    pub fn stopping(&self) -> watch::Receiver<bool> {
        self.stop.subscribe()
    }

    /// `true` se a pessoa pode atualizar agora (e marca o momento).
    async fn take_refresh_slot(&self, user: Uuid) -> bool {
        let mut marks = self.refreshes.lock().await;
        let now = Instant::now();
        match marks.get(&user) {
            Some(at) if now.duration_since(*at) < MANUAL_REFRESH_COOLDOWN => false,
            _ => {
                marks.insert(user, now);
                true
            }
        }
    }
}

/// A pessoa autenticada, já com a carteira garantida no banco.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: Uuid,
    pub email: String,
    /// Quando a credencial vence (ver [`crate::auth::Identity`]).
    pub expires_at: Option<OffsetDateTime>,
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // O guarda das carteiras já autenticou (rota com prefixo).
        if let Some(user) = parts.extensions.get::<CurrentUser>() {
            return Ok(user.clone());
        }
        let identity = state.auth.authenticate(&parts.headers).await?;
        let id = state.user_id(&identity.email).await?;
        Ok(CurrentUser {
            id,
            email: identity.email,
            expires_at: identity.expires_at,
        })
    }
}

/// `Json` com rejeição em problem+json. Só aceita OBJETO: o serde montaria
/// uma struct a partir de um array (`[6000]` viraria `{"amount": 6000}`), e um
/// contrato de objetos não deve aceitar a forma posicional.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: serde::de::DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let axum::Json(value) =
            axum::Json::<serde_json::Value>::from_request(request, state).await?;
        if !value.is_object() {
            return Err(ApiError::validation("O corpo precisa ser um objeto JSON."));
        }
        serde_json::from_value(value)
            .map(ApiJson)
            .map_err(|error| ApiError::validation(error.to_string()))
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        ApiError::validation(rejection.body_text())
    }
}

/// `Path` cujo valor inválido é 404, como um id que não existe.
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(ApiError))]
pub struct ApiPath<T>(pub T);

impl From<PathRejection> for ApiError {
    fn from(_: PathRejection) -> Self {
        ApiError::not_found()
    }
}

#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(ApiError))]
pub struct ApiQuery<T>(pub T);

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        ApiError::validation(rejection.body_text())
    }
}

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
                   img-src 'self' data:; font-src 'self'; connect-src 'self'; manifest-src 'self'; \
                   object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

/// A porta pública: API e os estáticos do PWA.
pub fn public_router(state: AppState, static_dir: &str) -> Router {
    let api = Router::new()
        .route("/info", get(handlers::info))
        .route("/me", get(handlers::me))
        .route(
            "/portfolios",
            get(portfolios::list).post(portfolios::create),
        )
        .route("/portfolios/{id}", patch(portfolios::update))
        .route("/portfolio", get(handlers::portfolio))
        .route("/portfolio/stream", get(live::portfolio_stream))
        .route("/portfolio/month", get(panel::month))
        .route("/portfolio/day-reference", get(panel::day_reference))
        .route("/goals", put(handlers::set_goals))
        .route("/assets", post(handlers::create_asset))
        .route(
            "/assets/{id}",
            patch(handlers::update_asset).delete(handlers::delete_asset),
        )
        .route("/assets/{id}/references", get(references::asset_references))
        .route(
            "/assets/{id}/questionnaire-preview",
            get(questionnaire::preview),
        )
        .route("/assets/{id}/us-treasury", get(us_treasury::asset_treasury))
        .route("/us-treasuries", post(us_treasury::create))
        .route("/us-treasuries/{cusip}", get(us_treasury::lookup))
        .route(
            "/checklists/{checklist}/questions",
            post(handlers::add_question),
        )
        .route(
            "/checklists/{checklist}/reset",
            post(handlers::reset_checklist),
        )
        .route(
            "/checklists/{checklist}/reset-preview",
            get(handlers::reset_preview),
        )
        .route(
            "/checklist-questions/{id}",
            patch(handlers::update_question).delete(handlers::delete_question),
        )
        .route("/auto-rules", get(auto_answers::rules))
        .route("/auto-answers/adopt", post(auto_answers::adopt))
        .route("/plans", post(handlers::plan))
        .route("/plans/paths", post(strategy::paths))
        .route("/strategies/candidates", get(criteria::candidates))
        .route(
            "/settings/strategy",
            get(criteria::settings).put(criteria::save_settings),
        )
        .route(
            "/seal/settings",
            get(seal::settings).patch(seal::change_settings),
        )
        .route("/seals", post(seal::seals))
        .route("/seals/{symbol}", get(seal::one))
        .route(
            "/contributions",
            get(contributions::list).post(handlers::record_contribution),
        )
        .route("/contributions/overview", get(contribution_days::overview))
        .route("/contributions/days", get(contribution_days::days))
        .route("/contributions/entries", get(contribution_days::entries))
        .route("/analysis", get(analysis::analysis))
        .route(
            "/analysis/rules",
            get(analysis::rules).put(analysis::save_rules),
        )
        .route("/health", get(health::health))
        .route("/health/rules", get(health::rules).put(health::save_rules))
        .route("/transactions", get(ledger::list).post(ledger::create))
        .route(
            "/transactions/{id}",
            patch(ledger::update).delete(ledger::delete),
        )
        .route("/transfers", post(ledger::create_transfer))
        .route(
            "/imports/b3/institutions",
            get(b3_import::institutions).put(b3_import::save_institution),
        )
        .route("/income", get(income::list).post(income::create))
        .route("/income/summary", get(income::summary))
        .route("/income/entitlement", get(income::entitlement))
        .route("/income/yield-on-cost", get(yoc::show))
        .route("/income/projection", get(projection::income_projection))
        .route("/income/history", get(income_history::show_history))
        .route("/income/typical-months", get(typical_months::show))
        .route("/income/heatmap", get(income_history::show_heatmap))
        .route("/income/auto", get(income_auto::get).put(income_auto::save))
        .route("/cash", get(cash::show))
        .route("/fundamentals", get(fundamentals::list))
        .route("/funds/{symbol}/properties", get(fund_properties::show))
        .route("/fundamentals/history", get(fundamentals_history::history))
        .route("/fundamentals/holding", get(fundamentals_history::holding))
        .route("/compare", get(compare::indicators))
        .route("/compare/returns", get(compare::returns))
        .route("/agenda", get(agenda::show))
        .route("/agenda/unusual-income", get(agenda::unusual_income))
        .route("/results", get(results::list))
        .route("/news", get(news::list))
        .route("/fii/magic-number", get(news::magic_number))
        // Mercado: rastreador, página de qualquer ativo, seguidos e filtros.
        .route("/market/screen", post(market::screen))
        .route("/market/assets/{symbol}", get(market::asset))
        .route(
            "/market/assets/{symbol}/fundamentals",
            get(market::fundamentals),
        )
        .route("/market/us/{symbol}", get(us_fundamentals::asset))
        .route(
            "/market/assets/{symbol}/references",
            get(market_references::b3_references),
        )
        .route(
            "/market/us/{symbol}/references",
            get(market_references::us_references),
        )
        // De quanta gente saiu o movimento: um papel, o mercado e a carteira.
        .route("/market/assets/{symbol}/movement", get(movement::asset))
        .route("/market/movements", get(movement::movements))
        .route("/market/movers", get(movement::movers::list))
        .route("/portfolio/movement", get(movement::portfolio))
        .route(
            "/market/assets/{symbol}/movement/news",
            get(movement_news::show),
        )
        .route("/market/assets/{symbol}/profile", get(profile::b3_profile))
        .route("/market/us/{symbol}/profile", get(profile::us_profile))
        .route(
            "/market/assets/{symbol}/criteria",
            get(criteria::asset_criteria),
        )
        .route("/market/us/{symbol}/criteria", get(criteria::us_criteria))
        .route("/market/follows", get(market::follows))
        .route("/study-list", get(study_list::list).post(study_list::add))
        .route(
            "/study-list/{symbol}",
            axum::routing::delete(study_list::remove),
        )
        .route(
            "/market/follows/{symbol}",
            put(market::follow).delete(market::unfollow),
        )
        .route(
            "/market/screens",
            get(market::saved_screens).post(market::save_screen),
        )
        .route(
            "/market/screens/{id}",
            axum::routing::delete(market::delete_screen),
        )
        .route(
            "/income/goal",
            get(income::get_goal)
                .put(income::set_goal)
                .delete(income::delete_goal),
        )
        .route("/income/{id}", patch(income::update).delete(income::delete))
        .route(
            "/objectives",
            get(objectives::list).post(objectives::create),
        )
        .route("/objectives/impact", post(objectives::impact))
        .route(
            "/objectives/{id}",
            patch(objectives::update).delete(objectives::delete),
        )
        .route("/objectives/{id}/need", get(objective_need::need))
        .route("/objectives/{id}/strategies", get(strategy::strategies))
        .route(
            "/objectives/{id}/strategy",
            put(strategy::put_strategy).delete(strategy::delete_strategy),
        )
        .route(
            "/benchmark-objectives",
            get(benchmark_objectives::list).post(benchmark_objectives::create),
        )
        .route(
            "/benchmark-objectives/{id}",
            get(benchmark_objectives::show)
                .patch(benchmark_objectives::update)
                .delete(benchmark_objectives::delete),
        )
        .route("/alerts", get(alerts::get).put(alerts::save))
        .route(
            "/alerts/telegram",
            post(alerts::link).delete(alerts::unlink),
        )
        .route("/alerts/test", post(alerts::test))
        .route("/symbols", get(handlers::symbols))
        .route("/quotes/refresh", post(handlers::refresh_quotes))
        .route("/history/net-worth", get(performance::net_worth))
        .route("/history/allocation", get(allocation_history::show))
        .route("/performance", get(performance::performance))
        .route("/performance/classes", get(performance::classes))
        .route("/performance/attribution", get(performance::attribution))
        .route("/risk", get(risk::risk))
        .route("/risk/diversification", get(risk::diversification))
        .route(
            "/settings/allocation",
            get(allocation::settings).put(allocation::save_settings),
        )
        .route("/tax/months", get(tax::months))
        .route("/tax/irpf/{year}", get(tax::irpf))
        .route("/tax/irpf/{year}/program", get(tax_program::program))
        .route("/tax/abroad/{year}", get(tax_abroad::abroad))
        .route(
            "/tax/darfs/{year}/{month}/paid",
            post(tax::mark_paid).delete(tax::unmark_paid),
        )
        .route("/tax/darfs/{year}/{month}/late", get(tax::late))
        .route(
            "/tax/withholding/{year}/{month}",
            put(tax::put_withholding).delete(tax::delete_withholding),
        )
        .route("/tax/rules/{year}", get(tax::rules))
        .route(
            "/tax/carryforward",
            get(tax::get_carryforward).put(tax::put_carryforward),
        )
        .route("/tax/taxpayer", put(taxpayers::set_portfolio_taxpayer))
        .route("/taxpayers", get(taxpayers::list).post(taxpayers::create))
        .route(
            "/taxpayers/{id}",
            patch(taxpayers::rename).delete(taxpayers::remove),
        )
        .merge(answers::routes())
        .merge(assistants::routes())
        .fallback(|| async { ApiError::not_found() })
        .layer(RequestBodyLimitLayer::new(64 * 1024))
        // Depois do teto geral: a importacao da B3 tem o corpo maior, so dela.
        .merge(b3_import::router())
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));

    let index = format!("{}/index.html", static_dir.trim_end_matches('/'));
    let assets = Router::new()
        .fallback_service(ServeDir::new(format!(
            "{}/assets",
            static_dir.trim_end_matches('/')
        )))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        ));
    let shell = ServeDir::new(static_dir).fallback(ServeFile::new(index));
    let not_public = || async { StatusCode::NOT_FOUND };

    let app = Router::new()
        // Os logos e as capas das notícias ficam fora do `api`: a resposta deles
        // traz o próprio `Cache-Control`, e a camada acima o trocaria por
        // `no-store`. Mesmo prefixo, mesma autenticação.
        .merge(icons::router())
        .merge(news::covers::router())
        // O MCP fica fora do `api`: outro AUD do Access, só o cabeçalho.
        .merge(mcp::router(&state))
        .nest("/api/v1", api)
        .route("/api", get(|| async { ApiError::not_found() }))
        .route(
            "/api/{*rest}",
            axum::routing::any(|| async { ApiError::not_found() }),
        )
        .route("/healthz", get(not_public))
        .route("/readyz", get(not_public))
        .route("/metrics", get(not_public))
        .nest("/assets", assets)
        .fallback_service(
            tower::ServiceBuilder::new()
                // `no-transform`: a Cloudflare não mexe no HTML. Sem ele, ela
                // injeta o beacon do Web Analytics (static.cloudflareinsights.com)
                // e o script inline da detecção de robôs, que a nossa CSP
                // (`script-src 'self'`) recusa com erro no console. O app fica
                // atrás do Access: a detecção de robôs não tem o que medir aqui,
                // e no plano gratuito ela não desliga por host. A documentação
                // da Cloudflare: com `no-transform`, nada é injetado.
                .layer(SetResponseHeaderLayer::if_not_present(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("no-cache, no-transform"),
                ))
                .service(shell),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            portfolios::guard,
        ))
        .layer(middleware::from_fn(record_metrics))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    // O prefixo de carteira sai do caminho antes de o roteador escolher a rota.
    portfolios::with_prefix(app)
}

/// A porta interna: sondas e métricas. A internet não alcança.
pub fn operational_router(state: AppState) -> Router {
    ops::router(state)
}

async fn record_metrics(request: Request, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_owned())
        .unwrap_or_else(|| "estaticos".to_owned());
    let method = request.method().to_string();
    let started = Instant::now();
    let response = next.run(request).await;
    let status = response.status().as_u16().to_string();
    metrics::counter!("http_requests_total", "method" => method.clone(), "route" => route.clone(), "status" => status)
        .increment(1);
    metrics::histogram!("http_request_duration_seconds", "method" => method, "route" => route)
        .record(started.elapsed().as_secs_f64());
    response.into_response()
}
