//! O servidor MCP do Prumo em `/mcp` (docs/mcp.md): um assistente de IA da
//! própria pessoa lê os ativos que ela segue (e os da carteira, sem valores),
//! lê o questionário e responde as perguntas, com histórico e "Desfazer".
//! Nada da carteira sai daqui: nem posição, nem valor, nem lançamento.
//!
//! O SDK oficial (`rmcp`) roda sem sessão: cada pedido HTTP se resolve
//! sozinho, nas duas réplicas. Quem chama vem do token do Access (o
//! `http::mcp` confere e põe o [`McpCaller`] no pedido); o interruptor da
//! pessoa, o cliente bloqueado e o limite de escritas valem em toda chamada de
//! ferramenta, e toda chamada fica registrada.

mod tools;

use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    InitializeRequestParams, InitializeResult, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::auth::Authenticator;
use crate::domain::answers::{clean_client_name, Client, UNKNOWN_CLIENT};
use crate::store::assistants::{CallKind, NewAccess};
use crate::store::{Store, StoreError};

pub use tools::ToolName;

/// O MCP como o servidor subiu (docs/mcp.md, "Configuração").
pub struct McpSettings {
    /// Quem confere o token do `/mcp` (o AUD do MCP, só o cabeçalho). `None`:
    /// o MCP está desligado neste servidor.
    pub auth: Option<Arc<dyn Authenticator>>,
    /// O endereço público (`MCP_PUBLIC_URL`).
    pub public_url: Option<String>,
    /// O host aceito no cabeçalho `Host`.
    pub public_host: Option<String>,
    /// O endereço do site (`APP_PUBLIC_URL`), para as respostas apontarem a
    /// Página do ativo.
    pub app_url: Option<String>,
    pub writes_per_minute: u32,
    /// As variáveis que faltam para ligar (vazio quando ligado).
    pub missing: Vec<&'static str>,
}

impl McpSettings {
    /// Desligado: faltam `missing`.
    pub fn disabled(missing: Vec<&'static str>) -> Self {
        Self {
            auth: None,
            public_url: None,
            public_host: None,
            app_url: None,
            writes_per_minute: 60,
            missing,
        }
    }

    pub fn enabled(&self) -> bool {
        self.auth.is_some()
    }
}

/// Quem chama o `/mcp`: a pessoa e o cliente que o token identifica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpCaller {
    pub user: Uuid,
    /// `oauth:<id>` ou `service:<id>`; `None`: o token não identifica.
    pub client_key: Option<String>,
}

/// As instruções que o assistente lê ao conectar.
const INSTRUCTIONS: &str = "Prumo: o questionário de estudo dos ativos que a pessoa segue. \
Use list_followed_assets para ver os ativos e o andamento do questionário, \
get_questionnaire para ver as perguntas (com a resposta do dado público e a da pessoa) e \
answer_questions para responder Sim, Não ou limpar, com uma nota curta do motivo. \
Toda resposta fica no histórico do Prumo e se desfaz (undo_last_batch, ou o Desfazer na \
Página do ativo). A resposta da pessoa vence a do dado. Não há dados da carteira aqui: \
nem posição, nem valor, nem lançamento.";

/// O servidor de um pedido.
#[derive(Clone)]
pub struct PrumoMcp {
    store: Store,
    settings: Arc<McpSettings>,
}

impl PrumoMcp {
    pub fn new(store: Store, settings: Arc<McpSettings>) -> Self {
        Self { store, settings }
    }

    /// O cliente da chamada: a chave do token e o nome que o assistente
    /// informou (no próprio pedido ou, com chave, numa vez anterior).
    async fn client(
        &self,
        caller: &McpCaller,
        info: Option<&Implementation>,
    ) -> Result<Client, StoreError> {
        let key = caller
            .client_key
            .clone()
            .unwrap_or_else(|| UNKNOWN_CLIENT.to_owned());
        let mut name = info.and_then(informed_name);
        if name.is_none() && key != UNKNOWN_CLIENT {
            name = self.store.assistant_client_name(caller.user, &key).await?;
        }
        Ok(Client { key, name })
    }

    /// Uma chamada de ferramenta: as travas, a ferramenta e o registro.
    async fn run(
        &self,
        caller: &McpCaller,
        tool: ToolName,
        arguments: &rmcp::model::JsonObject,
        info: Option<&Implementation>,
    ) -> Result<CallToolResult, StoreError> {
        let now = OffsetDateTime::now_utc();
        let client = self.client(caller, info).await?;
        let seen = self
            .store
            .touch_assistant_client(caller.user, &client, now)
            .await?;
        let refusal = self
            .refusal(caller.user, tool, seen.blocked_at, now)
            .await?;
        let outcome = match refusal {
            Some(refusal) => tools::Outcome::refused(refusal),
            None => {
                let ctx = tools::Ctx {
                    store: &self.store,
                    user: caller.user,
                    client: &client,
                    app_url: self.settings.app_url.as_deref(),
                    now,
                };
                tools::run(tool, arguments, &ctx).await
            }
        };
        let entry = NewAccess {
            user: caller.user,
            client: &client,
            tool: tool.as_str(),
            kind: if tool.writes() {
                CallKind::Write
            } else {
                CallKind::Read
            },
            market: outcome.market.as_deref(),
            symbol: outcome.symbol.as_deref(),
            outcome: outcome.code(),
            count: outcome.count,
            batch_id: outcome.batch_id,
            at: now,
        };
        if let Err(error) = self.store.log_assistant_access(&entry).await {
            tracing::error!(error = %error, "chamada do MCP nao registrada");
        }
        Ok(outcome.into_result())
    }

    /// Por que a chamada é recusada antes de rodar: acesso desligado, cliente
    /// bloqueado ou limite de escritas.
    async fn refusal(
        &self,
        user: Uuid,
        tool: ToolName,
        blocked_at: Option<OffsetDateTime>,
        now: OffsetDateTime,
    ) -> Result<Option<tools::Refusal>, StoreError> {
        if !self.store.assistant_access(user).await?.enabled {
            return Ok(Some(tools::Refusal::new(
                "refused_disabled",
                "O acesso de assistentes de IA está desligado no Prumo. A pessoa liga em \
                 Ajustes › Assistentes de IA.",
            )));
        }
        if blocked_at.is_some() {
            return Ok(Some(tools::Refusal::new(
                "refused_blocked",
                "Este assistente foi bloqueado no Prumo (Ajustes › Assistentes de IA).",
            )));
        }
        if tool.writes() {
            let limit = self.settings.writes_per_minute;
            let recent = self
                .store
                .assistant_writes_since(user, now - Duration::minutes(1))
                .await?;
            if recent >= limit {
                return Ok(Some(tools::Refusal::new(
                    "refused_rate_limit",
                    format!(
                        "Limite de {limit} escritas por minuto atingido. Espere um minuto e \
                         tente de novo."
                    ),
                )));
            }
        }
        Ok(None)
    }
}

/// O nome que o assistente informou: o título, ou o nome.
fn informed_name(info: &Implementation) -> Option<String> {
    info.title
        .as_deref()
        .and_then(clean_client_name)
        .or_else(|| clean_client_name(&info.name))
}

/// O [`McpCaller`] que o `http::mcp` pôs no pedido HTTP.
fn caller(context: &RequestContext<RoleServer>) -> Option<McpCaller> {
    context
        .extensions
        .get::<axum::http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<McpCaller>())
        .cloned()
}

fn failure() -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(
        "Não deu para falar com o Prumo agora. Tente de novo em instantes.",
    )])
}

impl ServerHandler for PrumoMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("prumo", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        context.peer.set_peer_info(request.clone());
        // O cliente identificado pelo token guarda o nome que informou aqui:
        // as chamadas seguintes (sem sessão) chegam sem ele.
        if let Some(caller) = caller(&context) {
            let client = self.client(&caller, Some(&request.client_info)).await;
            let touched = match client {
                Ok(client) => {
                    self.store
                        .touch_assistant_client(caller.user, &client, OffsetDateTime::now_utc())
                        .await
                }
                Err(error) => Err(error),
            };
            if let Err(error) = touched {
                tracing::error!(error = %error, "cliente do MCP nao registrado");
            }
        }
        self.negotiate_initialize(&request)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools::catalog()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools::catalog().into_iter().find(|tool| tool.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let caller = caller(&context)
            .ok_or_else(|| ErrorData::internal_error("pedido sem identidade", None))?;
        let tool = ToolName::parse(&request.name).ok_or_else(|| {
            ErrorData::invalid_params(format!("ferramenta desconhecida: {}", request.name), None)
        })?;
        let arguments = request.arguments.unwrap_or_default();
        let info = context.meta.client_info();
        let result = match self.run(&caller, tool, &arguments, info.as_ref()).await {
            Ok(result) => result,
            Err(error) => {
                tracing::error!(error = %error, tool = tool.as_str(), "ferramenta do MCP falhou");
                failure()
            }
        };
        Ok(result.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_informed_name_prefers_the_title() {
        let mut info = Implementation::new("claude-ai", "1.0");
        assert_eq!(informed_name(&info).as_deref(), Some("claude-ai"));
        info.title = Some(" Claude ".into());
        assert_eq!(informed_name(&info).as_deref(), Some("Claude"));
        info.title = Some("  ".into());
        assert_eq!(informed_name(&info).as_deref(), Some("claude-ai"));
    }

    #[test]
    fn disabled_settings_list_what_is_missing() {
        let settings = McpSettings::disabled(vec!["MCP_PUBLIC_URL"]);
        assert!(!settings.enabled());
        assert_eq!(settings.missing, vec!["MCP_PUBLIC_URL"]);
    }
}
