//! A rede dos portais: feed, começo de página e imagem. O endereço da matéria e o
//! da imagem vêm de fora, então cada pedido passa pelas mesmas portas
//! (docs/agenda.md, "Portais"):
//!
//! - só `https`, na porta 443, por nome, e o nome só pode resolver para IP da
//!   internet ([`PublicOnly`]): a conexão usa os IPs conferidos, sem resolver de novo;
//! - o redirecionamento é seguido à mão, até [`MAX_REDIRECTS`], e cada destino passa
//!   pelas mesmas portas;
//! - o `robots.txt` de cada servidor decide o caminho e a espera entre pedidos;
//! - `429` e `503` calam o servidor por [`BACKOFF`]; o corpo tem teto, conferido
//!   enquanto chega.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, IF_MODIFIED_SINCE, IF_NONE_MATCH, LOCATION};
use reqwest::{Response, StatusCode, Url};
use tokio::time::Instant;

use super::page::{scan, Head};
use crate::domain::news_cover::MAX_SOURCE_BYTES;
use crate::domain::news_portals::belongs;
use crate::domain::public_address::{is_public, public_url};
use crate::domain::robots::{Robots, MAX_ROBOTS};
use crate::fundamentals::download::Validators;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_REDIRECTS: usize = 3;
/// O maior feed aceito: o maior tem uns 630 KB.
const MAX_FEED: usize = 3 * 1024 * 1024;
/// O mais que se lê de uma página: nas medidas, a imagem estava nos primeiros
/// 110 KB.
const MAX_PAGE: usize = 256 * 1024;
/// A espera mínima entre dois pedidos ao mesmo servidor.
pub const PAUSE: Duration = Duration::from_secs(2);
/// O servidor que pediu espera fica quieto por isto.
const BACKOFF: Duration = Duration::from_secs(3 * 60 * 60);
/// Quanto vale um `robots.txt` lido, e um que não pôde ser lido.
const ROBOTS_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const ROBOTS_RETRY: Duration = Duration::from_secs(60 * 60);
/// Quantos servidores se lembra. Os portais e as fotos deles são umas dezenas; o teto
/// é para um feed que traga um endereço diferente em cada foto.
const MAX_HOSTS: usize = 500;
/// O nome com que o Prumo se apresenta aos portais: só o do programa, sem o endereço
/// do repositório que o cliente do app leva. É também o do `robots.txt`.
const AGENT: &str = concat!(
    "Mozilla/5.0 (compatible; prumo/",
    env!("CARGO_PKG_VERSION"),
    ")"
);
/// Sem AVIF: o servidor que negocia o formato manda um dos três que se lê.
const IMAGE_TYPES: &str = "image/webp,image/jpeg,image/png";

/// Por que um pedido não deu em nada.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WebError {
    /// O servidor pediu espera, agora ou há pouco.
    #[error("espera pedida: {0}")]
    Limited(String),
    /// Não adianta repetir: proibido, inexistente ou grande demais.
    #[error("recusado: {0}")]
    Refused(String),
    /// Pode dar certo depois.
    #[error("falhou: {0}")]
    Failed(String),
}

fn failed(error: reqwest::Error) -> WebError {
    WebError::Failed(error.without_url().to_string())
}

/// A resposta de um feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedAnswer {
    NotModified,
    Body(String, Validators),
}

/// O que a tarefa pede à rede (ou a um falso, nos testes).
#[async_trait]
pub trait PortalWeb: Send + Sync {
    async fn feed(&self, url: &str, known: &Validators) -> Result<FeedAnswer, WebError>;
    /// A imagem que a página da matéria declara; a página tem de ser do `domain`.
    async fn page_image(&self, url: &str, domain: &str) -> Result<Option<String>, WebError>;
    async fn image(&self, url: &str) -> Result<Vec<u8>, WebError>;
}

/// Resolve o nome e só devolve os IPs da internet. É o cliente HTTP que chama, a
/// cada conexão: não há um segundo momento em que o nome poderia mudar.
#[derive(Debug, Clone, Copy)]
struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 443)).await?;
            let public: Vec<_> = found.filter(|address| is_public(address.ip())).collect();
            if public.is_empty() {
                return Err("nome sem endereco publico".into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

/// Quem decide se um endereço pode ser pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Door {
    Public,
    /// O servidor falso dos testes daqui: `http`, em 127.0.0.1.
    #[cfg(test)]
    Local,
}

impl Door {
    fn admit(self, raw: &str) -> Result<Url, WebError> {
        let url = match self {
            Door::Public => public_url(raw),
            #[cfg(test)]
            Door::Local => Url::parse(raw).ok(),
        };
        url.ok_or_else(|| WebError::Refused("endereco nao permitido".to_owned()))
    }
}

/// O que se sabe de um servidor.
#[derive(Default)]
struct Host {
    /// Até quando vale; `None` no lugar das regras: não pôde ser lido.
    robots: Option<(Option<Arc<Robots>>, Instant)>,
    /// Antes disto, nenhum pedido.
    next: Option<Instant>,
    quiet_until: Option<Instant>,
}

pub struct HttpWeb {
    http: reqwest::Client,
    door: Door,
    pause: Duration,
    hosts: Mutex<HashMap<String, Host>>,
}

impl HttpWeb {
    /// `builder`: o cliente do app. O nome, o redirecionamento e a resolução de nome
    /// passam a ser os daqui, e nenhum proxy do ambiente vale.
    pub fn new(builder: reqwest::ClientBuilder) -> Result<Self, reqwest::Error> {
        let http = builder
            .user_agent(AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .https_only(true)
            .dns_resolver(Arc::new(PublicOnly))
            .build()?;
        Ok(Self::with(http, Door::Public, PAUSE))
    }

    fn with(http: reqwest::Client, door: Door, pause: Duration) -> Self {
        Self {
            http,
            door,
            pause,
            hosts: Mutex::new(HashMap::new()),
        }
    }

    fn host<T>(&self, name: &str, read: impl FnOnce(&mut Host) -> T) -> T {
        let mut hosts = self
            .hosts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if hosts.len() >= MAX_HOSTS && !hosts.contains_key(name) {
            hosts.clear();
        }
        read(hosts.entry(name.to_owned()).or_default())
    }

    /// Um pedido só, na vez do servidor.
    async fn send(
        &self,
        url: &Url,
        headers: &HeaderMap,
        pause: Duration,
    ) -> Result<Response, WebError> {
        let name = url.authority();
        let now = Instant::now();
        let turn = self.host(name, |host| {
            if host.quiet_until.is_some_and(|until| now < until) {
                return None;
            }
            let turn = host.next.map_or(now, |next| next.max(now));
            host.next = Some(turn + pause);
            Some(turn)
        });
        let Some(turn) = turn else {
            return Err(WebError::Limited("servidor quieto".to_owned()));
        };
        tokio::time::sleep_until(turn).await;
        let request = self.http.get(url.clone()).timeout(TIMEOUT);
        let response = request.headers(headers.clone()).send().await;
        let response = response.map_err(failed)?;
        let status = response.status();
        if matches!(
            status,
            StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
        ) {
            self.host(name, |host| {
                host.quiet_until = Some(Instant::now() + BACKOFF)
            });
            return Err(WebError::Limited(format!("status {status}")));
        }
        Ok(response)
    }

    /// O destino de um redirecionamento, já conferido.
    fn next_url(&self, from: &Url, response: &Response) -> Result<Url, WebError> {
        let target = response.headers().get(LOCATION);
        let target = target.and_then(|value| value.to_str().ok());
        let target = target.and_then(|target| from.join(target).ok());
        let target =
            target.ok_or_else(|| WebError::Failed("redirecionamento sem destino".into()))?;
        self.door.admit(target.as_str())
    }

    /// O `robots.txt` do servidor de `url`: do que se leu há pouco, ou da rede. Sem
    /// conseguir lê-lo, nada dali é pedido por um tempo.
    async fn robots(&self, url: &Url) -> Result<Arc<Robots>, WebError> {
        let name = url.authority();
        let known = self.host(name, |host| {
            let (robots, until) = host.robots.as_ref()?;
            (Instant::now() < *until).then(|| robots.clone())
        });
        let robots = match known {
            Some(robots) => robots,
            None => {
                let robots = self.fetch_robots(url).await.ok().map(Arc::new);
                let ttl = robots.as_ref().map_or(ROBOTS_RETRY, |_| ROBOTS_TTL);
                self.host(name, |host| {
                    host.robots = Some((robots.clone(), Instant::now() + ttl));
                });
                robots
            }
        };
        robots.ok_or_else(|| WebError::Failed("robots.txt ilegivel".to_owned()))
    }

    /// Pela RFC 9309: sem o arquivo (4xx), tudo liberado; servidor com problema,
    /// nada.
    async fn fetch_robots(&self, url: &Url) -> Result<Robots, WebError> {
        let mut at = url
            .join("/robots.txt")
            .map_err(|_| WebError::Failed("endereco sem raiz".into()))?;
        for _ in 0..=MAX_REDIRECTS {
            let response = self.send(&at, &HeaderMap::new(), self.pause).await?;
            let status = response.status();
            if status.is_redirection() {
                at = self.next_url(&at, &response)?;
            } else if status.is_client_error() {
                return Ok(Robots::allow_all());
            } else if status.is_success() {
                let bytes = start_of(response, MAX_ROBOTS).await?;
                return Ok(Robots::parse(&String::from_utf8_lossy(&bytes)));
            } else {
                break;
            }
        }
        Err(WebError::Failed("robots.txt ilegivel".to_owned()))
    }

    /// Busca `raw`, seguindo os redirecionamentos. `keep`: se o servidor do destino
    /// ainda serve.
    async fn get(
        &self,
        raw: &str,
        headers: &HeaderMap,
        keep: impl Fn(&Url) -> bool,
    ) -> Result<Response, WebError> {
        let mut url = self.door.admit(raw)?;
        for _ in 0..=MAX_REDIRECTS {
            if !keep(&url) {
                return Err(WebError::Refused("fora do dominio do portal".to_owned()));
            }
            let robots = self.robots(&url).await?;
            if !robots.allows(&path_of(&url)) {
                return Err(WebError::Refused("robots.txt nao permite".to_owned()));
            }
            let pause = robots.delay().unwrap_or_default().max(self.pause);
            let response = self.send(&url, headers, pause).await?;
            let status = response.status();
            if status == StatusCode::NOT_MODIFIED || status.is_success() {
                return Ok(response);
            }
            if !status.is_redirection() {
                let reason = format!("status {status}");
                return Err(match status.is_client_error() {
                    true => WebError::Refused(reason),
                    false => WebError::Failed(reason),
                });
            }
            url = self.next_url(&url, &response)?;
        }
        Err(WebError::Refused("redirecionamentos demais".to_owned()))
    }
}

/// O caminho com a consulta, que é o que o `robots.txt` compara.
fn path_of(url: &Url) -> String {
    match url.query() {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().to_owned(),
    }
}

/// Os cabeçalhos de um pedido: o que se aceita e, no feed, a versão que já se tem.
fn headers(accept: &'static str, known: &Validators) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static(accept));
    for (name, value) in [
        (IF_NONE_MATCH, &known.etag),
        (IF_MODIFIED_SINCE, &known.last_modified),
    ] {
        let value = value.as_ref().and_then(|v| HeaderValue::from_str(v).ok());
        if let Some(value) = value {
            headers.insert(name, value);
        }
    }
    headers
}

/// Põe mais um pedaço do corpo em `bytes`, sem passar de `max`. `false`: acabou, ou
/// chegou ao teto.
async fn more(response: &mut Response, bytes: &mut Vec<u8>, max: usize) -> Result<bool, WebError> {
    let room = max.saturating_sub(bytes.len());
    if room == 0 {
        return Ok(false);
    }
    let Some(chunk) = response.chunk().await.map_err(failed)? else {
        return Ok(false);
    };
    bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
    Ok(true)
}

/// O corpo até `max` bytes; o resto não é baixado.
async fn start_of(mut response: Response, max: usize) -> Result<Vec<u8>, WebError> {
    let mut bytes = Vec::new();
    while more(&mut response, &mut bytes, max).await? {}
    Ok(bytes)
}

/// O corpo inteiro, recusado assim que passa de `max`.
async fn whole(response: Response, max: usize) -> Result<Vec<u8>, WebError> {
    let too_large = || WebError::Refused("resposta grande demais".to_owned());
    if response
        .content_length()
        .is_some_and(|size| size > max as u64)
    {
        return Err(too_large());
    }
    let bytes = start_of(response, max + 1).await?;
    if bytes.len() > max {
        return Err(too_large());
    }
    Ok(bytes)
}

#[async_trait]
impl PortalWeb for HttpWeb {
    async fn feed(&self, url: &str, known: &Validators) -> Result<FeedAnswer, WebError> {
        let accept = "application/rss+xml,application/xml;q=0.9,*/*;q=0.8";
        let response = self.get(url, &headers(accept, known), |_| true).await?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(FeedAnswer::NotModified);
        }
        let validators = Validators::of(response.headers());
        let bytes = whole(response, MAX_FEED).await?;
        let text =
            String::from_utf8(bytes).map_err(|_| WebError::Failed("feed sem UTF-8".to_owned()))?;
        Ok(FeedAnswer::Body(text, validators))
    }

    async fn page_image(&self, url: &str, domain: &str) -> Result<Option<String>, WebError> {
        let same_site = |url: &Url| url.host_str().is_some_and(|host| belongs(host, domain));
        let headers = headers("text/html", &Validators::default());
        let mut response = self.get(url, &headers, same_site).await?;
        let mut page = Vec::new();
        while more(&mut response, &mut page, MAX_PAGE).await? {
            match scan(&String::from_utf8_lossy(&page)) {
                Head::Image(image) => return Ok(Some(image)),
                Head::Ended => return Ok(None),
                Head::Partial => {}
            }
        }
        Ok(None)
    }

    async fn image(&self, url: &str) -> Result<Vec<u8>, WebError> {
        let headers = headers(IMAGE_TYPES, &Validators::default());
        whole(self.get(url, &headers, |_| true).await?, MAX_SOURCE_BYTES).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn local(pause: Duration) -> HttpWeb {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        HttpWeb::with(http, Door::Local, pause)
    }

    async fn serve(server: &MockServer, at: &str, answer: ResponseTemplate) {
        Mock::given(path(at))
            .respond_with(answer)
            .mount(server)
            .await;
    }

    fn ok(body: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_string(body)
    }

    async fn hits(server: &MockServer, at: &str) -> usize {
        let received = server.received_requests().await.unwrap();
        received.iter().filter(|r| r.url.path() == at).count()
    }

    #[tokio::test]
    async fn a_feed_is_read_once_per_version() {
        let server = MockServer::start().await;
        Mock::given(path("/feed"))
            .and(header("if-none-match", "\"v1\""))
            .respond_with(ResponseTemplate::new(304))
            .with_priority(1)
            .mount(&server)
            .await;
        serve(
            &server,
            "/feed",
            ok("<rss/>").insert_header("etag", "\"v1\""),
        )
        .await;
        let web = local(Duration::ZERO);
        let url = format!("{}/feed", server.uri());
        let FeedAnswer::Body(text, validators) =
            web.feed(&url, &Validators::default()).await.unwrap()
        else {
            panic!("a primeira leitura traz o corpo");
        };
        assert_eq!(text, "<rss/>");
        let again = web.feed(&url, &validators).await.unwrap();
        assert_eq!(again, FeedAnswer::NotModified);
        // O `robots.txt` (aqui, 404) vale para os dois pedidos.
        assert_eq!(hits(&server, "/robots.txt").await, 1);
    }

    #[tokio::test]
    async fn the_robots_file_decides_the_path_and_the_pace() {
        let server = MockServer::start().await;
        let robots = "User-agent: *\nDisallow: /fechado\nDisallow: /*?w=\nCrawl-delay: 0.3";
        serve(&server, "/robots.txt", ok(robots)).await;
        serve(&server, "/aberto", ok("a")).await;
        let web = local(Duration::ZERO);
        for closed in ["/fechado/a", "/aberto?w=640"] {
            let refused = web.image(&format!("{}{closed}", server.uri())).await;
            assert!(matches!(refused, Err(WebError::Refused(_))), "{refused:?}");
        }
        let started = Instant::now();
        for _ in 0..3 {
            web.image(&format!("{}/aberto", server.uri()))
                .await
                .unwrap();
        }
        assert!(started.elapsed() >= Duration::from_millis(600));
        assert_eq!(hits(&server, "/fechado/a").await, 0);
    }

    #[tokio::test]
    async fn without_a_readable_robots_file_nothing_is_asked() {
        let server = MockServer::start().await;
        serve(&server, "/robots.txt", ResponseTemplate::new(500)).await;
        serve(&server, "/a.jpg", ok("a")).await;
        let web = local(Duration::ZERO);
        for _ in 0..2 {
            let answer = web.image(&format!("{}/a.jpg", server.uri())).await;
            assert!(matches!(answer, Err(WebError::Failed(_))), "{answer:?}");
        }
        assert_eq!(hits(&server, "/a.jpg").await, 0);
        assert_eq!(hits(&server, "/robots.txt").await, 1);
    }

    #[tokio::test]
    async fn a_server_that_asks_to_wait_is_left_alone() {
        let server = MockServer::start().await;
        serve(&server, "/a", ResponseTemplate::new(429)).await;
        serve(&server, "/b", ok("b")).await;
        let web = local(Duration::ZERO);
        for at in ["/a", "/b"] {
            let answer = web.image(&format!("{}{at}", server.uri())).await;
            assert!(
                matches!(answer, Err(WebError::Limited(_))),
                "{at} {answer:?}"
            );
        }
        assert_eq!(hits(&server, "/b").await, 0);
    }

    #[tokio::test]
    async fn the_answer_says_whether_to_try_again() {
        let server = MockServer::start().await;
        serve(&server, "/nada", ResponseTemplate::new(404)).await;
        serve(&server, "/caiu", ResponseTemplate::new(502)).await;
        let big = vec![0_u8; MAX_SOURCE_BYTES + 1];
        serve(
            &server,
            "/grande",
            ResponseTemplate::new(200).set_body_bytes(big),
        )
        .await;
        let web = local(Duration::ZERO);
        let ask = |at: &str| format!("{}{at}", server.uri());
        for at in ["/nada", "/grande"] {
            let answer = web.image(&ask(at)).await;
            assert!(matches!(answer, Err(WebError::Refused(_))), "{at}");
        }
        let answer = web.image(&ask("/caiu")).await;
        assert!(matches!(answer, Err(WebError::Failed(_))));
        let answer = web.feed(&ask("/caiu"), &Validators::default()).await;
        assert!(matches!(answer, Err(WebError::Failed(_))));
    }

    #[tokio::test]
    async fn redirects_are_few_and_the_page_stays_on_its_site() {
        let server = MockServer::start().await;
        let to = |target: &str| ResponseTemplate::new(302).insert_header("location", target);
        let head = r#"<head><meta property="og:image" content="https://cdn.example/a.jpg"></head>"#;
        serve(&server, "/materia", to("/materia/")).await;
        serve(&server, "/materia/", ok(head)).await;
        serve(&server, "/volta", to("/volta")).await;
        let elsewhere = format!("http://localhost:{}/materia/", server.address().port());
        serve(&server, "/foge", to(&elsewhere)).await;
        serve(&server, "/sem", ok("<head></head>")).await;
        let web = local(Duration::ZERO);
        let ask = |at: &str| format!("{}{at}", server.uri());
        let found = web.page_image(&ask("/materia"), "127.0.0.1").await;
        assert_eq!(found, Ok(Some("https://cdn.example/a.jpg".to_owned())));
        assert_eq!(web.page_image(&ask("/sem"), "127.0.0.1").await, Ok(None));
        for at in ["/volta", "/foge"] {
            let answer = web.page_image(&ask(at), "127.0.0.1").await;
            assert!(
                matches!(answer, Err(WebError::Refused(_))),
                "{at} {answer:?}"
            );
        }
        let other = web.page_image(&ask("/materia"), "portal.example").await;
        assert!(matches!(other, Err(WebError::Refused(_))));
    }

    #[tokio::test]
    async fn a_page_without_an_end_is_cut() {
        let server = MockServer::start().await;
        let far = format!(
            r#"<head>{}<meta property="og:image" content="https://cdn.example/a.jpg">"#,
            "<!-- -->".repeat(MAX_PAGE / 8)
        );
        serve(&server, "/longa", ok(&far)).await;
        let web = local(Duration::ZERO);
        let url = format!("{}/longa", server.uri());
        assert_eq!(web.page_image(&url, "127.0.0.1").await, Ok(None));
    }

    /// O cliente de verdade: nada daqui sai para a rede, porque é recusado antes.
    #[tokio::test]
    async fn the_real_door_never_opens_inwards() {
        let web = HttpWeb::new(reqwest::Client::builder()).unwrap();
        for inside in [
            "https://127.0.0.1/a.jpg",
            "https://10.43.0.1/a.jpg",
            "https://[::1]/a.jpg",
            "http://portal.example/a.jpg",
            "https://portal.example:8443/a.jpg",
            "https://localhost/a.jpg",
        ] {
            let answer = web.image(inside).await;
            assert!(matches!(answer, Err(WebError::Refused(_))), "{inside}");
        }
        // O nome que aponta para dentro.
        let name: Name = "localhost".parse().unwrap();
        assert!(PublicOnly.resolve(name).await.is_err());
        // O destino de um redirecionamento passa pela mesma porta.
        let from = Url::parse("https://portal.example/a").unwrap();
        for (target, admitted) in [
            ("https://169.254.169.254/latest", false),
            ("http://portal.example/b", false),
            ("//10.0.0.1/b", false),
            ("https://cdn.example/b", true),
            ("/b", true),
        ] {
            let response = axum::http::Response::builder()
                .status(302)
                .header("location", target)
                .body("")
                .unwrap();
            let next = web.next_url(&from, &Response::from(response));
            assert_eq!(next.is_ok(), admitted, "{target}");
        }
    }
}
