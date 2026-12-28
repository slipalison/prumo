//! O leitor dos feeds dos portais: o RSS e o mapa de notícias (`news-sitemap`), que
//! é o que os portais publicam para robôs. De cada matéria ficam o endereço, o
//! título, a data, as categorias e o endereço da imagem, quando o feed a declara
//! num campo próprio. O texto da matéria (`description`, `content:encoded`) **nunca
//! é lido**, nem para procurar imagem dentro dele.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use time::format_description::well_known::{Iso8601, Rfc2822};
use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};

use crate::domain::public_address::public_url;
use crate::news::google::{reference_text, unreadable};

/// Quantas matérias se lê de um feed no máximo (o maior tem umas 530).
const MAX_ITEMS: usize = 1_000;
/// O maior título guardado, em caracteres (a tabela aceita 400).
const MAX_TITLE: usize = 300;
/// Quantas categorias de uma matéria se guarda, e o tamanho de cada uma.
const MAX_CATEGORIES: usize = 30;
const MAX_CATEGORY: usize = 80;

/// Uma matéria como o portal a publica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortalItem {
    pub url: String,
    pub title: String,
    pub published_at: OffsetDateTime,
    pub categories: Vec<String>,
    pub image: Option<String>,
}

#[derive(Default)]
struct RawItem {
    link: String,
    title: String,
    published: String,
    categories: Vec<String>,
    image: String,
}

/// O campo aberto: para onde vai o texto que vier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Link,
    Title,
    Published,
    Category,
    Image,
}

/// O campo de uma tag. `parent`: a tag em volta (a `<url>` de um `<enclosure>` é a
/// imagem; a de um mapa é a matéria, e quem a trata é o leitor).
fn field_of(name: &str, parent: &str) -> Option<Field> {
    match name {
        "link" | "loc" => Some(Field::Link),
        "title" | "news:title" => Some(Field::Title),
        "pubDate" | "news:publication_date" => Some(Field::Published),
        "category" => Some(Field::Category),
        "image:loc" | "imagem-destaque" => Some(Field::Image),
        "url" if parent == "enclosure" => Some(Field::Image),
        _ => None,
    }
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let found = tag.try_get_attribute(name).ok()??;
    Some(
        found
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .ok()?
            .into_owned(),
    )
}

/// O endereço da imagem num atributo: `<media:content url medium="image">` e
/// `<enclosure url type="image/…">`. Vídeo e áudio ficam de fora; sem tipo, o
/// anexo de uma matéria é a foto dela.
fn image_attribute(tag: &BytesStart<'_>) -> Option<String> {
    if !matches!(tag.name().as_ref(), "media:content" | "enclosure") {
        return None;
    }
    let kind = attribute(tag, "medium").or_else(|| attribute(tag, "type"));
    if kind.is_some_and(|kind| !kind.starts_with("image")) {
        return None;
    }
    attribute(tag, "url")
}

/// As entidades de HTML que um título carrega além das cinco do XML.
const ENTITIES: [(&str, &str); 14] = [
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", " "),
    ("ndash", "–"),
    ("mdash", "—"),
    ("hellip", "…"),
    ("lsquo", "‘"),
    ("rsquo", "’"),
    ("ldquo", "“"),
    ("rdquo", "”"),
    ("ordm", "º"),
];

/// `amp`, `#8211` ou `#x2013`, já sem o `&` e o `;`.
fn entity(name: &str) -> Option<String> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        return char::from_u32(code.ok()?).map(String::from);
    }
    let found = ENTITIES.iter().find(|(entity, _)| *entity == name)?;
    Some(found.1.to_owned())
}

/// O texto de um campo: o WordPress escreve entidades de HTML dentro do CDATA
/// (`&#8211;`), que o leitor de XML entrega como vieram. Espaço, quebra de linha e
/// caractere de controle viram um espaço só.
pub(super) fn plain_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        text.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        // A maior entidade daqui tem 8 caracteres (`#x1f4c8`).
        let end = rest.find(';').filter(|end| *end <= 8);
        match end.and_then(|end| Some((entity(&rest[..end])?, end))) {
            Some((decoded, end)) => {
                text.push_str(&decoded);
                rest = &rest[end + 1..];
            }
            None => text.push('&'),
        }
    }
    text.push_str(rest);
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A data de um item: RFC 2822 (RSS) ou ISO 8601 (mapa). Sem fuso, vale o do
/// portal (`local`); só com o dia, não há hora para ordenar e o item não entra.
fn published_at(raw: &str, local: UtcOffset) -> Option<OffsetDateTime> {
    let raw = raw.trim();
    OffsetDateTime::parse(raw, &Rfc2822)
        .or_else(|_| OffsetDateTime::parse(raw, &Iso8601::DEFAULT))
        .or_else(|_| {
            PrimitiveDateTime::parse(raw, &Iso8601::DEFAULT).map(|at| at.assume_offset(local))
        })
        .ok()
}

fn clean_list(raw: Vec<String>) -> Vec<String> {
    raw.iter()
        .map(|category| plain_text(category).chars().take(MAX_CATEGORY).collect())
        .filter(|category: &String| !category.is_empty())
        .take(MAX_CATEGORIES)
        .collect()
}

impl RawItem {
    fn push(&mut self, field: Field, text: &str) {
        let target = match field {
            Field::Link => &mut self.link,
            Field::Title => &mut self.title,
            Field::Published => &mut self.published,
            Field::Image => &mut self.image,
            Field::Category => {
                if let Some(last) = self.categories.last_mut() {
                    last.push_str(text);
                }
                return;
            }
        };
        target.push_str(text);
    }

    /// Conferida, ou `None`: sem título, sem data legível ou sem link `https`.
    fn checked(self, local: UtcOffset) -> Option<PortalItem> {
        let title: String = plain_text(&self.title).chars().take(MAX_TITLE).collect();
        if title.is_empty() {
            return None;
        }
        Some(PortalItem {
            url: public_url(&self.link)?.into(),
            title,
            published_at: published_at(&self.published, local)?,
            categories: clean_list(self.categories),
            image: public_url(&plain_text(&self.image)).map(String::from),
        })
    }
}

/// Onde o leitor está: as tags abertas, a matéria que está lendo e o campo dela.
#[derive(Default)]
struct Cursor {
    open: Vec<String>,
    item: Option<RawItem>,
    field: Option<Field>,
}

impl Cursor {
    /// `item` do RSS, ou a `url` que é filha direta do mapa.
    fn starts_item(&self, name: &str) -> bool {
        name == "item" || (name == "url" && self.parent() == "urlset")
    }

    fn parent(&self) -> &str {
        self.open.last().map_or("", String::as_str)
    }

    /// A primeira imagem declarada fica: as outras do item são da galeria.
    fn keep_image(&mut self, tag: &BytesStart<'_>) {
        if let Some(item) = self.item.as_mut().filter(|item| item.image.is_empty()) {
            item.image = image_attribute(tag).unwrap_or_default();
        }
    }

    fn open(&mut self, tag: &BytesStart<'_>) {
        let name = tag.name().as_ref().to_owned();
        if self.starts_item(&name) {
            self.item = Some(RawItem::default());
            self.field = None;
        } else if self.item.is_some() {
            self.keep_image(tag);
            self.field = field_of(&name, self.parent());
            self.begin_field();
        }
        self.open.push(name);
    }

    fn begin_field(&mut self) {
        let Some(item) = self.item.as_mut() else {
            return;
        };
        match self.field {
            Some(Field::Category) if item.categories.len() < MAX_CATEGORIES => {
                item.categories.push(String::new());
            }
            Some(Field::Category) => self.field = None,
            Some(Field::Image) if !item.image.is_empty() => self.field = None,
            _ => {}
        }
    }

    fn close(&mut self) -> Option<RawItem> {
        let name = self.open.pop()?;
        self.field = None;
        if self.starts_item(&name) {
            self.item.take()
        } else {
            None
        }
    }

    fn text(&mut self, text: &str) {
        if let (Some(item), Some(field)) = (self.item.as_mut(), self.field) {
            item.push(field, text);
        }
    }
}

/// As matérias de um RSS 2.0 ou de um mapa de notícias, na ordem do portal. A
/// matéria sem data, sem link `https` ou sem título é pulada; XML quebrado é erro
/// (e o gravado fica). `local`: o fuso da data que vem sem fuso.
pub fn parse_items(xml: &str, local: UtcOffset) -> Result<Vec<PortalItem>, String> {
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}').trim_start());
    let mut items = Vec::new();
    let mut cursor = Cursor::default();
    while items.len() < MAX_ITEMS {
        match reader.read_event().map_err(unreadable)? {
            Event::Start(tag) => cursor.open(&tag),
            Event::Empty(tag) => cursor.keep_image(&tag),
            Event::End(_) => {
                let read = cursor.close().and_then(|raw| raw.checked(local));
                items.extend(read);
            }
            Event::Text(text) => cursor.text(&text.xml10_content()),
            Event::CData(text) => cursor.text(&text.into_inner()),
            Event::GeneralRef(reference) => {
                if let Some(text) = reference_text(&reference)? {
                    cursor.text(&text);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{datetime, offset};

    const BRASILIA: UtcOffset = offset!(-3);

    fn only(xml: &str) -> PortalItem {
        let mut items = parse_items(xml, BRASILIA).unwrap();
        assert_eq!(items.len(), 1, "{items:?}");
        items.remove(0)
    }

    fn rss(inside: &str) -> String {
        format!(
            "<rss><channel><title>Portal</title><link>https://portal.example/</link>\
             <image><url>https://portal.example/logo.png</url></image>\
             <item><title>Fortaleza (FORT3) sobe</title><link>https://portal.example/a</link>\
             <pubDate>Mon, 28 Dec 2026 11:41:26 +0000</pubDate>{inside}</item></channel></rss>"
        )
    }

    #[test]
    fn a_wordpress_item_with_entities_inside_the_cdata() {
        let item = only(
            "\u{feff}<?xml version=\"1.0\"?><rss><channel><item>\
             <title><![CDATA[Fortaleza (FORT3) &#8211; lucro\n de &quot;R$&nbsp;1 bi&quot; &amp; mais &semfim &x;]]></title>\
             <link>https://portal.example/mercado/a/?utm=1#topo</link>\
             <pubDate>Mon, 28 Dec 2026 11:41:26 +0000</pubDate>\
             <category><![CDATA[Mercado]]></category><category>Bolsa &amp; ações</category>\
             <category> </category>\
             <description><![CDATA[<img src=\"https://portal.example/no-texto.jpg\">texto]]></description>\
             <content:encoded><![CDATA[<p>texto da matéria</p>]]></content:encoded>\
             </item></channel></rss>",
        );
        assert_eq!(
            item,
            PortalItem {
                url: "https://portal.example/mercado/a/?utm=1".to_owned(),
                title: "Fortaleza (FORT3) – lucro de \"R$ 1 bi\" & mais &semfim &x;".to_owned(),
                published_at: datetime!(2026-12-28 11:41:26 UTC),
                categories: vec!["Mercado".to_owned(), "Bolsa & ações".to_owned()],
                // A imagem que só está no texto não é lida.
                image: None,
            }
        );
    }

    #[test]
    fn a_news_sitemap() {
        let item = only(
            "<?xml version=\"1.0\"?><urlset><url><loc>https://portal.example/noticias/b/</loc>\
             <news:news><news:publication><news:name>Portal</news:name></news:publication>\
             <news:publication_date>2026-12-28T01:35:24-03:00</news:publication_date>\
             <news:title><![CDATA[Beta (BETA3) cai]]></news:title>\
             <news:keywords>Beta, queda</news:keywords></news:news>\
             <image:image><image:loc>https://cdn.example/b.jpg?w=1200&amp;h=675</image:loc>\
             <image:title>Outra coisa</image:title></image:image>\
             <image:image><image:loc>https://cdn.example/segunda.jpg</image:loc></image:image>\
             <lastmod>2026-12-28T09:00:00-03:00</lastmod></url></urlset>",
        );
        assert_eq!(item.title, "Beta (BETA3) cai");
        assert_eq!(item.url, "https://portal.example/noticias/b/");
        assert_eq!(item.published_at, datetime!(2026-12-28 04:35:24 UTC));
        assert_eq!(
            item.image.as_deref(),
            Some("https://cdn.example/b.jpg?w=1200&h=675")
        );
        assert!(item.categories.is_empty());
    }

    #[test]
    fn every_way_a_feed_declares_the_image() {
        for (inside, expected) in [
            (
                "<enclosure url=\"https://cdn.example/1.jpg\" length=\"9\" type=\"image/jpeg\"/>",
                Some("https://cdn.example/1.jpg"),
            ),
            (
                "<enclosure><url>https://cdn.example/2.jpg</url></enclosure>",
                Some("https://cdn.example/2.jpg"),
            ),
            (
                "<media:content medium=\"image\" url=\"https://cdn.example/3.jpg\"><media:credit>x</media:credit></media:content>",
                Some("https://cdn.example/3.jpg"),
            ),
            (
                "<imagem-destaque>https://cdn.example/4.jpg</imagem-destaque>",
                Some("https://cdn.example/4.jpg"),
            ),
            (
                "<media:content url=\"https://cdn.example/v.mp4\" type=\"video/mp4\"/>\
                 <media:content url=\"https://cdn.example/5.jpg?a=1&amp;b=2\" type=\"image/webp\"/>",
                Some("https://cdn.example/5.jpg?a=1&b=2"),
            ),
            ("<enclosure url=\"http://cdn.example/6.jpg\"/>", None),
            ("<enclosure url=\"https://10.0.0.1/7.jpg\"/>", None),
            ("<enclosure url=\"\"/>", None),
            ("", None),
        ] {
            assert_eq!(only(&rss(inside)).image.as_deref(), expected, "{inside}");
        }
    }

    #[test]
    fn the_date_without_a_zone_is_the_one_of_the_portal() {
        for (raw, expected) in [
            (
                "Mon, 28 Dec 2026 11:33:36 -0000",
                Some(datetime!(2026-12-28 11:33:36 UTC)),
            ),
            (
                "Mon, 28 Dec 2026 08:33:18 -0300",
                Some(datetime!(2026-12-28 11:33:18 UTC)),
            ),
            (
                "Mon, 28 Dec 2026 11:37:00 GMT",
                Some(datetime!(2026-12-28 11:37:00 UTC)),
            ),
            (
                "2026-12-28T11:41:13+00:00",
                Some(datetime!(2026-12-28 11:41:13 UTC)),
            ),
            (
                "2026-12-28T11:41:13.123Z",
                Some(datetime!(2026-12-28 11:41:13.123 UTC)),
            ),
            (
                "2026-12-28T08:36-03:00",
                Some(datetime!(2026-12-28 11:36 UTC)),
            ),
            (
                " 2026-12-28T08:27:06 ",
                Some(datetime!(2026-12-28 11:27:06 UTC)),
            ),
            ("2026-12-28", None),
            ("ontem", None),
            ("", None),
        ] {
            assert_eq!(published_at(raw, BRASILIA), expected, "{raw}");
        }
    }

    #[test]
    fn an_item_that_cannot_open_is_skipped() {
        let item = |title: &str, link: &str| {
            format!(
                "<item><title>{title}</title><link>{link}</link>\
                 <pubDate>Mon, 28 Dec 2026 11:41:26 +0000</pubDate></item>"
            )
        };
        let xml = format!(
            "<rss><channel>{}{}{}<item><title>Sem data</title><link>https://portal.example/d</link></item></channel></rss>",
            item(" ", "https://portal.example/a"),
            item("Inseguro", "http://portal.example/b"),
            item("Vale", "https://portal.example/c"),
        );
        let items = parse_items(&xml, BRASILIA).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Vale");
    }

    #[test]
    fn broken_xml_is_an_error_and_an_empty_feed_is_not() {
        assert!(parse_items("<rss><channel><item><title>x</item>", BRASILIA).is_err());
        assert_eq!(parse_items("<rss><channel/></rss>", BRASILIA), Ok(vec![]));
        assert_eq!(parse_items("<urlset></urlset>", BRASILIA), Ok(vec![]));
    }

    #[test]
    fn a_feed_and_a_title_have_a_ceiling() {
        let one = rss(&"<category>c</category>".repeat(MAX_CATEGORIES + 5));
        assert_eq!(only(&one).categories.len(), MAX_CATEGORIES);
        let long = one.replace("Fortaleza (FORT3) sobe", &"a".repeat(MAX_TITLE * 2));
        assert_eq!(only(&long).title.len(), MAX_TITLE);
        let start = one.find("<item>").unwrap();
        let end = one.find("</item>").unwrap() + "</item>".len();
        let many = format!(
            "<rss><channel>{}</channel></rss>",
            one[start..end].repeat(MAX_ITEMS + 1)
        );
        assert_eq!(parse_items(&many, BRASILIA).unwrap().len(), MAX_ITEMS);
    }
}
