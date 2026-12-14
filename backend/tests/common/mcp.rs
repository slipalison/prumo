//! O MCP de ponta a ponta nos testes: o app com o site e o `/mcp` em AUDs
//! diferentes do Access (JWKS falso, chave RSA gerada no teste), as chamadas
//! de ferramenta e os atalhos da tela que os testes do assistente usam.

use std::sync::Arc;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::{KeyPair, KeySize, PublicKeyComponents};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use http_body_util::BodyExt;
use prumo::auth::{AccessAuthenticator, Authenticator};
use prumo::history::HistoryProvider;
use prumo::mcp::McpSettings;
use serde_json::{json, Value};
use tower::ServiceExt;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{app_with_auth, tempfile_dir, Database, FakeQuotes, Reply};

pub const SITE_AUD: &str = "aud-do-site";
pub const MCP_AUD: &str = "aud-do-mcp";
pub const HOST: &str = "mcp.prumo.test";
pub const EMAIL: &str = "eu@prumo.test";

pub struct Key {
    pair: KeyPair,
    jwk: Value,
}

fn key() -> Key {
    let pair = KeyPair::generate(KeySize::Rsa2048).unwrap();
    let public = PublicKeyComponents::<Vec<u8>>::from(pair.public_key());
    Key {
        jwk: json!({
            "kid": "k1", "kty": "RSA", "alg": "RS256", "use": "sig",
            "n": URL_SAFE_NO_PAD.encode(&public.n),
            "e": URL_SAFE_NO_PAD.encode(&public.e),
        }),
        pair,
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// Um JWT RS256 do Access com o AUD dado (e as claims extras).
pub fn token(key: &Key, issuer: &str, aud: &str, extra: Value) -> String {
    let mut claims = json!({
        "aud": [aud], "iss": issuer, "email": EMAIL,
        "exp": now() + 600, "iat": now(), "sub": "123",
    });
    if let (Some(claims), Some(extra)) = (claims.as_object_mut(), extra.as_object()) {
        claims.extend(extra.clone());
    }
    let header = json!({ "alg": "RS256", "typ": "JWT", "kid": "k1" });
    let input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    );
    let mut signature = vec![0u8; key.pair.public_modulus_len()];
    key.pair
        .sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            input.as_bytes(),
            &mut signature,
        )
        .unwrap();
    format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature))
}

fn access(server: &MockServer, aud: &str) -> AccessAuthenticator {
    AccessAuthenticator::with_endpoints(
        &server.uri(),
        &format!("{}/cdn-cgi/access/certs", server.uri()),
        aud,
        reqwest::Client::new(),
    )
}

/// O app com o site no AUD do site e o MCP no AUD do MCP.
pub struct Fixture {
    pub router: Router,
    pub key: Key,
    pub issuer: String,
    _jwks: MockServer,
    _dir: tempfile_dir::Dir,
}

impl Fixture {
    pub fn site(&self) -> String {
        token(&self.key, &self.issuer, SITE_AUD, json!({}))
    }

    pub fn mcp(&self) -> String {
        token(&self.key, &self.issuer, MCP_AUD, json!({}))
    }
}

/// O app de teste com o MCP ligado e `writes_per_minute` escritas por minuto.
pub async fn fixture(db: &Database, writes_per_minute: u32) -> Fixture {
    build(db, writes_per_minute, None).await
}

/// O app de teste com o MCP ligado e o histórico sob demanda (EUA e cripto)
/// pelo provedor dado.
pub async fn fixture_with_history(db: &Database, history: Arc<dyn HistoryProvider>) -> Fixture {
    build(db, 30, Some(history)).await
}

async fn build(
    db: &Database,
    writes_per_minute: u32,
    history: Option<Arc<dyn HistoryProvider>>,
) -> Fixture {
    let key = key();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cdn-cgi/access/certs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "keys": [key.jwk] })))
        .mount(&server)
        .await;
    let dir = tempfile_dir::Dir::new();
    let site: Arc<dyn Authenticator> = Arc::new(access(&server, SITE_AUD));
    let app = app_with_auth(&db.store, site, FakeQuotes::with_market(), &dir.path());
    let settings = McpSettings {
        auth: Some(Arc::new(access(&server, MCP_AUD).header_only())),
        public_url: Some(format!("https://{HOST}/mcp")),
        public_host: Some(HOST.to_owned()),
        app_url: Some("https://app.prumo.test".to_owned()),
        writes_per_minute,
        missing: Vec::new(),
    };
    let state = match history {
        Some(history) => app.state.with_history_provider(history),
        None => app.state,
    };
    let router = prumo::http::public_router(state.with_mcp(settings), &dir.path());
    Fixture {
        router,
        issuer: server.uri(),
        key,
        _jwks: server,
        _dir: dir,
    }
}

/// Um pedido HTTP com o token no cabeçalho do Access (ou no cookie).
pub async fn send(router: &Router, request: Request<Body>) -> Reply {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Reply {
        status,
        headers,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        text,
    }
}

pub fn site_request(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("cf-access-jwt-assertion", token)
        .header("content-type", "application/json")
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap()
}

/// Um pedido ao `/mcp` no host dado, com o cabeçalho de autenticação dado.
pub fn rpc_request(host: &str, auth: Option<(&str, &str)>, message: &Value) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", host)
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json");
    if let Some((name, value)) = auth {
        builder = builder.header(name, value);
    }
    builder.body(Body::from(message.to_string())).unwrap()
}

pub async fn rpc(router: &Router, token: &str, message: Value) -> Reply {
    send(
        router,
        rpc_request(HOST, Some(("cf-access-jwt-assertion", token)), &message),
    )
    .await
}

/// `tools/call`: devolve o `result` (com `isError` e `structuredContent`).
pub async fn tool(router: &Router, token: &str, name: &str, arguments: Value) -> Value {
    let reply = rpc(
        router,
        token,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call",
                "params": { "name": name, "arguments": arguments } }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body["result"].clone()
}

pub fn tool_text(result: &Value) -> String {
    result["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Um pedido à API do site, com o token do site.
pub async fn site(f: &Fixture, method: &str, uri: &str, body: Option<Value>) -> Reply {
    send(&f.router, site_request(method, uri, &f.site(), body)).await
}

/// O `structuredContent` de uma chamada que deu certo.
pub async fn ok(f: &Fixture, name: &str, arguments: Value) -> Value {
    let result = tool(&f.router, &f.mcp(), name, arguments).await;
    assert_eq!(result["isError"], false, "{name}: {result}");
    result["structuredContent"].clone()
}

/// O texto de uma chamada recusada.
pub async fn refused(f: &Fixture, name: &str, arguments: Value) -> String {
    let result = tool(&f.router, &f.mcp(), name, arguments).await;
    assert_eq!(result["isError"], true, "{name}: {result}");
    tool_text(&result)
}

/// Liga o acesso de assistentes da pessoa.
pub async fn switch_on(f: &Fixture) {
    let on = site(
        f,
        "PUT",
        "/api/v1/settings/assistants",
        Some(json!({ "access_enabled": true })),
    )
    .await;
    assert_eq!(on.body["access"]["enabled"], true, "{}", on.text);
}

/// A data de hoje no Brasil mais `offset` dias: a mesma régua do servidor
/// (a data UTC já é amanhã das 21h às 24h de Brasília, e o lançamento de
/// "hoje" seria recusado como futuro).
pub fn day(offset: i64) -> String {
    (prumo::domain::income::today_in_brazil(time::OffsetDateTime::now_utc())
        + time::Duration::days(offset))
    .to_string()
}

/// Um ativo da carteira, pela tela. Devolve o id.
pub async fn add_by_app(f: &Fixture, body: Value) -> String {
    let created = site(f, "POST", "/api/v1/assets", Some(body)).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}

/// O desfazer de uma ação pela tela.
pub async fn undo_by_app(f: &Fixture, id: &str) -> Reply {
    let reply = site(
        f,
        "POST",
        &format!("/api/v1/assistants/changes/{id}/undo"),
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply
}

/// O id da ação que a ferramenta devolveu.
pub fn change_id(result: &Value) -> String {
    result["change_id"]
        .as_str()
        .unwrap_or_else(|| panic!("sem change_id: {result}"))
        .to_owned()
}

/// Os resultados do registro de acessos, do mais novo.
pub async fn outcomes(f: &Fixture) -> Vec<String> {
    let log = site(
        f,
        "GET",
        "/api/v1/assistants/activity?view=access&period=all",
        None,
    )
    .await;
    log.body["accesses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["outcome"].as_str().unwrap().to_owned())
        .collect()
}
