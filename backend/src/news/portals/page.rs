//! A imagem que a página de uma matéria declara para quem compartilha o link
//! (`og:image`). Só o `<head>` interessa, e só essa marca: o texto da matéria não é
//! lido, e o que vem depois não chega a ser baixado ([`scan`] diz quando parar).

use super::feed::plain_text;

/// O que há no pedaço da página que já chegou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    Image(String),
    /// O `<head>` fechou sem imagem.
    Ended,
    /// Falta página.
    Partial,
}

fn starts_with(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// Onde a tag acaba (o `>` fora de aspas), contado do começo de `tag`.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.char_indices().find_map(|(at, c)| {
        match (quote, c) {
            (None, '>') => return Some(at),
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), c) if open == c => quote = None,
            _ => {}
        }
        None
    })
}

/// O próximo atributo (`nome="valor"`, `nome='valor'` ou `nome=valor`) e o resto.
fn next_attribute(text: &str) -> Option<(&str, &str, &str)> {
    let text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
    let end = text.find(|c: char| c.is_whitespace() || c == '=')?;
    let (name, rest) = text.split_at(end);
    let Some(value) = rest.trim_start().strip_prefix('=').map(str::trim_start) else {
        return Some((name, "", rest));
    };
    let (value, rest) = match value.chars().next() {
        Some(quote @ ('"' | '\'')) => value[1..].split_once(quote)?,
        _ => value.split_at(value.find(char::is_whitespace).unwrap_or(value.len())),
    };
    Some((name, value, rest))
}

/// O que um `<meta>` diz: o nome (`property` ou `name`) e o conteúdo.
fn meta(mut attributes: &str) -> Option<(String, &str)> {
    let (mut name, mut content) = (None, None);
    while let Some((attribute, value, rest)) = next_attribute(attributes) {
        match attribute.to_ascii_lowercase().as_str() {
            "property" | "name" => name = name.or_else(|| Some(value.to_ascii_lowercase())),
            "content" => content = Some(value),
            _ => {}
        }
        attributes = rest;
    }
    Some((name?, content.filter(|content| !content.is_empty())?))
}

/// Procura a imagem no começo da página. A `og:image` vence; a do Twitter só vale
/// quando o `<head>` acaba sem ela.
pub fn scan(html: &str) -> Head {
    let mut second = None;
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        if starts_with(rest, "</head") || starts_with(rest, "<body") {
            return second.map_or(Head::Ended, Head::Image);
        }
        let Some(end) = tag_end(rest) else {
            return Head::Partial;
        };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        rest = after;
        if starts_with(tag, "<script") {
            let Some(close) = after.find("</script") else {
                return Head::Partial;
            };
            rest = &after[close..];
            continue;
        }
        let found = starts_with(tag, "<meta").then(|| meta(&tag["<meta".len()..]));
        match found.flatten() {
            Some((name, content)) if matches!(name.as_str(), "og:image" | "og:image:url") => {
                return Head::Image(plain_text(content));
            }
            Some((name, content)) if name == "twitter:image" => {
                second.get_or_insert_with(|| plain_text(content));
            }
            _ => {}
        }
    }
    Head::Partial
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(url: &str) -> Head {
        Head::Image(url.to_owned())
    }

    #[test]
    fn the_shared_image_in_every_spelling() {
        for tag in [
            r#"<meta property="og:image" content="https://cdn.example/a.jpg">"#,
            r#"<META content='https://cdn.example/a.jpg' data-x property='og:image' />"#,
            r#"<meta name=og:image content=https://cdn.example/a.jpg >"#,
            r#"<meta property="og:image:url" content="https://cdn.example/a.jpg"/>"#,
            r#"<meta data-rh="a > b" property="og:image" content="https://cdn.example/a.jpg">"#,
        ] {
            let page = format!("<!doctype html><html><head><title>x</title>{tag}");
            assert_eq!(scan(&page), image("https://cdn.example/a.jpg"), "{tag}");
        }
        assert_eq!(
            scan(r#"<meta property="og:image" content="https://cdn.example/a?x=1&amp;y=2">"#),
            image("https://cdn.example/a?x=1&y=2")
        );
    }

    #[test]
    fn the_second_choice_waits_for_the_end_of_the_head() {
        let twitter = r#"<head><meta name="twitter:image" content="https://cdn.example/t.jpg">"#;
        assert_eq!(scan(twitter), Head::Partial);
        assert_eq!(
            scan(&format!("{twitter}</head>")),
            image("https://cdn.example/t.jpg")
        );
        let both = format!(
            r#"{twitter}<meta property="og:image" content="https://cdn.example/o.jpg"></head>"#
        );
        assert_eq!(scan(&both), image("https://cdn.example/o.jpg"));
    }

    #[test]
    fn it_stops_at_the_end_of_the_head_and_asks_for_more_before_it() {
        let after = r#"</head><meta property="og:image" content="https://cdn.example/a.jpg">"#;
        assert_eq!(scan(after), Head::Ended);
        assert_eq!(scan("<html><BODY class=x>"), Head::Ended);
        for partial in [
            "",
            "<html><head>",
            r#"<head><meta property="og:image" content="https://cdn.exa"#,
            r#"<script>var a = '<meta property="og:image" content="https://no.example/x">'"#,
        ] {
            assert_eq!(scan(partial), Head::Partial, "{partial}");
        }
        // O que está dentro de um script não é marca da página.
        let script = r#"<script>var a = '<meta property="og:image" content="x">'</script></head>"#;
        assert_eq!(scan(script), Head::Ended);
        // Marca sem conteúdo, ou com acento cortando o prefixo, não derruba.
        assert_eq!(
            scan(r#"<é><meta property="og:image" content=""><meta></head>"#),
            Head::Ended
        );
    }
}
