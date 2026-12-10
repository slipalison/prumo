//! O cadastro de uma empresa ou de um fundo como a página do ativo mostra: a
//! limpeza dos textos que a B3, a CVM e a SEC mandam (vírgula trocada por
//! ponto, acento quebrado, texto todo em maiúsculas) e os resumos estáveis
//! (segmento de listagem, situação na CVM, controle acionário, gestão,
//! público-alvo). Tudo puro: quem lê a rede e o banco está em
//! `crate::profiles`. Contrato em `docs/api.md` ("Página do ativo: cadastro e
//! referências de preço").

use serde::{Deserialize, Serialize};
use time::Date;

/// Os caracteres que o Windows-1252 põe de 0x80 a 0x9F (onde o Latin-1 tem
/// controles), com o byte de cada um.
const CP1252_HIGH: [(char, u8); 27] = [
    ('€', 0x80),
    ('‚', 0x82),
    ('ƒ', 0x83),
    ('„', 0x84),
    ('…', 0x85),
    ('†', 0x86),
    ('‡', 0x87),
    ('ˆ', 0x88),
    ('‰', 0x89),
    ('Š', 0x8A),
    ('‹', 0x8B),
    ('Œ', 0x8C),
    ('Ž', 0x8E),
    ('\u{2018}', 0x91),
    ('\u{2019}', 0x92),
    ('\u{201C}', 0x93),
    ('\u{201D}', 0x94),
    ('•', 0x95),
    ('–', 0x96),
    ('—', 0x97),
    ('˜', 0x98),
    ('™', 0x99),
    ('š', 0x9A),
    ('›', 0x9B),
    ('œ', 0x9C),
    ('ž', 0x9E),
    ('Ÿ', 0x9F),
];

/// Desfaz o UTF-8 lido como Windows-1252 (`FUNDAÃ‡ÃƒO` → `FUNDAÇÃO`): cada
/// caractere volta ao byte que era e o resultado é lido de novo como UTF-8.
/// Texto que não tem esse defeito (ou que não volta a UTF-8 válido, como o
/// que mistura acento certo e quebrado) fica como veio.
pub fn fix_mojibake(text: &str) -> String {
    if !text.contains(['Ã', 'Â']) {
        return text.to_owned();
    }
    let mut bytes = Vec::with_capacity(text.len());
    for c in text.chars() {
        let byte = u8::try_from(u32::from(c)).ok().or_else(|| {
            CP1252_HIGH
                .iter()
                .find(|(high, _)| *high == c)
                .map(|(_, b)| *b)
        });
        match byte {
            Some(b) => bytes.push(b),
            None => return text.to_owned(),
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

/// Texto todo em maiúsculas vira frase ("FABRICAÇÃO DE MOTORES" → "Fabricação
/// de motores"); texto que já tem minúsculas fica como veio.
pub fn sentence_case(text: &str) -> String {
    if text.chars().any(char::is_lowercase) {
        return text.to_owned();
    }
    let lower = text.to_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Cada palavra com a inicial maiúscula ("NOVO MERCADO" → "Novo Mercado"),
/// com as preposições curtas em minúsculas.
pub fn title_case(text: &str) -> String {
    text.split_whitespace()
        .enumerate()
        .map(|(i, word)| {
            let lower = word.to_lowercase();
            if i > 0 && matches!(lower.as_str(), "de" | "da" | "do" | "das" | "dos" | "e") {
                return lower;
            }
            let mut chars = lower.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Espaços repetidos viram um; vazio vira `None`.
fn tidy(text: &str) -> Option<String> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!joined.is_empty()).then_some(joined)
}

/// A atividade da B3: o acento consertado, o ponto que a B3 usa no lugar da
/// vírgula ("Pesquisa. lavra. refinação") de volta a vírgula (ponto seguido de
/// minúscula, ou ponto solto entre espaços) e o texto em maiúsculas em frase.
pub fn b3_activity(raw: &str) -> Option<String> {
    let fixed = tidy(&fix_mojibake(raw))?;
    let chars: Vec<char> = fixed.chars().collect();
    let mut out = String::with_capacity(fixed.len());
    for (i, c) in chars.iter().enumerate() {
        let next_lower = chars.get(i + 2).is_some_and(|n| n.is_lowercase());
        let spaced = i > 0 && chars[i - 1] == ' ';
        if *c == '.' && chars.get(i + 1) == Some(&' ') && (next_lower || spaced) {
            if spaced {
                out.pop();
            }
            out.push(',');
        } else {
            out.push(*c);
        }
    }
    Some(sentence_case(&out))
}

/// Um nível da classificação da B3 ("Petróleo. Gás e Biocombustíveis"): nome
/// de setor não tem fim de frase, então todo ponto seguido de espaço é a
/// vírgula trocada.
pub fn b3_level(raw: &str) -> Option<String> {
    let fixed = tidy(&fix_mojibake(raw))?;
    Some(fixed.replace(" . ", ", ").replace(". ", ", "))
}

/// Setor, subsetor e segmento da B3 ("Setor / Subsetor / Segmento").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classification {
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
}

pub fn b3_classification(raw: &str) -> Option<Classification> {
    let mut parts = raw.split('/').map(b3_level);
    let sector = parts.next().flatten();
    let subsector = parts.next().flatten();
    let segment = parts.next().flatten();
    (sector.is_some() || subsector.is_some() || segment.is_some()).then_some(Classification {
        sector,
        subsector,
        segment,
    })
}

/// Maiúsculas sem acento, para comparar o que as fontes escrevem.
fn plain(text: &str) -> String {
    fix_mojibake(text)
        .to_uppercase()
        .chars()
        .map(|c| match c {
            'À'..='Ä' => 'A',
            'È'..='Ë' => 'E',
            'Ì'..='Ï' => 'I',
            'Ò'..='Ö' => 'O',
            'Ù'..='Ü' => 'U',
            'Ç' => 'C',
            '-' | '_' => ' ',
            other => other,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// O segmento de listagem da B3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListingSegment {
    pub code: &'static str,
    pub label: String,
    pub source_text: String,
}

/// O segmento pelo texto da B3 (`market`). O GetDetail escreve "NOVO
/// MERCADO", "BOVESPA NIVEL 1", "BOVESPA NIVEL 2", "BOVESPA MAIS" e "BOLSA"
/// (o segmento básico, sem regra extra); as siglas e "NIVEL 2" sem o
/// "BOVESPA" valem também. Nível 2 do Bovespa Mais antes do Bovespa Mais, que
/// é prefixo dele.
pub fn listing_segment(source: &str) -> Option<ListingSegment> {
    let source_text = tidy(&fix_mojibake(source))?;
    let key = plain(&source_text);
    let level = key.strip_prefix("BOVESPA ").unwrap_or(&key);
    let (code, label): (&'static str, Option<&str>) = match level {
        "NOVO MERCADO" | "NM" => ("novo_mercado", Some("Novo Mercado")),
        "NIVEL 2" | "N2" => ("level_2", Some("Nível 2")),
        "NIVEL 1" | "N1" => ("level_1", Some("Nível 1")),
        k if k.starts_with("MAIS") && k.contains('2') => {
            ("bovespa_mais_level_2", Some("Bovespa Mais Nível 2"))
        }
        k if k.starts_with("MAIS") || k == "MA" => ("bovespa_mais", Some("Bovespa Mais")),
        "BOLSA" | "TRADICIONAL" | "BASICO" | "TRADICIONAL BASICO" => ("basic", Some("Tradicional")),
        "BALCAO ORGANIZADO" | "MB" => ("other", Some("Balcão organizado")),
        _ => ("other", None),
    };
    Some(ListingSegment {
        code,
        label: label.map_or_else(|| title_case(&source_text), str::to_owned),
        source_text,
    })
}

/// A situação da empresa na CVM, em resumo: o registro (`SIT`) cancelado ou
/// suspenso vence; senão, a fase do emissor (`SIT_EMISSOR`).
pub fn situation(cvm_status: Option<&str>, issuer_status: Option<&str>) -> Option<&'static str> {
    let status = cvm_status.map(plain);
    let issuer = issuer_status.map(plain);
    if status.is_none() && issuer.is_none() {
        return None;
    }
    if let Some(s) = status.as_deref() {
        if s.starts_with("CANCELAD") {
            return Some("cancelled");
        }
        if s.starts_with("SUSPENS") {
            return Some("suspended");
        }
    }
    let Some(issuer) = issuer else {
        return Some("other");
    };
    Some(
        if issuer.contains("EXTRAJUDICIAL") && issuer.contains("RECUPERACAO") {
            "extrajudicial_recovery"
        } else if issuer.contains("RECUPERACAO JUDICIAL") {
            "judicial_recovery"
        } else if issuer.contains("LIQUIDACAO") {
            "liquidation"
        } else if issuer.contains("FALIDA") || issuer.contains("FALENCIA") {
            "bankrupt"
        } else if issuer.contains("PARALISAD") || issuer.contains("SUSPENS") {
            "suspended"
        } else if issuer.contains("PRE OPERACIONAL") {
            "pre_operational"
        } else if issuer.contains("OPERACIONAL") {
            "operational"
        } else {
            "other"
        },
    )
}

/// O controle acionário (`CONTROLE_ACIONARIO` da CVM).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareControl {
    pub kind: Option<&'static str>,
    pub holding: bool,
    pub source_text: String,
}

pub fn share_control(raw: &str) -> Option<ShareControl> {
    let source_text = tidy(&fix_mojibake(raw))?;
    let key = plain(&source_text);
    let kind = if key.starts_with("ESTATAL") {
        Some("state")
    } else if key.starts_with("PRIVAD") {
        Some("private")
    } else if key.starts_with("ESTRANGEIR") {
        Some("foreign")
    } else {
        None
    };
    Some(ShareControl {
        kind,
        holding: key.contains("HOLDING"),
        source_text,
    })
}

/// Um código com o texto da fonte (gestão, público-alvo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Coded {
    pub code: &'static str,
    pub source_text: String,
}

/// O tipo de gestão do FII (`Tipo_Gestao`).
pub fn management(raw: &str) -> Option<Coded> {
    let source_text = tidy(&fix_mojibake(raw))?;
    let key = plain(&source_text);
    let code = if key.starts_with("ATIV") {
        "active"
    } else if key.starts_with("PASSIV") {
        "passive"
    } else if key.starts_with("DEFINID") {
        "defined"
    } else {
        "other"
    };
    Some(Coded { code, source_text })
}

/// O público-alvo do FII (`Publico_Alvo`).
pub fn audience(raw: &str) -> Option<Coded> {
    let source_text = tidy(&fix_mojibake(raw))?;
    let key = plain(&source_text);
    let code = if key.contains("GERAL") {
        "general"
    } else if key.contains("QUALIFICAD") {
        "qualified"
    } else if key.contains("PROFISSIONA") {
        "professional"
    } else {
        "other"
    };
    Some(Coded { code, source_text })
}

/// Só `https://` com domínio válido: o domínio solto ganha o `https://`, o
/// `http://` vira `https://`; com espaço, usuário (`@`), domínio sem ponto ou
/// rótulo inválido, `None`.
pub fn website(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() || text.contains(char::is_whitespace) || text.contains('@') {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("https://") {
        &text[text.len() - rest.len()..]
    } else if let Some(rest) = lower.strip_prefix("http://") {
        &text[text.len() - rest.len()..]
    } else if lower.contains("://") {
        return None;
    } else {
        text
    };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(host_end);
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let valid_label = |l: &&str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let tld_ok = labels
        .last()
        .is_some_and(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()));
    if labels.len() < 2 || !labels.iter().all(valid_label) || !tld_ok || host.len() > 253 {
        return None;
    }
    if !path.chars().all(|c| c.is_ascii_graphic()) {
        return None;
    }
    Some(format!("https://{host}{path}"))
}

/// O CNPJ formatado (`12.345.678/0001-90`), dos 14 dígitos (com ou sem a
/// pontuação); outro tamanho, `None`.
pub fn cnpj(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 14 || raw.chars().any(char::is_alphabetic) {
        return None;
    }
    Some(format!(
        "{}.{}.{}/{}-{}",
        &digits[0..2],
        &digits[2..5],
        &digits[5..8],
        &digits[8..12],
        &digits[12..14]
    ))
}

/// Data `dd/mm/aaaa` (B3) ou `aaaa-mm-dd` (CVM, SEC).
pub fn date(raw: &str) -> Option<Date> {
    let text = raw.trim();
    let text = text.get(..10).unwrap_or(text);
    let iso = time::macros::format_description!("[year]-[month]-[day]");
    let br = time::macros::format_description!("[day]/[month]/[year]");
    Date::parse(text, iso)
        .or_else(|_| Date::parse(text, br))
        .ok()
        .filter(|d| d.year() > 1800)
}

/// Um código de negociação de ação ou unit (`FORT4`, `FORT11`): quatro letras
/// e um ou dois dígitos. Debênture e outros títulos ficam de fora.
pub fn share_ticker(code: &str) -> bool {
    let bytes = code.as_bytes();
    (5..=6).contains(&bytes.len())
        && bytes[..4].iter().all(u8::is_ascii_uppercase)
        && bytes[4..].iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn broken_accents_are_restored_and_good_text_is_kept() {
        assert_eq!(
            fix_mojibake("FUNDAÃ‡ÃƒO FICTÃ\u{8d}CIA"),
            "FUNDAÇÃO FICTÍCIA"
        );
        assert_eq!(
            fix_mojibake("IndÃºstria de MÃ¡quinas"),
            "Indústria de Máquinas"
        );
        assert_eq!(fix_mojibake("Fundação Fictícia"), "Fundação Fictícia");
        // Não volta a UTF-8 válido: fica como veio.
        assert_eq!(fix_mojibake("Ã fim"), "Ã fim");
    }

    #[test]
    fn the_b3_activity_gets_its_commas_back() {
        assert_eq!(
            b3_activity("Pesquisa. lavra. refinação e comércio de petróleo").as_deref(),
            Some("Pesquisa, lavra, refinação e comércio de petróleo")
        );
        assert_eq!(
            b3_activity("FABRICAÃ‡ÃƒO DE MOTORES . COMPRESSORES E OUTROS").as_deref(),
            Some("Fabricação de motores, compressores e outros")
        );
        assert_eq!(
            b3_activity("Fabricação de motores. Venda no exterior.").as_deref(),
            Some("Fabricação de motores. Venda no exterior.")
        );
        assert_eq!(b3_activity("   "), None);
    }

    #[test]
    fn the_classification_splits_in_three_levels() {
        assert_eq!(
            b3_classification("Petróleo. Gás e Biocombustíveis / Petróleo. Gás e Biocombustíveis / Exploração. Refino e Distribuição"),
            Some(Classification {
                sector: Some("Petróleo, Gás e Biocombustíveis".into()),
                subsector: Some("Petróleo, Gás e Biocombustíveis".into()),
                segment: Some("Exploração, Refino e Distribuição".into()),
            })
        );
        assert_eq!(
            b3_classification(
                "Bens Industriais / Máquinas e Equipamentos / Motores . Compressores e Outros"
            )
            .and_then(|c| c.segment)
            .as_deref(),
            Some("Motores, Compressores e Outros")
        );
        assert_eq!(b3_classification(" / / "), None);
    }

    #[test]
    fn the_listing_segment_has_a_stable_code() {
        let code = |s: &str| listing_segment(s).map(|l| (l.code, l.label));
        assert_eq!(
            code("NOVO MERCADO"),
            Some(("novo_mercado", "Novo Mercado".into()))
        );
        assert_eq!(code("NÍVEL 2"), Some(("level_2", "Nível 2".into())));
        assert_eq!(code("Nivel 1"), Some(("level_1", "Nível 1".into())));
        // Como o GetDetail da B3 escreve de fato.
        assert_eq!(code("BOVESPA NIVEL 1"), Some(("level_1", "Nível 1".into())));
        assert_eq!(code("BOVESPA NIVEL 2"), Some(("level_2", "Nível 2".into())));
        assert_eq!(code("BOLSA"), Some(("basic", "Tradicional".into())));
        assert_eq!(
            code("BOVESPA MAIS NIVEL 2"),
            Some(("bovespa_mais_level_2", "Bovespa Mais Nível 2".into()))
        );
        assert_eq!(
            code("BOVESPA MAIS"),
            Some(("bovespa_mais", "Bovespa Mais".into()))
        );
        assert_eq!(code("TRADICIONAL"), Some(("basic", "Tradicional".into())));
        assert_eq!(
            code("BALCAO ORGANIZADO"),
            Some(("other", "Balcão organizado".into()))
        );
        assert_eq!(code("MERCADO X"), Some(("other", "Mercado X".into())));
        assert_eq!(code(""), None);
    }

    #[test]
    fn the_cvm_situation_is_summarised() {
        let s = situation;
        assert_eq!(
            s(Some("ATIVO"), Some("FASE OPERACIONAL")),
            Some("operational")
        );
        assert_eq!(
            s(Some("ATIVO"), Some("FASE PRÉ-OPERACIONAL")),
            Some("pre_operational")
        );
        assert_eq!(
            s(
                Some("ATIVO"),
                Some("EM RECUPERAÇÃO JUDICIAL OU EQUIVALENTE")
            ),
            Some("judicial_recovery")
        );
        assert_eq!(
            s(Some("ATIVO"), Some("EM RECUPERAÇÃO EXTRAJUDICIAL")),
            Some("extrajudicial_recovery")
        );
        assert_eq!(
            s(Some("ATIVO"), Some("LIQUIDAÇÃO EXTRAJUDICIAL")),
            Some("liquidation")
        );
        assert_eq!(s(Some("ATIVO"), Some("FALIDA")), Some("bankrupt"));
        assert_eq!(
            s(Some("CANCELADA"), Some("FASE OPERACIONAL")),
            Some("cancelled")
        );
        assert_eq!(
            s(Some("SUSPENSO(A) - DECISÃO ADM"), None),
            Some("suspended")
        );
        assert_eq!(s(Some("ATIVO"), Some("OUTRA COISA")), Some("other"));
        assert_eq!(s(None, None), None);
    }

    #[test]
    fn control_management_and_audience_have_codes() {
        let control = share_control("PRIVADO HOLDING").unwrap();
        assert_eq!((control.kind, control.holding), (Some("private"), true));
        assert_eq!(share_control("ESTATAL").unwrap().kind, Some("state"));
        assert_eq!(share_control("ESTRANGEIRO").unwrap().kind, Some("foreign"));
        assert_eq!(share_control(""), None);
        assert_eq!(management("Ativa").unwrap().code, "active");
        assert_eq!(management("Passiva").unwrap().code, "passive");
        assert_eq!(management("Outra").unwrap().code, "other");
        assert_eq!(audience("INVESTIDORES EM GERAL").unwrap().code, "general");
        assert_eq!(
            audience("Investidor Qualificado").unwrap().code,
            "qualified"
        );
        assert_eq!(
            audience("Investidor Profissional").unwrap().code,
            "professional"
        );
    }

    #[test]
    fn only_https_sites_with_a_valid_domain_pass() {
        assert_eq!(
            website("www.forteindustria.example.com/br").as_deref(),
            Some("https://www.forteindustria.example.com/br")
        );
        assert_eq!(
            website("http://Exemplo.test").as_deref(),
            Some("https://exemplo.test")
        );
        assert_eq!(
            website("https://exemplo.test/ri?x=1").as_deref(),
            Some("https://exemplo.test/ri?x=1")
        );
        for bad in [
            "",
            "exemplo",
            "javascript:alert(1)",
            "ftp://exemplo.test",
            "https://user@exemplo.test",
            "exemplo .test",
            "https://-x.test",
            "https://exemplo.123",
        ] {
            assert_eq!(website(bad), None, "{bad}");
        }
    }

    #[test]
    fn cnpj_dates_and_tickers() {
        assert_eq!(
            cnpj("12345678000190").as_deref(),
            Some("12.345.678/0001-90")
        );
        assert_eq!(
            cnpj("12.345.678/0001-90").as_deref(),
            Some("12.345.678/0001-90")
        );
        assert_eq!(cnpj("1234"), None);
        assert_eq!(date("20/04/2006"), Some(date!(2006 - 04 - 20)));
        assert_eq!(
            date("2007-01-04T00:00:00.000Z"),
            Some(date!(2007 - 01 - 04))
        );
        assert_eq!(date("01/01/0001"), None);
        assert!(share_ticker("FORT4"));
        assert!(share_ticker("FORT11"));
        assert!(!share_ticker("FORT12A"));
        assert!(!share_ticker("FORTA1"));
    }

    #[test]
    fn upper_case_becomes_a_sentence_and_names_get_title_case() {
        assert_eq!(
            sentence_case("FABRICAÇÃO DE MOTORES"),
            "Fabricação de motores"
        );
        assert_eq!(sentence_case("Já em frase"), "Já em frase");
        assert_eq!(title_case("BANCO DO EXEMPLO S.A."), "Banco do Exemplo S.a.");
    }
}
