//! O cliente dos logos dos EUA (Financial Modeling Prep) contra um servidor
//! falso: o caminho pelo ticker, os erros viram o erro certo, e nada que vem
//! de fora (tipo, tamanho, redirecionamento) é aceito sem conferir. O PNG é
//! feito aqui (fictício); a conferência e a reescrita são de `domain::icon_png`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use prumo::brapi::{LogoError, LogoSource};
use prumo::us_logos::FmpLogos;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0];

fn client(server: &MockServer) -> FmpLogos {
    // O mesmo cliente do app: sem seguir redirecionamento.
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    FmpLogos::with_origin(http, &server.uri())
}

async fn serve(server: &MockServer, at: &str, template: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(at))
        .respond_with(template)
        .mount(server)
        .await;
}

#[tokio::test]
async fn fetches_the_png_by_ticker_in_the_path() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/symbol/XMPL-B.png",
        ResponseTemplate::new(200).set_body_raw(PNG, "image/png"),
    )
    .await;
    let logo = client(&server).fetch("xmpl-b").await.unwrap();
    assert_eq!(logo.bytes, PNG);
    assert_eq!(logo.url, format!("{}/symbol/XMPL-B.png", server.uri()));
}

#[tokio::test]
async fn statuses_become_the_right_error() {
    let cases = [
        (ResponseTemplate::new(404), LogoError::NotFound),
        (ResponseTemplate::new(401), LogoError::Unauthorized),
        (ResponseTemplate::new(403), LogoError::Forbidden),
        (
            ResponseTemplate::new(429).insert_header("retry-after", "30"),
            LogoError::RateLimited(Duration::from_secs(30)),
        ),
        (
            ResponseTemplate::new(429),
            LogoError::RateLimited(Duration::from_secs(600)),
        ),
        (
            ResponseTemplate::new(503),
            LogoError::Unavailable("logo: status 503".to_owned()),
        ),
    ];
    for (template, expected) in cases {
        let server = MockServer::start().await;
        serve(&server, "/symbol/XMPL.png", template).await;
        let error = client(&server).fetch("XMPL").await.unwrap_err();
        assert_eq!(error, expected);
        assert!(!error.to_string().contains(&server.uri()), "{error}");
    }
}

#[tokio::test]
async fn what_is_not_a_small_png_is_rejected() {
    let big = vec![0u8; 129 * 1024];
    for template in [
        ResponseTemplate::new(200).set_body_raw("<html></html>", "text/html"),
        ResponseTemplate::new(200).set_body_raw(PNG, "application/octet-stream"),
        ResponseTemplate::new(200).set_body_raw(big, "image/png"),
    ] {
        let server = MockServer::start().await;
        serve(&server, "/symbol/XMPL.png", template).await;
        assert!(matches!(
            client(&server).fetch("XMPL").await,
            Err(LogoError::Rejected(_))
        ));
    }
}

#[tokio::test]
async fn a_symbol_outside_the_format_never_leaves_the_server() {
    let server = MockServer::start().await;
    for bad in ["../x", "A/B", "", "-AB"] {
        assert_eq!(
            client(&server).fetch(bad).await,
            Err(LogoError::NotFound),
            "{bad}"
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let (server, elsewhere) = (MockServer::start().await, MockServer::start().await);
    serve(
        &server,
        "/symbol/XMPL.png",
        ResponseTemplate::new(302).insert_header("location", format!("{}/x.png", elsewhere.uri())),
    )
    .await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(PNG, "image/png"))
        .mount(&elsewhere)
        .await;
    assert!(matches!(
        client(&server).fetch("XMPL").await,
        Err(LogoError::Unavailable(_))
    ));
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
}
