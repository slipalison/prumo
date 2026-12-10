//! Quem está chamando.
//!
//! Em produção, o Cloudflare Access autentica na borda e manda o JWT em
//! `Cf-Access-Jwt-Assertion` (e no cookie `CF_Authorization`). O gateway do
//! cluster já confere o token; o app confere de novo — assinatura pelo JWKS do
//! team, `iss`, `aud` e `exp` — porque a política do gateway é de outro
//! repositório e um erro lá não pode abrir a carteira de ninguém.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::http::{header, HeaderMap};
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use time::OffsetDateTime;
use tokio::sync::{Mutex, RwLock};

use crate::error::ApiError;

const ACCESS_HEADER: &str = "cf-access-jwt-assertion";
const ACCESS_COOKIE: &str = "CF_Authorization";
/// Intervalo mínimo entre duas buscas do JWKS provocadas por `kid` desconhecido.
/// Conta a partir do FIM da busca: marcar antes faria um token válido ser
/// recusado durante o intervalo inteiro se a primeira busca falhasse.
const REFRESH_COOLDOWN: Duration = Duration::from_secs(30);

/// A pessoa autenticada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub email: String,
    /// Quando a credencial vence. Uma conexão longa (o stream da carteira)
    /// termina aqui, e a reconexão passa pelo Access de novo.
    pub expires_at: Option<OffsetDateTime>,
    /// O cliente que o token identifica, quando identifica: `oauth:<id>` (a
    /// claim `client_id` ou `azp` de um token OAuth) ou `service:<id>` (a
    /// `common_name` de um token de serviço do Access). O MCP guarda quem
    /// respondeu por aqui (docs/mcp.md); o site não usa.
    pub client: Option<String>,
}

#[async_trait]
pub trait Authenticator: Send + Sync {
    async fn authenticate(&self, headers: &HeaderMap) -> Result<Identity, ApiError>;
}

/// Desenvolvimento: toda requisição é a mesma pessoa.
pub struct DevAuthenticator {
    email: String,
}

impl DevAuthenticator {
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            email: email.into(),
        }
    }
}

#[async_trait]
impl Authenticator for DevAuthenticator {
    async fn authenticate(&self, _headers: &HeaderMap) -> Result<Identity, ApiError> {
        Ok(Identity {
            email: self.email.clone(),
            expires_at: None,
            client: None,
        })
    }
}

#[derive(Debug, Deserialize)]
struct Jwks {
    keys: Vec<Jwk>,
}

#[derive(Debug, Deserialize)]
struct Jwk {
    kid: String,
    kty: String,
    n: Option<String>,
    e: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AccessClaims {
    email: Option<String>,
    exp: Option<i64>,
    /// OAuth: o cliente que pediu o token (o Access não documenta mandar; se
    /// um dia mandar, o MCP passa a separar os clientes).
    client_id: Option<String>,
    azp: Option<String>,
    /// Token de serviço do Access: o Client ID dele.
    common_name: Option<String>,
}

impl AccessClaims {
    /// A chave do cliente que o token identifica (ver [`Identity::client`]).
    fn client(&self) -> Option<String> {
        let clean = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty() && v.len() <= 150 && !v.chars().any(char::is_control))
                .map(str::to_owned)
        };
        clean(&self.client_id)
            .or_else(|| clean(&self.azp))
            .map(|id| format!("oauth:{id}"))
            .or_else(|| clean(&self.common_name).map(|id| format!("service:{id}")))
    }
}

#[derive(Default)]
struct KeyCache {
    keys: HashMap<String, DecodingKey>,
    last_fetch_finished: Option<Instant>,
}

/// Confere o JWT do Cloudflare Access.
pub struct AccessAuthenticator {
    certs_url: String,
    validation: Validation,
    http: reqwest::Client,
    cache: RwLock<KeyCache>,
    fetching: Mutex<()>,
    /// Só o cabeçalho, sem o cookie: o `/mcp` não é aberto por navegador, e
    /// sem cookie um site de fora não chama a ferramenta com a sessão de
    /// quem está logado no Prumo.
    header_only: bool,
}

impl AccessAuthenticator {
    /// `team_domain` é o domínio do team (`<nome>.cloudflareaccess.com`).
    pub fn new(team_domain: &str, audience: &str, http: reqwest::Client) -> Self {
        let issuer = format!("https://{team_domain}");
        let certs_url = format!("{issuer}/cdn-cgi/access/certs");
        Self::with_endpoints(&issuer, &certs_url, audience, http)
    }

    /// Mesmo que [`AccessAuthenticator::new`], com emissor e JWKS explícitos.
    pub fn with_endpoints(
        issuer: &str,
        certs_url: &str,
        audience: &str,
        http: reqwest::Client,
    ) -> Self {
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[audience]);
        validation.set_issuer(&[issuer]);
        validation.leeway = 60;
        validation.set_required_spec_claims(&["exp", "iss", "aud"]);
        Self {
            certs_url: certs_url.to_owned(),
            validation,
            http,
            cache: RwLock::new(KeyCache::default()),
            fetching: Mutex::new(()),
            header_only: false,
        }
    }

    /// Lê o token só do cabeçalho `Cf-Access-Jwt-Assertion` (o `/mcp`).
    #[must_use]
    pub fn header_only(mut self) -> Self {
        self.header_only = true;
        self
    }

    async fn key_for(&self, kid: &str) -> Option<DecodingKey> {
        if let Some(key) = self.cache.read().await.keys.get(kid) {
            return Some(key.clone());
        }
        // Uma busca por vez; quem esperou confere de novo antes de buscar.
        let _guard = self.fetching.lock().await;
        {
            let cache = self.cache.read().await;
            if let Some(key) = cache.keys.get(kid) {
                return Some(key.clone());
            }
            if cache
                .last_fetch_finished
                .is_some_and(|at| at.elapsed() < REFRESH_COOLDOWN)
            {
                return None;
            }
        }
        let fetched = self.fetch_keys().await;
        let mut cache = self.cache.write().await;
        cache.last_fetch_finished = Some(Instant::now());
        match fetched {
            Ok(keys) => cache.keys = keys,
            Err(error) => {
                tracing::warn!(error = %error, "nao foi possivel buscar o JWKS do Access")
            }
        }
        cache.keys.get(kid).cloned()
    }

    async fn fetch_keys(&self) -> Result<HashMap<String, DecodingKey>, reqwest::Error> {
        let jwks: Jwks = self
            .http
            .get(&self.certs_url)
            .timeout(Duration::from_secs(5))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(jwks
            .keys
            .into_iter()
            .filter(|k| k.kty == "RSA")
            .filter_map(|k| {
                let key =
                    DecodingKey::from_rsa_components(k.n.as_deref()?, k.e.as_deref()?).ok()?;
                Some((k.kid, key))
            })
            .collect())
    }
}

#[async_trait]
impl Authenticator for AccessAuthenticator {
    async fn authenticate(&self, headers: &HeaderMap) -> Result<Identity, ApiError> {
        let token = if self.header_only {
            header_token(headers)
        } else {
            token_from(headers)
        }
        .ok_or_else(|| ApiError::unauthenticated("Sem credencial do Access."))?;
        let kid = decode_header(&token)
            .ok()
            .and_then(|h| h.kid)
            .ok_or_else(|| ApiError::unauthenticated("Credencial malformada."))?;
        let key = self
            .key_for(&kid)
            .await
            .ok_or_else(|| ApiError::unauthenticated("Chave da credencial desconhecida."))?;
        let data = decode::<AccessClaims>(&token, &key, &self.validation).map_err(|error| {
            tracing::info!(error = %error, "token do Access recusado");
            ApiError::unauthenticated("Credencial invalida ou expirada.")
        })?;
        let client = data.claims.client();
        let email = data
            .claims
            .email
            .map(|e| e.trim().to_lowercase())
            .filter(|e| e.contains('@'))
            .ok_or_else(|| ApiError::unauthenticated("Credencial sem e-mail."))?;
        let expires_at = data
            .claims
            .exp
            .and_then(|exp| OffsetDateTime::from_unix_timestamp(exp).ok());
        Ok(Identity {
            email,
            expires_at,
            client,
        })
    }
}

fn header_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(ACCESS_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

fn token_from(headers: &HeaderMap) -> Option<String> {
    if let Some(token) = header_token(headers) {
        return Some(token);
    }
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == ACCESS_COOKIE && !value.is_empty())
        .map(|(_, value)| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[tokio::test]
    async fn dev_mode_accepts_everyone_as_the_configured_email() {
        let auth = DevAuthenticator::new("eu@exemplo.com");
        let identity = auth.authenticate(&HeaderMap::new()).await.unwrap();
        assert_eq!(identity.email, "eu@exemplo.com");
    }

    #[test]
    fn token_comes_from_header_or_cookie() {
        let mut headers = HeaderMap::new();
        assert_eq!(token_from(&headers), None);
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("a=1; CF_Authorization=cookie-token; b=2"),
        );
        assert_eq!(token_from(&headers).as_deref(), Some("cookie-token"));
        headers.insert(ACCESS_HEADER, HeaderValue::from_static("header-token"));
        assert_eq!(token_from(&headers).as_deref(), Some("header-token"));
        headers.insert(ACCESS_HEADER, HeaderValue::from_static("  "));
        assert_eq!(token_from(&headers).as_deref(), Some("cookie-token"));
        assert_eq!(header_token(&headers), None);
    }

    #[test]
    fn the_client_comes_from_oauth_or_service_claims() {
        let claims =
            |client_id: Option<&str>, azp: Option<&str>, common_name: Option<&str>| AccessClaims {
                email: None,
                exp: None,
                client_id: client_id.map(str::to_owned),
                azp: azp.map(str::to_owned),
                common_name: common_name.map(str::to_owned),
            };
        assert_eq!(claims(None, None, None).client(), None);
        assert_eq!(
            claims(Some("abc"), Some("xyz"), Some("svc"))
                .client()
                .as_deref(),
            Some("oauth:abc")
        );
        assert_eq!(
            claims(Some(" "), Some("xyz"), None).client().as_deref(),
            Some("oauth:xyz")
        );
        assert_eq!(
            claims(None, None, Some("svc.access")).client().as_deref(),
            Some("service:svc.access")
        );
    }
}
