//! O `robots.txt` de um portal, pela RFC 9309: o que ele deixa um robô buscar e
//! quanto pede para esperar entre dois pedidos. A regra do Prumo é a do grupo
//! `prumo`, se o portal tiver um; senão, a de `*`.

use std::time::Duration;

/// O nome pelo qual um portal pode falar com o Prumo.
pub const PRODUCT: &str = "prumo";
/// O mais que se lê de um `robots.txt` (a RFC pede ao menos 500 KiB).
pub const MAX_ROBOTS: usize = 512 * 1024;
/// A maior espera entre pedidos que se obedece ao pé da letra; acima dela o portal
/// não quer ser lido aos poucos, e o endereço fica proibido.
const MAX_DELAY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    allow: bool,
    pattern: String,
}

/// O que vale para o Prumo num portal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Robots {
    rules: Vec<Rule>,
    delay: Option<Duration>,
}

#[derive(Default)]
struct Group {
    named: bool,
    any: bool,
    /// Já veio regra: o próximo `User-agent` abre outro grupo.
    closed: bool,
}

impl Robots {
    /// Tudo liberado: o portal não tem `robots.txt` (4xx, na RFC).
    pub fn allow_all() -> Self {
        Self::default()
    }

    pub fn parse(text: &str) -> Self {
        let mut named: Option<Self> = None;
        let mut any = Self::default();
        let mut group = Group::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.split('#').next().unwrap_or_default();
            let Some((field, value)) = line.split_once(':') else {
                continue;
            };
            let (field, value) = (field.trim().to_ascii_lowercase(), value.trim());
            if field == "user-agent" {
                if group.closed {
                    group = Group::default();
                }
                let is_named = value.eq_ignore_ascii_case(PRODUCT);
                group.named |= is_named;
                group.any |= value == "*";
                if is_named {
                    named.get_or_insert_with(Self::default);
                }
                continue;
            }
            let targets = [
                group.any.then_some(&mut any),
                named.as_mut().filter(|_| group.named),
            ];
            for robots in targets.into_iter().flatten() {
                robots.take(&field, value);
            }
            group.closed |= matches!(field.as_str(), "allow" | "disallow" | "crawl-delay");
        }
        named.unwrap_or(any)
    }

    fn take(&mut self, field: &str, value: &str) {
        match field {
            // Vazio não casa com nada: `Disallow:` libera tudo.
            "allow" | "disallow" if !value.is_empty() => self.rules.push(Rule {
                allow: field == "allow",
                pattern: value.to_owned(),
            }),
            "crawl-delay" => {
                let seconds = value.parse::<f64>().ok();
                self.delay = seconds
                    .and_then(|s| Duration::try_from_secs_f64(s).ok())
                    .or(self.delay);
            }
            _ => {}
        }
    }

    /// O portal deixa buscar este caminho (com a consulta)? Vale a regra mais
    /// específica, a de padrão mais longo; no empate, a que libera.
    pub fn allows(&self, path: &str) -> bool {
        if self.delay.is_some_and(|delay| delay > MAX_DELAY) {
            return false;
        }
        self.rules
            .iter()
            .filter(|rule| matches(&rule.pattern, path))
            .max_by_key(|rule| (rule.pattern.len(), rule.allow))
            .is_none_or(|rule| rule.allow)
    }

    /// A espera que o portal pede entre dois pedidos.
    pub fn delay(&self) -> Option<Duration> {
        self.delay
    }
}

/// O padrão casa com o começo do caminho; `*` vale qualquer coisa e `$` no fim
/// exige que o caminho acabe ali.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, whole) = match pattern.strip_suffix('$') {
        Some(pattern) => (pattern, true),
        None => (pattern, false),
    };
    let mut pieces = pattern.split('*');
    let Some(mut rest) = path.strip_prefix(pieces.next().unwrap_or_default()) else {
        return false;
    };
    let mut pieces = pieces.peekable();
    if pieces.peek().is_none() {
        return !whole || rest.is_empty();
    }
    while let Some(piece) = pieces.next() {
        if whole && pieces.peek().is_none() {
            return rest.ends_with(piece);
        }
        let Some(at) = rest.find(piece) else {
            return false;
        };
        rest = &rest[at + piece.len()..];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_rule_wins_and_the_tie_allows() {
        let robots = Robots::parse(
            "\u{feff}# comentario\nUser-Agent: *\nDisallow: /wp-admin/\nAllow: /wp-admin/ajax.php\n\
             Disallow: /busca # so a busca\nDisallow: /igual\nAllow: /igual\nDisallow:\n",
        );
        for (path, allowed) in [
            ("/", true),
            ("/feed/", true),
            ("/wp-admin/x", false),
            ("/wp-admin/ajax.php?a=1", true),
            ("/buscador", false),
            ("/igual", true),
        ] {
            assert_eq!(robots.allows(path), allowed, "{path}");
        }
        assert_eq!(robots.delay(), None);
    }

    #[test]
    fn wildcards_and_the_end_mark() {
        for (pattern, path, expected) in [
            ("/*.pdf$", "/a/b.pdf", true),
            ("/*.pdf$", "/a/b.pdf?x=1", false),
            ("/*?*", "/a?b", true),
            ("/*?*", "/a", false),
            ("/a*b*c", "/a-b-c-d", true),
            ("/a*b*c", "/a-c-b", false),
            ("/fim$", "/fim", true),
            ("/fim$", "/fim/", false),
            ("*/interno/", "/x/interno/y", true),
            ("/a*", "/abc", true),
            ("/a*$", "/abc", true),
            ("/á", "/a", false),
        ] {
            assert_eq!(matches(pattern, path), expected, "{pattern} {path}");
        }
    }

    #[test]
    fn only_the_group_that_speaks_to_the_app_counts() {
        let text = "User-agent: OutroRobo\nDisallow: /\n\nUser-agent: *\nDisallow: /a\nCrawl-delay: 10\n\n\
                    User-agent: MaisUm\nUser-agent: *\nDisallow: /b\n";
        let robots = Robots::parse(text);
        assert!(robots.allows("/c"));
        // Os dois grupos de `*` valem juntos.
        assert!(!robots.allows("/a") && !robots.allows("/b"));
        assert_eq!(robots.delay(), Some(Duration::from_secs(10)));

        // Um grupo com o nome do app substitui o de `*`, mesmo sem regra nenhuma.
        let named = Robots::parse(&format!("{text}\nUser-agent: Prumo\nDisallow: /so-aqui\n"));
        assert!(named.allows("/a") && !named.allows("/so-aqui"));
        assert_eq!(named.delay(), None);
        let free = Robots::parse(&format!("{text}\nUser-agent: Prumo\nDisallow:\n"));
        assert!(free.allows("/a"));
    }

    #[test]
    fn no_rules_allow_everything() {
        assert!(Robots::allow_all().allows("/x"));
        assert!(Robots::parse("<html>nao e robots</html>").allows("/x"));
        assert!(!Robots::parse("User-agent: *\nDisallow: /").allows("/feed"));
        // Uma hora entre pedidos: não quer robô.
        assert!(!Robots::parse("User-agent: *\nCrawl-delay: 3600").allows("/feed"));
        assert!(Robots::parse("User-agent: *\nCrawl-delay: ontem").allows("/feed"));
    }
}
