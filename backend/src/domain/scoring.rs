//! A nota de um ativo: de onde ela vem, quanto vale e quanto pesa no aporte.

use serde::Serialize;

use super::asset_class::Checklist;

/// Nota manual máxima aceita (a manual vai de 0 a 10).
pub const MAX_SCORE: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoreSource {
    Manual,
    Checklist,
    None,
}

/// A nota e a origem dela.
///
/// - `score_override` vence tudo (é a nota que a pessoa escolheu à mão, de 0 a
///   10);
/// - numa classe com checklist, cada "sim" soma 1 e cada "não" tira 1, **sem
///   piso**: vai de −N a +N (N = perguntas respondidas), como a pontuação
///   "sins − nãos" dos checklists de origem. Pergunta sem resposta não pesa;
/// - sem nenhum dos dois, o ativo nunca foi avaliado (`ScoreSource::None`, nota
///   0 por convenção): fica sem nota e fora do aporte. Nota 0 calculada não é
///   isso — ela recebe (ver [`weight`]).
pub fn score(
    score_override: Option<u8>,
    checklist: Option<Checklist>,
    answers: impl IntoIterator<Item = bool>,
) -> (i16, ScoreSource) {
    if let Some(manual) = score_override {
        return (i16::from(manual.min(MAX_SCORE)), ScoreSource::Manual);
    }
    if checklist.is_none() {
        return (0, ScoreSource::None);
    }
    let (mut yes, mut no, mut answered) = (0i64, 0i64, false);
    for answer in answers {
        answered = true;
        if answer {
            yes += 1;
        } else {
            no += 1;
        }
    }
    if !answered {
        return (0, ScoreSource::None);
    }
    let net = (yes - no).clamp(i64::from(i16::MIN), i64::from(i16::MAX));
    (
        i16::try_from(net).unwrap_or_default(),
        ScoreSource::Checklist,
    )
}

/// Quanto a nota pesa na fatia do ativo dentro da classe (`docs/alocacao.md`,
/// passo 4): nota ≥ 0 pesa `nota + 1` (nota 0 ainda recebe, com peso 1); nota
/// negativa pesa 0 e tira o ativo do aporte. `None` é o ativo nunca avaliado:
/// também fica fora.
pub fn weight(score: Option<i16>) -> u32 {
    match score {
        Some(s) if s >= 0 => u32::from(s.unsigned_abs()) + 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_score_wins_and_stays_between_zero_and_ten() {
        assert_eq!(
            score(Some(7), Some(Checklist::Stocks), [false, false]),
            (7, ScoreSource::Manual)
        );
        assert_eq!(score(Some(42), None, []), (10, ScoreSource::Manual));
        assert_eq!(score(Some(0), None, []), (0, ScoreSource::Manual));
    }

    #[test]
    fn checklist_score_is_yes_minus_no_without_a_floor() {
        assert_eq!(
            score(
                None,
                Some(Checklist::RealEstate),
                [true, true, true, true, true, false]
            ),
            (4, ScoreSource::Checklist)
        );
        assert_eq!(
            score(
                None,
                Some(Checklist::RealEstate),
                [false, true, false, true, true, false]
            ),
            (0, ScoreSource::Checklist)
        );
        assert_eq!(
            score(None, Some(Checklist::Stocks), [false, false]),
            (-2, ScoreSource::Checklist)
        );
        // Onze "não": −11, como na pontuação de origem.
        assert_eq!(
            score(None, Some(Checklist::Stocks), [false; 11]),
            (-11, ScoreSource::Checklist)
        );
    }

    #[test]
    fn no_answers_or_no_checklist_means_no_score() {
        assert_eq!(
            score(None, Some(Checklist::Stocks), []),
            (0, ScoreSource::None)
        );
        assert_eq!(score(None, None, [true, true]), (0, ScoreSource::None));
    }

    #[test]
    fn the_weight_is_score_plus_one_and_negative_or_unrated_weigh_nothing() {
        assert_eq!(weight(Some(10)), 11);
        assert_eq!(weight(Some(5)), 6);
        assert_eq!(weight(Some(0)), 1);
        assert_eq!(weight(Some(-1)), 0);
        assert_eq!(weight(Some(-11)), 0);
        assert_eq!(weight(None), 0);
    }
}
