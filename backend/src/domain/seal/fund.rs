//! Os critérios do FII de tijolo e do híbrido: vacância, imóveis e
//! alavancagem.

use rust_decimal::Decimal;
use time::Date;

use super::facts::{FundFacts, VacancyGap};
use super::limits::Limits;
use super::{Criterion, CriterionReading, Note, Reason, SealFact, SealSource, SealUnit, State};
use crate::domain::auto_answers::{too_old, Period, MAX_MONTHLY_AGE_DAYS, MAX_QUARTERLY_AGE_DAYS};
use crate::domain::fundamentals::RATIO_DP;

/// O informe `on` ainda vale hoje.
fn recent(on: Option<Date>, today: Date, max_days: i64) -> bool {
    on.is_some_and(|on| !too_old(on, today, max_days))
}

/// A vacância física do informe trimestral.
pub(super) fn vacancy(f: &FundFacts, limits: &Limits, today: Date) -> CriterionReading {
    let mut reading = CriterionReading::new(
        Criterion::Vacancy,
        SealUnit::Percent,
        SealSource::CvmFundQuarterly,
        limits,
    );
    reading.period = f.vacancy_on.and_then(Period::day);
    reading.facts =
        vec![SealFact::number("vacancy", f.vacancy_percent, SealUnit::Percent).keyed(true)];
    if !recent(f.vacancy_on, today, MAX_QUARTERLY_AGE_DAYS) {
        // O informe novo existe, mas ficou de fora por preenchimento errado.
        return reading.missing(if f.vacancy_skipped {
            Reason::Implausible
        } else {
            Reason::NoQuarterlyReport
        });
    }
    match (f.vacancy_percent, limits.pair(Criterion::Vacancy)) {
        (Some(percent), Some(pair)) => reading.answered(pair.state(percent), Some(percent)),
        _ => reading.missing(match f.vacancy_gap {
            Some(VacancyGap::Implausible) => Reason::Implausible,
            Some(VacancyGap::NoProperties) => Reason::NoProperties,
            None => Reason::NoQuarterlyReport,
        }),
    }
}

/// Quantos imóveis o informe trimestral lista (terreno não conta).
pub(super) fn properties(f: &FundFacts, limits: &Limits, today: Date) -> CriterionReading {
    let mut reading = CriterionReading::new(
        Criterion::Properties,
        SealUnit::Count,
        SealSource::CvmFundQuarterly,
        limits,
    );
    let count = f.properties.map(Decimal::from);
    reading.period = f.properties_on.and_then(Period::day);
    reading.facts = vec![SealFact::number("properties", count, SealUnit::Count).keyed(true)];
    if !recent(f.properties_on, today, MAX_QUARTERLY_AGE_DAYS) {
        return reading.missing(Reason::NoQuarterlyReport);
    }
    match (count, limits.pair(Criterion::Properties)) {
        // Fundo de tijolo sem imóvel na lista: os dele estão em empresas.
        (Some(count), _) if count.is_zero() => reading.missing(Reason::NoProperties),
        (Some(count), Some(pair)) => reading.answered(pair.state(count), Some(count)),
        _ => reading.missing(Reason::NoQuarterlyReport),
    }
}

/// As dívidas do fundo sobre o patrimônio, em percentual, sem e com "outros a
/// pagar".
struct Leverage {
    without: Decimal,
    /// `None`: o informe não traz a linha.
    with_other: Option<Decimal>,
}

/// Uma dívida negativa é erro de preenchimento: sem número.
fn valid(debt: Option<Decimal>) -> Option<Decimal> {
    debt.filter(|d| *d >= Decimal::ZERO)
}

/// `None`: falta uma das duas dívidas.
fn leverage_of(f: &FundFacts, net_assets: Decimal) -> Option<Leverage> {
    let percent = |debt: Decimal| {
        debt.checked_div(net_assets)
            .map(|share| (share.round_dp(RATIO_DP) * Decimal::ONE_HUNDRED).normalize())
    };
    let debt = valid(f.property_acquisition_debt)? + valid(f.securitized_receivables_debt)?;
    Some(Leverage {
        without: percent(debt)?,
        with_other: valid(f.other_payables).and_then(|other| percent(debt + other)),
    })
}

/// A alavancagem do balanço do informe mensal, medida sem e com "outros a
/// pagar": só responde se as duas dão o mesmo estado.
pub(super) fn leverage(f: &FundFacts, limits: &Limits, today: Date) -> CriterionReading {
    let mut reading = CriterionReading::new(
        Criterion::Leverage,
        SealUnit::Percent,
        SealSource::CvmFundMonthly,
        limits,
    );
    let net_assets = f.net_assets.filter(|n| *n > Decimal::ZERO);
    let measured = net_assets.and_then(|n| leverage_of(f, n));
    let without = measured.as_ref().map(|m| m.without);
    let with_other = measured.as_ref().and_then(|m| m.with_other);
    let other = valid(f.other_payables);
    reading.period = f.balance_on.and_then(Period::day);
    reading.facts = vec![
        SealFact::number("without_other_payables", without, SealUnit::Percent).keyed(true),
        SealFact::number("with_other_payables", with_other, SealUnit::Percent),
        SealFact::number("other_payables", other, SealUnit::Brl),
    ];
    if !recent(f.balance_on, today, MAX_MONTHLY_AGE_DAYS) {
        return reading.missing(Reason::NoMonthlyReport);
    }
    if net_assets.is_none() {
        return reading.missing(Reason::NoNetAssets);
    }
    let (Some(without), Some(pair)) = (without, limits.pair(Criterion::Leverage)) else {
        return reading.missing(Reason::NoMonthlyReport);
    };
    // Sem a linha, "outros a pagar" pode ser qualquer valor: o pior caso não
    // atende.
    let state = pair.state(without);
    let with_state = with_other.map_or(State::Unmet, |v| pair.state(v));
    if state != with_state {
        return reading.missing(Reason::DebtMayBeElsewhere);
    }
    let owed = other.is_some_and(|v| v > Decimal::ZERO);
    reading.note = owed.then_some(Note::OtherPayables);
    reading.answered(state, Some(without))
}
