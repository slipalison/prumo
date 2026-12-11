//! A rota `/mcp` (docs/mcp.md): o transporte Streamable HTTP do `rmcp`, sem
//! sessão, atrás de uma trava que confere o token do Access do MCP (o AUD
//! dele, só no cabeçalho) e põe o [`McpCaller`] no pedido. Sem o MCP
//! configurado, `404 mcp_disabled`.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::Router;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};

use super::AppState;
use crate::error::ApiError;
use crate::mcp::{McpCaller, McpServices, PrumoMcp};

/// O teto do corpo de um pedido ao `/mcp` (50 respostas com nota cabem com
/// folga).
const BODY_LIMIT: usize = 64 * 1024;

fn mcp_disabled() -> ApiError {
    ApiError {
        status: StatusCode::NOT_FOUND,
        code: "mcp_disabled",
        title: "MCP desligado neste servidor",
        detail: "O servidor MCP nao esta configurado aqui (docs/mcp.md).".to_owned(),
        extensions: Vec::new(),
    }
}

/// O `/mcp`, para o roteador público.
pub fn router(state: &AppState) -> Router<AppState> {
    let settings = state.mcp.clone();
    let mut config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None)
        .with_max_request_body_bytes(BODY_LIMIT);
    // Só o host público do MCP no `Host` (a proteção contra DNS rebinding do
    // SDK); sem ele, o padrão do SDK (só a própria máquina).
    if let Some(host) = settings.public_host.clone() {
        config = config.with_allowed_hosts([host]);
    }
    let store = state.store.clone();
    // Só os serviços que as ferramentas usam, não o estado inteiro.
    let services = McpServices {
        quotes: state.quotes.clone(),
        income: state.income.clone(),
        icons: state.icons.clone(),
        fundamentals: state.fundamentals.clone(),
    };
    let service = StreamableHttpService::new(
        move || {
            Ok(PrumoMcp::new(
                store.clone(),
                services.clone(),
                settings.clone(),
            ))
        },
        Arc::new(NeverSessionManager::default()),
        config,
    );
    Router::new()
        .route_service("/mcp", service)
        .route_layer(middleware::from_fn_with_state(state.clone(), guard))
}

/// Confere o token do MCP e diz quem chama.
async fn guard(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let Some(auth) = state.mcp.auth.clone() else {
        return mcp_disabled().into_response();
    };
    let identity = match auth.authenticate(request.headers()).await {
        Ok(identity) => identity,
        Err(error) => return error.into_response(),
    };
    let user = match state.user_id(&identity.email).await {
        Ok(user) => user,
        Err(error) => return error.into_response(),
    };
    request.extensions_mut().insert(McpCaller {
        user,
        client_key: identity.client,
    });
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_is_a_clear_404() {
        let error = mcp_disabled();
        assert_eq!(error.status, StatusCode::NOT_FOUND);
        assert_eq!(error.code, "mcp_disabled");
    }
}
