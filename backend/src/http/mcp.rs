//! A rota `/mcp` (docs/mcp.md): o transporte Streamable HTTP do `rmcp`, sem
//! sessão, atrás de uma trava que confere o token do Access do MCP (o AUD
//! dele, só no cabeçalho) e põe o [`McpCaller`] no pedido. Sem o MCP
//! configurado, `404 mcp_disabled`.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::Router;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};

use super::AppState;
use crate::error::ApiError;
use crate::mcp::{McpCaller, McpServices, PrumoMcp};

/// O teto do corpo de um pedido ao `/mcp`: as planilhas da importação da B3
/// em base64 (até 10 MiB juntas, `http::b3_import::MAX_BODY`, viram até
/// 13,4 MiB de texto), com as decisões (até 256 KiB) e folga para o JSON.
/// O teto das planilhas em si quem confere é a ferramenta.
pub const BODY_LIMIT: usize = 16 * 1024 * 1024;

// As planilhas no teto da importação, em base64, com as decisões no teto,
// cabem no pedido.
const _: () = assert!(
    crate::http::b3_import::MAX_BODY.div_ceil(3) * 4 + crate::http::b3_import::MAX_DECISIONS_BYTES
        < BODY_LIMIT
);

/// 413: o pedido passa do teto. Em pt-BR, no lugar do texto do SDK.
fn too_large() -> ApiError {
    ApiError {
        status: StatusCode::PAYLOAD_TOO_LARGE,
        code: "payload_too_large",
        title: "Pedido grande demais",
        detail: format!(
            "O pedido ao MCP passa de {} MiB. Mande menos planilhas por vez (ate 10 MiB              juntas, antes do base64).",
            BODY_LIMIT / (1024 * 1024)
        ),
        extensions: Vec::new(),
    }
}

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
        on_demand: state.on_demand.clone(),
        history: state.history.clone(),
        us_treasury: state.us_treasury.clone(),
        news: state.news.clone(),
        agenda: state.agenda.clone(),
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

/// Confere o token do MCP e diz quem chama. O corpo acima do teto é
/// recusado com o motivo em pt-BR: pelo `Content-Length`, antes de ler; sem
/// ele, o SDK para a leitura no teto e o 413 dele vira o nosso.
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
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared.is_some_and(|length| length > BODY_LIMIT as u64) {
        return too_large().into_response();
    }
    request.extensions_mut().insert(McpCaller {
        user,
        client_key: identity.client,
    });
    let response = next.run(request).await;
    if response.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return too_large().into_response();
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_large_is_a_problem_json_413_in_portuguese() {
        let error = too_large();
        assert_eq!(error.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(error.code, "payload_too_large");
        assert!(error.detail.contains("16 MiB"), "{}", error.detail);
    }

    #[test]
    fn disabled_is_a_clear_404() {
        let error = mcp_disabled();
        assert_eq!(error.status, StatusCode::NOT_FOUND);
        assert_eq!(error.code, "mcp_disabled");
    }
}
