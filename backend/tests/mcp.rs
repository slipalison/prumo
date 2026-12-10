//! O servidor MCP em `/mcp` (docs/mcp.md) de ponta a ponta: o token do Access
//! com o AUD próprio (o do site não abre o MCP, o do MCP não abre a API), o
//! interruptor da pessoa, o cliente bloqueado, o limite de escritas, as
//! respostas com histórico e o "Desfazer" do lote. JWKS falso, chave gerada no
//! teste; papéis e perguntas fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::{KeyPair, KeySize, PublicKeyComponents};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use common::*;
use http_body_util::BodyExt;
use prumo::auth::{AccessAuthenticator, Authenticator};
use prumo::mcp::McpSettings;
use serde_json::{json, Value};
use tower::ServiceExt;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SITE_AUD: &str = "aud-do-site";
const MCP_AUD: &str = "aud-do-mcp";
const HOST: &str = "mcp.prumo.test";
const EMAIL: &str = "eu@prumo.test";

struct Key {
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
fn token(key: &Key, issuer: &str, aud: &str, extra: Value) -> String {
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

async fn jwks(key: &Key) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cdn-cgi/access/certs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "keys": [key.jwk] })))
        .mount(&server)
        .await;
    server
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
struct Fixture {
    router: Router,
    key: Key,
    issuer: String,
    _jwks: MockServer,
    _dir: tempfile_dir::Dir,
}

impl Fixture {
    fn site(&self) -> String {
        token(&self.key, &self.issuer, SITE_AUD, json!({}))
    }

    fn mcp(&self) -> String {
        token(&self.key, &self.issuer, MCP_AUD, json!({}))
    }
}

async fn fixture(db: &Database, writes_per_minute: u32) -> Fixture {
    let key = key();
    let server = jwks(&key).await;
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
    let router = prumo::http::public_router(app.state.with_mcp(settings), &dir.path());
    Fixture {
        router,
        issuer: server.uri(),
        key,
        _jwks: server,
        _dir: dir,
    }
}

/// Um pedido HTTP com o token no cabeçalho do Access (ou no cookie).
async fn send(router: &Router, request: Request<Body>) -> Reply {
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

fn site_request(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("cf-access-jwt-assertion", token)
        .header("content-type", "application/json");
    builder
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap()
}

fn rpc_request(host: &str, auth: Option<(&str, &str)>, message: &Value) -> Request<Body> {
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

async fn rpc(router: &Router, token: &str, message: Value) -> Reply {
    send(
        router,
        rpc_request(HOST, Some(("cf-access-jwt-assertion", token)), &message),
    )
    .await
}

/// `tools/call`: devolve o `result` (com `isError` e `structuredContent`).
async fn tool(router: &Router, token: &str, name: &str, arguments: Value) -> Value {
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

fn tool_text(result: &Value) -> String {
    result["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn initialize(name: &str, title: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": { "name": name, "title": title, "version": "1.0" } } })
}

async fn screen(url: &str, symbol: &str) {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
         values ($1, 'stock', substr($1, 1, 4), 'BR' || $1, 'Empresa Ficticia', 10, current_date, 30, now())",
    )
    .bind(symbol)
    .execute(&pool)
    .await
    .unwrap();
}

async fn site(f: &Fixture, method: &str, uri: &str, body: Option<Value>) -> Reply {
    send(&f.router, site_request(method, uri, &f.site(), body)).await
}

async fn question(f: &Fixture, prompt: &str) -> String {
    let created = site(
        f,
        "POST",
        "/api/v1/checklists/stocks/questions",
        Some(json!({ "prompt": prompt })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn without_configuration_mcp_answers_a_clear_404() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(&db.store, EMAIL, FakeQuotes::with_market(), &dir.path());
    let reply = send(&app.router, rpc_request(HOST, None, &initialize("x", "X"))).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.body["code"], "mcp_disabled");
    let settings = get(&app.router, "/api/v1/settings/assistants").await;
    assert_eq!(settings.body["server"]["enabled"], false);
    assert_eq!(settings.body["server"]["url"], Value::Null);
    assert_eq!(settings.body["access"]["enabled"], false);
}

#[tokio::test]
async fn one_token_does_not_open_the_other_door() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    let init = initialize("cliente", "Cliente");

    // O token do site não abre o MCP; o do MCP abre.
    let site_on_mcp = rpc(&f.router, &f.site(), init.clone()).await;
    assert_eq!(
        site_on_mcp.status,
        StatusCode::UNAUTHORIZED,
        "{}",
        site_on_mcp.text
    );
    let ok = rpc(&f.router, &f.mcp(), init.clone()).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    assert_eq!(ok.body["result"]["serverInfo"]["name"], "prumo");

    // O token do MCP não abre a API.
    let mcp_on_api = send(&f.router, site_request("GET", "/api/v1/me", &f.mcp(), None)).await;
    assert_eq!(mcp_on_api.status, StatusCode::UNAUTHORIZED);
    let site_on_api = site(&f, "GET", "/api/v1/me", None).await;
    assert_eq!(site_on_api.status, StatusCode::OK);

    // Só o cabeçalho: o cookie do Access não vale no MCP.
    let cookie = format!("CF_Authorization={}", f.mcp());
    let by_cookie = send(
        &f.router,
        rpc_request(HOST, Some(("cookie", &cookie)), &init),
    )
    .await;
    assert_eq!(by_cookie.status, StatusCode::UNAUTHORIZED);
    // Outro host: recusado pelo SDK.
    let other_host = send(
        &f.router,
        rpc_request(
            "outro.exemplo",
            Some(("cf-access-jwt-assertion", &f.mcp())),
            &init,
        ),
    )
    .await;
    assert_eq!(other_host.status, StatusCode::FORBIDDEN);

    // O catálogo: cinco ferramentas, leitura marcada.
    let list = rpc(
        &f.router,
        &f.mcp(),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )
    .await;
    let tools = list.body["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "list_followed_assets",
            "get_asset_profile",
            "get_questionnaire",
            "answer_questions",
            "undo_last_batch"
        ]
    );
    let questionnaire = tools
        .iter()
        .find(|t| t["name"] == "get_questionnaire")
        .unwrap();
    assert_eq!(questionnaire["annotations"]["readOnlyHint"], true);
}

#[tokio::test]
async fn the_assistant_answers_with_history_switch_block_and_limit() {
    let db = database().await;
    let f = fixture(&db, 3).await;
    screen(&db.url, "FORT3").await;
    screen(&db.url, "LONG3").await;
    let q1 = question(&f, "Pergunta fictícia 1?").await;
    let q2 = question(&f, "Pergunta fictícia 2?").await;
    // Um token de serviço do Access identifica o cliente; o nome vem do initialize.
    let service = token(
        &f.key,
        &f.issuer,
        MCP_AUD,
        json!({ "common_name": "svc-teste.access" }),
    );
    let init = rpc(
        &f.router,
        &service,
        initialize("cliente-teste", "Cliente Teste"),
    )
    .await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);

    // Nasce desligado: toda chamada recusada, e registrada.
    let off = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    assert_eq!(off["isError"], true);
    assert!(tool_text(&off).contains("desligado"), "{off}");
    let on = site(
        &f,
        "PUT",
        "/api/v1/settings/assistants",
        Some(json!({ "access_enabled": true })),
    )
    .await;
    assert_eq!(on.body["access"]["enabled"], true, "{}", on.text);
    assert_eq!(on.body["server"]["url"], format!("https://{HOST}/mcp"));
    assert_eq!(on.body["rate_limit_per_minute"], 3);
    let client = find(&on.body["clients"], "id", "service:svc-teste.access");
    assert_eq!(client["name"], "Cliente Teste");

    // Fora dos seguidos: recusa. Seguido: lê o questionário.
    let outside = tool(
        &f.router,
        &service,
        "get_questionnaire",
        json!({ "symbol": "FORT3" }),
    )
    .await;
    assert_eq!(outside["isError"], true);
    assert!(tool_text(&outside).contains("seguidos"), "{outside}");
    site(&f, "PUT", "/api/v1/market/follows/FORT3", None).await;
    let sheet = tool(
        &f.router,
        &service,
        "get_questionnaire",
        json!({ "symbol": "fort3" }),
    )
    .await;
    assert_eq!(sheet["isError"], false, "{sheet}");
    let questions = &sheet["structuredContent"]["questions"];
    assert!(questions
        .as_array()
        .unwrap()
        .iter()
        .any(|q| q["question_id"] == q1.as_str()));
    assert_eq!(sheet["structuredContent"]["answers_go_to"], "study");
    let listed = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    assert_eq!(
        find(&listed["structuredContent"]["assets"], "symbol", "FORT3")["in_portfolio"],
        false
    );
    let profile = tool(
        &f.router,
        &service,
        "get_asset_profile",
        json!({ "symbol": "FORT3" }),
    )
    .await;
    assert_eq!(profile["structuredContent"]["kind"], "stock", "{profile}");
    assert!(profile["structuredContent"].get("quantity").is_none());

    // Pergunta de fora do questionário: recusa sem gravar nada.
    let stranger = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "FORT3", "answers": [{ "question_id": uuid::Uuid::new_v4(), "answer": "yes" }] }),
    )
    .await;
    assert_eq!(stranger["isError"], true);

    // Escrita 1: um lote com duas respostas e uma nota.
    let answered = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "FORT3", "answers": [
            { "question_id": q1, "answer": "yes", "note": "Motivo curto em texto simples." },
            { "question_id": q2, "answer": "no" } ] }),
    )
    .await;
    assert_eq!(answered["isError"], false, "{answered}");
    assert_eq!(answered["structuredContent"]["changed"], 2);
    let batch = answered["structuredContent"]["batch_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let page = site(&f, "GET", "/api/v1/market/assets/FORT3/answers", None).await;
    let mine = |page: &Value, q: &str| find(&page["questions"], "question_id", q)["mine"].clone();
    assert_eq!(mine(&page.body, &q1)["origin"], "mcp");
    assert_eq!(mine(&page.body, &q1)["client_name"], "Cliente Teste");
    assert_eq!(
        mine(&page.body, &q1)["note"],
        "Motivo curto em texto simples."
    );
    assert_eq!(page.body["latest_mcp_batch"]["batch_id"], batch.as_str());
    assert_eq!(page.body["latest_mcp_batch"]["count"], 2);

    // A pessoa muda uma depois; escrita 2: o desfazer do lote pula essa.
    site(
        &f,
        "PUT",
        &format!("/api/v1/market/assets/FORT3/answers/{q2}"),
        Some(json!({ "answer": true })),
    )
    .await;
    let undone = tool(&f.router, &service, "undo_last_batch", json!({})).await;
    assert_eq!(undone["structuredContent"]["undone"], 1, "{undone}");
    assert_eq!(undone["structuredContent"]["skipped"], 1);
    let page = site(&f, "GET", "/api/v1/market/assets/FORT3/answers", None).await;
    assert_eq!(mine(&page.body, &q1), Value::Null);
    assert_eq!(mine(&page.body, &q2)["answer"], true);
    assert_eq!(mine(&page.body, &q2)["origin"], "app");
    assert_eq!(page.body["latest_mcp_batch"]["undone"], true);

    // Escrita 3 (num ativo da carteira: grava na carteira); a 4ª passa do limite.
    let created = site(
        &f,
        "POST",
        "/api/v1/assets",
        Some(json!({ "asset_class": "br_stocks", "symbol": "LONG3", "quantity": "5" })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let third = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "LONG3", "answers": [{ "question_id": q1, "answer": "yes" }] }),
    )
    .await;
    assert_eq!(
        third["structuredContent"]["saved_to"], "portfolio",
        "{third}"
    );
    let held = site(&f, "GET", "/api/v1/market/assets/LONG3/answers", None).await;
    assert_eq!(held.body["in_portfolio"], true);
    assert_eq!(mine(&held.body, &q1)["origin"], "mcp");
    let fourth = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "FORT3", "answers": [{ "question_id": q1, "answer": "no" }] }),
    )
    .await;
    assert_eq!(fourth["isError"], true);
    assert!(tool_text(&fourth).contains("Limite de 3"), "{fourth}");
    // Ler continua valendo.
    let read = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    assert_eq!(read["isError"], false);

    // Cliente bloqueado: só ele é recusado.
    let blocked = site(
        &f,
        "PUT",
        "/api/v1/settings/assistants/clients/service:svc-teste.access",
        Some(json!({ "blocked": true })),
    )
    .await;
    assert!(blocked.body["blocked_at"].is_string(), "{}", blocked.text);
    let refused = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    assert!(tool_text(&refused).contains("bloqueado"), "{refused}");
    let other = tool(&f.router, &f.mcp(), "list_followed_assets", json!({})).await;
    assert_eq!(other["isError"], false, "{other}");
    let never = site(
        &f,
        "PUT",
        "/api/v1/settings/assistants/clients/oauth:nunca",
        Some(json!({ "blocked": true })),
    )
    .await;
    assert_eq!(never.status, StatusCode::NOT_FOUND);

    // Desligar o acesso recusa todos.
    site(
        &f,
        "PUT",
        "/api/v1/settings/assistants",
        Some(json!({ "access_enabled": false })),
    )
    .await;
    let off = tool(&f.router, &f.mcp(), "list_followed_assets", json!({})).await;
    assert!(tool_text(&off).contains("desligado"), "{off}");

    // A atividade: os lotes do assistente e cada chamada, com o motivo.
    let activity = site(&f, "GET", "/api/v1/assistants/activity", None).await;
    assert_eq!(activity.status, StatusCode::OK, "{}", activity.text);
    assert_eq!(
        activity.body["counts"]["7d"]["answers"], 3,
        "{}",
        activity.text
    );
    assert_eq!(activity.body["counts"]["7d"]["assets"], 2);
    let batches = activity.body["batches"].as_array().unwrap();
    assert_eq!(batches.len(), 2);
    let first = batches
        .iter()
        .find(|b| b["batch_id"] == batch.as_str())
        .unwrap();
    assert_eq!(first["undone"], true);
    assert_eq!(first["events"].as_array().unwrap().len(), 2);
    let log = site(
        &f,
        "GET",
        "/api/v1/assistants/activity?view=access&period=all",
        None,
    )
    .await;
    let outcomes: Vec<&str> = log.body["accesses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["outcome"].as_str().unwrap())
        .collect();
    for expected in [
        "refused_disabled",
        "refused_not_followed",
        "refused_invalid",
        "refused_rate_limit",
        "refused_blocked",
        "ok",
    ] {
        assert!(outcomes.contains(&expected), "{expected} em {outcomes:?}");
    }
}
