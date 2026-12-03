//! As regras automáticas do questionário de ETF (`docs/questionario-etf.md`).
//!
//! Os ids são o contrato entre as frentes do ETF (não renomeie). Esta frente
//! calcula a **idade** (`etf_age_min`, o primeiro pregão no Yahoo para o ETF
//! dos EUA) e o **volume** (`etf_volume_30d_min`, a COTAHIST da B3 e o volume do
//! Yahoo × câmbio nos EUA). As outras ficam **sem resposta, com o motivo**
//! ([`Reason::EtfDataPending`]) até a frente de dados entregar os leitores
//! (registro e carteira da CVM, N-CEN, N-PORT e Risk/Return da SEC).
//!
//! Os limiares vêm de `domain::questionnaire::limits`.

use time::Date;

use super::{full_years, AutoRule, EvidenceSource, Fact, Outcome, Reason, Unit};
use crate::domain::fundamentals::{Figure, Gap};
use crate::domain::questionnaire::{limits, EtfVenue};

/// A data em que o ETF começou a negociar e de onde ela veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inception {
    pub date: Date,
    pub source: EvidenceSource,
}

/// O que se sabe de um ETF para as regras.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexFundData {
    pub venue: EtfVenue,
    /// O primeiro pregão (`None`: sem a data no Prumo).
    pub inception: Option<Inception>,
    /// Volume médio diário dos últimos 30 pregões, em reais (nos EUA, o
    /// volume em dólar × o câmbio do dia).
    pub volume_30: Figure,
}

impl IndexFundData {
    fn trading_source(&self) -> EvidenceSource {
        match self.venue {
            EtfVenue::Us => EvidenceSource::UsTrading,
            EtfVenue::B3 | EtfVenue::Bdr => EvidenceSource::B3Trading,
        }
    }
}

/// A resposta de uma regra de ETF.
pub fn answer(rule: AutoRule, data: &IndexFundData, today: Date) -> Outcome {
    match rule {
        AutoRule::EtfAgeMin => age_rule(data, today),
        AutoRule::EtfVolume30dMin => volume_rule(data),
        AutoRule::EtfFeeMax
        | AutoRule::EtfTracking12m
        | AutoRule::EtfNetAssetsMin
        | AutoRule::EtfHoldingsMin
        | AutoRule::EtfTopWeightMax
        | AutoRule::EtfTop10Max
        | AutoRule::EtfTurnoverMax
        | AutoRule::EtfGovernmentOnly => Outcome::without_data(Reason::EtfDataPending),
        _ => Outcome::without_data(Reason::WrongKind),
    }
}

/// N4: negocia há pelo menos 3 anos. No ETF da B3 a data vem do registro da
/// CVM (a frente de dados); até lá, sem resposta.
fn age_rule(data: &IndexFundData, today: Date) -> Outcome {
    let Some(inception) = data.inception else {
        let reason = match data.venue {
            EtfVenue::Us => Reason::Pending,
            EtfVenue::B3 | EtfVenue::Bdr => Reason::EtfDataPending,
        };
        return Outcome::without_data(reason);
    };
    let age = full_years(inception.date, today);
    let facts = vec![
        Fact::date("primeiro pregão", inception.date),
        Fact::number("anos negociando", age.into(), Unit::Years).key(),
    ];
    Outcome::yes_no(age >= limits::AGE_MIN_YEARS, inception.source, None, facts)
}

/// N5: volume médio dos últimos 30 pregões acima de R$ 1 milhão.
fn volume_rule(data: &IndexFundData) -> Outcome {
    let source = data.trading_source();
    match data.volume_30.value() {
        Some(v) => Outcome::yes_no(
            v > limits::VOLUME_MIN_BRL,
            source,
            None,
            vec![
                Fact::number("volume médio diário (30 pregões)", v.round_dp(0), Unit::Brl).key(),
                Fact::number("limiar", limits::VOLUME_MIN_BRL, Unit::Brl),
            ],
        ),
        None => {
            // O motivo diz o que falta: os 30 pregões, a sigla na COTAHIST ou o volume.
            let reason = match data.volume_30.gap() {
                Some(Gap::InsufficientHistory) => Reason::InsufficientHistory,
                Some(Gap::NoQuote) => Reason::NoQuote,
                _ => Reason::NoTradedValue,
            };
            Outcome::blank(reason, source, None, Vec::new())
        }
    }
}

/// As regras do questionário de ETF, na ordem das perguntas.
pub const RULES: [AutoRule; 10] = [
    AutoRule::EtfFeeMax,
    AutoRule::EtfTracking12m,
    AutoRule::EtfNetAssetsMin,
    AutoRule::EtfAgeMin,
    AutoRule::EtfVolume30dMin,
    AutoRule::EtfHoldingsMin,
    AutoRule::EtfTopWeightMax,
    AutoRule::EtfTop10Max,
    AutoRule::EtfTurnoverMax,
    AutoRule::EtfGovernmentOnly,
];

/// Se a regra é do questionário de ETF.
pub fn is_etf(rule: AutoRule) -> bool {
    RULES.contains(&rule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use time::macros::date;

    fn data(venue: EtfVenue) -> IndexFundData {
        IndexFundData {
            venue,
            inception: None,
            volume_30: Figure::missing(Gap::InsufficientHistory),
        }
    }

    #[test]
    fn the_age_counts_full_years_from_the_first_session() {
        let today = date!(2026 - 12 - 02);
        let mut d = data(EtfVenue::Us);
        assert_eq!(age_rule(&d, today).evidence.reason, Some(Reason::Pending));
        d.inception = Some(Inception {
            date: date!(2023 - 12 - 03),
            source: EvidenceSource::YahooChart,
        });
        let young = age_rule(&d, today);
        assert_eq!(young.answer, Some(false));
        assert_eq!(young.evidence.facts[1].value, "2");
        d.inception = Some(Inception {
            date: date!(2023 - 12 - 02),
            source: EvidenceSource::YahooChart,
        });
        assert_eq!(age_rule(&d, today).answer, Some(true));
        // ETF da B3 sem a data da CVM: sem resposta, dado ainda não disponível.
        assert_eq!(
            age_rule(&data(EtfVenue::B3), today).evidence.reason,
            Some(Reason::EtfDataPending)
        );
    }

    #[test]
    fn the_volume_must_pass_one_million_reais() {
        let mut d = data(EtfVenue::B3);
        assert_eq!(
            volume_rule(&d).evidence.reason,
            Some(Reason::InsufficientHistory)
        );
        d.volume_30 = Figure::missing(Gap::NoQuote);
        assert_eq!(volume_rule(&d).evidence.reason, Some(Reason::NoQuote));
        d.volume_30 = Figure::missing(Gap::NotReported);
        assert_eq!(volume_rule(&d).evidence.reason, Some(Reason::NoTradedValue));
        d.volume_30 = Figure::known(Decimal::from(1_000_000));
        assert_eq!(volume_rule(&d).answer, Some(false));
        d.volume_30 = Figure::known(Decimal::from(1_000_001));
        let yes = volume_rule(&d);
        assert_eq!(yes.answer, Some(true));
        assert_eq!(yes.evidence.source, EvidenceSource::B3Trading);
        assert_eq!(
            volume_rule(&data(EtfVenue::Us)).evidence.source,
            EvidenceSource::UsTrading
        );
    }

    #[test]
    fn the_rules_of_the_data_front_wait_with_the_reason() {
        let d = data(EtfVenue::B3);
        for rule in RULES {
            let outcome = answer(rule, &d, date!(2026 - 12 - 02));
            if !matches!(rule, AutoRule::EtfAgeMin | AutoRule::EtfVolume30dMin) {
                assert_eq!(outcome.answer, None, "{rule:?}");
                assert_eq!(outcome.evidence.reason, Some(Reason::EtfDataPending));
            }
        }
        assert_eq!(
            answer(AutoRule::RoeAverage5yAbove10, &d, date!(2026 - 12 - 02))
                .evidence
                .reason,
            Some(Reason::WrongKind)
        );
    }
}
