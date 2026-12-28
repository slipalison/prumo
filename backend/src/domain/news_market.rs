//! O que é notícia do mercado (Bolsa, juros, câmbio, economia, empresas e fundos)
//! entre tudo o que um portal publica, e quais títulos contam a mesma coisa.
//! Regras puras, sobre o endereço, as categorias e o título; a medida delas sobre
//! os feeds de verdade está em `docs/agenda.md` ("A regra do mercado").

use std::collections::BTreeSet;

use super::news::fold;
use super::news_portals::Beat;

/// O que a regra olha numa matéria.
#[derive(Debug, Clone, Copy)]
pub struct Story<'a> {
    pub url: &'a str,
    pub title: &'a str,
    pub categories: &'a [String],
    pub beat: Beat,
}

/// Seções que são de mercado: a matéria dali entra, salvo o assunto barrado.
const MARKET_SECTIONS: &[&str] = &[
    "acoes",
    "bancos",
    "bolsa",
    "bolsa dolar",
    "bolsas",
    "business",
    "cambio",
    "commodities",
    "cripto",
    "criptomoedas",
    "de olho no mercado",
    "dividendos",
    "economia",
    "empresas",
    "energia",
    "fiis",
    "financas",
    "fundos",
    "fundos imobiliarios",
    "hora de investir",
    "infra",
    "infra journal",
    "invest",
    "investimento no exterior",
    "investimentos",
    "investir",
    "macroeconomia",
    "mercado",
    "mercado financeiro",
    "mercados",
    "negocios",
    "onde investir",
    "previdencia privada",
    "renda fixa",
    "renda variavel",
];

/// Seções de política, mundo e contas de casa: só entra a matéria cujo título fala
/// de mercado, mesmo num portal que só trata disso.
const OTHER_SECTIONS: &[&str] = &[
    "brasil",
    "carreira",
    "dicas",
    "empreenda se",
    "empreendedorismo e trabalho",
    "esg",
    "gastar bem",
    "global",
    "internacional",
    "meu dinheiro",
    "minhas financas",
    "mundo",
    "opiniao",
    "organize as contas",
    "politica",
    "programas sociais",
    "seguros",
    "servicos financeiros",
    "seu bolso",
];

/// Seções que nunca são de mercado, nem quando o título fala em dinheiro.
const BARRED_SECTIONS: &[&str] = &[
    "apresentado",
    "auto",
    "automotivo",
    "automoveis",
    "avaliacao automotiva",
    "brand stories",
    "branded content",
    "carros",
    "casa",
    "celebridades",
    "ciencia",
    "clima",
    "comportamento",
    "concursos",
    "conteudo de marca",
    "cultura",
    "entretenimento",
    "esporte",
    "esportes",
    "estilo de vida",
    "finde",
    "futebol",
    "games",
    "gastronomia",
    "horoscopo",
    "lifestyle",
    "loteria",
    "loterias",
    "marcas",
    "moda",
    "patrocinado",
    "pop",
    "publieditorial",
    "receitas",
    "saude",
    "signos",
    "turismo",
    "veiculos",
    "viagem",
    "viagens",
    "weekend",
];

/// Palavras e frases de título de mercado e economia.
const MARKET_TERMS: &[&str] = &[
    "acionistas",
    "ajuste fiscal",
    "anbima",
    "b3",
    "balanca comercial",
    "banco central",
    "banco do brasil",
    "barreiras comerciais",
    "bc",
    "bdr",
    "bdrs",
    "bitcoin",
    "bolsa",
    "bolsas",
    "bradesco",
    "cambio",
    "cdb",
    "cdbs",
    "cdi",
    "circuit breaker",
    "commodities",
    "confianca da industria",
    "copom",
    "cripto",
    "criptoativos",
    "criptomoedas",
    "cvm",
    "debentures",
    "divida publica",
    "dividendo",
    "dividendos",
    "dolar",
    "dow jones",
    "ebitda",
    "economia mundial",
    "etf",
    "etfs",
    "exportacoes",
    "fato relevante",
    "fed",
    "fii",
    "fiis",
    "fintech",
    "fintechs",
    "focus",
    "fomc",
    "fundos",
    "ibov",
    "ibovespa",
    "ifix",
    "igp m",
    "importacoes",
    "indicadores",
    "industria",
    "inflacao",
    "investidores",
    "ipca",
    "ipo",
    "itau",
    "jcp",
    "juro",
    "juros",
    "mercado de trabalho",
    "mercado financeiro",
    "minerio de ferro",
    "nasdaq",
    "petrobras",
    "petroleo",
    "pib",
    "proventos",
    "recuperacao judicial",
    "reforma tributaria",
    "renda fixa",
    "s p 500",
    "santander",
    "selic",
    "tesouro direto",
    "varejo",
    "wall street",
];

/// Assuntos que os portais de mercado também publicam e que não são dele, mesmo na
/// seção "economia": sorteio, esporte, tempo, novela, programa social.
const BARRED_TERMS: &[&str] = &[
    "bbb",
    "bolsa de estudo",
    "bolsa de estudos",
    "bolsa familia",
    "brasileirao",
    "calor",
    "campeonato",
    "concurso",
    "concursos",
    "datafolha",
    "dia de sorte",
    "dupla sena",
    "futebol",
    "horoscopo",
    "loteria",
    "loterias",
    "lotofacil",
    "lotomania",
    "mega da virada",
    "mega sena",
    "milionaria",
    "novela",
    "onde assistir",
    "previsao do tempo",
    "quina",
    "stf",
    "super sete",
    "temperatura",
    "temperaturas",
    "timemania",
];

fn has_any(folded: &str, terms: &[&str]) -> bool {
    let padded = format!(" {folded} ");
    terms
        .iter()
        .any(|term| padded.contains(&format!(" {term} ")))
}

/// Um código da B3: quatro letras (ou letra e dígito, como `B3SA3`) e o número do
/// tipo do papel.
pub fn looks_like_ticker(word: &str) -> bool {
    let bytes = word.as_bytes();
    let (Some(head), Some(tail)) = (bytes.get(..4), bytes.get(4..)) else {
        return false;
    };
    head[0].is_ascii_uppercase()
        && head
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && head.iter().filter(|b| b.is_ascii_uppercase()).count() >= 3
        && matches!(tail, [b'3'..=b'8'] | [b'1', b'1'])
}

/// Os códigos escritos no título, na ordem em que aparecem.
pub fn tickers(title: &str) -> impl Iterator<Item = &str> {
    title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| looks_like_ticker(word))
}

/// As partes do caminho do endereço, sem o nome da matéria, que é a última: a
/// seção em que o portal a pôs.
fn sections(url: &str) -> Vec<String> {
    let path = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut parts: Vec<String> = path.split('/').skip(1).map(fold).collect();
    parts.retain(|part| !part.is_empty());
    parts.pop();
    parts
}

/// As regiões que abrem uma linha de calendário ("EUA - PIB").
const CALENDAR_REGIONS: &[&str] = &[
    "alemanha",
    "brasil",
    "china",
    "eua",
    "japao",
    "reino unido",
    "ue",
    "zona do euro",
];

/// Os títulos de série, que todo dia são o mesmo.
const SERIES: &[&str] = &[
    "boletim cambial",
    "destaque do dia",
    "destaques d",
    "tradeletter",
];

/// Uma linha de calendário ("EUA - PIB") ou de série ("Destaques do dia"), que
/// alguns portais publicam como matéria: não há notícia no título.
fn is_calendar_line(title: &str) -> bool {
    let region = title.split_once(" - ").map(|(region, _)| fold(region));
    let title = fold(title);
    region.is_some_and(|region| CALENDAR_REGIONS.contains(&region.as_str()))
        || SERIES.iter().any(|series| title.starts_with(series))
}

/// A matéria é do mercado?
///
/// 1. O código de um papel no título resolve: é.
/// 2. Seção ou assunto barrado, ou linha de calendário: não é.
/// 3. Termo de mercado no título: é.
/// 4. Seção de política, mundo ou contas de casa: não é.
/// 5. Seção de mercado: é. Sem pista, vale do que o portal trata.
///
/// A seção é a parte do endereço ou a primeira categoria do feed; as outras
/// categorias são etiquetas, e só valem a favor.
pub fn is_market(story: &Story<'_>) -> bool {
    if tickers(story.title).next().is_some() {
        return true;
    }
    let title = fold(story.title);
    let tags: Vec<String> = story.categories.iter().map(|c| fold(c)).collect();
    let mut sections = sections(story.url);
    sections.extend(tags.first().cloned());
    let any = |names: &[&str], of: &[String]| of.iter().any(|s| names.contains(&s.as_str()));
    let barred = any(BARRED_SECTIONS, &sections) || has_any(&title, BARRED_TERMS);
    if barred || is_calendar_line(story.title) {
        return false;
    }
    if has_any(&title, MARKET_TERMS) {
        return true;
    }
    if any(OTHER_SECTIONS, &sections) {
        return false;
    }
    any(MARKET_SECTIONS, &sections) || any(MARKET_SECTIONS, &tags) || story.beat == Beat::Finance
}

/// Palavras que não dizem do que o título trata.
const FILLER: &[&str] = &[
    "a", "ao", "aos", "as", "com", "como", "da", "das", "de", "do", "dos", "e", "em", "entre",
    "mais", "na", "nas", "no", "nos", "o", "os", "ou", "para", "pela", "pelo", "por", "que", "se",
    "sobre", "um", "uma", "veja", "diz", "apos",
];

/// Quantas palavras em comum provam que dois títulos tratam da mesma coisa.
const COMMON_WORDS: usize = 4;
/// Quanto depois do primeiro título outro ainda conta a mesma história. Menos de um
/// dia: "Bolsa opera em alta: confira os destaques", à mesma hora do dia seguinte,
/// já é outra.
pub const STORY_SPAN: time::Duration = time::Duration::hours(20);

/// Do que um título trata: as palavras que dizem algo e os papéis citados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gist {
    words: BTreeSet<String>,
    tickers: BTreeSet<String>,
}

impl Gist {
    pub fn of(title: &str) -> Self {
        Self {
            words: fold(title)
                .split(' ')
                .filter(|word| !word.is_empty() && !FILLER.contains(word))
                .map(str::to_owned)
                .collect(),
            tickers: tickers(title).map(str::to_owned).collect(),
        }
    }

    /// Dois títulos contam a mesma coisa? Pelo menos [`COMMON_WORDS`] em comum e
    /// seis em cada dez das do título mais curto. Papéis diferentes são histórias
    /// diferentes, por mais que a frase seja a mesma ("aprova dividendos de …").
    pub fn same_story(&self, other: &Self) -> bool {
        let both_name = !self.tickers.is_empty() && !other.tickers.is_empty();
        if both_name && self.tickers.is_disjoint(&other.tickers) {
            return false;
        }
        let common = self.words.intersection(&other.words).count();
        common >= COMMON_WORDS && common * 10 >= self.words.len().min(other.words.len()) * 6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market(path: &str, title: &str, categories: &[&str], beat: Beat) -> bool {
        let categories: Vec<String> = categories.iter().map(|c| (*c).to_owned()).collect();
        is_market(&Story {
            url: &format!("https://portal.example/{path}/materia-de-exemplo/?utm=mercados/a"),
            title,
            categories: &categories,
            beat,
        })
    }

    #[test]
    fn a_ticker_in_the_title_settles_it() {
        assert!(market(
            "esportes",
            "Fortaleza (FORT3) patrocina time",
            &[],
            Beat::General
        ));
        for (word, expected) in [
            ("FORT3", true),
            ("GAMA11", true),
            ("B3SA3", true),
            ("DELT4", true),
            ("FORT", false),
            ("FORT2", false),
            ("FORT12", false),
            ("Fort3", false),
            ("KM1111", false),
            ("2027", false),
            ("AÇÃO3", false),
        ] {
            assert_eq!(looks_like_ticker(word), expected, "{word}");
        }
        let cited: Vec<&str> = tickers("NOVA3 e (FORT3) sobem; NOVA3F não").collect();
        assert_eq!(cited, ["NOVA3", "FORT3"]);
    }

    #[test]
    fn the_section_and_the_title_decide_on_a_general_portal() {
        for (path, title, categories, expected) in [
            ("mercados", "O que esperar da semana", &[][..], true),
            ("2026/bolsa-dolar", "O ano do esvaziamento", &[], true),
            (
                "noticias",
                "Empresa fictícia abre fábrica",
                &["Negócios"],
                true,
            ),
            (
                "noticias",
                "Empresa fictícia abre fábrica",
                &["Notícias", "Economia"],
                true,
            ),
            ("mundo", "Dólar sobe com tensão", &[], true),
            ("mundo", "Presidente viaja", &[], false),
            ("business/global", "Presidente viaja", &[], false),
            ("noticias", "Presidente viaja", &[], false),
            // Seção barrada, no endereço ou na primeira categoria.
            ("esportes", "Clube emite debêntures", &[], false),
            (
                "a",
                "Carro novo parece investimento",
                &["Veículos", "Economia"],
                false,
            ),
            // A segunda categoria é etiqueta: não barra.
            ("a", "Montadora lucra", &["Negócios", "Veículos"], true),
            // Assunto barrado, mesmo na seção de mercado.
            ("mercados", "Mega-Sena acumula", &[], false),
            ("economia", "Bolsa Família: veja as datas", &[], false),
            // Contas de casa só com termo de mercado.
            (
                "invest/minhas-financas",
                "Loja é obrigada a trocar?",
                &["Invest"],
                false,
            ),
            (
                "invest/minhas-financas",
                "CDB ou poupança?",
                &["Invest"],
                true,
            ),
            // O nome da matéria e a consulta do endereço não são seção.
            ("", "Presidente viaja", &[], false),
        ] {
            let found = market(path, title, categories, Beat::General);
            assert_eq!(found, expected, "{path} {title} {categories:?}");
        }
    }

    #[test]
    fn a_market_portal_only_loses_the_other_subjects() {
        for (title, categories, expected) in [
            ("Retrospectiva do ano", &[][..], true),
            ("Presidente viaja", &["Internacional"], false),
            ("Banco central corta os juros", &["Internacional"], true),
            ("Quem ganhou o campeonato", &[], false),
            ("Banco Central abre concurso com 150 vagas", &[], false),
            ("EUA - PIB", &[], false),
            ("Zona do Euro - Inflação (CPI)", &["Economia"], false),
            ("Boletim Cambial (22/12): Euro e Dólar", &[], false),
            ("Destaques do dia", &[], false),
            ("PIB dos EUA cresce", &[], true),
        ] {
            let found = market("noticias", title, categories, Beat::Finance);
            assert_eq!(found, expected, "{title}");
        }
    }

    #[test]
    fn the_same_story_in_other_words() {
        let same = |a: &str, b: &str| {
            let (a, b) = (Gist::of(a), Gist::of(b));
            assert_eq!(a.same_story(&b), b.same_story(&a));
            a.same_story(&b)
        };
        assert!(same(
            "Banco Fictício anuncia pacote de apoio a vítimas das chuvas",
            "Banco Fictício (FORT3) anuncia pacote de apoio às vítimas da chuva"
        ));
        assert!(same(
            "Fábrica Gama diz que ataque a lojas online pode afetar 18 mil clientes",
            "Ataque cibernético da Fábrica Gama pode atingir 18 mil clientes"
        ));
        // A mesma frase, de outro papel.
        assert!(!same(
            "Beta (BETA3) aprova JCP de R$ 0,26 por ação; data com em 30/12",
            "Delta (DELT3) aprova JCP de R$ 0,26 por ação; data com em 30/12"
        ));
        assert!(!same("Dólar fecha em alta", "Dólar fecha em alta"));
        assert!(!same(
            "Ibovespa sobe com inflação menor e juros em queda no Brasil",
            "Ibovespa cai com petróleo e tensão no Oriente Médio pesando na sessão"
        ));
        assert!(!same("", ""));
    }
}
