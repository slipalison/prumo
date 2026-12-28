//! Notícias dos ativos: a regra pura de ligar uma manchete a um ativo. Só o
//! título, o veículo, a data e o link são guardados (nunca o texto da matéria);
//! quem lê a fonte é `crate::news`, e o porquê de cada escolha está em
//! `docs/agenda.md` ("Notícias").
//!
//! A ligação é **conservadora**: a manchete só é do ativo quando o título cita
//! o ticker (palavra inteira, sem importar a caixa) ou o nome do ativo (uma
//! frase inteira, sem acento nem caixa, de pelo menos [`MIN_NAME_CHARS`]
//! letras). Na dúvida, não liga: o resultado da busca na fonte também traz
//! matéria que só cita o ticker no corpo, e essa não entra.

use time::OffsetDateTime;

/// O nome do ativo só vale na ligação com pelo menos esta quantidade de
/// caracteres (depois de tirar a sigla da classe): nome curto ("Vale", "Cosan")
/// é palavra comum demais para ligar uma manchete sozinho, o ticker já cobre.
pub const MIN_NAME_CHARS: usize = 6;

/// O mais velho que uma notícia fica guardada, em dias.
pub const KEEP_DAYS: i64 = 45;

/// O que o leitor devolve de cada item do feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Headline {
    /// O identificador da matéria na fonte.
    pub item_id: String,
    pub title: String,
    pub outlet: Option<String>,
    pub published_at: OffsetDateTime,
    pub url: String,
}

/// Separa o veículo do título: agregadores escrevem "Manchete - Veículo".
/// `outlet` é o veículo que o feed informa (o tira do fim do título); sem ele,
/// o título fica como está.
pub fn split_outlet(raw_title: &str, outlet: Option<&str>) -> (String, Option<String>) {
    let title = raw_title.trim();
    let outlet = outlet.map(str::trim).filter(|o| !o.is_empty());
    if let Some(outlet) = outlet {
        let suffix = format!(" - {outlet}");
        if let Some(head) = title.strip_suffix(&suffix) {
            let head = head.trim_end();
            if !head.is_empty() {
                return (head.to_owned(), Some(outlet.to_owned()));
            }
        }
    }
    (title.to_owned(), outlet.map(str::to_owned))
}

/// A letra sem acento (minúscula), ou o próprio caractere.
fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        other => other,
    }
}

/// Minúscula, sem acento e só com letras e dígitos separados por um espaço.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = true;
    for c in text.chars() {
        let c = plain(c);
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            gap = false;
        } else if !gap {
            out.push(' ');
            gap = true;
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// As siglas que o nome de um ativo carrega no fim ("Cia Ficticia ON",
/// "Fundo Ficticio FII") e que a manchete não repete.
const CLASS_SUFFIXES: [&str; 9] = [
    "on", "pn", "pna", "pnb", "unt", "units", "fii", "etf", "bdr",
];

/// O fim jurídico do nome ("Banco do Brasil S.A."), que a manchete também não
/// repete; `fold` separa as letras.
const LEGAL_SUFFIX: [&str; 2] = ["s", "a"];

/// Os nomes de pregão que são palavra comum: a manchete a usa em outro sentido ("os
/// mais ricos do Brasil", "economia mundial", "bolsas americanas"). Ao lado, o nome
/// que a imprensa dá à empresa; sem um, só o ticker liga.
const COMMON_WORDS: [(&str, Option<&str>); 19] = [
    ("alphaville", None),
    ("amazonia", Some("banco da amazonia")),
    ("americanas", Some("lojas americanas")),
    ("azevedo", None),
    ("brasil", Some("banco do brasil")),
    ("cambuci", None),
    ("cristal", None),
    ("desktop", None),
    ("direcional", Some("direcional engenharia")),
    ("equatorial", Some("equatorial energia")),
    ("estrela", Some("brinquedos estrela")),
    ("excelsior", None),
    ("hidrovias", Some("hidrovias do brasil")),
    ("localiza", None),
    ("mercantil", Some("banco mercantil")),
    ("movida", None),
    ("mundial", None),
    ("natura", None),
    ("renova", Some("renova energia")),
];

/// O nome do ativo pronto para procurar no título, ou `None` se ele é curto
/// demais (ver [`MIN_NAME_CHARS`]), é o próprio ticker ou é palavra comum
/// ([`COMMON_WORDS`]).
pub fn searchable_name(display_name: &str, symbol: &str) -> Option<String> {
    let folded = fold(display_name);
    let mut words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    while words.last().is_some_and(|w| CLASS_SUFFIXES.contains(w)) {
        words.pop();
    }
    if words.ends_with(&LEGAL_SUFFIX) {
        words.truncate(words.len() - LEGAL_SUFFIX.len());
    }
    let name = words.join(" ");
    if let Some((_, press)) = COMMON_WORDS.iter().find(|(word, _)| *word == name) {
        return press.map(str::to_owned);
    }
    (name.chars().count() >= MIN_NAME_CHARS && name != fold(symbol)).then_some(name)
}

/// O título cita a palavra inteira (`PETR4`, `(PETR4)`, `petr4:`)?
fn has_word(folded_title: &str, word: &str) -> bool {
    !word.is_empty() && folded_title.split(' ').any(|w| w == word)
}

/// O título cita a frase inteira (`phrase` já passou por [`searchable_name`])?
fn has_phrase(folded_title: &str, phrase: &str) -> bool {
    format!(" {folded_title} ").contains(&format!(" {phrase} "))
}

/// A manchete é do ativo? O ticker como palavra inteira, ou algum dos nomes
/// (já tratados por [`searchable_name`]) como frase inteira.
pub fn mentions(title: &str, symbol: &str, names: &[String]) -> bool {
    let folded = fold(title);
    has_word(&folded, &fold(symbol)) || names.iter().any(|name| has_phrase(&folded, name))
}

/// O ticker de uma busca: só letras e dígitos, em maiúsculas, de 4 a 12
/// caracteres (a forma que as tabelas aceitam). `None` se não for um ticker.
pub fn clean_symbol(symbol: &str) -> Option<String> {
    let upper = symbol.trim().to_ascii_uppercase();
    let ok = (4..=12).contains(&upper.len()) && upper.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then_some(upper)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outlet_leaves_the_title() {
        assert_eq!(
            split_outlet(
                "Petrobras (PETR4) paga dividendos - Veículo Um",
                Some("Veículo Um")
            ),
            (
                "Petrobras (PETR4) paga dividendos".to_owned(),
                Some("Veículo Um".to_owned())
            )
        );
        // Sem o sufixo igual ao veículo, o título fica inteiro.
        assert_eq!(
            split_outlet("Manchete - outro", Some("Veículo")),
            ("Manchete - outro".to_owned(), Some("Veículo".to_owned()))
        );
        assert_eq!(
            split_outlet("  Só título ", None),
            ("Só título".to_owned(), None)
        );
        // Veículo vazio não é veículo; título que seria só o veículo não se esvazia.
        assert_eq!(split_outlet("A", Some("  ")), ("A".to_owned(), None));
        assert_eq!(
            split_outlet(" - Veículo", Some("Veículo")),
            ("- Veículo".to_owned(), Some("Veículo".to_owned()))
        );
    }

    #[test]
    fn fold_drops_accents_case_and_punctuation() {
        assert_eq!(fold("Petrobras (PETR4): lucro!"), "petrobras petr4 lucro");
        assert_eq!(fold("  Ação  do Itaú  "), "acao do itau");
        assert_eq!(fold(""), "");
    }

    #[test]
    fn the_ticker_matches_as_a_whole_word() {
        let none: [String; 0] = [];
        assert!(mentions(
            "Petrobras (PETR4) anuncia dividendos",
            "PETR4",
            &none
        ));
        assert!(mentions("petr4 sobe", "PETR4", &none));
        assert!(mentions("Ações: PETR4, VALE3 e ITUB4", "VALE3", &none));
        // Outro ticker da mesma empresa, ou o ticker colado em outra palavra, não liga.
        assert!(!mentions("Petrobras (PETR3) sobe", "PETR4", &none));
        assert!(!mentions("Código XPETR4Y no relatório", "PETR4", &none));
        assert!(!mentions("Bolsa fecha em alta", "PETR4", &none));
    }

    #[test]
    fn the_name_matches_only_as_a_whole_long_phrase() {
        let names: Vec<String> = ["Petrobras ON", "Vale ON", "Maxi Renda FII", "MXRF11"]
            .iter()
            .filter_map(|n| searchable_name(n, "MXRF11"))
            .collect();
        // "Petrobras" (9 letras) vale; "Vale" (4) e o próprio ticker não.
        assert_eq!(names, vec!["petrobras".to_owned(), "maxi renda".to_owned()]);
        assert!(mentions("Petrobras anuncia lucro", "PETR4", &names));
        assert!(mentions(
            "Maxi Renda divulga rendimento de novembro",
            "MXRF11",
            &names
        ));
        assert!(!mentions("Petrobrasil não liga", "PETR4", &names));
        assert!(!mentions("Vale a pena esperar?", "VALE3", &names));
    }

    #[test]
    fn the_class_suffix_is_not_part_of_the_name() {
        assert_eq!(
            searchable_name("Cia Ficticia ON", "FICT3"),
            Some("cia ficticia".to_owned())
        );
        assert_eq!(
            searchable_name("Fundo Ficticio FII", "FUNR11"),
            Some("fundo ficticio".to_owned())
        );
        assert_eq!(searchable_name("Cosan", "CSAN3"), None);
        assert_eq!(searchable_name("PETR4", "PETR4"), None);
    }

    #[test]
    fn a_common_word_is_not_a_name() {
        let named = |name: &str, symbol: &str| -> Vec<String> {
            searchable_name(name, symbol).into_iter().collect()
        };
        for (name, symbol, headline) in [
            (
                "BRASIL",
                "BBAS3",
                "Prêmio leva vencedor à lista dos mais ricos do Brasil",
            ),
            (
                "MUNDIAL",
                "MNDL3",
                "Economia mundial terá menos margem em 2027",
            ),
            (
                "RENOVA",
                "RNEW3",
                "Fabrica Forte renova contrato por 15 anos",
            ),
            ("AMERICANAS ON", "AMER3", "Bolsas americanas fecham em alta"),
            (
                "Natura S.A.",
                "NATU3",
                "Exportação de carne in natura cresce",
            ),
        ] {
            assert!(!mentions(headline, symbol, &named(name, symbol)), "{name}");
        }
        // O nome que a imprensa usa e o ticker continuam ligando.
        let bank = named("BRASIL", "BBAS3");
        assert!(mentions("Banco do Brasil abre crédito", "BBAS3", &bank));
        assert!(mentions("BBAS3 cai", "BBAS3", &bank));
        // O fim jurídico não é do nome, e sem ele o nome curto continua curto.
        assert_eq!(named("Banco do Brasil S.A.", "BBAS3"), bank);
        assert_eq!(named("Cia Ficticia S/A", "FICT3"), ["cia ficticia"]);
        assert_eq!(searchable_name("Vale S.A.", "VALE3"), None);
    }

    #[test]
    fn the_symbol_is_clean_or_nothing() {
        assert_eq!(clean_symbol(" petr4 "), Some("PETR4".to_owned()));
        assert_eq!(clean_symbol("MXRF11"), Some("MXRF11".to_owned()));
        assert_eq!(clean_symbol("AB"), None);
        assert_eq!(clean_symbol("PETR4.SA"), None);
        assert_eq!(clean_symbol("PE TR4"), None);
        assert_eq!(clean_symbol("x; drop table"), None);
    }
}
