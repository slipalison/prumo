//! As regras automáticas do questionário de ETF (`docs/questionario-etf.md`).
//!
//! Os ids são o contrato entre as frentes do ETF (não renomeie). Aqui ficam a
//! **idade** (`etf_age_min`: o primeiro pregão no Yahoo para o ETF dos EUA, a
//! constituição do fundo no registro da CVM para o da B3) e o **volume**
//! (`etf_volume_30d_min`, a COTAHIST da B3 e o volume do Yahoo × câmbio nos
//! EUA). As outras oito saem dos dados de ETF (registro, carteira e balancete
//! da CVM, preço × índice, N-CEN, N-PORT e Risk/Return da SEC), em
//! [`crate::domain::etf_metrics`] (`docs/dados-etf.md`). O BDR de ETF não tem
//! esses dados abertos: fica sem resposta, com o motivo.
//!
//! Os limiares vêm de `domain::questionnaire::limits`.

use time::Date;

use super::{full_years, AutoRule, EvidenceSource, Fact, Outcome, Reason, Unit};
use crate::domain::etf_metrics::{self, EtfData, Measure};
use crate::domain::fundamentals::{Figure, Gap};
use crate::domain::questionnaire::{limits, EtfVenue};

/// A data em que o ETF começou (o primeiro pregão no Yahoo, ou a constituição
/// do fundo no registro da CVM) e de onde ela veio.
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
    /// Os dados de ETF (`Store::etf_data_for`); `None` no BDR, que não os tem.
    pub metrics: Option<EtfData>,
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
        rule if etf_metrics::RULES.contains(&rule) => match &data.metrics {
            Some(metrics) => etf_metrics::answer(rule, metrics, today),
            None => Outcome::without_data(Reason::NoOpenData),
        },
        _ => Outcome::without_data(Reason::WrongKind),
    }
}

/// N4: negocia há pelo menos 3 anos. Nos EUA, o primeiro pregão no Yahoo; na
/// B3, a constituição do fundo no registro da CVM (a data do fundo, nunca a da
/// classe), com a mediana dos ETFs da B3 ao lado. O BDR não tem a data aberta.
fn age_rule(data: &IndexFundData, today: Date) -> Outcome {
    let Some(inception) = data.inception else {
        let reason = match (data.venue, &data.metrics) {
            (EtfVenue::Bdr, _) => Reason::NoOpenData,
            (EtfVenue::B3, Some(m)) if !m.identified => Reason::NotAnEtf,
            // A constituição vem do registro da CVM, pelo CNPJ do detalhe.
            (EtfVenue::B3, Some(m)) if m.cnpj_pending => Reason::EtfDataPending,
            _ => Reason::Pending,
        };
        return Outcome::without_data(reason);
    };
    let age = full_years(inception.date, today);
    let (since, years) = if inception.source == EvidenceSource::CvmFundRegistry {
        ("constituição do fundo", "anos desde a constituição")
    } else {
        ("primeiro pregão", "anos negociando")
    };
    let mut facts = vec![
        Fact::date(since, inception.date),
        Fact::number(years, age.into(), Unit::Years).key(),
    ];
    facts.extend(
        data.metrics
            .as_ref()
            .and_then(|m| m.median_fact(Measure::AgeYears)),
    );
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
    use crate::domain::etf_metrics::{Median, NetAssets, Venue};
    use rust_decimal::Decimal;
    use time::macros::date;

    fn data(venue: EtfVenue) -> IndexFundData {
        IndexFundData {
            venue,
            inception: None,
            volume_30: Figure::missing(Gap::InsufficientHistory),
            metrics: None,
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
        // ETF da B3 sem a data da CVM: buscando; fora da lista da B3: não é
        // ETF; BDR: sem dado aberto.
        let mut b3 = data(EtfVenue::B3);
        assert_eq!(age_rule(&b3, today).evidence.reason, Some(Reason::Pending));
        b3.metrics = Some(EtfData {
            identified: false,
            ..EtfData::empty(Venue::B3)
        });
        assert_eq!(age_rule(&b3, today).evidence.reason, Some(Reason::NotAnEtf));
        // Na lista da B3, sem o CNPJ do detalhe ainda: o dado está a caminho.
        b3.metrics = Some(EtfData {
            identified: true,
            cnpj_pending: true,
            ..EtfData::empty(Venue::B3)
        });
        assert_eq!(
            age_rule(&b3, today).evidence.reason,
            Some(Reason::EtfDataPending)
        );
        assert_eq!(
            age_rule(&data(EtfVenue::Bdr), today).evidence.reason,
            Some(Reason::NoOpenData)
        );
        // Pela constituição na CVM, com a mediana dos ETFs da B3.
        let metrics = b3.metrics.as_mut().unwrap();
        metrics.identified = true;
        metrics.medians.insert(
            Measure::AgeYears,
            Median {
                value: Decimal::new(15, 1),
                sample: 244,
                reference: None,
            },
        );
        b3.inception = Some(Inception {
            date: date!(2008 - 11 - 19),
            source: EvidenceSource::CvmFundRegistry,
        });
        let old = age_rule(&b3, today);
        assert_eq!(old.answer, Some(true));
        assert_eq!(old.evidence.source, EvidenceSource::CvmFundRegistry);
        assert_eq!(old.evidence.facts[0].label, "constituição do fundo");
        assert_eq!(old.evidence.facts[1].value, "18");
        assert_eq!(old.evidence.facts[2].value, "1.5");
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
    fn the_data_rules_answer_from_the_etf_data() {
        let today = date!(2026 - 12 - 02);
        // BDR: sem os dados abertos, cada regra diz o motivo.
        let bdr = data(EtfVenue::Bdr);
        for rule in etf_metrics::RULES {
            let outcome = answer(rule, &bdr, today);
            assert_eq!(outcome.answer, None, "{rule:?}");
            assert_eq!(outcome.evidence.reason, Some(Reason::NoOpenData));
        }
        // B3 com o patrimônio da CVM: a regra de dados responde.
        let mut b3 = data(EtfVenue::B3);
        b3.metrics = Some(EtfData {
            identified: true,
            net_assets: Some(NetAssets {
                value: Decimal::from(17_000_000_000_i64),
                on: date!(2026 - 11 - 28),
            }),
            ..EtfData::empty(Venue::B3)
        });
        let assets = answer(AutoRule::EtfNetAssetsMin, &b3, today);
        assert_eq!(assets.answer, Some(true));
        assert_eq!(assets.evidence.source, EvidenceSource::CvmFundRegistry);
        assert_eq!(
            answer(AutoRule::RoeAverage5yAbove10, &b3, today)
                .evidence
                .reason,
            Some(Reason::WrongKind)
        );
    }
}
