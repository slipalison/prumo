//! "Seus critérios" (proposta § 4.3, `docs/estrategias.md`): a parte
//! calculável da nota de qualquer ativo, dentro ou fora da carteira, pelas
//! perguntas **da pessoa** ligadas a uma regra automática e pelo cache
//! `auto_answers` (por símbolo, igual para todo mundo). A conta é
//! `domain::strategy::basket::PartialScore`.
//!
//! Uma função só mede os dois lados ([`measure_answers`]): quem está na
//! carteira entra com as respostas automáticas que a leitura da carteira já
//! traz (as mesmas do cache, pelo mesmo símbolo); quem está fora, com as do
//! cache lidas aqui. Por isso o mesmo símbolo tem a mesma aderência dentro e
//! fora. A nota completa de quem está na carteira vai ao lado e só veta.

use std::collections::HashMap;

use rust_decimal::Decimal;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auto_answers::AutoAnswerView;
use crate::domain::asset_class::Checklist;
use crate::domain::auto_answers::{AutoRule, Outcome, Reason};
use crate::domain::market::Kind;
use crate::domain::questionnaire::Questionnaire;
use crate::domain::scoring::ScoreSource;
use crate::domain::strategy::basket::{placement, PartialScore, Placement};
use crate::service::AssetView;
use crate::store::auto_answers::CachedAnswer;
use crate::store::Question;

/// Uma pergunta da pessoa ligada a uma regra, com a resposta do dado.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedAnswer {
    pub question_id: Uuid,
    pub checklist: Checklist,
    /// O texto da pessoa.
    pub prompt: String,
    pub rule: AutoRule,
    pub answer: Option<bool>,
    pub reason: Option<Reason>,
    pub placement: Placement,
    /// `domain::auto_answers::Evidence` como o cache guarda.
    pub evidence: serde_json::Value,
    pub computed_at: Option<OffsetDateTime>,
}

/// A régua da pessoa aplicada a um ativo.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    pub questionnaire: Questionnaire,
    pub score: PartialScore,
    /// Na ordem das perguntas da pessoa.
    pub answers: Vec<LinkedAnswer>,
    /// Quantas perguntas o questionário dela tem (ligadas ou não).
    pub questions: u32,
    pub in_portfolio: bool,
    pub asset_id: Option<Uuid>,
    /// A nota completa: só de quem está na carteira e foi avaliado.
    pub full_score: Option<i32>,
    /// A nota completa é a manual (0 a 10), fora da escala sins − nãos.
    pub manual_score: bool,
    /// Perguntas ainda sem resposta (da pessoa ou do dado).
    pub unanswered: u32,
}

impl Measured {
    /// O intervalo da nota completa possível: `[S − r, S + r]` fora da
    /// carteira (ou na carteira sem avaliação), `[nota − r, nota + r]` na
    /// carteira; `None` com nota manual.
    pub fn full_range(&self) -> Option<(i32, i32)> {
        if self.manual_score {
            return None;
        }
        let r = i32::try_from(self.unanswered).unwrap_or(i32::MAX);
        Some(match self.full_score {
            Some(full) => (full.saturating_sub(r), full.saturating_add(r)),
            None => self.score.full_range(self.unanswered),
        })
    }
}

/// O questionário de um papel do universo da B3 (ação e unit: empresas; FII:
/// imóveis).
pub fn universe_questionnaire(kind: Kind) -> Questionnaire {
    match kind {
        Kind::Stock | Kind::Unit => Questionnaire::Stocks,
        Kind::Fund => Questionnaire::RealEstate,
    }
}

/// O código da régua que mediu (`stocks`, `real_estate`, `etf`).
pub fn scale_code(questionnaire: Questionnaire) -> &'static str {
    match questionnaire {
        Questionnaire::Stocks => "stocks",
        Questionnaire::RealEstate => "real_estate",
        Questionnaire::Etf { .. } => "etf",
    }
}

/// As perguntas da pessoa no questionário.
fn in_questionnaire(
    questions: &[Question],
    questionnaire: Questionnaire,
) -> impl Iterator<Item = &Question> {
    questions
        .iter()
        .filter(move |q| questionnaire.contains(q.checklist))
}

/// A regra ligada a uma pergunta, quando ela responde aquele checklist.
fn linked_rule(question: &Question) -> Option<AutoRule> {
    question
        .auto_rule
        .filter(|r| r.applies_to(question.checklist))
}

/// Quantas perguntas do questionário estão ligadas a uma regra (os
/// "critérios calculáveis" da pessoa).
pub fn linked_count(questions: &[Question], questionnaire: Questionnaire) -> u32 {
    let n = in_questionnaire(questions, questionnaire)
        .filter(|q| linked_rule(q).is_some())
        .count();
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn reason_of(evidence: &serde_json::Value) -> Option<Reason> {
    serde_json::from_value(evidence.get("reason")?.clone()).ok()
}

fn blank(reason: Reason) -> serde_json::Value {
    serde_json::to_value(Outcome::without_data(reason).evidence).unwrap_or(serde_json::Value::Null)
}

/// A parte calculável pelas respostas automáticas das perguntas ligadas
/// (`auto`, por id da pergunta; a que falta conta como "ainda não
/// calculada"). A mesma conta para quem está dentro e fora da carteira.
pub fn measure_answers(
    questions: &[Question],
    questionnaire: Questionnaire,
    auto: &HashMap<Uuid, AutoAnswerView>,
) -> (PartialScore, Vec<LinkedAnswer>) {
    let mut score = PartialScore::default();
    let mut answers = Vec::new();
    for q in in_questionnaire(questions, questionnaire) {
        let Some(rule) = linked_rule(q) else { continue };
        let (answer, evidence, computed_at) = match auto.get(&q.id) {
            Some(view) => (view.answer, view.evidence.clone(), view.computed_at),
            None => (None, blank(Reason::Pending), None),
        };
        let reason = if answer.is_some() {
            None
        } else {
            Some(reason_of(&evidence).unwrap_or(Reason::Pending))
        };
        score.add(rule, answer, reason);
        answers.push(LinkedAnswer {
            question_id: q.id,
            checklist: q.checklist,
            prompt: q.prompt.clone(),
            rule,
            answer,
            reason,
            placement: placement(answer, reason),
            evidence,
            computed_at,
        });
    }
    (score, answers)
}

/// As respostas do cache de um símbolo de fora da carteira, por pergunta
/// ligada (a mesma leitura que `AutoData::for_asset` faz para a carteira).
pub fn cached_answers(
    questions: &[Question],
    questionnaire: Questionnaire,
    symbol: &str,
    cache: &HashMap<(String, AutoRule), CachedAnswer>,
) -> HashMap<Uuid, AutoAnswerView> {
    in_questionnaire(questions, questionnaire)
        .filter_map(|q| {
            let rule = linked_rule(q)?;
            let view = match cache.get(&(symbol.to_owned(), rule)) {
                Some(cached) => AutoAnswerView {
                    rule,
                    answer: cached.answer,
                    evidence: cached.evidence.clone(),
                    computed_at: Some(cached.computed_at),
                },
                None => AutoAnswerView {
                    rule,
                    answer: None,
                    evidence: blank(Reason::Pending),
                    computed_at: None,
                },
            };
            Some((q.id, view))
        })
        .collect()
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A régua de um símbolo de fora da carteira.
pub fn measure_outside(
    questions: &[Question],
    questionnaire: Questionnaire,
    symbol: &str,
    cache: &HashMap<(String, AutoRule), CachedAnswer>,
) -> Measured {
    let auto = cached_answers(questions, questionnaire, symbol, cache);
    let (score, answers) = measure_answers(questions, questionnaire, &auto);
    let total = count(in_questionnaire(questions, questionnaire).count());
    Measured {
        questionnaire,
        score,
        answers,
        questions: total,
        in_portfolio: false,
        asset_id: None,
        full_score: None,
        manual_score: false,
        unanswered: total.saturating_sub(score.answered()),
    }
}

/// A régua de um ativo da carteira, com a nota completa ao lado; `None` sem
/// questionário (cripto, renda fixa).
pub fn measure_held(view: &AssetView, questions: &[Question]) -> Option<Measured> {
    let questionnaire = view.resolution.questionnaire?;
    let (score, answers) = measure_answers(questions, questionnaire, &view.auto_answers);
    let mine: Vec<&Question> = in_questionnaire(questions, questionnaire).collect();
    let answered = mine
        .iter()
        .filter(|q| {
            view.answers.contains_key(&q.id)
                || view
                    .auto_answers
                    .get(&q.id)
                    .is_some_and(|a| a.answer.is_some())
        })
        .count();
    let evaluated = view.score_source != ScoreSource::None;
    Some(Measured {
        questionnaire,
        score,
        answers,
        questions: count(mine.len()),
        in_portfolio: true,
        asset_id: Some(view.asset.id),
        full_score: evaluated.then_some(i32::from(view.score)),
        manual_score: view.score_source == ScoreSource::Manual,
        unanswered: count(mine.len().saturating_sub(answered)),
    })
}

/// Aderência e cobertura em %, duas casas.
pub fn percent(fraction: Option<Decimal>) -> Option<Decimal> {
    fraction.map(|f| (f * Decimal::ONE_HUNDRED).round_dp(2))
}
