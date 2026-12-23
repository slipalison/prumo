//! O que um documento entregue diz ao lado do movimento de um papel: fato,
//! rotina ou consequência. Regra pura, a da pesquisa do movimento
//! (`docs/agenda.md`, "Fato, rotina e consequência"); a tela mostra o documento,
//! nunca que ele causou o movimento.

use super::{Document, DocumentCategory};
use crate::domain::fundamentals::fold;

/// O papel de um documento ao lado do movimento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Disclosure {
    /// A entrega de um resultado: press-release ou demonstrações, a primeira
    /// versão, não a tradução.
    Results,
    /// Fato relevante que não é rotina.
    Fact,
    /// Fato relevante de rotina: recompra, provento, dívida, plano de opções.
    RoutineFact,
    /// Esclarecimento que a CVM ou a B3 pediu, quase sempre sobre uma oscilação
    /// ou uma notícia: vem depois do movimento, é consequência dele.
    Clarification,
    /// O resto: comunicado, aviso, assembleia, tradução e reapresentação.
    Other,
}

impl Disclosure {
    /// O fato da regra: um resultado ou um fato relevante que não é rotina.
    pub fn is_fact(self) -> bool {
        matches!(self, Disclosure::Results | Disclosure::Fact)
    }
}

/// O que, no assunto (sem acento nem caixa), faz do fato relevante uma rotina.
/// A lista é a que a pesquisa mediu; mudar um termo pede medir de novo.
const ROUTINE: [&str; 16] = [
    "recompra",
    "aquisicao de acoes de emissao",
    "acoes de propria emissao",
    "juros sobre capital",
    "juros sobre o capital",
    "dividendo",
    "jcp",
    "provento",
    "formador de mercado",
    "calendario",
    "plano de outorga",
    "opcao de compra de acoes",
    "debenture",
    "notas promissorias",
    "letras financeiras",
    "certificados de recebiveis",
];

/// A sigla do certificado de recebíveis imobiliários: só como palavra ("crise"
/// não é rotina).
const ROUTINE_WORD: &str = "cri";

/// As marcas da tradução no assunto ("Versão em inglês", "English version").
const TRANSLATION: [&str; 2] = ["ingles", "english"];

/// O começo do tipo do esclarecimento, na CVM e no Fundos.NET.
const CLARIFICATION: &str = "esclarecimento";

fn routine(subject: &str) -> bool {
    ROUTINE.iter().any(|term| subject.contains(term))
        || subject
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == ROUTINE_WORD)
}

fn translated(subject: &str) -> bool {
    TRANSLATION.iter().any(|mark| subject.contains(mark))
}

/// O papel de `document` ao lado do movimento. Reapresentação (a versão 2 em
/// diante) não traz fato novo. Fato relevante sem assunto conta como fato: não há
/// como dizer que é rotina.
pub fn disclosure(document: &Document) -> Disclosure {
    let subject = document.subject.as_deref().map(fold).unwrap_or_default();
    let title = document.title.as_deref().map(fold).unwrap_or_default();
    let first = document.version <= 1;
    match document.category {
        DocumentCategory::Results if first && !translated(&subject) => Disclosure::Results,
        DocumentCategory::MaterialFact if first && routine(&subject) => Disclosure::RoutineFact,
        DocumentCategory::MaterialFact if first => Disclosure::Fact,
        DocumentCategory::MarketNotice if title.starts_with(CLARIFICATION) => {
            Disclosure::Clarification
        }
        DocumentCategory::Results
        | DocumentCategory::MaterialFact
        | DocumentCategory::MarketNotice
        | DocumentCategory::ShareholderNotice
        | DocumentCategory::Meeting
        | DocumentCategory::ManagementReport => Disclosure::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::agenda::DocumentSource;
    use time::macros::date;

    fn document(category: DocumentCategory, title: &str, subject: &str, version: i32) -> Document {
        let text = |t: &str| (!t.is_empty()).then(|| t.to_owned());
        Document {
            source: DocumentSource::CvmIpe,
            category,
            title: text(title),
            subject: text(subject),
            reference_date: None,
            delivered_on: date!(2026 - 12 - 18),
            version,
            url: None,
            filing: None,
        }
    }

    fn fact(subject: &str) -> Disclosure {
        disclosure(&document(DocumentCategory::MaterialFact, "", subject, 1))
    }

    #[test]
    fn a_result_is_the_first_version_in_portuguese() {
        let result = |title, subject, version| {
            disclosure(&document(
                DocumentCategory::Results,
                title,
                subject,
                version,
            ))
        };
        for (title, subject) in [
            ("Press-release", ""),
            ("Press-release", "Earnings release - 3T26"),
            ("Demonstrações Financeiras Anuais Completas", ""),
            (
                "Demonstrações Financeiras em Padrões Internacionais · Demonstrações Financeiras em IFRS",
                "Versão em Português",
            ),
        ] {
            assert_eq!(result(title, subject, 1), Disclosure::Results, "{subject}");
        }
        assert_eq!(
            result("Press-release", "Versão em INGLÊS", 1),
            Disclosure::Other
        );
        assert_eq!(
            result("Press-release", "3Q26 results (English version)", 1),
            Disclosure::Other
        );
        // A reapresentação não é entrega nova.
        assert_eq!(result("Press-release", "", 2), Disclosure::Other);
    }

    #[test]
    fn routine_material_facts_are_told_apart() {
        for subject in [
            "Programa de Recompra de Ações",
            "Aquisição de ações de emissão própria",
            "Negociação com ações de própria emissão",
            "Juros sobre Capital Próprio",
            "Declaração de juros sobre o capital próprio",
            "Pagamento de Dividendos",
            "JCP do 3T26",
            "Distribuição de proventos",
            "Contratação de formador de mercado",
            "Calendário de eventos",
            "Plano de Outorga de ações",
            "Opção de compra de ações",
            "9ª Emissão de Debêntures",
            "Emissão de Notas Promissórias",
            "Letras financeiras subordinadas",
            "Lastro de Certificados de Recebíveis do Agronegócio",
            "Aprovação da emissão de CRI",
            "Liquidação do CRI - série única",
        ] {
            assert_eq!(fact(subject), Disclosure::RoutineFact, "{subject}");
        }
        for subject in [
            "Aquisição de controle fictícia",
            "Pedido de recuperação judicial",
            "Medidas diante da crise hídrica",
            "Descrição do acordo",
            "Renúncia do diretor presidente",
            "",
        ] {
            assert_eq!(fact(subject), Disclosure::Fact, "{subject}");
        }
        let again = document(
            DocumentCategory::MaterialFact,
            "",
            "Aquisição de controle fictícia",
            2,
        );
        assert_eq!(disclosure(&again), Disclosure::Other);
    }

    #[test]
    fn a_clarification_is_a_consequence_not_a_fact() {
        let notice = |title, version| {
            disclosure(&document(
                DocumentCategory::MarketNotice,
                title,
                "Negociações atípicas de valores mobiliários",
                version,
            ))
        };
        // O nome de hoje e o de antes de 2018.
        for title in [
            "Esclarecimentos sobre questionamentos da CVM/B3",
            "Esclarecimentos Sobre Consultas CVM/BOVESPA",
        ] {
            assert_eq!(notice(title, 1), Disclosure::Clarification);
            assert_eq!(notice(title, 2), Disclosure::Clarification);
        }
        assert_eq!(
            notice("Outros Comunicados Não Considerados Fatos Relevantes", 1),
            Disclosure::Other
        );
        assert!(!Disclosure::Clarification.is_fact());
        assert!(!Disclosure::RoutineFact.is_fact());
        assert!(Disclosure::Results.is_fact() && Disclosure::Fact.is_fact());
    }

    #[test]
    fn the_rest_is_neither_a_fact_nor_a_routine_fact() {
        for category in [
            DocumentCategory::ShareholderNotice,
            DocumentCategory::Meeting,
            DocumentCategory::ManagementReport,
        ] {
            let rest = document(category, "Outros avisos", "Pagamento de dividendos", 1);
            assert_eq!(disclosure(&rest), Disclosure::Other);
        }
    }
}
