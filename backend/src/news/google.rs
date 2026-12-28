//! O feed RSS de busca do Google Notícias, a fonte pública das manchetes:
//!
//! `GET https://news.google.com/rss/search?q="<TICKER>" when:30d&hl=pt-BR&gl=BR&ceid=BR:pt-419`
//!
//! Sem login, chave nem cadastro. Cada `<item>` traz `title` ("Manchete -
//! Veículo"), `link` (o endereço do Google que leva à matéria), `guid`,
//! `pubDate` (RFC 2822) e `<source url="...">Veículo</source>`; o `description`
//! é um trecho de HTML que **nunca é lido nem guardado**. Conferido em
//! 30/11/2026: uns 100 itens e uns 100 KB por busca. O único dado que sai do
//! app é o ticker da busca.
//!
//! Nada contorna bloqueio: `429`/`503` é o pedido de espera da fonte
//! ([`FeedError::Limited`]) e a rodada para; qualquer outra falha é falha, e o
//! gravado continua.

use std::time::Duration;

use async_trait::async_trait;
use quick_xml::events::{BytesRef, Event};
use quick_xml::Reader;
use time::format_description::well_known::Rfc2822;
use time::OffsetDateTime;

use super::{FeedError, NewsFeed};
use crate::domain::news::{split_outlet, Headline};

pub const GOOGLE_NEWS_BASE: &str = "https://news.google.com";

/// Quantas manchetes uma busca guarda no máximo (a fonte devolve até 100).
const MAX_ITEMS: usize = 100;
const TIMEOUT: Duration = Duration::from_secs(20);
/// O maior corpo aceito: uma busca tem ~100 KB.
const MAX_BODY: usize = 2 * 1024 * 1024;
/// O maior título guardado, em caracteres (a tabela aceita 400).
const MAX_TITLE: usize = 300;
const MAX_OUTLET: usize = 100;

pub struct GoogleNews {
    http: reqwest::Client,
    base: String,
}

impl GoogleNews {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, GOOGLE_NEWS_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }
}

#[async_trait]
impl NewsFeed for GoogleNews {
    async fn headlines(&self, symbol: &str) -> Result<Vec<Headline>, FeedError> {
        let query = format!("\"{symbol}\" when:30d");
        let response = self
            .http
            .get(format!("{}/rss/search", self.base))
            .timeout(TIMEOUT)
            .query(&[
                ("q", query.as_str()),
                ("hl", "pt-BR"),
                ("gl", "BR"),
                ("ceid", "BR:pt-419"),
            ])
            .send()
            .await
            .map_err(|e| FeedError::Failed(e.without_url().to_string()))?;
        let status = response.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS
            || status == reqwest::StatusCode::SERVICE_UNAVAILABLE
        {
            return Err(FeedError::Limited(format!("status {status}")));
        }
        if !status.is_success() {
            return Err(FeedError::Failed(format!("status {status}")));
        }
        let body = response
            .bytes()
            .await
            .map_err(|e| FeedError::Failed(e.without_url().to_string()))?;
        if body.len() > MAX_BODY {
            return Err(FeedError::Failed("resposta grande demais".to_owned()));
        }
        let text = std::str::from_utf8(&body)
            .map_err(|_| FeedError::Failed("feed sem UTF-8".to_owned()))?;
        parse_feed(text).map_err(FeedError::Failed)
    }
}

/// Um `<item>` como o feed escreve, antes de ser conferido.
#[derive(Default)]
struct RawItem {
    title: String,
    link: String,
    guid: String,
    published: String,
    source: String,
}

fn truncated(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn headline(raw: &RawItem) -> Option<Headline> {
    let published_at = OffsetDateTime::parse(raw.published.trim(), &Rfc2822).ok()?;
    let url = raw.link.trim();
    // Abre fora do app: só https, e o endereço cabe na coluna.
    if !url.starts_with("https://") || url.chars().count() > 1000 {
        return None;
    }
    let item_id = if raw.guid.trim().is_empty() {
        url
    } else {
        raw.guid.trim()
    };
    if item_id.chars().count() > 600 {
        return None;
    }
    let (title, outlet) = split_outlet(&raw.title, Some(&raw.source));
    if title.is_empty() {
        return None;
    }
    Some(Headline {
        item_id: item_id.to_owned(),
        title: truncated(&title, MAX_TITLE),
        outlet: outlet.map(|o| truncated(&o, MAX_OUTLET)),
        published_at,
        url: url.to_owned(),
    })
}

/// Onde o leitor está no feed: dentro de um `<item>` (com o que já leu dele) e em
/// qual campo. Fora de um item, nada do que vem é guardado.
#[derive(Default)]
struct ItemCursor {
    item: Option<RawItem>,
    field: Option<String>,
}

impl ItemCursor {
    /// Abriu uma tag: `item` começa um item novo; qualquer outra, dentro de um item, é o campo.
    fn open(&mut self, name: String) {
        if name == "item" {
            self.item = Some(RawItem::default());
            self.field = None;
        } else if self.item.is_some() {
            self.field = Some(name);
        }
    }

    /// Fechou uma tag: o fim de `item` devolve o item lido; o campo termina em qualquer fechamento.
    fn close(&mut self, name: &str) -> Option<RawItem> {
        let finished = if name == "item" {
            self.item.take()
        } else {
            None
        };
        self.field = None;
        finished
    }

    /// Texto do campo aberto (fora de item ou de campo, é descartado).
    fn text(&mut self, text: &str) {
        if let (Some(raw), Some(name)) = (self.item.as_mut(), self.field.as_deref()) {
            push(raw, name, text);
        }
    }
}

/// O texto de `&#233;` ou de `&amp;`; entidade que não é predefinida fica de fora.
pub(super) fn reference_text(reference: &BytesRef<'_>) -> Result<Option<String>, String> {
    if let Some(c) = reference.resolve_char_ref().map_err(unreadable)? {
        return Ok(Some(c.to_string()));
    }
    Ok(quick_xml::escape::resolve_predefined_entity(reference).map(str::to_owned))
}

/// As manchetes de um feed RSS 2.0. Item sem data, sem link https ou sem título
/// é pulado; XML quebrado é erro (e o gravado fica).
pub fn parse_feed(xml: &str) -> Result<Vec<Headline>, String> {
    let mut reader = Reader::from_str(xml);
    let mut headlines = Vec::new();
    let mut cursor = ItemCursor::default();
    loop {
        match reader.read_event().map_err(unreadable)? {
            Event::Start(e) => cursor.open(e.name().as_ref().to_owned()),
            Event::End(e) => {
                if let Some(raw) = cursor.close(e.name().as_ref()) {
                    headlines.extend(headline(&raw));
                    if headlines.len() >= MAX_ITEMS {
                        break;
                    }
                }
            }
            Event::Text(t) => cursor.text(&t.xml10_content()),
            Event::CData(t) => cursor.text(&t.into_inner()),
            Event::GeneralRef(r) => {
                if let Some(text) = reference_text(&r)? {
                    cursor.text(&text);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(headlines)
}

pub(super) fn unreadable(error: impl std::fmt::Display) -> String {
    format!("feed ilegivel: {error}")
}

fn push(raw: &mut RawItem, field: &str, text: &str) {
    let target = match field {
        "title" => &mut raw.title,
        "link" => &mut raw.link,
        "guid" => &mut raw.guid,
        "pubDate" => &mut raw.published,
        "source" => &mut raw.source,
        // O `description` (o trecho em HTML) nunca é lido.
        _ => return,
    };
    target.push_str(text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>"FICT3" - Google Notícias</title>
<item><title>Cia Ficticia (FICT3) anuncia R$ 1 bi &amp; mais - Veículo Um</title>
<link>https://news.google.com/rss/articles/AAA?oc=5</link><guid isPermaLink="false">AAA</guid>
<pubDate>Fri, 27 Nov 2026 22:39:57 GMT</pubDate>
<description>&lt;a href="x"&gt;texto da matéria que não é guardado&lt;/a&gt;</description>
<source url="https://um.example">Veículo Um</source></item>
<item><title><![CDATA[Outra manchete sobre FICT3 - Veículo Dois]]></title>
<link>https://news.google.com/rss/articles/BBB?oc=5</link><guid>BBB</guid>
<pubDate>Thu, 26 Nov 2026 10:00:00 GMT</pubDate><source url="https://dois.example">Veículo Dois</source></item>
<item><title>Sem data - V</title><link>https://news.google.com/rss/articles/CCC</link><guid>CCC</guid><pubDate>ontem</pubDate></item>
<item><title>Link inseguro - V</title><link>http://news.example/x</link><guid>DDD</guid><pubDate>Thu, 26 Nov 2026 10:00:00 GMT</pubDate></item>
</channel></rss>"#;

    #[test]
    fn reads_title_outlet_date_and_link_only() {
        let list = parse_feed(FEED).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "Cia Ficticia (FICT3) anuncia R$ 1 bi & mais");
        assert_eq!(list[0].outlet.as_deref(), Some("Veículo Um"));
        assert_eq!(list[0].published_at, datetime!(2026-11-27 22:39:57 UTC));
        assert_eq!(list[0].url, "https://news.google.com/rss/articles/AAA?oc=5");
        assert_eq!(list[0].item_id, "AAA");
        // CDATA vale como texto.
        assert_eq!(list[1].title, "Outra manchete sobre FICT3");
    }

    #[test]
    fn reads_character_references_and_drops_unknown_entities() {
        let xml = r#"<rss><channel><item><title>Caf&#233; sobe &lt;10%&naoexiste; - Veiculo</title>
<link>https://news.google.com/rss/articles/EEE</link><guid>EEE</guid>
<pubDate>Fri, 27 Nov 2026 22:39:57 GMT</pubDate><source url="https://v.example">Veiculo</source></item></channel></rss>"#;
        let list = parse_feed(xml).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Café sobe <10%");
        assert_eq!(list[0].outlet.as_deref(), Some("Veiculo"));
    }

    #[test]
    fn text_outside_an_item_is_not_kept() {
        let xml = r#"<rss><channel><title>solto</title><link>https://news.google.com/x</link></channel></rss>"#;
        assert!(parse_feed(xml).unwrap().is_empty());
    }

    #[test]
    fn broken_xml_is_an_error() {
        assert!(parse_feed("<rss><channel><item><title>x</item>").is_err());
    }

    #[test]
    fn an_empty_feed_is_no_headlines() {
        assert!(parse_feed("<rss><channel></channel></rss>")
            .unwrap()
            .is_empty());
    }
}
