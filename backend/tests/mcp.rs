//! O servidor MCP em `/mcp` (docs/mcp.md) de ponta a ponta: o token do Access
//! com o AUD próprio (o do site não abre o MCP, o do MCP não abre a API), o
//! interruptor da pessoa, o cliente bloqueado, o limite de escritas, as
//! respostas com histórico e o "Desfazer" do lote; as leituras da carteira e
//! do mercado; seguir, adicionar e escolher teto com histórico e as regras do
//! "Desfazer" (pelo assistente e pela tela). JWKS falso, chave gerada no
//! teste; carteira, papéis e perguntas fictícios.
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

    // O catálogo: as quinze ferramentas, leitura marcada como leitura e só
    // deixar de seguir e escolher teto como destrutivas.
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
            "undo_last_batch",
            "get_portfolio",
            "list_contributions",
            "get_income",
            "get_taxes",
            "search_assets",
            "screen_assets",
            "follow_asset",
            "unfollow_asset",
            "add_to_portfolio",
            "set_ceiling",
        ]
    );
    assert_eq!(names.len(), READS.len() + WRITES.len());
    let hint = |name: &str, key: &str| {
        tools.iter().find(|t| t["name"] == name).unwrap()["annotations"][key].clone()
    };
    for name in READS {
        assert_eq!(hint(name, "readOnlyHint"), true, "{name}");
    }
    for name in WRITES {
        assert_eq!(hint(name, "readOnlyHint"), false, "{name}");
    }
    for (name, destructive) in [
        ("follow_asset", false),
        ("add_to_portfolio", false),
        ("unfollow_asset", true),
        ("set_ceiling", true),
    ] {
        assert_eq!(hint(name, "destructiveHint"), destructive, "{name}");
    }
}

/// As leituras do catálogo.
const READS: &[&str] = &[
    "list_followed_assets",
    "get_asset_profile",
    "get_questionnaire",
    "get_portfolio",
    "list_contributions",
    "get_income",
    "get_taxes",
    "search_assets",
    "screen_assets",
];

/// As escritas do catálogo.
const WRITES: &[&str] = &[
    "answer_questions",
    "undo_last_batch",
    "follow_asset",
    "unfollow_asset",
    "add_to_portfolio",
    "set_ceiling",
];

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

/// Liga o acesso de assistentes da pessoa.
async fn switch_on(f: &Fixture) {
    let on = site(
        f,
        "PUT",
        "/api/v1/settings/assistants",
        Some(json!({ "access_enabled": true })),
    )
    .await;
    assert_eq!(on.body["access"]["enabled"], true, "{}", on.text);
}

/// O `structuredContent` de uma chamada que deu certo.
async fn ok(f: &Fixture, name: &str, arguments: Value) -> Value {
    let result = tool(&f.router, &f.mcp(), name, arguments).await;
    assert_eq!(result["isError"], false, "{name}: {result}");
    result["structuredContent"].clone()
}

/// O texto de uma chamada recusada.
async fn refused(f: &Fixture, name: &str, arguments: Value) -> String {
    let result = tool(&f.router, &f.mcp(), name, arguments).await;
    assert_eq!(result["isError"], true, "{name}: {result}");
    tool_text(&result)
}

fn day(offset: i64) -> String {
    (time::OffsetDateTime::now_utc().date() + time::Duration::days(offset)).to_string()
}

/// Um ativo da carteira, pela tela.
async fn add_by_app(f: &Fixture, body: Value) -> String {
    let created = site(f, "POST", "/api/v1/assets", Some(body)).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}

async fn outcomes(f: &Fixture) -> Vec<String> {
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

#[tokio::test]
async fn the_assistant_reads_portfolio_income_taxes_and_market() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3").await;
    let knri = add_by_app(
        &f,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10, "average_price": 130,
                "ceiling": { "method": "manual", "value": 150 } }),
    )
    .await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 4 }),
    )
    .await;
    let contribution = site(
        &f,
        "POST",
        "/api/v1/contributions",
        Some(json!({ "amount": 1420, "items": [{ "asset_id": knri, "quantity": 10, "unit_price": 142 }] })),
    )
    .await;
    assert_eq!(
        contribution.status,
        StatusCode::CREATED,
        "{}",
        contribution.text
    );
    let income = site(
        &f,
        "POST",
        "/api/v1/income",
        Some(json!({ "asset_id": knri, "kind": "reit_income", "pay_date": day(-20), "amount_per_unit": 1.1 })),
    )
    .await;
    assert_eq!(income.status, StatusCode::CREATED, "{}", income.text);

    // Carteira: posição, peso, teto e totais.
    let portfolio = ok(&f, "get_portfolio", json!({})).await;
    assert_eq!(portfolio["scope"], "all");
    assert_eq!(portfolio["portfolios"].as_array().unwrap().len(), 1);
    let position = find(&portfolio["positions"], "symbol", "KNRI11");
    assert_eq!(position["market"], "b3");
    assert_eq!(position["asset_class"], "br_reits");
    assert_eq!(position["quantity"], 20.0, "{position}");
    assert_eq!(position["price"], 142.0);
    assert_eq!(position["current_value"], 2840.0);
    assert!(position["average_price"].is_number());
    assert!(position["weight_percent"].is_number());
    assert!(position["unrealized_gain"].is_number());
    assert_eq!(position["ceiling"]["method"], "manual");
    assert_eq!(position["ceiling"]["value"], 150.0);
    assert_eq!(position["portfolios"].as_array().unwrap().len(), 1);
    assert!(find(&portfolio["classes"], "asset_class", "br_reits")["current_percent"].is_number());
    assert_eq!(portfolio["totals"]["current_value"], 2840.0);
    let one = ok(
        &f,
        "get_portfolio",
        json!({ "portfolio": portfolio["portfolios"][0]["name"] }),
    )
    .await;
    assert_eq!(one["scope"]["name"], portfolio["portfolios"][0]["name"]);
    assert!(
        refused(&f, "get_portfolio", json!({ "portfolio": "Outra" }))
            .await
            .contains("não encontrada")
    );

    // Aportes.
    let contributions = ok(&f, "list_contributions", json!({ "limit": 5 })).await;
    let first = &contributions["contributions"][0];
    assert_eq!(first["amount"], 1420.0, "{contributions}");
    assert_eq!(first["items"][0]["symbol"], "KNRI11");
    assert!(first["portfolio"].is_string());
    assert!(refused(&f, "list_contributions", json!({ "limit": 500 }))
        .await
        .contains("limite"));

    // Proventos, com o filtro por símbolo.
    let paid = ok(&f, "get_income", json!({})).await;
    let event = &paid["events"][0];
    assert_eq!(event["symbol"], "KNRI11", "{paid}");
    assert_eq!(event["kind"], "reit_income");
    assert_eq!(event["status"], "received");
    assert_eq!(event["net"], 11.0);
    assert_eq!(paid["window_total_net"], 11.0);
    assert!(paid["total_12m"].is_number());
    assert!(paid["monthly_average"].is_number());
    assert!(paid["by_payer"].is_array());
    let only = ok(&f, "get_income", json!({ "symbol": "knri11" })).await;
    assert_eq!(only["count"], 1);
    let none = ok(&f, "get_income", json!({ "symbol": "FORT3" })).await;
    assert_eq!(none["count"], 0);
    assert!(
        refused(&f, "get_income", json!({ "from": day(1), "to": day(0) }))
            .await
            .contains("depois")
    );

    // IR: o titular pelo nome; nenhum documento, nem o e-mail.
    let taxes = tool(&f.router, &f.mcp(), "get_taxes", json!({})).await;
    assert_eq!(taxes["isError"], false, "{taxes}");
    let content = &taxes["structuredContent"];
    assert!(content["taxpayer"].is_string(), "{content}");
    assert!(content["months"].is_array());
    assert!(content["losses_carried_forward"].is_object());
    assert!(content["unpaid_darfs"].is_array());
    let text = taxes.to_string().to_lowercase();
    for secret in ["cpf", "cnpj", "document", "e-mail", EMAIL] {
        assert!(!text.contains(secret), "{secret} em {text}");
    }

    // Mercado: busca, rastreador (com filtro guardado) e o perfil de qualquer papel.
    let found = ok(&f, "search_assets", json!({ "query": "fort3" })).await;
    assert_eq!(found["results"][0]["symbol"], "FORT3", "{found}");
    assert_eq!(found["results"][0]["in_portfolio"], true);
    assert_eq!(found["results"][0]["followed"], false);
    let screened = ok(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "page_size": 5 }),
    )
    .await;
    let row = find(&screened["rows"], "symbol", "FORT3");
    assert_eq!(row["in_portfolio"], true, "{screened}");
    assert_eq!(screened["page_size"], 5);
    assert!(refused(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "page_size": 51 })
    )
    .await
    .contains("page_size"));
    let saved = site(
        &f,
        "POST",
        "/api/v1/market/screens",
        Some(json!({ "name": "Filtro fictício", "criteria": { "universe": "stocks" } })),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text);
    let by_saved = ok(
        &f,
        "screen_assets",
        json!({ "saved_screen": "filtro fictício" }),
    )
    .await;
    assert!(by_saved["total"].as_i64().unwrap() >= 1);
    assert!(
        refused(&f, "screen_assets", json!({ "saved_screen": "Outro" }))
            .await
            .contains("Filtro fictício")
    );
    screen(&db.url, "LONG3").await;
    let profile = ok(&f, "get_asset_profile", json!({ "symbol": "LONG3" })).await;
    assert_eq!(profile["followed"], false);
    assert_eq!(profile["in_portfolio"], false);
    assert_eq!(profile["kind"], "stock");
    assert!(
        refused(&f, "get_asset_profile", json!({ "symbol": "ZZZZ3" }))
            .await
            .contains("universo")
    );
    // O questionário continua só do que a pessoa segue ou tem.
    assert!(
        refused(&f, "get_questionnaire", json!({ "symbol": "LONG3" }))
            .await
            .contains("seguidos")
    );
}

#[tokio::test]
async fn assistant_actions_go_to_the_history_and_undo_by_the_rules() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3").await;
    screen(&db.url, "LONG3").await;

    // Seguir: muda uma vez; de novo, nada (e sem registro).
    let followed = ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await;
    assert_eq!(followed["changed"], true, "{followed}");
    let again = ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await;
    assert_eq!(again["changed"], false);
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    find(&follows.body["follows"], "symbol", "FORT3");
    assert!(refused(&f, "follow_asset", json!({ "symbol": "ZZZZ3" }))
        .await
        .contains("universo"));
    let activity = site(&f, "GET", "/api/v1/assistants/activity?view=changes", None).await;
    assert_eq!(
        activity.body["counts"]["7d"]["changes"], 1,
        "{}",
        activity.text
    );
    let change = &activity.body["changes"][0];
    assert_eq!(change["action"], "follow");
    assert_eq!(change["symbol"], "FORT3");
    assert_eq!(change["market"], "b3");
    assert_eq!(change["can_undo"], true);
    assert_eq!(change["blocked"], Value::Null);
    assert_eq!(change["portfolio"], Value::Null);
    let answers_view = site(&f, "GET", "/api/v1/assistants/activity", None).await;
    assert_eq!(answers_view.body["changes"], json!([]));

    // undo_last_batch desfaz a ação mais nova: deixa de seguir.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["kind"], "change", "{undone}");
    assert_eq!(undone["undone"], 1);
    assert_eq!(undone["change"]["action"], "follow");
    assert_eq!(undone["change"]["undone"]["origin"], "mcp");
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    assert_eq!(follows.body["follows"], json!([]), "{}", follows.text);
    let nothing = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(nothing["undone"], 0, "{nothing}");

    // EUA: tirar da lista e desfazer pela tela volta com a mesma classe.
    ok(
        &f,
        "follow_asset",
        json!({ "symbol": "XMPL", "market": "us", "asset_class": "us_reits" }),
    )
    .await;
    let unfollowed = ok(
        &f,
        "unfollow_asset",
        json!({ "symbol": "XMPL", "market": "us" }),
    )
    .await;
    assert_eq!(unfollowed["changed"], true, "{unfollowed}");
    let not_there = ok(
        &f,
        "unfollow_asset",
        json!({ "symbol": "XMPL", "market": "us" }),
    )
    .await;
    assert_eq!(not_there["changed"], false);
    let id = unfollowed["change_id"].as_str().unwrap();
    let by_app = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{id}/undo"),
        None,
    )
    .await;
    assert_eq!(by_app.status, StatusCode::OK, "{}", by_app.text);
    assert_eq!(by_app.body["undone"], true);
    assert_eq!(by_app.body["reason"], Value::Null);
    assert_eq!(by_app.body["change"]["undone"]["origin"], "app");
    assert_eq!(by_app.body["change"]["asset_class"], "us_reits");
    let study = site(&f, "GET", "/api/v1/study-list", None).await;
    assert_eq!(
        find(&study.body["items"], "symbol", "XMPL")["asset_class"],
        "us_reits"
    );
    let twice = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{id}/undo"),
        None,
    )
    .await;
    assert_eq!(twice.body["undone"], false);
    assert_eq!(twice.body["reason"], "already_undone");
    let ghost = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{}/undo", uuid::Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(ghost.status, StatusCode::NOT_FOUND);

    // Adicionar: com saldo inicial e teto; de novo, recusa; Tesouro, só pelo app.
    let added = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "LONG3", "quantity": 10, "average_price": 9.5,
                "ceiling": { "method": "manual", "value": 12 } }),
    )
    .await;
    assert_eq!(added["changed"], true, "{added}");
    assert_eq!(added["asset_class"], "br_stocks");
    assert_eq!(added["ceiling"]["value"], 12.0);
    assert!(
        refused(&f, "add_to_portfolio", json!({ "symbol": "LONG3" }))
            .await
            .contains("já está na carteira")
    );
    assert!(refused(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "TD-IPCA-20350515" })
    )
    .await
    .contains("adicione pelo app"));
    let on_long = site(
        &f,
        "GET",
        "/api/v1/assistants/changes?market=b3&symbol=long3",
        None,
    )
    .await;
    assert_eq!(on_long.status, StatusCode::OK, "{}", on_long.text);
    let add_change = &on_long.body[0];
    assert_eq!(add_change["action"], "add_asset");
    assert_eq!(
        add_change["after"],
        json!({ "quantity": "10", "average_price": "9.5",
                "ceiling": { "method": "manual", "value": 12.0 } })
    );
    assert!(add_change["portfolio"]["name"].is_string());
    assert_eq!(add_change["can_undo"], true);

    // Teto: muda, o mesmo de novo não muda nada.
    let ceiling = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "graham" } }),
    )
    .await;
    assert_eq!(ceiling["changed"], true, "{ceiling}");
    assert_eq!(
        ceiling["before"],
        json!({ "method": "manual", "value": 12.0 })
    );
    assert_eq!(
        ceiling["after"],
        json!({ "method": "graham", "value": null })
    );
    let same = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "graham" } }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert!(refused(
        &f,
        "set_ceiling",
        json!({ "symbol": "FORT3", "ceiling": { "method": "none" } })
    )
    .await
    .contains("não está na carteira"));
    assert!(refused(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "nav" } })
    )
    .await
    .contains("recusou"));

    // A pessoa muda o teto depois: o desfazer pula com changed_later.
    let ceiling_id = ceiling["change_id"].as_str().unwrap().to_owned();
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    let long = find(&portfolio.body["assets"], "symbol", "LONG3")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let patched = site(
        &f,
        "PATCH",
        &format!("/api/v1/assets/{long}"),
        Some(json!({ "ceiling": { "method": "bazin" } })),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    let later = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{ceiling_id}/undo"),
        None,
    )
    .await;
    assert_eq!(later.body["undone"], false, "{}", later.text);
    assert_eq!(later.body["reason"], "changed_later");
    assert_eq!(later.body["change"]["blocked"], "changed_later");
    assert_eq!(later.body["change"]["can_undo"], false);

    // Teto escolhido pelo assistente e ainda igual: undo_last_batch volta ao de antes.
    ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "none" } }),
    )
    .await;
    let back = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(back["change"]["action"], "set_ceiling", "{back}");
    assert_eq!(back["undone"], 1);
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    assert_eq!(
        find(&portfolio.body["assets"], "symbol", "LONG3")["ceiling"]["method"],
        "bazin"
    );

    // Uma compra depois da adição: o desfazer pula com has_records.
    let bought = site(
        &f,
        "POST",
        "/api/v1/transactions",
        Some(json!({ "asset_id": long, "kind": "buy", "trade_date": day(0), "quantity": 1, "unit_price": 10 })),
    )
    .await;
    assert_eq!(bought.status, StatusCode::CREATED, "{}", bought.text);
    let add_id = added["change_id"].as_str().unwrap();
    let kept = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{add_id}/undo"),
        None,
    )
    .await;
    assert_eq!(kept.body["undone"], false, "{}", kept.text);
    assert_eq!(kept.body["reason"], "has_records");
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    find(&portfolio.body["assets"], "symbol", "LONG3");

    // Adição sem lançamento depois: o desfazer tira o ativo da carteira.
    let fort = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "FORT3", "quantity": 3 }),
    )
    .await;
    let fort_id = fort["change_id"].as_str().unwrap();
    let removed = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{fort_id}/undo"),
        None,
    )
    .await;
    assert_eq!(removed.body["undone"], true, "{}", removed.text);
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    assert!(portfolio.body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| a["symbol"] != "FORT3"));

    // Duas carteiras: a escrita pede qual, com os nomes.
    let renda = site(
        &f,
        "POST",
        "/api/v1/portfolios",
        Some(json!({ "name": "Renda fictícia" })),
    )
    .await;
    assert_eq!(renda.status, StatusCode::CREATED, "{}", renda.text);
    let ask = refused(&f, "add_to_portfolio", json!({ "symbol": "FORT3" })).await;
    assert!(ask.contains("Renda fictícia"), "{ask}");
    let in_renda = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "LONG3", "portfolio": "renda fictícia" }),
    )
    .await;
    assert_eq!(in_renda["portfolio"]["name"], "Renda fictícia");
    let which = refused(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "none" } }),
    )
    .await;
    assert!(which.contains("Renda fictícia"), "{which}");

    // Todas as ações ficam no registro, e as recusas com o motivo.
    let log = outcomes(&f).await;
    for expected in [
        "refused_not_found",
        "refused_not_held",
        "refused_duplicate",
        "refused_out_of_scope",
        "refused_ambiguous",
        "refused_invalid",
        "ok",
    ] {
        assert!(log.iter().any(|o| o == expected), "{expected} em {log:?}");
    }
}

#[tokio::test]
async fn the_switch_and_the_write_limit_cover_the_new_tools() {
    let db = database().await;
    let f = fixture(&db, 2).await;
    screen(&db.url, "FORT3").await;
    screen(&db.url, "LONG3").await;

    // Desligado: leitura e escrita novas recusadas.
    for (name, arguments) in [
        ("get_portfolio", json!({})),
        ("search_assets", json!({ "query": "fort3" })),
        ("follow_asset", json!({ "symbol": "FORT3" })),
        ("add_to_portfolio", json!({ "symbol": "FORT3" })),
    ] {
        assert!(
            refused(&f, name, arguments).await.contains("desligado"),
            "{name}"
        );
    }
    switch_on(&f).await;

    // Duas escritas por minuto: seguir e deixar de seguir contam; a 3ª passa.
    ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await;
    ok(&f, "unfollow_asset", json!({ "symbol": "FORT3" })).await;
    let third = refused(&f, "add_to_portfolio", json!({ "symbol": "LONG3" })).await;
    assert!(third.contains("Limite de 2"), "{third}");
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    assert_eq!(portfolio.body["assets"], json!([]), "{}", portfolio.text);
    // Ler continua valendo.
    ok(&f, "get_portfolio", json!({})).await;
    let log = outcomes(&f).await;
    assert!(log.iter().any(|o| o == "refused_rate_limit"), "{log:?}");
    assert!(log.iter().any(|o| o == "refused_disabled"), "{log:?}");
}
