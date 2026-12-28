//! Os portais que o Prumo lê direto (docs/agenda.md, "Portais"): onde está o feed
//! de cada um, como o agregador escreve o nome dele e de onde sai a capa. Cada um
//! foi conferido em 28/12/2026: o feed responde a um robô que se identifica, e o
//! `robots.txt` deixa buscar o feed e a matéria.

use time::UtcOffset;

use super::news::fold;

/// De onde sai a capa de uma matéria do portal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverSource {
    /// Do feed; sem imagem nele, da página.
    Feed,
    /// Só do feed: a página recusa robô.
    FeedOnly,
    /// Da página (`og:image`): o feed não traz imagem, traz pequena ou traz uma que
    /// não abre.
    Page,
}

/// Do que o portal trata, para a regra do mercado (`domain::news_market`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beat {
    /// Só mercado e economia: a matéria entra, salvo o assunto barrado.
    Finance,
    /// De tudo um pouco: a matéria precisa da seção ou do título.
    General,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Portal {
    /// Como o banco o chama.
    pub id: &'static str,
    /// O nome que a tela mostra.
    pub outlet: &'static str,
    /// Outros nomes que o agregador usa, na forma de [`compact`].
    pub aliases: &'static [&'static str],
    /// O domínio das matérias: a página de outro domínio não é buscada.
    pub domain: &'static str,
    pub feeds: &'static [&'static str],
    pub cover: CoverSource,
    pub beat: Beat,
    /// Trechos do endereço da imagem padrão do portal (o logotipo que ele põe na
    /// matéria sem foto): não é capa.
    pub placeholders: &'static [&'static str],
    /// A consulta que o servidor de imagens do portal aceita para mandar a foto já
    /// reduzida, em vez do original de vários megabytes.
    pub smaller: Option<&'static str>,
}

impl Portal {
    /// O fuso da data que o feed escreve sem fuso: todos são do Brasil.
    pub const ZONE: UtcOffset = time::macros::offset!(-3);

    /// O endereço da foto como ela é pedida.
    pub fn smaller_image(&self, image: &str) -> String {
        match self.smaller {
            Some(query) if !image.contains('?') => format!("{image}?{query}"),
            _ => image.to_owned(),
        }
    }

    const fn new(
        id: &'static str,
        outlet: &'static str,
        domain: &'static str,
        feeds: &'static [&'static str],
    ) -> Self {
        Self {
            id,
            outlet,
            aliases: &[],
            domain,
            feeds,
            cover: CoverSource::Feed,
            beat: Beat::Finance,
            placeholders: &[],
            smaller: None,
        }
    }

    const fn aliases(self, aliases: &'static [&'static str]) -> Self {
        Self { aliases, ..self }
    }

    const fn cover(self, cover: CoverSource) -> Self {
        Self { cover, ..self }
    }

    const fn general(self) -> Self {
        Self {
            beat: Beat::General,
            ..self
        }
    }

    const fn placeholders(self, placeholders: &'static [&'static str]) -> Self {
        Self {
            placeholders,
            ..self
        }
    }

    const fn smaller(self, query: &'static str) -> Self {
        Self {
            smaller: Some(query),
            ..self
        }
    }
}

pub static PORTALS: [Portal; 20] = [
    Portal::new(
        "acionista",
        "Acionista",
        "acionista.com.br",
        &["https://acionista.com.br/feed/"],
    )
    .placeholders(&["/2025/04/thumb-v3"]),
    Portal::new(
        "ativovirtual",
        "Ativo Virtual",
        "ativovirtual.com.br",
        &["https://www.ativovirtual.com.br/avnews/api/v1/sitemap-news"],
    )
    .cover(CoverSource::Page)
    .general(),
    // O `/noticias/feed/` fica de fora: a imagem é uma só para tudo, e a data vem
    // com três horas a menos.
    Portal::new(
        "suno",
        "Suno Notícias",
        "suno.com.br",
        &["https://www.suno.com.br/noticias/news-sitemap.xml"],
    )
    .aliases(&["suno", "sunoinvestimentosinteligentes"])
    .placeholders(&["rss-default-image"]),
    Portal::new(
        "moneytimes",
        "Money Times",
        "moneytimes.com.br",
        &["https://www.moneytimes.com.br/feed/"],
    )
    .cover(CoverSource::Page),
    Portal::new(
        "investidor10",
        "Investidor10",
        "investidor10.com.br",
        &["https://investidor10.com.br/sitemap-news.xml"],
    )
    .cover(CoverSource::Page),
    Portal::new(
        "infomoney",
        "InfoMoney",
        "infomoney.com.br",
        &["https://www.infomoney.com.br/news-sitemap.xml"],
    )
    .cover(CoverSource::Page)
    .general(),
    // As fotos do feed são de outros sites.
    Portal::new(
        "opetroleo",
        "O Petróleo",
        "opetroleo.com.br",
        &["https://opetroleo.com.br/feed/"],
    )
    .cover(CoverSource::Page)
    .general(),
    Portal::new(
        "visno",
        "Visno Invest",
        "visnoinvest.com.br",
        &["https://visnoinvest.com.br/rss-news.xml"],
    )
    .aliases(&["visno"])
    .cover(CoverSource::FeedOnly),
    Portal::new(
        "guiadoinvestidor",
        "Guia do Investidor",
        "guiadoinvestidor.com.br",
        &["https://guiadoinvestidor.com.br/feed/"],
    )
    .general(),
    Portal::new(
        "seudinheiro",
        "Seu Dinheiro",
        "seudinheiro.com",
        &["https://www.seudinheiro.com/news-sitemap.xml"],
    )
    .cover(CoverSource::Page)
    .general(),
    Portal::new(
        "trademap",
        "TradeMap",
        "trademap.com.br",
        &["https://trademap.com.br/noticias/feed.xml"],
    )
    .placeholders(&["/social/v3/news.jpg"]),
    Portal::new(
        "bpmoney",
        "BP Money",
        "bpmoney.com.br",
        &["https://bpmoney.com.br/feed/"],
    )
    .general(),
    Portal::new(
        "investnews",
        "InvestNews",
        "investnews.com.br",
        &["https://investnews.com.br/sitemap-news.xml"],
    )
    .general(),
    Portal::new(
        "exame",
        "Exame",
        "exame.com",
        &["https://exame.com/invest/feed/", "https://exame.com/feed/"],
    )
    .general()
    .smaller("w=640"),
    Portal::new(
        "valor",
        "Valor Econômico",
        "valor.globo.com",
        &["https://pox.globo.com/rss/valor/"],
    )
    .aliases(&["valor"])
    .cover(CoverSource::Page)
    .general(),
    // O endereço das fotos do feed não existe no DNS.
    Portal::new(
        "valorinveste",
        "Valor Investe",
        "valorinveste.globo.com",
        &["https://pox.globo.com/rss/valorinveste/"],
    )
    .cover(CoverSource::Page)
    .general(),
    Portal::new(
        "agenciabrasil",
        "Agência Brasil",
        "agenciabrasil.ebc.com.br",
        &["https://agenciabrasil.ebc.com.br/rss/economia/feed.xml"],
    )
    .general(),
    Portal::new(
        "cnnbrasil",
        "CNN Brasil",
        "cnnbrasil.com.br",
        &["https://admin.cnnbrasil.com.br/sitemap-news.xml"],
    )
    .aliases(&["cnn"])
    .general()
    .smaller("w=640"),
    Portal::new(
        "neofeed",
        "NeoFeed",
        "neofeed.com.br",
        &["https://neofeed.com.br/feed/"],
    )
    .cover(CoverSource::Page)
    .general(),
    Portal::new(
        "braziljournal",
        "Brazil Journal",
        "braziljournal.com",
        &["https://braziljournal.com/feed"],
    )
    .cover(CoverSource::Page)
    .general(),
];

/// O nome de um veículo para comparar: sem acento, caixa, espaço nem o fim do
/// domínio ("Acionista.com.br" e "Acionista" são o mesmo).
pub fn compact(outlet: &str) -> String {
    let joined: String = fold(outlet).split(' ').collect();
    ["combr", "com"]
        .iter()
        .find_map(|end| joined.strip_suffix(end))
        .filter(|name| !name.is_empty())
        .map_or(joined.clone(), str::to_owned)
}

/// O portal da lista com este nome de veículo.
pub fn portal_of(outlet: &str) -> Option<&'static Portal> {
    let name = compact(outlet);
    PORTALS
        .iter()
        .find(|p| compact(p.outlet) == name || p.aliases.contains(&name.as_str()))
}

/// O endereço é do próprio domínio do portal (ou de um subdomínio)?
pub fn belongs(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::public_address::public_url;
    use std::collections::BTreeSet;

    #[test]
    fn every_portal_is_whole_and_has_its_own_names() {
        let mut names = BTreeSet::new();
        for portal in &PORTALS {
            assert!(names.insert(portal.id.to_owned()), "{}", portal.id);
            let id = portal.id.chars().all(|c| c.is_ascii_alphanumeric());
            assert!(id && portal.id.len() <= 20, "{}", portal.id);
            assert!(!portal.feeds.is_empty());
            for feed in portal.feeds {
                assert!(public_url(feed).is_some(), "{feed}");
                assert!(names.insert((*feed).to_owned()), "{feed}");
            }
            assert_eq!(portal_of(portal.outlet), Some(portal));
            for alias in portal.aliases {
                assert_eq!(compact(alias), *alias);
                assert_eq!(portal_of(alias), Some(portal));
            }
        }
    }

    #[test]
    fn the_aggregator_may_write_the_name_in_other_ways() {
        for portal in &PORTALS {
            let spaced: String = portal.outlet.split(' ').collect();
            for written in [
                portal.outlet.to_uppercase(),
                spaced,
                format!("{}.com.br", portal.outlet),
            ] {
                assert_eq!(portal_of(&written), Some(portal), "{written}");
            }
        }
        for (outlet, name) in [
            ("Veículo Fictício", "veiculoficticio"),
            ("veiculoficticio.com.br", "veiculoficticio"),
            ("Veículo-Fictício.com", "veiculoficticio"),
            (".com.br", "combr"),
            ("", ""),
        ] {
            assert_eq!(compact(outlet), name, "{outlet}");
            assert_eq!(portal_of(outlet), None, "{outlet}");
        }
    }

    #[test]
    fn the_smaller_picture_is_asked_only_where_the_server_makes_it() {
        let plain = PORTALS.iter().find(|p| p.smaller.is_none()).unwrap();
        let resized = PORTALS.iter().find(|p| p.smaller == Some("w=640")).unwrap();
        let image = "https://cdn.example/a.jpg";
        assert_eq!(plain.smaller_image(image), image);
        assert_eq!(resized.smaller_image(image), format!("{image}?w=640"));
        // A foto que já vem com consulta fica como o portal a escreveu.
        let asked = format!("{image}?quality=70");
        assert_eq!(resized.smaller_image(&asked), asked);
    }

    #[test]
    fn the_domain_includes_its_subdomains_and_nothing_that_only_looks_like_it() {
        for (host, expected) in [
            ("portal.example", true),
            ("www.portal.example", true),
            ("outroportal.example", false),
            ("portal.example.evil.example", false),
        ] {
            assert_eq!(belongs(host, "portal.example"), expected, "{host}");
        }
    }
}
