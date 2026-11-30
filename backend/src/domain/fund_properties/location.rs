//! O estado (UF) de um imóvel, lido do endereço que o fundo declara.
//!
//! A tabela `imovel` da CVM não tem coluna de cidade nem de estado: o endereço é
//! um texto livre de 255 caracteres, escrito de cem jeitos ("Rio de Janeiro -
//! RJ", "Jundiaí / SP", "Porto Alegre-RS.", "Estado de São Paulo", só a rua).
//! Medido nos 12.090 imóveis para renda acabados dos informes de 2026, a UF
//! aparece em cerca de dois terços dos endereços; no resto, o imóvel fica **sem
//! estado**: o Prumo não adivinha pelo nome da cidade nem pelo CEP.
//!
//! A regra, em ordem, e a primeira que acha ganha:
//! 1. a sigla de duas letras maiúsculas (`SP`, `RJ`...) no fim de um trecho do
//!    endereço, depois de `-`, `/`, `,`, `(` ou do nome da cidade ("Belo
//!    Horizonte MG"), e antes do fim, de pontuação, de "Brasil", de "CEP" ou de
//!    um CEP. Valem a última do endereço. Não vale rodovia ("SC-401", "SP 101",
//!    "SC 401"), nem abreviatura no começo ("AL. Santos");
//! 2. o nome do estado, no fim do endereço ("..., Minas Gerais"; "Estado de São
//!    Paulo") ou "Brasília" (DF);
//! 3. a sigla no nome do imóvel, pela mesma regra de (1) ("Cogna - Betim/MG").

use super::super::fundamentals::fold;

const STATES: [&str; 27] = [
    "AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB", "PR",
    "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO",
];

/// O nome do estado (sem acento, minúsculo) e a sigla. "Brasília" entra porque
/// é cidade e estado ao mesmo tempo.
const NAMES: [(&str, &str); 28] = [
    ("acre", "AC"),
    ("alagoas", "AL"),
    ("amapa", "AP"),
    ("amazonas", "AM"),
    ("bahia", "BA"),
    ("ceara", "CE"),
    ("distrito federal", "DF"),
    ("brasilia", "DF"),
    ("espirito santo", "ES"),
    ("goias", "GO"),
    ("maranhao", "MA"),
    ("mato grosso", "MT"),
    ("mato grosso do sul", "MS"),
    ("minas gerais", "MG"),
    ("para", "PA"),
    ("paraiba", "PB"),
    ("parana", "PR"),
    ("pernambuco", "PE"),
    ("piaui", "PI"),
    ("rio de janeiro", "RJ"),
    ("rio grande do norte", "RN"),
    ("rio grande do sul", "RS"),
    ("rondonia", "RO"),
    ("roraima", "RR"),
    ("santa catarina", "SC"),
    ("sao paulo", "SP"),
    ("sergipe", "SE"),
    ("tocantins", "TO"),
];

/// O estado do imóvel (sigla), pelo endereço e, se ele não diz, pelo nome.
pub fn state_of(address: &str, name: &str) -> Option<&'static str> {
    token_state(address)
        .or_else(|| named_state(address))
        .or_else(|| token_state(name))
}

/// A sigla do estado como palavra solta de duas letras maiúsculas, a última que
/// passar nas regras de fronteira.
fn token_state(text: &str) -> Option<&'static str> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = None;
    let mut at = 0;
    while at < chars.len() {
        if !chars[at].is_ascii_alphabetic() {
            at += 1;
            continue;
        }
        let mut end = at;
        while end < chars.len() && chars[end].is_ascii_alphabetic() {
            end += 1;
        }
        // Colada numa letra acentuada, a palavra é outra ("SÃO" não é "SA").
        let glued = (at > 0 && chars[at - 1].is_alphabetic())
            || (end < chars.len() && chars[end].is_alphabetic());
        if end - at == 2 && !glued {
            let word: String = chars[at..end].iter().collect();
            if let Some(state) = STATES.iter().find(|s| **s == word) {
                if fits(&chars, at, end) {
                    found = Some(*state);
                }
            }
        }
        at = end;
    }
    found
}

/// Se a palavra de `chars[at..end]` está onde uma sigla de estado fica.
fn fits(chars: &[char], at: usize, end: usize) -> bool {
    let before = chars[..at].iter().rposition(|c| !c.is_whitespace());
    let prev = before.map(|i| chars[i]);
    let spaced = before.is_some_and(|i| i + 1 < at);
    let separated = prev.is_some_and(|c| "-/,(\u{2013}".contains(c));
    let after_a_word = spaced && prev.is_some_and(char::is_alphabetic);
    if prev.is_some() && !separated && !after_a_word {
        return false;
    }
    let next = chars[end..].iter().position(|c| !c.is_whitespace());
    let gap = next.is_some_and(|n| n > 0);
    let rest: String = match next {
        Some(n) => chars[end + n..].iter().collect(),
        None => return true,
    };
    let mut rest_chars = rest.chars();
    let first = rest_chars.next();
    match first {
        Some(',' | ')' | ';' | '(') => true,
        // "Belo Horizonte MG." e "Porto Alegre-RS. Quadra 14": o ponto de
        // quem escreveu a sigla; "AL. Santos" (abreviatura no começo) não.
        Some('.') => prev.is_some(),
        // "SC-401" e "RS/324" são rodovia; "RS - 92420-360" é sigla e CEP.
        Some('-' | '/') => !rest_chars.next().is_some_and(|c| c.is_ascii_digit()),
        _ => {
            let lower = rest.to_lowercase();
            starts_with_word(&lower, "brasil")
                || starts_with_word(&lower, "cep")
                || (gap && rest.chars().take(5).filter(char::is_ascii_digit).count() == 5)
        }
    }
}

fn starts_with_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word)
        .is_some_and(|tail| !tail.chars().next().is_some_and(char::is_alphabetic))
}

/// O nome do estado no fim do endereço: "... Estado de São Paulo", "...,
/// Minas Gerais", "... - Brasília".
fn named_state(address: &str) -> Option<&'static str> {
    let folded = fold(address);
    for marker in ["estado de ", "estadode ", "estado do ", "estado da "] {
        if let Some(at) = folded.rfind(marker) {
            let name = folded[at + marker.len()..]
                .trim_matches(|c: char| !c.is_alphanumeric())
                .trim();
            if let Some(state) = by_name(name) {
                return Some(state);
            }
        }
    }
    let mut segments: Vec<&str> = folded
        .split([',', '-', '/'])
        .map(|s| s.trim_matches(|c: char| c.is_whitespace() || c == '.'))
        .collect();
    while let Some(last) = segments.last() {
        let filler = last.is_empty()
            || last
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_whitespace() || c == '.' || c == ':')
            || *last == "brasil"
            || last.starts_with("cep");
        if !filler {
            break;
        }
        segments.pop();
    }
    segments.last().and_then(|s| by_name(s))
}

fn by_name(name: &str) -> Option<&'static str> {
    NAMES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, state)| *state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> Option<&'static str> {
        state_of(text, "")
    }

    #[test]
    fn the_state_comes_after_the_city_in_the_usual_ways() {
        // Endereços como o fundo os declara (informes de 2026).
        for (text, state) in [
            (
                "Av. Ayrton Senna, 3000 - Barra da Tijuca, Rio de Janeiro - RJ",
                "RJ",
            ),
            ("Travessa Padre Eutíquio nº 1078 - Batista Campos - Belém/PA", "PA"),
            ("Rua Rangel Pestana, 278, Centro - Jundiaí / SP", "SP"),
            ("Rua Maria Luiza Santiago, 200 - Belo Horizonte MG", "MG"),
            ("Av. Tênis, 12, Porto Alegre-RS. Lojas 101 a 107.", "RS"),
            ("Rua Comendador Araujo, 731 - Curitiba - PR", "PR"),
            (
                "Rodovia Presidente Dutra Km 230000 S/n. Saida 225, Porto Da Igreja, Guarulhos/SP, Brasil, 07034-911",
                "SP",
            ),
            (
                "Av. Rio Verde, s/n, Quadra 102, na cidade de Aparecida de Goiânia - GO",
                "GO",
            ),
            ("Av. Paulista, 1728, São Paulo/SP (10º ANDAR)", "SP"),
            ("Av. Rio Branco, 1, Centro, Canoas-RS - 92420-360", "RS"),
            ("Rua Atílio Bilibio, 160 - Niterói, RJ", "RJ"),
            ("Avenida Menino Marcelo, 3800\u{a0}-\u{a0}Maceió\u{a0}-\u{a0}AL", "AL"),
            ("Rua Teste, 10, Natal - RN, CEP: 59064-900", "RN"),
            ("Av. das Américas 500, Barra da Tijuca. Rio de Janeiro, RJ, 59064-900", "RJ"),
        ] {
            assert_eq!(address(text), Some(state), "{text}");
        }
    }

    #[test]
    fn the_last_state_of_the_address_wins() {
        assert_eq!(
            address(
                "Rua Dr. Rudge Ramos 80 São Bernardo do Campo SP Av. Anhanguera 546 Goiânia GO"
            ),
            Some("GO")
        );
    }

    #[test]
    fn highways_and_abbreviations_are_not_states() {
        for text in [
            "Rodovia SC 401, KM 5",
            "Rodovia SP-308, KM 146",
            "Rod. SP 101, Km 9,5",
            "Rodovia Amaral Peixoto, RJ 106",
            "AL. Campinas, 457",
            "Av. Brasil 1000",
            "Rua Teste, 10 SE 2",
            "Praça da Sé, 100",
            "SAUN, Quadra 5, Lote B",
            "Avenida Paulista, 668",
            "Não possui informação apresentada",
            "",
        ] {
            assert_eq!(address(text), None, "{text}");
        }
        // Uma sigla colada num código não é palavra.
        assert_eq!(state_of("Sem endereço", "MT14277"), None);
    }

    #[test]
    fn the_name_of_the_state_at_the_end_is_enough() {
        for (text, state) in [
            (
                "Avenida Lauro de Gusmão Silveira, nº 1.125, CEP 07.140-010, na cidade de Guarulhos, Estado de São Paulo",
                "SP",
            ),
            ("Alameda Fernão Cardim, 70 - Jardim Paulista - Estadode São Paulo", "SP"),
            ("Uberlandia - Minas Gerais", "MG"),
            ("SAUN, Quadra 5, Lote B, Brasília, Distrito Federal", "DF"),
            ("Rua General Olímpio, 100, Santa Cruz, Rio de Janeiro", "RJ"),
            ("Rua Marechal, 99, Marília, São Paulo.", "SP"),
            ("Rod BR 101, KM 335, s/n - Tubarão/ Santa Catarina", "SC"),
            ("Rua Teste, 3 - Centro, Brasília", "DF"),
            ("Rodovia PE-060 - Km 14,5 - Ipojuca, Pernambuco", "PE"),
            ("Rua Teste, 3, Rio Grande do Sul, Brasil", "RS"),
        ] {
            assert_eq!(address(text), Some(state), "{text}");
        }
        // O nome da cidade não vale: só o do estado, no fim.
        assert_eq!(address("Rua São Paulo, 100"), None);
        assert_eq!(address("Rua Estado de Israel, 100, Vila Clementino"), None);
        assert_eq!(address("Rua Bahia, 100, Funcionários"), None);
    }

    #[test]
    fn the_name_of_the_property_is_the_last_resort() {
        assert_eq!(
            state_of(
                "Av. Santa Catarina, 287",
                "Caixa - Vila Mascote - São Paulo/SP"
            ),
            Some("SP")
        );
        // O endereço manda quando diz.
        assert_eq!(
            state_of("Rua A, 1 - Curitiba - PR", "Loja - São Paulo/SP"),
            Some("PR")
        );
        assert_eq!(state_of("Rua A, 1", "Shopping Iguatemi RJ"), Some("RJ"));
    }
}
