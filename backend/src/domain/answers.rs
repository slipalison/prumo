//! As respostas dadas à mão ao questionário (docs/api.md, "Respostas do
//! questionário"): quem deu (na tela ou um assistente pelo MCP), a nota curta
//! do assistente, o que muda numa gravação, a conta da frase da seção e o plano
//! de um "Desfazer". Sem banco: `store::answers` grava, `crate::answers`
//! junta.

use std::collections::HashMap;

use serde::Serialize;
use uuid::Uuid;

/// Tamanho máximo da nota que o assistente manda junto da resposta.
pub const NOTE_MAX: usize = 280;
/// Tamanho máximo do nome de um cliente do MCP (o que ele informa).
pub const CLIENT_NAME_MAX: usize = 100;
/// A chave dos clientes do MCP que o token do Access não identifica.
pub const UNKNOWN_CLIENT: &str = "unknown";

/// Quem deu a resposta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Na tela do Prumo.
    App,
    /// Um assistente de IA, pelo MCP.
    Mcp,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::App => "app",
            Origin::Mcp => "mcp",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "app" => Some(Origin::App),
            "mcp" => Some(Origin::Mcp),
            _ => None,
        }
    }
}

/// O que a mudança foi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Uma resposta dada (ou limpa) numa pergunta.
    Answer,
    /// Uma mudança desfeita (desfazer um `Undo` é o "Refazer").
    Undo,
    /// "Limpar todas as respostas" de um ativo.
    Clear,
    /// O ativo saiu da carteira: as respostas dele voltaram para o estudo.
    FromPortfolio,
    /// O ativo entrou na carteira levando as respostas de estudo.
    FromStudy,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Answer => "answer",
            Action::Undo => "undo",
            Action::Clear => "clear",
            Action::FromPortfolio => "from_portfolio",
            Action::FromStudy => "from_study",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "answer" => Some(Action::Answer),
            "undo" => Some(Action::Undo),
            "clear" => Some(Action::Clear),
            "from_portfolio" => Some(Action::FromPortfolio),
            "from_study" => Some(Action::FromStudy),
            _ => None,
        }
    }
}

/// O cliente do MCP que fez o pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    /// `oauth:<client_id>`, `service:<id>` ou [`UNKNOWN_CLIENT`].
    pub key: String,
    /// O nome que o próprio assistente informou (`None`: não informou).
    pub name: Option<String>,
}

/// Texto simples numa linha: sem caractere de controle (quebra de linha vira
/// espaço), espaços repetidos viram um, sem espaço nas pontas.
fn plain(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A nota do assistente como fica guardada: texto simples, até
/// [`NOTE_MAX`] caracteres; vazia vira `None`. Mais longa é recusada (cortar
/// mudaria o que o assistente disse).
pub fn clean_note(raw: &str) -> Result<Option<String>, String> {
    let text = plain(raw);
    if text.chars().count() > NOTE_MAX {
        return Err(format!(
            "A nota tem mais de {NOTE_MAX} caracteres; mande um motivo mais curto."
        ));
    }
    Ok((!text.is_empty()).then_some(text))
}

/// Texto de fora (o nome que o cliente informou, o nome de uma empresa) como
/// vai para o banco ou para o assistente: texto simples numa linha, cortado em
/// `max` caracteres; vazio vira `None`.
pub fn short_text(raw: &str, max: usize) -> Option<String> {
    let text: String = plain(raw).chars().take(max).collect();
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// O nome que o cliente informou, como fica guardado (até
/// [`CLIENT_NAME_MAX`] caracteres).
pub fn clean_client_name(raw: &str) -> Option<String> {
    short_text(raw, CLIENT_NAME_MAX)
}

/// A resposta pedida pelo assistente: `yes`, `no` ou `clear`.
pub fn parse_answer(text: &str) -> Option<Option<bool>> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" => Some(Some(true)),
        "no" => Some(Some(false)),
        "clear" => Some(None),
        _ => None,
    }
}

/// Uma resposta que muda numa gravação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub question_id: Uuid,
    pub before: Option<bool>,
    pub after: Option<bool>,
}

/// O que muda quando `requested` é gravado sobre `current`: a mesma resposta
/// de antes (ou limpar o que já está vazio) não é mudança. Pergunta repetida
/// no pedido: vale a última.
pub fn diff(current: &HashMap<Uuid, bool>, requested: &[(Uuid, Option<bool>)]) -> Vec<Change> {
    let mut last: Vec<(Uuid, Option<bool>)> = Vec::new();
    for (question, answer) in requested {
        match last.iter_mut().find(|(q, _)| q == question) {
            Some(entry) => entry.1 = *answer,
            None => last.push((*question, *answer)),
        }
    }
    last.into_iter()
        .filter_map(|(question_id, after)| {
            let before = current.get(&question_id).copied();
            (before != after).then_some(Change {
                question_id,
                before,
                after,
            })
        })
        .collect()
}

/// Uma pergunta do questionário, com a resposta da pessoa e a do dado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answered {
    pub mine: Option<bool>,
    pub auto: Option<bool>,
}

impl Answered {
    /// A que vale: a da pessoa vence a do dado.
    pub fn effective(self) -> Option<bool> {
        self.mine.or(self.auto)
    }
}

/// A conta da frase de "Seus critérios" ("12 de 20 perguntas respondidas (4
/// por você, 8 pelo dado): 9 sim e 3 não").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    pub total: u32,
    pub answered: u32,
    pub mine: u32,
    pub by_data: u32,
    pub yes: u32,
    pub no: u32,
    pub unanswered: u32,
}

impl Tally {
    pub fn of(questions: impl IntoIterator<Item = Answered>) -> Self {
        let mut tally = Tally::default();
        for q in questions {
            tally.total += 1;
            match (q.mine, q.effective()) {
                (Some(_), _) => tally.mine += 1,
                (None, Some(_)) => tally.by_data += 1,
                (None, None) => tally.unanswered += 1,
            }
            match q.effective() {
                Some(true) => tally.yes += 1,
                Some(false) => tally.no += 1,
                None => {}
            }
        }
        tally.answered = tally.mine + tally.by_data;
        tally
    }

    /// Sins − nãos das que valem.
    pub fn score(&self) -> i32 {
        i32::try_from(self.yes).unwrap_or(i32::MAX) - i32::try_from(self.no).unwrap_or(i32::MAX)
    }

    /// A nota completa possível com as que faltam: `[S − r, S + r]`.
    pub fn full_range(&self) -> (i32, i32) {
        let r = i32::try_from(self.unanswered).unwrap_or(i32::MAX);
        (
            self.score().saturating_sub(r),
            self.score().saturating_add(r),
        )
    }
}

/// Uma mudança que se pede para desfazer, com a resposta de agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UndoCandidate {
    pub event_id: Uuid,
    pub before: Option<bool>,
    pub after: Option<bool>,
    /// A resposta de agora no mesmo lugar (estudo ou ativo da carteira).
    pub current: Option<bool>,
    /// O lugar não existe mais (o ativo da carteira foi apagado).
    pub gone: bool,
    /// Um lote anterior já desfez esta mudança.
    pub undone: bool,
    /// Uma resposta do assistente mais nova, ainda não desfeita, mexeu na mesma
    /// pergunta do mesmo lugar: voltar esta passaria por cima dela (mesmo que a
    /// resposta de agora seja igual ao `after`, porque a pessoa voltou a ela).
    pub newer: bool,
}

/// O que fazer com cada mudança.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoStep {
    /// Volta ao `before`.
    Apply {
        event_id: Uuid,
        from: Option<bool>,
        to: Option<bool>,
    },
    /// A resposta mudou depois (ou o lugar sumiu, ou já foi desfeita, ou o
    /// assistente respondeu de novo depois): fica como está.
    Skip { event_id: Uuid },
}

/// O plano de um "Desfazer": só volta o que ainda está como a mudança deixou
/// e que nenhuma resposta do assistente mais nova e aberta tocou, para não
/// apagar uma resposta dada depois dela.
pub fn plan_undo(candidates: &[UndoCandidate]) -> Vec<UndoStep> {
    candidates
        .iter()
        .map(|c| {
            if c.undone || c.gone || c.newer || c.current != c.after {
                UndoStep::Skip {
                    event_id: c.event_id,
                }
            } else {
                UndoStep::Apply {
                    event_id: c.event_id,
                    from: c.after,
                    to: c.before,
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn codes_go_both_ways() {
        for origin in [Origin::App, Origin::Mcp] {
            assert_eq!(Origin::parse(origin.as_str()), Some(origin));
        }
        for action in [
            Action::Answer,
            Action::Undo,
            Action::Clear,
            Action::FromPortfolio,
            Action::FromStudy,
        ] {
            assert_eq!(Action::parse(action.as_str()), Some(action));
        }
        assert_eq!(Origin::parse("tela"), None);
        assert_eq!(Action::parse("redo"), None);
    }

    #[test]
    fn the_note_is_plain_text_up_to_280_characters() {
        assert_eq!(clean_note("   "), Ok(None));
        assert_eq!(
            clean_note("  ROE alto\n\tnos  últimos anos \u{7} "),
            Ok(Some("ROE alto nos últimos anos".to_owned()))
        );
        let long = "á".repeat(NOTE_MAX);
        assert_eq!(clean_note(&long), Ok(Some(long.clone())));
        assert!(clean_note(&format!("{long}b")).is_err());
    }

    #[test]
    fn the_client_name_is_cut_not_refused() {
        assert_eq!(clean_client_name(""), None);
        assert_eq!(clean_client_name(" Claude\n"), Some("Claude".to_owned()));
        let long = "x".repeat(CLIENT_NAME_MAX + 20);
        assert_eq!(
            clean_client_name(&long).map(|n| n.chars().count()),
            Some(CLIENT_NAME_MAX)
        );
    }

    #[test]
    fn the_assistant_answers_yes_no_or_clear() {
        assert_eq!(parse_answer("yes"), Some(Some(true)));
        assert_eq!(parse_answer(" NO "), Some(Some(false)));
        assert_eq!(parse_answer("clear"), Some(None));
        assert_eq!(parse_answer("sim"), None);
    }

    #[test]
    fn only_what_changes_is_a_change() {
        let current = HashMap::from([(id(1), true), (id(2), false)]);
        let changes = diff(
            &current,
            &[
                (id(1), Some(true)),  // igual: nada
                (id(2), None),        // limpa
                (id(3), None),        // já vazia: nada
                (id(4), Some(false)), // nova
                (id(4), Some(true)),  // repetida: vale a última
            ],
        );
        assert_eq!(
            changes,
            vec![
                Change {
                    question_id: id(2),
                    before: Some(false),
                    after: None
                },
                Change {
                    question_id: id(4),
                    before: None,
                    after: Some(true)
                },
            ]
        );
    }

    #[test]
    fn mine_wins_over_the_data_and_each_question_counts_once() {
        let tally = Tally::of([
            Answered {
                mine: Some(false),
                auto: Some(true),
            },
            Answered {
                mine: None,
                auto: Some(true),
            },
            Answered {
                mine: Some(true),
                auto: None,
            },
            Answered {
                mine: None,
                auto: None,
            },
        ]);
        assert_eq!(
            tally,
            Tally {
                total: 4,
                answered: 3,
                mine: 2,
                by_data: 1,
                yes: 2,
                no: 1,
                unanswered: 1,
            }
        );
        assert_eq!(tally.score(), 1);
        assert_eq!(tally.full_range(), (0, 2));
    }

    #[test]
    fn undo_only_reverts_what_is_still_as_the_change_left_it() {
        let candidate = |n, current, gone, undone| UndoCandidate {
            event_id: id(n),
            before: None,
            after: Some(true),
            current,
            gone,
            undone,
            newer: false,
        };
        let plan = plan_undo(&[
            candidate(1, Some(true), false, false),
            candidate(2, Some(false), false, false),
            candidate(3, Some(true), true, false),
            candidate(4, Some(true), false, true),
            // A resposta de agora é a desta mudança, mas o assistente respondeu
            // de novo depois (e a pessoa voltou a ela): fica.
            UndoCandidate {
                newer: true,
                ..candidate(5, Some(true), false, false)
            },
        ]);
        assert_eq!(
            plan,
            vec![
                UndoStep::Apply {
                    event_id: id(1),
                    from: Some(true),
                    to: None
                },
                UndoStep::Skip { event_id: id(2) },
                UndoStep::Skip { event_id: id(3) },
                UndoStep::Skip { event_id: id(4) },
                UndoStep::Skip { event_id: id(5) },
            ]
        );
    }
}
