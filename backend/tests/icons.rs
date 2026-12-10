//! Logos dos ativos contra um Postgres de verdade: o serviço (uma busca por
//! símbolo, revalidação lenta, falha que não apaga o logo, parada no limite), a
//! reserva entre réplicas, o que a carteira manda buscar e a rota que serve o
//! logo do domínio do Prumo. A brapi é um falso em memória (o cliente real tem
//! o próprio teste em `tests/brapi_logos.rs`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use prumo::auth::{Authenticator, Identity};
use prumo::brapi::{FetchedLogo, LogoError, LogoSource};
use prumo::domain::asset_class::Market;
use prumo::domain::icon::sanitize_svg;
use prumo::error::ApiError;
use prumo::icons::{IconService, CLAIM_TTL, LOCK_KEY, RETRY_FAILED_AFTER, REVALIDATE_AFTER};
use prumo::store::icons::IconOutcome;
use prumo::store::Store;
use serde_json::json;
use time::macros::datetime;
use time::OffsetDateTime;
use tower::ServiceExt;

const LOGO: &[u8] = include_bytes!("fixtures/logo_exemplo.svg");
const EVIL: &[u8] = include_bytes!("fixtures/logo_malicioso.svg");
const T0: OffsetDateTime = datetime!(2026-11-26 12:00 UTC);

/// A brapi em memória: cada símbolo tem uma resposta fixa (padrão: sem logo) e
/// toda chamada fica registrada.
#[derive(Default)]
struct FakeLogos {
    replies: Mutex<HashMap<String, Result<FetchedLogo, LogoError>>>,
    calls: Mutex<Vec<String>>,
    /// Demora de cada chamada, para duas réplicas se atropelarem.
    delay: Duration,
}

impl FakeLogos {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn slow(delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            delay,
            ..Self::default()
        })
    }

    fn logo(&self, symbol: &str, bytes: &[u8]) {
        self.set(
            symbol,
            Ok(FetchedLogo {
                url: format!("https://icons.brapi.dev/icons/{symbol}.svg"),
                bytes: bytes.to_vec(),
            }),
        );
    }

    fn set(&self, symbol: &str, reply: Result<FetchedLogo, LogoError>) {
        self.replies
            .lock()
            .unwrap()
            .insert(symbol.to_owned(), reply);
    }

    fn calls(&self) -> Vec<String> {
        let mut calls = self.calls.lock().unwrap().clone();
        calls.sort();
        calls
    }

    fn calls_to(&self, symbol: &str) -> usize {
        self.calls().iter().filter(|s| *s == symbol).count()
    }
}

#[async_trait]
impl LogoSource for FakeLogos {
    async fn fetch(&self, symbol: &str) -> Result<FetchedLogo, LogoError> {
        self.calls.lock().unwrap().push(symbol.to_owned());
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        self.replies
            .lock()
            .unwrap()
            .get(symbol)
            .cloned()
            .unwrap_or(Err(LogoError::NotFound))
    }
}

fn service(store: &Store, source: &Arc<FakeLogos>) -> Arc<IconService> {
    Arc::new(IconService::new(
        store.clone(),
        Some(Arc::clone(source) as Arc<dyn LogoSource>),
    ))
}

/// O serviço com as duas fontes: a brapi (B3) e a dos EUA.
fn both(store: &Store, b3: &Arc<FakeLogos>, us: &Arc<FakeLogos>) -> Arc<IconService> {
    Arc::new(
        IconService::new(store.clone(), Some(Arc::clone(b3) as Arc<dyn LogoSource>))
            .with_us_source(Arc::clone(us) as Arc<dyn LogoSource>),
    )
}

/// Um PNG feito aqui (a fixture fictícia do logo dos EUA): `mark` pinta o
/// miolo de 2×2 de um quadro 4×4; `background` pinta o resto.
fn png_logo(mark: [u8; 4], background: [u8; 4]) -> Vec<u8> {
    let mut pixels = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            let inner = (1..3).contains(&x) && (1..3).contains(&y);
            pixels.extend_from_slice(if inner { &mark } else { &background });
        }
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, 4, 4);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .add_text_chunk("Comment".to_owned(), "dado de fora".to_owned())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
    }
    out
}

fn png_reply(symbol: &str, bytes: Vec<u8>) -> Result<FetchedLogo, LogoError> {
    Ok(FetchedLogo {
        url: format!("https://images.financialmodelingprep.com/symbol/{symbol}.png"),
        bytes,
    })
}

fn names(symbols: &[&str]) -> Vec<String> {
    symbols.iter().map(|s| (*s).to_owned()).collect()
}

fn clean(svg: &[u8]) -> Vec<u8> {
    sanitize_svg(svg).unwrap()
}

// ---------------------------------------------------------------- serviço --

#[tokio::test]
async fn each_symbol_is_fetched_once_and_revalidated_slowly() {
    let db = database().await;
    let source = FakeLogos::new();
    source.logo("ITSA4", LOGO);
    source.logo("EVIL3", EVIL);
    source.set("DOWN3", Err(LogoError::Unavailable("fora do ar".into())));
    let svc = service(&db.store, &source);
    let all = names(&["ITSA4", "EVIL3", "NONE3", "DOWN3"]);

    let first = svc.fill(&all, T0).await;
    assert_eq!(
        (first.claimed, first.found, first.missing, first.failed),
        (4, 1, 2, 1)
    );
    assert_eq!(first.stopped, None);
    assert_eq!(source.calls().len(), 4);

    // O logo bom é guardado já saneado, com o tipo e a versão.
    let stored = db.store.icon("ITSA4").await.unwrap().unwrap();
    assert_eq!(stored.content_type, "image/svg+xml");
    assert_eq!(stored.bytes, clean(LOGO));
    assert_eq!(stored.etag.len(), 32);
    // O malicioso nunca é guardado, e o ativo fica "sem logo".
    assert!(db.store.icon("EVIL3").await.unwrap().is_none());
    assert_eq!(
        db.store.icon_state("EVIL3").await.unwrap().unwrap().outcome,
        IconOutcome::Missing
    );
    assert_eq!(
        db.store.icon_state("NONE3").await.unwrap().unwrap().outcome,
        IconOutcome::Missing
    );
    assert_eq!(
        db.store.icon_state("DOWN3").await.unwrap().unwrap().outcome,
        IconOutcome::Failed
    );

    // Uma hora depois, nada vai à rede: o achado e o "sem logo" esperam o mês e
    // a falha espera algumas horas.
    let again = svc.fill(&all, T0 + time::Duration::hours(1)).await;
    assert_eq!(again.claimed, 0);
    assert_eq!(source.calls().len(), 4);

    // Passadas as horas de descanso, só o que falhou volta.
    source.logo("DOWN3", LOGO);
    let retry = svc
        .fill(&all, T0 + RETRY_FAILED_AFTER + time::Duration::minutes(1))
        .await;
    assert_eq!((retry.claimed, retry.found), (1, 1));
    assert_eq!(source.calls_to("DOWN3"), 2);
    assert_eq!(source.calls_to("ITSA4"), 1);

    // Passado o mês, tudo é conferido de novo.
    let month = T0 + REVALIDATE_AFTER + time::Duration::days(1);
    source.set("ITSA4", Err(LogoError::Unavailable("fora do ar".into())));
    let revalidate = svc.fill(&all, month).await;
    assert_eq!(revalidate.claimed, 4);
    // A revalidação que falhou não apagou o logo que já havia.
    let kept = db.store.icon("ITSA4").await.unwrap().unwrap();
    assert_eq!(kept, stored);
    assert_eq!(
        db.store.icon_state("ITSA4").await.unwrap().unwrap().outcome,
        IconOutcome::Failed
    );

    // E, de volta, o logo novo troca o velho (a versão muda).
    let redesigned = String::from_utf8(LOGO.to_vec())
        .unwrap()
        .replace("#0B5FA5", "#0B5FA6");
    source.logo("ITSA4", redesigned.as_bytes());
    svc.fill(
        &all,
        month + RETRY_FAILED_AFTER + time::Duration::minutes(1),
    )
    .await;
    let renewed = db.store.icon("ITSA4").await.unwrap().unwrap();
    assert_ne!(renewed.etag, stored.etag);
    assert_eq!(
        db.store.icon_state("ITSA4").await.unwrap().unwrap().outcome,
        IconOutcome::Found
    );

    // Quando a fonte passa a dizer que não há logo, o antigo sai.
    source.set("ITSA4", Err(LogoError::NotFound));
    svc.fill(&all, month + REVALIDATE_AFTER + time::Duration::days(2))
        .await;
    assert!(db.store.icon("ITSA4").await.unwrap().is_none());
}

#[tokio::test]
async fn the_provider_limits_stop_the_round_and_pause_the_task() {
    let db = database().await;
    let source = FakeLogos::new();
    for symbol in ["AAAA3", "CCCC3", "DDDD3"] {
        source.logo(symbol, LOGO);
    }
    source.set(
        "BBBB3",
        Err(LogoError::RateLimited(Duration::from_secs(120))),
    );
    let svc = service(&db.store, &source);

    // 429 no segundo: o primeiro fica, o segundo falha, o resto volta a ficar livre.
    let round = svc
        .fill(&names(&["AAAA3", "BBBB3", "CCCC3", "DDDD3"]), T0)
        .await;
    assert_eq!((round.claimed, round.found, round.failed), (4, 1, 1));
    assert!(round.stopped.is_some());
    assert_eq!(source.calls(), names(&["AAAA3", "BBBB3"]));
    for released in ["CCCC3", "DDDD3"] {
        let state = db.store.icon_state(released).await.unwrap().unwrap();
        assert_eq!(state.outcome, IconOutcome::Pending);
        assert_eq!(state.claimed_at, None, "{released}");
    }

    // Dentro do tempo que a brapi pediu, nem tenta.
    let paused = svc
        .fill(&names(&["CCCC3"]), T0 + time::Duration::seconds(60))
        .await;
    assert_eq!(paused.claimed, 0);
    assert_eq!(source.calls().len(), 2);

    // Passado o tempo, segue de onde parou.
    let resumed = svc
        .fill(
            &names(&["CCCC3", "DDDD3"]),
            T0 + time::Duration::seconds(121),
        )
        .await;
    assert_eq!((resumed.claimed, resumed.found), (2, 2));
}

#[tokio::test]
async fn a_refused_token_pauses_for_hours_and_a_dead_provider_ends_the_round() {
    let db = database().await;
    let source = FakeLogos::new();
    source.set("AAAA3", Err(LogoError::Unauthorized));
    let svc = service(&db.store, &source);
    let round = svc.fill(&names(&["AAAA3", "BBBB3"]), T0).await;
    assert_eq!(round.failed, 1);
    assert!(round.stopped.unwrap().contains("credencial"));
    assert_eq!(source.calls().len(), 1);
    let hour_later = svc
        .fill(&names(&["BBBB3"]), T0 + time::Duration::hours(1))
        .await;
    assert_eq!(hour_later.claimed, 0);
    assert_eq!(source.calls().len(), 1);

    // O plano sem o recurso (403) é igual.
    let forbidden = FakeLogos::new();
    forbidden.set("AAAA3", Err(LogoError::Forbidden));
    let round = service(&db.store, &forbidden)
        .fill(&names(&["AAAA3"]), T0 + time::Duration::days(3))
        .await;
    assert!(round.stopped.is_some());

    // Três falhas de rede seguidas: a brapi está fora, a rodada para.
    let db2 = database().await;
    let down = FakeLogos::new();
    for symbol in ["A1", "A2", "A3", "A4", "A5"] {
        down.set(symbol, Err(LogoError::Unavailable("timeout".into())));
    }
    let round = service(&db2.store, &down)
        .fill(&names(&["A1", "A2", "A3", "A4", "A5"]), T0)
        .await;
    assert_eq!((round.failed, down.calls().len()), (3, 3));
    assert!(round.stopped.is_some());
    // Os dois que sobraram não ficam presos: a próxima rodada os pega.
    assert_eq!(
        db2.store
            .icon_state("A5")
            .await
            .unwrap()
            .unwrap()
            .claimed_at,
        None
    );
}

#[tokio::test]
async fn without_a_source_nothing_is_fetched_and_the_cache_still_serves() {
    let db = database().await;
    db.store
        .save_icon(
            "ITSA4",
            &clean(LOGO),
            "https://icons.brapi.dev/icons/ITSA4.svg",
            T0,
        )
        .await
        .unwrap();
    let svc = IconService::disabled(db.store.clone());
    assert!(!svc.enabled());
    let round = svc.fill(&names(&["ITSA4", "KNRI11"]), T0).await;
    assert_eq!(round.claimed, 0);
    assert!(db.store.icon_state("KNRI11").await.unwrap().is_none());
    assert!(db.store.icon("ITSA4").await.unwrap().is_some());
}

// ---------------------------------------------------------------- réplicas --

#[tokio::test]
async fn two_replicas_never_fetch_the_same_symbol() {
    let db = database().await;
    let source = FakeLogos::slow(Duration::from_millis(120));
    let symbols = names(&["AAAA3", "BBBB3", "CCCC3", "DDDD3", "EEEE3", "FFFF3"]);
    for symbol in &symbols {
        source.logo(symbol, LOGO);
    }
    // Duas réplicas = dois serviços com a mesma fonte e o mesmo banco.
    let (a, b) = (service(&db.store, &source), service(&db.store, &source));
    let (ra, rb) = tokio::join!(a.fill(&symbols, T0), b.fill(&symbols, T0));
    for symbol in &symbols {
        assert_eq!(source.calls_to(symbol), 1, "{symbol}");
        assert!(db.store.icon(symbol).await.unwrap().is_some());
    }
    assert_eq!(ra.found + rb.found, symbols.len());

    // Rodar de novo (qualquer réplica) não busca nada.
    let again = tokio::join!(a.fill(&symbols, T0), b.fill(&symbols, T0));
    assert_eq!(again.0.claimed + again.1.claimed, 0);
    assert_eq!(source.calls().len(), symbols.len());
}

#[tokio::test]
async fn a_claim_from_a_crashed_replica_expires() {
    let db = database().await;
    let source = FakeLogos::new();
    source.logo("AAAA3", LOGO);
    let svc = service(&db.store, &source);
    // A outra réplica reservou e caiu antes de gravar.
    let claimed = db
        .store
        .claim_icons(&names(&["AAAA3"]), LOCK_KEY, T0, |_| true)
        .await
        .unwrap();
    assert_eq!(claimed, names(&["AAAA3"]));

    let early = svc
        .fill(
            &names(&["AAAA3"]),
            T0 + CLAIM_TTL - time::Duration::minutes(1),
        )
        .await;
    assert_eq!(early.claimed, 0);
    let late = svc
        .fill(
            &names(&["AAAA3"]),
            T0 + CLAIM_TTL + time::Duration::minutes(1),
        )
        .await;
    assert_eq!((late.claimed, late.found), (1, 1));
}

#[tokio::test]
async fn a_held_lock_skips_the_round_without_holding_a_connection() {
    let db = database().await;
    let source = FakeLogos::new();
    source.logo("AAAA3", LOGO);
    let svc = service(&db.store, &source);
    // Outra transação segura o lock da reserva.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let mut holder = pool.begin().await.unwrap();
    let (held,): (bool,) = sqlx::query_as("select pg_try_advisory_xact_lock($1)")
        .bind(LOCK_KEY)
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    assert!(held);
    let skipped = svc.fill(&names(&["AAAA3"]), T0).await;
    assert_eq!(skipped.claimed, 0);
    assert!(source.calls().is_empty());
    holder.rollback().await.unwrap();

    // Solto o lock, a rodada segue, e o lock da reserva não ficou preso.
    let round = svc.fill(&names(&["AAAA3"]), T0).await;
    assert_eq!(round.found, 1);
    let (free,): (bool,) = sqlx::query_as("select pg_try_advisory_lock($1)")
        .bind(LOCK_KEY)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(free);
}

// ----------------------------------------------- carteira, rota e cabeçalhos --

struct Refuse;

#[async_trait]
impl Authenticator for Refuse {
    async fn authenticate(&self, _headers: &HeaderMap) -> Result<Identity, ApiError> {
        Err(ApiError::unauthenticated("sem credencial"))
    }
}

struct Raw {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

async fn fetch(router: &axum::Router, uri: &str, extra: &[(&str, &str)]) -> Raw {
    let mut request = Request::builder().method(Method::GET).uri(uri);
    for (name, value) in extra {
        request = request.header(*name, *value);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    Raw {
        status: response.status(),
        headers: response.headers().clone(),
        body: response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    }
}

/// Depois do `settle`: a busca disparada pelo cadastro já terminou, sem prazo
/// de relógio (a esteira, com cobertura e vários Postgres, é lenta).
async fn assert_icon(store: &Store, symbol: &str) {
    assert!(
        store.icon(symbol).await.unwrap().is_some(),
        "o logo de {symbol} nao chegou"
    );
}

#[tokio::test]
async fn the_portfolio_decides_what_is_fetched_and_new_assets_fetch_their_own() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let source = FakeLogos::new();
    for symbol in ["WEGE3", "KNRI11", "QBTC11", "MXRF11", "BTC", "AAPL"] {
        source.logo(symbol, LOGO);
    }
    let svc = service(&db.store, &source);
    let base = app(
        &db.store,
        "logos@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let router = prumo::http::public_router(
        base.state.clone().with_icon_service(Arc::clone(&svc)),
        &dir.path(),
    );

    // Ação e FII da B3, cripto de verdade e ação dos EUA.
    for body in [
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 10 }),
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
        json!({ "asset_class": "crypto", "symbol": "BTC", "quantity": "0.5" }),
        json!({ "asset_class": "intl_stocks", "symbol": "AAPL", "quantity": 3 }),
        // ETF de bitcoin: cripto na carteira, mas negociado na B3.
        json!({ "asset_class": "crypto", "symbol": "QBTC11", "quantity": 4, "listed_on_b3": true }),
    ] {
        let reply = post(&router, "/api/v1/assets", body.clone()).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{body} {}", reply.text);
    }

    // Cada ativo novo da B3 busca o próprio logo; os outros não vão à brapi.
    svc.settle().await;
    for symbol in ["WEGE3", "KNRI11", "QBTC11"] {
        assert_icon(&db.store, symbol).await;
    }
    assert_eq!(source.calls(), names(&["KNRI11", "QBTC11", "WEGE3"]));

    // A rodada periódica não repete o que já está guardado, e pega o que faltar.
    let round = svc.refresh_all(OffsetDateTime::now_utc()).await;
    assert_eq!(round.claimed, 0);
    sqlx::query("delete from asset_icons where symbol = 'KNRI11'")
        .execute(&sqlx::PgPool::connect(&db.url).await.unwrap())
        .await
        .unwrap();
    let round = svc.refresh_all(OffsetDateTime::now_utc()).await;
    assert_eq!((round.claimed, round.found), (1, 1));
    assert_eq!(source.calls_to("KNRI11"), 2);

    // ETF de renda fixa negociado na B3: também é da B3.
    let moved = post(
        &router,
        "/api/v1/assets",
        json!({ "asset_class": "fixed_income", "symbol": "MXRF11", "quantity": 1, "listed_on_b3": true }),
    )
    .await;
    assert_eq!(moved.status, StatusCode::CREATED, "{}", moved.text);
    svc.settle().await;
    assert_icon(&db.store, "MXRF11").await;
}

/// Vários ativos nascem juntos (uma importação da B3): cada um busca o próprio
/// logo, e a reserva (lock "tenta e desiste" do Postgres) não pode fazer uma
/// busca perder para a vizinha e voltar sem logo.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn assets_born_together_each_fetch_their_own_logo() {
    let db = database().await;
    let source = FakeLogos::new();
    let tickers: Vec<String> = (1..=16).map(|n| format!("TST{n:02}3")).collect();
    for ticker in &tickers {
        source.logo(ticker, LOGO);
    }
    let svc = service(&db.store, &source);

    for ticker in &tickers {
        svc.prefetch(Market::B3, Some(ticker));
    }
    svc.settle().await;

    for ticker in &tickers {
        assert_icon(&db.store, ticker).await;
    }
    assert_eq!(source.calls().len(), tickers.len());
}

#[tokio::test]
async fn the_icon_route_serves_the_cache_with_hostile_content_headers() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let source = FakeLogos::new();
    source.logo("ITSA4", LOGO);
    source.logo("EVIL3", EVIL);
    service(&db.store, &source)
        .fill(&names(&["ITSA4", "EVIL3", "NONE3"]), T0)
        .await;
    let router = app(
        &db.store,
        "rota@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    )
    .router;

    // 200 com o SVG saneado e todos os cabeçalhos de defesa.
    let ok = fetch(&router, "/api/v1/icons/ITSA4", &[]).await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.body, clean(LOGO));
    let header_of = |raw: &Raw, name: &str| {
        raw.headers
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    assert_eq!(header_of(&ok, "content-type"), "image/svg+xml");
    assert_eq!(
        header_of(&ok, "content-security-policy"),
        "default-src 'none'; style-src 'unsafe-inline'; sandbox"
    );
    assert_eq!(header_of(&ok, "x-content-type-options"), "nosniff");
    assert_eq!(header_of(&ok, "content-disposition"), "inline");
    assert_eq!(
        header_of(&ok, "cross-origin-resource-policy"),
        "same-origin"
    );
    assert_eq!(header_of(&ok, "cache-control"), "private, max-age=86400");
    let etag = header_of(&ok, "etag");
    assert!(
        etag.starts_with('"') && etag.ends_with('"') && etag.len() == 34,
        "{etag}"
    );

    // Letra minúscula vale o mesmo símbolo.
    assert_eq!(
        fetch(&router, "/api/v1/icons/itsa4", &[]).await.body,
        ok.body
    );

    // Validador: o mesmo ETag volta 304 sem corpo e com os mesmos cabeçalhos.
    let cached = fetch(&router, "/api/v1/icons/ITSA4", &[("if-none-match", &etag)]).await;
    assert_eq!(cached.status, StatusCode::NOT_MODIFIED);
    assert!(cached.body.is_empty());
    assert_eq!(header_of(&cached, "etag"), etag);
    assert_eq!(
        header_of(&cached, "cache-control"),
        "private, max-age=86400"
    );
    let stale = fetch(
        &router,
        "/api/v1/icons/ITSA4",
        &[("if-none-match", "\"outra\"")],
    )
    .await;
    assert_eq!(stale.status, StatusCode::OK);

    // O que não tem logo, o que foi recusado e o que não é símbolo: 404.
    for uri in [
        "/api/v1/icons/NONE3",
        "/api/v1/icons/EVIL3",
        "/api/v1/icons/ZZZZ9",
        "/api/v1/icons/TD-IPCA-20350515",
        "/api/v1/icons/..%2F..%2Fetc%2Fpasswd",
        "/api/v1/icons/ABCDEFGHIJKLM",
        "/api/v1/icons/%E3%81%82",
    ] {
        let missing = fetch(&router, uri, &[]).await;
        assert_eq!(missing.status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(header_of(&missing, "cache-control"), "no-store", "{uri}");
        assert!(
            header_of(&missing, "content-type").contains("json"),
            "{uri}: {}",
            header_of(&missing, "content-type")
        );
    }

    // O malicioso não chegou nem ao banco: nada dele pode ser servido.
    for hostile in [
        "onload",
        "<script",
        "foreignObject",
        "javascript:",
        "exemplo.test",
    ] {
        assert!(!String::from_utf8_lossy(&ok.body).contains(hostile));
    }

    // O resto da API continua sem guardar nada.
    let me = fetch(&router, "/api/v1/me", &[]).await;
    assert_eq!(header_of(&me, "cache-control"), "no-store");
    // E a CSP da página não mudou.
    let page = fetch(&router, "/", &[]).await;
    assert!(header_of(&page, "content-security-policy").contains("img-src 'self' data:"));

    // A lista traz só os símbolos com logo, com a versão do ETag.
    let index = get(&router, "/api/v1/icons").await;
    assert_eq!(index.status, StatusCode::OK);
    assert_eq!(
        index.body,
        json!({ "icons": [{
            "symbol": "ITSA4", "version": etag.trim_matches('"'), "fit": "bleed", "plate": null
        }] })
    );
    assert_eq!(
        header_of(&fetch(&router, "/api/v1/icons", &[]).await, "cache-control"),
        "no-store"
    );
}

#[tokio::test]
async fn the_icon_routes_need_a_signed_in_person() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    db.store
        .save_icon(
            "ITSA4",
            &clean(LOGO),
            "https://icons.brapi.dev/icons/ITSA4.svg",
            T0,
        )
        .await
        .unwrap();
    let refused = app_with_auth(
        &db.store,
        Arc::new(Refuse),
        FakeQuotes::with_market(),
        &dir.path(),
    );
    for uri in ["/api/v1/icons", "/api/v1/icons/ITSA4"] {
        let reply = fetch(&refused.router, uri, &[]).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{uri}");
        assert!(!String::from_utf8_lossy(&reply.body).contains("<svg"));
    }
}

// -------------------------------------------------- EUA, encaixe e universo --

#[tokio::test]
async fn us_logos_come_from_their_own_source_as_rewritten_png() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let (b3, us) = (FakeLogos::new(), FakeLogos::new());
    b3.logo("ITSA4", LOGO);
    // Marca preta em fundo transparente; marca branca; fundo opaco.
    us.set(
        "XMPL",
        png_reply("XMPL", png_logo([0, 0, 0, 255], [0, 0, 0, 0])),
    );
    us.set(
        "XLITE",
        png_reply("XLITE", png_logo([255, 255, 255, 255], [0, 0, 0, 0])),
    );
    us.set(
        "XFUL-B",
        png_reply("XFUL-B", png_logo([0, 0, 0, 255], [200, 0, 0, 255])),
    );
    us.set("XBAD", png_reply("XBAD", b"<svg/>".to_vec()));
    let svc = both(&db.store, &b3, &us);

    let round = svc
        .fill_us(&names(&["XMPL", "XLITE", "XFUL-B", "XBAD", "XNONE"]), T0)
        .await;
    assert_eq!(
        (round.claimed, round.found, round.missing, round.failed),
        (5, 3, 2, 0)
    );
    // A brapi não foi chamada para os EUA, nem a fonte dos EUA para a B3.
    assert!(b3.calls().is_empty());
    svc.fill(&names(&["ITSA4"]), T0).await;
    assert_eq!(b3.calls(), names(&["ITSA4"]));
    assert_eq!(us.calls_to("ITSA4"), 0);

    // Guardado reescrito: só os pixels, sem o bloco de texto de fora.
    let stored = db.store.icon("XMPL").await.unwrap().unwrap();
    assert_eq!(stored.content_type, "image/png");
    assert!(stored.bytes.starts_with(b"\x89PNG"));
    assert!(!stored.bytes.windows(4).any(|w| w == b"tEXt"));
    let failed = db.store.icon_state("XBAD").await.unwrap().unwrap();
    assert_eq!(failed.outcome, IconOutcome::Missing);

    // A rota serve o PNG com os mesmos cabeçalhos de defesa.
    let router = app(
        &db.store,
        "eua@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    )
    .router;
    let served = fetch(&router, "/api/v1/icons/xful-b", &[]).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(served.headers["content-type"], "image/png");
    assert_eq!(
        served.headers["content-security-policy"],
        "default-src 'none'; style-src 'unsafe-inline'; sandbox"
    );
    assert_eq!(served.headers["x-content-type-options"], "nosniff");

    // O índice traz o encaixe decidido ao guardar.
    let index = get(&router, "/api/v1/icons").await;
    let entry = |symbol: &str| find(&index.body["icons"], "symbol", symbol).clone();
    assert_eq!(entry("ITSA4")["fit"], "bleed");
    assert!(entry("ITSA4")["plate"].is_null());
    assert_eq!(
        (entry("XMPL")["fit"].clone(), entry("XMPL")["plate"].clone()),
        (json!("inset"), json!("light"))
    );
    assert_eq!(entry("XLITE")["plate"], "dark");
    assert_eq!(entry("XFUL-B")["fit"], "bleed");
    assert!(entry("XFUL-B")["plate"].is_null());
}

#[tokio::test]
async fn logos_saved_before_the_framing_get_it_on_the_next_round() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    // Um logo transparente de marca branca, gravado como a versão anterior
    // gravava: sem fit, plate nem a versão do encaixe.
    let white = clean(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 56 56"><path fill="#fff" d="M10 10h20v20H10z"/></svg>"##,
    );
    sqlx::query(
        "insert into asset_icons (symbol, outcome, content_type, bytes, fetched_at, attempted_at)
         values ('OLDW3', 'found', 'image/svg+xml', $1, $2, $2)",
    )
    .bind(&white)
    .bind(T0)
    .execute(&pool)
    .await
    .unwrap();
    let router = app(
        &db.store,
        "antigo@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    )
    .router;
    let entry = |body: &serde_json::Value| find(&body["icons"], "symbol", "OLDW3").clone();

    // Antes da volta: o padrão do SVG.
    let before = get(&router, "/api/v1/icons").await;
    assert_eq!(entry(&before.body)["fit"], "bleed");

    // A volta decide e grava; o índice passa a ler o gravado.
    let svc = service(&db.store, &FakeLogos::new());
    assert_eq!(svc.frame_unframed().await, 1);
    assert_eq!(svc.frame_unframed().await, 0);
    let after = get(&router, "/api/v1/icons").await;
    assert_eq!(entry(&after.body)["fit"], "inset");
    assert_eq!(entry(&after.body)["plate"], "dark");

    // Uma réplica antiga regrava os bytes sem mexer no encaixe: a versão não
    // bate, o índice volta ao padrão e a volta seguinte decide de novo.
    sqlx::query("update asset_icons set bytes = $1 where symbol = 'OLDW3'")
        .bind(clean(LOGO))
        .execute(&pool)
        .await
        .unwrap();
    let stale = get(&router, "/api/v1/icons").await;
    assert_eq!(entry(&stale.body)["fit"], "bleed");
    assert!(entry(&stale.body)["plate"].is_null());
    assert_eq!(svc.frame_unframed().await, 1);
    let (fit, plate): (Option<String>, Option<String>) =
        sqlx::query_as("select fit, plate from asset_icons where symbol = 'OLDW3'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((fit.as_deref(), plate), (Some("bleed"), None));

    // O banco recusa placa sem `inset` e símbolo fora do formato.
    let bad_plate =
        sqlx::query("update asset_icons set fit = 'bleed', plate = 'dark' where symbol = 'OLDW3'")
            .execute(&pool)
            .await;
    assert!(bad_plate.is_err());
    let bad_symbol =
        sqlx::query("insert into asset_icons (symbol, outcome) values ('-X', 'pending')")
            .execute(&pool)
            .await;
    assert!(bad_symbol.is_err());
}

#[tokio::test]
async fn the_periodic_round_puts_portfolios_first_and_caps_the_universe() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (b3, us) = (FakeLogos::new(), FakeLogos::new());
    let svc = both(&db.store, &b3, &us);
    // O universo do rastreador, mais que uma rodada; o menos negociado por último.
    let universe: Vec<String> = (1..=prumo::icons::PER_ROUND + 5)
        .map(|n| format!("UNV{n:02}3"))
        .collect();
    for (n, symbol) in universe.iter().enumerate() {
        sqlx::query(
            "insert into market_screen
                (symbol, kind, issuer, isin, name, price, price_date, sessions, liquidity, computed_at)
             values ($1, 'stock', substr($1, 1, 4), 'BR' || $1, $1, 10, '2026-11-25', 20, $2, $3)",
        )
        .bind(symbol)
        .bind(1_000_000 - n as i64)
        .bind(T0)
        .execute(&pool)
        .await
        .unwrap();
    }
    // Um papel de carteira (fora do universo) e um da lista de estudo dos EUA.
    let base = app(
        &db.store,
        "rodada@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let created = post(
        &base.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_stocks", "symbol": "CART3", "quantity": 1 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let studied = post(
        &base.router,
        "/api/v1/study-list",
        json!({ "symbol": "XMPL", "asset_class": "intl_stocks" }),
    )
    .await;
    assert_eq!(studied.status, StatusCode::CREATED, "{}", studied.text);

    let round = svc.refresh_all(T0).await;
    // A brapi: a carteira primeiro, depois o universo até o limite da rodada.
    assert_eq!(b3.calls().len(), prumo::icons::PER_ROUND);
    assert_eq!(b3.calls_to("CART3"), 1);
    assert_eq!(b3.calls_to(&universe[0]), 1);
    assert_eq!(b3.calls_to(universe.last().unwrap()), 0);
    // Os EUA na fonte deles, com o limite próprio.
    assert_eq!(us.calls(), names(&["XMPL"]));
    assert_eq!(round.claimed, prumo::icons::PER_ROUND + 1);

    // A rodada seguinte pega o resto do universo, sem repetir nada.
    svc.refresh_all(T0 + time::Duration::hours(1)).await;
    assert_eq!(b3.calls().len(), universe.len() + 1);
    assert_eq!(b3.calls_to(universe.last().unwrap()), 1);
    assert_eq!(us.calls().len(), 1);
}
