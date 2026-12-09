//! Configuração lida do ambiente, uma vez, no arranque.
//!
//! O binário recusa subir com configuração pela metade: sem `DATABASE_URL`,
//! sem `AUTH_MODE`, ou em modo Access sem team e AUD. Falhar no arranque é
//! melhor que subir aceitando requisição que não sabe autenticar.

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthConfig {
    /// Cloudflare Access: JWT do team, conferido pelo AUD da aplicação.
    CloudflareAccess {
        team_domain: String,
        audience: String,
    },
    /// Desenvolvimento: toda requisição é esta pessoa.
    Dev { email: String },
}

/// O servidor MCP em `/mcp` (docs/mcp.md). Ligado no modo Access com
/// `CF_ACCESS_MCP_AUD` e `MCP_PUBLIC_URL`; no modo dev, só com
/// `MCP_PUBLIC_URL`. Desligado, `/mcp` responde `404 mcp_disabled`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpConfig {
    /// `CF_ACCESS_MCP_AUD`: o AUD da aplicação do Access do MCP, outra que a
    /// do site. Um token de um não abre o outro.
    pub audience: Option<String>,
    /// `MCP_PUBLIC_URL`: o endereço público do servidor
    /// (`https://<host do MCP>/mcp`). O host é o único aceito no cabeçalho
    /// `Host` do `/mcp`, e a tela de Ajustes mostra o endereço.
    pub public_url: Option<String>,
    /// `APP_PUBLIC_URL`: o endereço do site, para as respostas das ferramentas
    /// apontarem a Página do ativo ("para conferir ou desfazer").
    pub app_url: Option<String>,
    /// `MCP_WRITES_PER_MINUTE`: escritas aceitas por pessoa por minuto
    /// (padrão 60).
    pub writes_per_minute: u32,
}

impl McpConfig {
    /// As variáveis que faltam para ligar o MCP, na ordem da documentação.
    pub fn missing(&self, auth: &AuthConfig) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if matches!(auth, AuthConfig::CloudflareAccess { .. }) && self.audience.is_none() {
            missing.push("CF_ACCESS_MCP_AUD");
        }
        if self.public_url.is_none() {
            missing.push("MCP_PUBLIC_URL");
        }
        missing
    }

    /// O host do endereço público (o `Host` aceito no `/mcp`).
    pub fn public_host(&self) -> Option<String> {
        self.public_url.as_deref().and_then(url_host)
    }
}

fn url_host(raw: &str) -> Option<String> {
    reqwest::Url::parse(raw)
        .ok()
        .filter(|u| matches!(u.scheme(), "https" | "http"))
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
}

/// Um endereço público (`https://…`, ou `http://` em desenvolvimento), sem a
/// barra do fim.
fn public_url(name: &'static str, value: Option<String>) -> Result<Option<String>, ConfigError> {
    match value {
        None => Ok(None),
        Some(value) if url_host(&value).is_some() => {
            Ok(Some(value.trim_end_matches('/').to_owned()))
        }
        Some(value) => Err(ConfigError::Invalid { name, value }),
    }
}

/// Um segredo do ambiente. O `Debug` não o mostra: a `Config` inteira vai parar
/// em log de arranque e em mensagem de teste que falha.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// O valor, só para quem vai usá-lo (os clientes do Telegram e da brapi).
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub port: u16,
    pub operational_port: u16,
    pub database_url: String,
    /// Teto de conexões do pool de cada réplica. O papel do app no Postgres
    /// aceita 20; no canário convivem 4 pods (2 estáveis + 2 novos), então o
    /// padrão 4 cabe com folga (16).
    pub database_max_connections: u32,
    pub static_dir: String,
    pub auth: AuthConfig,
    pub quotes_enabled: bool,
    /// Preço ao vivo pelo streamer do Yahoo (com `quotes_enabled`).
    pub quotes_stream: bool,
    pub quotes_refresh: Duration,
    /// Setor e segmento dos papeis, de fontes publicas da B3 e da CVM.
    pub sectors_enabled: bool,
    /// Indicadores fundamentalistas (DFP/ITR e informes de FII da CVM).
    pub fundamentals_enabled: bool,
    /// Horário de Brasília da tarefa diária de desempenho (`None` = desligada).
    pub snapshot_at: Option<time::Time>,
    /// Token do bot do Telegram (`TELEGRAM_BOT_TOKEN`). Sem ele, os alertas
    /// ficam desligados: a tela diz isso, sem erro.
    pub telegram_bot_token: Option<Secret>,
    /// Token da brapi (`BRAPI_TOKEN`), só do servidor. Sem ele, os logos dos
    /// ativos ficam desligados e todo ativo usa o ícone de iniciais.
    pub brapi_token: Option<Secret>,
    /// `User-Agent` dos pedidos à SEC (`SEC_USER_AGENT`, "Nome Sobrenome
    /// contato@exemplo.com"), que a política de acesso justo da SEC exige. Sem
    /// ele, os fundamentos dos EUA ficam desligados (a tela diz o motivo).
    /// Nunca vai a log: é nome e e-mail de uma pessoa.
    pub sec_user_agent: Option<Secret>,
    pub mcp: McpConfig,
    pub version: String,
    pub commit: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("variavel obrigatoria ausente ou vazia: {0}")]
    Missing(&'static str),
    #[error("valor invalido em {name}: {value}")]
    Invalid { name: &'static str, value: String },
}

/// Conexões do teto da réplica que ficam com as tarefas em segundo plano
/// (`Config::pool_split`).
pub const BACKGROUND_CONNECTIONS: u32 = 1;

impl Config {
    /// Como o teto de conexões da réplica se divide: `(telas, segundo plano)`.
    /// As tarefas em segundo plano (cotações, renda, mercado, universo, ETF,
    /// SEC, lista de estudo...) dividem [`BACKGROUND_CONNECTIONS`] num pool
    /// próprio, e as telas ficam com o resto, sempre: nenhuma rodada tira
    /// conexão de uma requisição. Com teto menor que 3 não há o que dividir
    /// (`None`: um pool só).
    pub fn pool_split(&self) -> Option<(u32, u32)> {
        let total = self.database_max_connections;
        (total >= 3).then(|| (total - BACKGROUND_CONNECTIONS, BACKGROUND_CONNECTIONS))
    }

    /// Lê do ambiente do processo.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Lê de uma função de busca — é o que deixa testar sem mexer no ambiente.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |name: &str| {
            lookup(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let required = |name: &'static str| get(name).ok_or(ConfigError::Missing(name));
        let number = |name: &'static str, default: u64| -> Result<u64, ConfigError> {
            match get(name) {
                None => Ok(default),
                Some(value) => value
                    .parse()
                    .map_err(|_| ConfigError::Invalid { name, value }),
            }
        };
        let port = |name: &'static str, default: u64| -> Result<u16, ConfigError> {
            let value = number(name, default)?;
            u16::try_from(value).map_err(|_| ConfigError::Invalid {
                name,
                value: value.to_string(),
            })
        };

        let auth = match required("AUTH_MODE")?.as_str() {
            "cloudflare-access" => AuthConfig::CloudflareAccess {
                team_domain: required("CF_ACCESS_TEAM_DOMAIN")?,
                audience: required("CF_ACCESS_AUD")?,
            },
            "dev" => AuthConfig::Dev {
                email: get("DEV_USER_EMAIL").unwrap_or_else(|| "dev@prumo.local".to_owned()),
            },
            other => {
                return Err(ConfigError::Invalid {
                    name: "AUTH_MODE",
                    value: other.to_owned(),
                });
            }
        };

        let flag = |name: &'static str| -> Result<bool, ConfigError> {
            match get(name).as_deref() {
                None | Some("true") => Ok(true),
                Some("false") => Ok(false),
                Some(other) => Err(ConfigError::Invalid {
                    name,
                    value: other.to_owned(),
                }),
            }
        };

        Ok(Self {
            port: port("PORT", 8080)?,
            operational_port: port("OPERATIONAL_PORT", 9090)?,
            database_url: required("DATABASE_URL")?,
            database_max_connections: u32::try_from(number("DATABASE_MAX_CONNECTIONS", 4)?)
                .ok()
                .filter(|n| (1..=100).contains(n))
                .ok_or_else(|| ConfigError::Invalid {
                    name: "DATABASE_MAX_CONNECTIONS",
                    value: get("DATABASE_MAX_CONNECTIONS").unwrap_or_default(),
                })?,
            static_dir: get("STATIC_DIR").unwrap_or_else(|| "static".to_owned()),
            auth,
            quotes_enabled: flag("QUOTES_ENABLED")?,
            quotes_stream: flag("QUOTES_STREAM")?,
            quotes_refresh: Duration::from_secs(number("QUOTES_REFRESH_SECS", 900)?.max(60)),
            sectors_enabled: flag("SECTORS_ENABLED")?,
            fundamentals_enabled: flag("FUNDAMENTALS_ENABLED")?,
            snapshot_at: snapshot_time(get("SNAPSHOT_AT"))?,
            telegram_bot_token: get("TELEGRAM_BOT_TOKEN").map(Secret::new),
            brapi_token: get("BRAPI_TOKEN").map(Secret::new),
            sec_user_agent: get("SEC_USER_AGENT").map(Secret::new),
            mcp: McpConfig {
                audience: get("CF_ACCESS_MCP_AUD"),
                public_url: public_url("MCP_PUBLIC_URL", get("MCP_PUBLIC_URL"))?,
                app_url: public_url("APP_PUBLIC_URL", get("APP_PUBLIC_URL"))?,
                writes_per_minute: u32::try_from(number("MCP_WRITES_PER_MINUTE", 60)?)
                    .ok()
                    .filter(|n| (1..=1000).contains(n))
                    .ok_or_else(|| ConfigError::Invalid {
                        name: "MCP_WRITES_PER_MINUTE",
                        value: get("MCP_WRITES_PER_MINUTE").unwrap_or_default(),
                    })?,
            },
            version: get("APP_VERSION").unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned()),
            commit: get("GIT_SHA").unwrap_or_else(|| "unknown".to_owned()),
        })
    }
}

/// `SNAPSHOT_AT`: `HH:MM` no horário de Brasília (padrão 19:00, depois do
/// fechamento da B3), ou `off`.
fn snapshot_time(value: Option<String>) -> Result<Option<time::Time>, ConfigError> {
    let invalid = |value: &str| ConfigError::Invalid {
        name: "SNAPSHOT_AT",
        value: value.to_owned(),
    };
    match value.as_deref() {
        None => Ok(Some(time::macros::time!(19:00))),
        Some("off") => Ok(None),
        Some(text) => {
            let (hour, minute) = text.split_once(':').ok_or_else(|| invalid(text))?;
            let hour: u8 = hour.parse().map_err(|_| invalid(text))?;
            let minute: u8 = minute.parse().map_err(|_| invalid(text))?;
            time::Time::from_hms(hour, minute, 0)
                .map(Some)
                .map_err(|_| invalid(text))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn access_mode_needs_team_and_audience() {
        let base = [
            ("DATABASE_URL", "postgres://x"),
            ("AUTH_MODE", "cloudflare-access"),
        ];
        assert_eq!(
            Config::from_lookup(lookup(&base)),
            Err(ConfigError::Missing("CF_ACCESS_TEAM_DOMAIN"))
        );

        let mut full = base.to_vec();
        full.push(("CF_ACCESS_TEAM_DOMAIN", "time.cloudflareaccess.com"));
        full.push(("CF_ACCESS_AUD", "  "));
        assert_eq!(
            Config::from_lookup(lookup(&full)),
            Err(ConfigError::Missing("CF_ACCESS_AUD"))
        );

        full.pop();
        full.push(("CF_ACCESS_AUD", "abc"));
        full.push(("GIT_SHA", "a1b2c3d"));
        let config = Config::from_lookup(lookup(&full)).unwrap();
        assert_eq!(
            config.auth,
            AuthConfig::CloudflareAccess {
                team_domain: "time.cloudflareaccess.com".into(),
                audience: "abc".into()
            }
        );
        assert_eq!(config.port, 8080);
        assert_eq!(config.operational_port, 9090);
        assert_eq!(config.static_dir, "static");
        assert!(config.quotes_enabled);
        assert!(config.quotes_stream);
        assert_eq!(config.database_max_connections, 4);
        assert_eq!(config.pool_split(), Some((3, 1)));
        assert!(config.sectors_enabled);
        assert!(config.fundamentals_enabled);
        assert_eq!(config.quotes_refresh, Duration::from_secs(900));
        assert_eq!(config.snapshot_at, Some(time::macros::time!(19:00)));
        assert_eq!(config.commit, "a1b2c3d");
    }

    #[test]
    fn dev_mode_has_a_default_email() {
        let config = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://x"),
            ("AUTH_MODE", "dev"),
            ("PORT", "3000"),
            ("QUOTES_ENABLED", "false"),
            ("QUOTES_STREAM", "false"),
            ("QUOTES_REFRESH_SECS", "5"),
            ("DATABASE_MAX_CONNECTIONS", "8"),
            ("SECTORS_ENABLED", "false"),
            ("FUNDAMENTALS_ENABLED", "false"),
        ]))
        .unwrap();
        assert_eq!(
            config.auth,
            AuthConfig::Dev {
                email: "dev@prumo.local".into()
            }
        );
        assert_eq!(config.port, 3000);
        assert!(!config.quotes_enabled);
        assert!(!config.quotes_stream);
        assert_eq!(config.database_max_connections, 8);
        assert_eq!(config.pool_split(), Some((7, 1)));
        let small = Config {
            database_max_connections: 2,
            ..config.clone()
        };
        assert_eq!(small.pool_split(), None);
        assert!(!config.sectors_enabled);
        assert!(!config.fundamentals_enabled);
        assert_eq!(config.quotes_refresh, Duration::from_secs(60));
    }

    #[test]
    fn snapshot_time_is_configurable() {
        let with = |value: &str| {
            Config::from_lookup(lookup(&[
                ("DATABASE_URL", "postgres://x"),
                ("AUTH_MODE", "dev"),
                ("SNAPSHOT_AT", value),
            ]))
        };
        assert_eq!(
            with("18:45").unwrap().snapshot_at,
            Some(time::macros::time!(18:45))
        );
        assert_eq!(with("off").unwrap().snapshot_at, None);
        for bad in ["19", "25:00", "19:60", "sete:00", "19:xx"] {
            assert!(matches!(
                with(bad),
                Err(ConfigError::Invalid {
                    name: "SNAPSHOT_AT",
                    ..
                })
            ));
        }
    }

    #[test]
    fn mcp_needs_its_own_audience_and_public_url() {
        let access = |pairs: &[(&str, &str)]| {
            let mut all = vec![
                ("DATABASE_URL", "postgres://x"),
                ("AUTH_MODE", "cloudflare-access"),
                ("CF_ACCESS_TEAM_DOMAIN", "time.cloudflareaccess.com"),
                ("CF_ACCESS_AUD", "site"),
            ];
            all.extend_from_slice(pairs);
            Config::from_lookup(lookup(&all))
        };
        let off = access(&[]).unwrap();
        assert_eq!(
            off.mcp.missing(&off.auth),
            vec!["CF_ACCESS_MCP_AUD", "MCP_PUBLIC_URL"]
        );
        assert_eq!(off.mcp.writes_per_minute, 60);
        let on = access(&[
            ("CF_ACCESS_MCP_AUD", "mcp"),
            ("MCP_PUBLIC_URL", "https://mcp.exemplo.com/mcp/"),
            ("APP_PUBLIC_URL", "https://app.exemplo.com"),
            ("MCP_WRITES_PER_MINUTE", "30"),
        ])
        .unwrap();
        assert!(on.mcp.missing(&on.auth).is_empty());
        assert_eq!(
            on.mcp.public_url.as_deref(),
            Some("https://mcp.exemplo.com/mcp")
        );
        assert_eq!(on.mcp.public_host().as_deref(), Some("mcp.exemplo.com"));
        assert_eq!(on.mcp.writes_per_minute, 30);
        assert!(matches!(
            access(&[("MCP_PUBLIC_URL", "mcp.exemplo.com")]),
            Err(ConfigError::Invalid {
                name: "MCP_PUBLIC_URL",
                ..
            })
        ));
        assert!(matches!(
            access(&[("MCP_WRITES_PER_MINUTE", "0")]),
            Err(ConfigError::Invalid {
                name: "MCP_WRITES_PER_MINUTE",
                ..
            })
        ));
        let dev = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://x"),
            ("AUTH_MODE", "dev"),
            ("MCP_PUBLIC_URL", "http://localhost:8081/mcp"),
        ]))
        .unwrap();
        assert!(dev.mcp.missing(&dev.auth).is_empty());
    }

    #[test]
    fn the_telegram_token_is_optional_and_never_printed() {
        let with = |pairs: &[(&str, &str)]| {
            let mut all = vec![("DATABASE_URL", "postgres://x"), ("AUTH_MODE", "dev")];
            all.extend_from_slice(pairs);
            Config::from_lookup(lookup(&all)).unwrap()
        };
        assert_eq!(with(&[]).telegram_bot_token, None);
        assert_eq!(
            with(&[("TELEGRAM_BOT_TOKEN", "  ")]).telegram_bot_token,
            None
        );
        let config = with(&[("TELEGRAM_BOT_TOKEN", " 123:segredo ")]);
        assert_eq!(
            config.telegram_bot_token.as_ref().map(Secret::expose),
            Some("123:segredo")
        );
        let printed = format!("{config:?}");
        assert!(!printed.contains("segredo"), "{printed}");
        assert!(printed.contains("Secret(***)"));
    }

    #[test]
    fn the_sec_user_agent_is_optional_and_never_printed() {
        let with = |pairs: &[(&str, &str)]| {
            let mut all = vec![("DATABASE_URL", "postgres://x"), ("AUTH_MODE", "dev")];
            all.extend_from_slice(pairs);
            Config::from_lookup(lookup(&all)).unwrap()
        };
        assert_eq!(with(&[]).sec_user_agent, None);
        assert_eq!(with(&[("SEC_USER_AGENT", "  ")]).sec_user_agent, None);
        let config = with(&[("SEC_USER_AGENT", " Fulano de Tal contato@exemplo.com ")]);
        assert_eq!(
            config.sec_user_agent.as_ref().map(Secret::expose),
            Some("Fulano de Tal contato@exemplo.com")
        );
        let printed = format!("{config:?}");
        assert!(!printed.contains("contato@exemplo.com"), "{printed}");
    }

    #[test]
    fn the_brapi_token_is_optional_and_never_printed() {
        let with = |pairs: &[(&str, &str)]| {
            let mut all = vec![("DATABASE_URL", "postgres://x"), ("AUTH_MODE", "dev")];
            all.extend_from_slice(pairs);
            Config::from_lookup(lookup(&all)).unwrap()
        };
        assert_eq!(with(&[]).brapi_token, None);
        assert_eq!(with(&[("BRAPI_TOKEN", "   ")]).brapi_token, None);
        let config = with(&[("BRAPI_TOKEN", " chave-da-brapi ")]);
        assert_eq!(
            config.brapi_token.as_ref().map(Secret::expose),
            Some("chave-da-brapi")
        );
        let printed = format!("{config:?}");
        assert!(!printed.contains("chave-da-brapi"), "{printed}");
        assert!(printed.contains("Secret(***)"));
    }

    #[test]
    fn refuses_half_configuration() {
        assert_eq!(
            Config::from_lookup(lookup(&[])),
            Err(ConfigError::Missing("AUTH_MODE"))
        );
        assert_eq!(
            Config::from_lookup(lookup(&[("AUTH_MODE", "dev")])),
            Err(ConfigError::Missing("DATABASE_URL"))
        );
        assert!(matches!(
            Config::from_lookup(lookup(&[("AUTH_MODE", "open"), ("DATABASE_URL", "x")])),
            Err(ConfigError::Invalid {
                name: "AUTH_MODE",
                ..
            })
        ));
        assert!(matches!(
            Config::from_lookup(lookup(&[
                ("AUTH_MODE", "dev"),
                ("DATABASE_URL", "x"),
                ("PORT", "99999")
            ])),
            Err(ConfigError::Invalid { name: "PORT", .. })
        ));
        assert!(matches!(
            Config::from_lookup(lookup(&[
                ("AUTH_MODE", "dev"),
                ("DATABASE_URL", "x"),
                ("QUOTES_ENABLED", "talvez")
            ])),
            Err(ConfigError::Invalid {
                name: "QUOTES_ENABLED",
                ..
            })
        ));
        assert!(matches!(
            Config::from_lookup(lookup(&[
                ("AUTH_MODE", "dev"),
                ("DATABASE_URL", "x"),
                ("QUOTES_STREAM", "sim")
            ])),
            Err(ConfigError::Invalid {
                name: "QUOTES_STREAM",
                ..
            })
        ));
        for bad in ["0", "101", "muitas"] {
            assert!(matches!(
                Config::from_lookup(lookup(&[
                    ("AUTH_MODE", "dev"),
                    ("DATABASE_URL", "x"),
                    ("DATABASE_MAX_CONNECTIONS", bad)
                ])),
                Err(ConfigError::Invalid {
                    name: "DATABASE_MAX_CONNECTIONS",
                    ..
                })
            ));
        }
        assert!(matches!(
            Config::from_lookup(lookup(&[
                ("AUTH_MODE", "dev"),
                ("DATABASE_URL", "x"),
                ("QUOTES_REFRESH_SECS", "x")
            ])),
            Err(ConfigError::Invalid {
                name: "QUOTES_REFRESH_SECS",
                ..
            })
        ));
    }
}
