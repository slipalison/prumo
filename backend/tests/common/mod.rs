//! Peças comuns dos testes de integração: um Postgres 17 de verdade (o mesmo
//! major do CloudNativePG do cluster) e um provedor de cotações falso.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod disclosures;
pub mod market;
pub mod mcp;
pub mod memory;
pub mod movement;
pub mod seal;
pub mod server;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use prumo::auth::Authenticator;
use prumo::auth::DevAuthenticator;
use prumo::domain::asset_class::AssetClass;
use prumo::http::{AppState, BuildInfo};
use prumo::live::LiveQuotes;
use prumo::quotes::{Quote, QuoteError, QuoteProvider, SymbolMatch};
use prumo::service::QuoteService;
use prumo::store::Store;
use rust_decimal::Decimal;
use serde_json::Value;
use tower::ServiceExt;

use self::server::Server;

pub struct Database {
    pub store: Store,
    /// Para o teste abrir o próprio pool (o `Store` não expõe o dele).
    pub url: String,
    /// Mantém o servidor no ar enquanto o teste roda.
    _server: Arc<Server>,
}

/// Um banco vazio, com as migrações, só deste teste.
pub async fn database() -> Database {
    let server = Server::shared().await;
    let url = server.database().await;
    let store = Store::connect(&url).await.expect("conexao");
    Database {
        store,
        url,
        _server: server,
    }
}

/// Provedor de cotações em memória. `fail` faz toda chamada falhar.
#[derive(Default)]
pub struct FakeQuotes {
    pub prices: Mutex<HashMap<String, (Decimal, &'static str, &'static str)>>,
    pub fail: Mutex<bool>,
    pub calls: Mutex<usize>,
    /// Hora do negócio que o falso diz em toda cotação (`None` = não diz).
    pub traded_at: Mutex<Option<time::OffsetDateTime>>,
}

impl FakeQuotes {
    pub fn with_market() -> Arc<Self> {
        let fake = FakeQuotes::default();
        {
            let mut prices = fake.prices.lock().unwrap();
            for (symbol, price, currency, name) in [
                ("KNRI11.SA", "142.00", "BRL", "Kinea Renda Imobiliaria"),
                ("HGLG11.SA", "140.80", "BRL", "Patria Log"),
                ("BTLG11.SA", "94.55", "BRL", "BTG Pactual Logistica"),
                ("TRXF11.SA", "53.81", "BRL", "TRX Real Estate"),
                ("MXRF11.SA", "8.37", "BRL", "Maxi Renda"),
                ("WEGE3.SA", "50.00", "BRL", "WEG"),
                ("QBTC11.SA", "52.00", "BRL", "QR Bitcoin"),
                ("HASH11.SA", "60.00", "BRL", "Hashdex Nasdaq Crypto Index"),
                ("IMAB11.SA", "100.00", "BRL", "It Now IMA-B"),
                ("BTC-USD", "60000", "USD", "Bitcoin USD"),
                ("AAPL", "200", "USD", "Apple Inc."),
                ("USDBRL=X", "5.50", "BRL", "USD/BRL"),
            ] {
                prices.insert(symbol.to_owned(), (price.parse().unwrap(), currency, name));
            }
        }
        Arc::new(fake)
    }
}

#[async_trait]
impl QuoteProvider for FakeQuotes {
    async fn quote(&self, provider_symbol: &str) -> Result<Quote, QuoteError> {
        *self.calls.lock().unwrap() += 1;
        if *self.fail.lock().unwrap() {
            return Err(QuoteError::Unavailable("falso fora do ar".into()));
        }
        let prices = self.prices.lock().unwrap();
        let (price, currency, name) = prices.get(provider_symbol).ok_or(QuoteError::NotFound)?;
        Ok(Quote {
            symbol: provider_symbol.to_owned(),
            price: *price,
            currency: (*currency).to_owned(),
            name: Some((*name).to_owned()),
            traded_at: *self.traded_at.lock().unwrap(),
        })
    }

    async fn search(&self, query: &str) -> Result<Vec<SymbolMatch>, QuoteError> {
        if *self.fail.lock().unwrap() {
            return Err(QuoteError::Unavailable("falso fora do ar".into()));
        }
        Ok(vec![SymbolMatch {
            symbol: query.to_uppercase(),
            display_name: format!("Resultado para {query}"),
            exchange: "SAO".into(),
            suggested_class: AssetClass::BrReits,
            listed_on_b3: true,
        }])
    }
}

pub struct TestApp {
    pub router: Router,
    pub ops: Router,
    pub state: AppState,
}

pub fn app(store: &Store, email: &str, quotes: Arc<FakeQuotes>, static_dir: &str) -> TestApp {
    app_with_auth(
        store,
        Arc::new(DevAuthenticator::new(email)),
        quotes,
        static_dir,
    )
}

/// Lote do hub nos testes: curto, para o teste não esperar o segundo de produção.
pub const TEST_FLUSH: std::time::Duration = std::time::Duration::from_millis(20);

pub fn app_with_auth(
    store: &Store,
    auth: Arc<dyn Authenticator>,
    quotes: Arc<FakeQuotes>,
    static_dir: &str,
) -> TestApp {
    let live = LiveQuotes::new(store.clone());
    live.spawn(TEST_FLUSH, std::time::Duration::from_millis(50));
    let service = Arc::new(QuoteService::new(store.clone(), quotes, live));
    let state = AppState::new(
        store.clone(),
        auth,
        service,
        BuildInfo {
            version: "9.9.9".into(),
            commit: "abc1234".into(),
        },
        None,
    );
    TestApp {
        router: prumo::http::public_router(state.clone(), static_dir),
        ops: prumo::http::operational_router(state.clone()),
        state,
    }
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub body: Value,
    pub text: String,
}

impl Reply {
    /// Lê a resposta e recusa a que tem data fora do contrato.
    pub async fn read(uri: &str, response: axum::response::Response) -> Self {
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if let Some(raw) = raw_date(&body) {
            panic!("{uri}: data como lista de números, e não como texto: {raw}");
        }
        Self {
            status,
            headers,
            body,
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }
}

/// A data que saiu no formato interno do `time` (`[ano, dia do ano, hora, …]`): é o
/// que o serde escreve quando o campo esquece o `time::serde::rfc3339`, e a tela
/// não a lê.
fn raw_date(value: &Value) -> Option<&Value> {
    match value {
        Value::Array(items) => {
            let parts: Option<Vec<i64>> = items.iter().map(Value::as_i64).collect();
            let is_date = parts.is_some_and(|parts| {
                matches!(parts.len(), 2 | 6 | 9)
                    && (1900..2200).contains(&parts[0])
                    && (1..=366).contains(&parts[1])
            });
            if is_date {
                return Some(value);
            }
            items.iter().find_map(raw_date)
        }
        Value::Object(fields) => fields.values().find_map(raw_date),
        _ => None,
    }
}

pub async fn call(router: &Router, method: Method, uri: &str, body: Option<Value>) -> Reply {
    let mut request = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(json) => {
            request = request.header("content-type", "application/json");
            Body::from(json.to_string())
        }
        None => Body::empty(),
    };
    let response = router
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    Reply::read(uri, response).await
}

pub async fn get(router: &Router, uri: &str) -> Reply {
    call(router, Method::GET, uri, None).await
}

pub async fn post(router: &Router, uri: &str, body: Value) -> Reply {
    call(router, Method::POST, uri, Some(body)).await
}

pub async fn put(router: &Router, uri: &str, body: Value) -> Reply {
    call(router, Method::PUT, uri, Some(body)).await
}

pub async fn patch(router: &Router, uri: &str, body: Value) -> Reply {
    call(router, Method::PATCH, uri, Some(body)).await
}

pub async fn delete(router: &Router, uri: &str) -> Reply {
    call(router, Method::DELETE, uri, None).await
}

/// Diretório temporário com um `index.html` e um asset, apagado no fim.
pub mod tempfile_dir {
    pub struct Dir(pub std::path::PathBuf);

    impl Dir {
        pub fn new() -> Self {
            let path = std::env::temp_dir().join(format!("prumo-static-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(path.join("assets")).unwrap();
            std::fs::write(
                path.join("index.html"),
                "<!doctype html><title>Prumo</title>",
            )
            .unwrap();
            std::fs::write(
                path.join("assets").join("app-123.js"),
                "console.log('prumo')",
            )
            .unwrap();
            Self(path)
        }

        pub fn path(&self) -> String {
            self.0.to_string_lossy().into_owned()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// O item de uma lista JSON com `key == value`.
pub fn find<'a>(list: &'a Value, key: &str, value: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|item| item[key] == value)
        .unwrap_or_else(|| panic!("{key}={value} nao encontrado em {list}"))
}

/// Uma carteira a mais da pessoa, pelo `POST /portfolios` de verdade (no fim
/// da ordem, no IR do "Eu"). Devolve o id dela.
pub async fn create_portfolio(router: &Router, name: &str) -> uuid::Uuid {
    let created = post(
        router,
        "/api/v1/portfolios",
        serde_json::json!({ "name": name }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().unwrap().parse().unwrap()
}
