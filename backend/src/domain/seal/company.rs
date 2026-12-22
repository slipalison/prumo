//! Os critérios da companhia: lucro, dívida líquida sobre o EBITDA e tag along.

use std::collections::BTreeSet;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use time::Date;

use super::facts::{
    CompanyFacts, DebtExemption, Exercise, Governance, GovernanceLevel, ShareType, DEBT_WINDOW,
    PROFIT_WINDOW,
};
use super::limits::{Limits, Pair};
use super::{
    Criterion, CriterionLimits, CriterionReading, Listing, Note, Reason, SealFact, SealSource,
    SealUnit, State,
};
use crate::domain::auto_answers::{full_years, Period, MAX_FILING_AGE_YEARS};

/// Anos em bolsa que passam de qualquer limite: o estado que sairia se o tempo
/// em bolsa não contasse.
const LONG_LISTED: i32 = 1000;
/// O tag along que o Novo Mercado e o Nível 2 garantem, em percentual.
const FULL_TAG_ALONG: i64 = 100;
/// O mínimo da lei para a ação ON (Lei 6.404/1976, art. 254-A).
const LEGAL_TAG_ALONG: i64 = 80;

/// Os `length` últimos exercícios guardados.
fn window(c: &CompanyFacts, length: usize) -> &[Exercise] {
    let from = c.exercises.len().saturating_sub(length);
    &c.exercises[from..]
}

fn period(years: &[Exercise]) -> Option<Period> {
    Period::years(years.first()?.year, years.last()?.year)
}

/// A companhia parou de entregar: o exercício mais novo é velho demais.
fn stale(years: &[Exercise], today: Date) -> bool {
    years
        .last()
        .is_some_and(|y| y.year < today.year() - MAX_FILING_AGE_YEARS)
}

// --------------------------------------------------------------- lucro --

/// O que se sabe dos exercícios da janela.
#[derive(Debug, Clone, Copy, Default)]
struct ProfitYears {
    profits: u32,
    losses: u32,
    /// Entregues, sem o número.
    blank: u32,
    /// Sem documento na CVM.
    absent: u32,
}

impl ProfitYears {
    fn of(years: &[Exercise]) -> Self {
        let mut out = Self::default();
        for year in years {
            let slot = match (year.filed, year.net_income) {
                (false, _) => &mut out.absent,
                (true, None) => &mut out.blank,
                (true, Some(v)) if v > Decimal::ZERO => &mut out.profits,
                (true, Some(_)) => &mut out.losses,
            };
            *slot += 1;
        }
        out
    }

    /// Cada mundo possível com o que falta: quantos anos com lucro na janela, e
    /// se houve lucro em todos os exercícios que a CVM tem.
    fn worlds(self) -> impl Iterator<Item = (u32, bool)> {
        (0..=self.blank).flat_map(move |filed| {
            (0..=self.absent).map(move |unfiled| {
                (
                    self.profits + filed + unfiled,
                    self.losses == 0 && filed == self.blank,
                )
            })
        })
    }
}

/// Os quatro limites do lucro.
struct ProfitRule {
    years: Pair,
    listed: Pair,
}

impl ProfitRule {
    /// O estado num mundo: `all`, lucro em todos os exercícios que a CVM tem.
    fn state(&self, profits: u32, all: bool, listed: i32) -> State {
        let listed = self.listed.state(Decimal::from(listed));
        let years = self.years.state(Decimal::from(profits));
        match (years, listed) {
            (_, State::Unmet) => State::Unmet,
            (State::Met, State::Met) => State::Met,
            (State::Unmet, _) if !all => State::Unmet,
            _ => State::Caution,
        }
    }

    /// Os estados possíveis com o que se sabe, para cada tempo em bolsa.
    fn states(&self, years: ProfitYears, listed: &[i32]) -> BTreeSet<State> {
        listed
            .iter()
            .flat_map(|l| {
                years
                    .worlds()
                    .map(|(profits, all)| self.state(profits, all, *l))
            })
            .collect()
    }

    /// Os tempos em bolsa possíveis: o conhecido; sem ele (ou só com o mínimo),
    /// o mínimo e cada limite acima dele, onde o estado muda.
    fn listed_candidates(&self, known: Option<i32>, at_least: bool) -> Vec<i32> {
        if let (Some(years), false) = (known, at_least) {
            return vec![years];
        }
        let floor = known.unwrap_or(0);
        let limit = |value: Decimal| value.to_i32().unwrap_or(floor);
        [floor, limit(self.listed.caution), limit(self.listed.met)]
            .into_iter()
            .filter(|years| *years >= floor)
            .collect()
    }

    /// O que falta para responder: o tempo em bolsa, quando os exercícios já
    /// decidiriam com ele; senão, os exercícios.
    fn gap(&self, years: ProfitYears, listed: &[i32]) -> Reason {
        let settled = listed.iter().all(|l| self.states(years, &[*l]).len() == 1);
        match (settled, years.absent) {
            (true, _) => Reason::NoListingDate,
            (false, 0) => Reason::MissingFigure,
            (false, _) => Reason::InsufficientHistory,
        }
    }
}

/// Lucro dos controladores em cada exercício da janela, e há quantos anos em
/// bolsa.
pub(super) fn profit(c: &CompanyFacts, limits: &Limits, today: Date) -> CriterionReading {
    let window = window(c, PROFIT_WINDOW);
    let mut reading = CriterionReading::new(
        Criterion::Profit,
        SealUnit::Years,
        SealSource::CvmAnnual,
        limits,
    );
    let listed_pair = limits.listed();
    reading.limits = limits.pair(Criterion::Profit).map(|p| CriterionLimits {
        met: p.met,
        caution: p.caution,
        listed: Some((listed_pair.met, listed_pair.caution)),
    });
    let listing = Listing {
        years: c.listed.map(|l| full_years(l.since, today)),
        since: c.listed.map(|l| l.since),
    };
    reading.listing = Some(listing);
    reading.period = period(window);
    reading.facts = window
        .iter()
        .map(|y| SealFact::number(y.year.to_string(), y.net_income, SealUnit::Brl))
        .collect();
    if stale(window, today) {
        return reading.missing(Reason::StaleData);
    }
    let (Some(years_pair), false) = (limits.pair(Criterion::Profit), window.is_empty()) else {
        return reading.missing(Reason::InsufficientHistory);
    };
    let rule = ProfitRule {
        years: years_pair,
        listed: listed_pair,
    };
    let years = ProfitYears::of(window);
    let at_least = c.listed.is_some_and(|l| l.at_least);
    let listed = rule.listed_candidates(listing.years, at_least);
    let states = rule.states(years, &listed);
    match (states.first(), states.len()) {
        (Some(state), 1) => {
            if rule.states(years, &[LONG_LISTED]) != states {
                reading.note = Some(Note::RecentlyListed);
            }
            reading.answered(*state, Some(Decimal::from(years.profits)))
        }
        _ => {
            let reason = rule.gap(years, &listed);
            if reason == Reason::NoListingDate {
                // Só o mínimo não é a data.
                reading.listing = Some(Listing::default());
            }
            reading.missing(reason)
        }
    }
}

// -------------------------------------------------------------- dívida --

/// De que lado um exercício conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum YearDebt {
    Ratio(Decimal),
    /// EBITDA zero ou negativo com dívida líquida: não atende.
    Uncovered,
    /// EBITDA zero ou negativo com caixa líquido: atende.
    NetCash,
    /// Falta o número.
    Blank,
    /// Sem documento na CVM.
    Absent,
}

impl YearDebt {
    fn of(year: &Exercise) -> Self {
        match (
            year.filed,
            year.leverage,
            year.non_positive_ebitda,
            year.net_debt,
        ) {
            (false, ..) => YearDebt::Absent,
            (_, Some(ratio), ..) => YearDebt::Ratio(ratio),
            (_, None, true, Some(debt)) if debt > Decimal::ZERO => YearDebt::Uncovered,
            (_, None, true, Some(_)) => YearDebt::NetCash,
            _ => YearDebt::Blank,
        }
    }
}

/// O que decide a dívida.
struct DebtVerdict {
    state: State,
    year: i32,
    /// `None`: o ano que decide tem EBITDA zero ou negativo.
    ratio: Option<Decimal>,
}

/// O que os cinco exercícios dizem, ou o que falta. Um ano que não atende
/// decide mesmo com outro faltando.
fn debt_verdict(years: &[(i32, YearDebt)], pair: &Pair) -> Result<DebtVerdict, Reason> {
    let highest = years
        .iter()
        .filter_map(|(year, debt)| match debt {
            YearDebt::Ratio(ratio) => Some((*ratio, *year)),
            _ => None,
        })
        .max()
        .map(|(ratio, year)| DebtVerdict {
            state: pair.state(ratio),
            year,
            ratio: Some(ratio),
        });
    if let Some(verdict) = highest {
        if verdict.state == State::Unmet {
            return Ok(verdict);
        }
        return no_worse(years).map(|worse| worse.unwrap_or(verdict));
    }
    if let Some(worse) = no_worse(years)? {
        return Ok(worse);
    }
    newest(years, YearDebt::NetCash)
        .map(|year| DebtVerdict {
            state: State::Met,
            year,
            ratio: None,
        })
        .ok_or(Reason::InsufficientHistory)
}

/// O ano de EBITDA zero ou negativo com dívida, que não atende; sem ele, o que
/// falta (qualquer ano que falte pode ser um que não atende).
fn no_worse(years: &[(i32, YearDebt)]) -> Result<Option<DebtVerdict>, Reason> {
    if let Some(year) = newest(years, YearDebt::Uncovered) {
        return Ok(Some(DebtVerdict {
            state: State::Unmet,
            year,
            ratio: None,
        }));
    }
    if newest(years, YearDebt::Absent).is_some() {
        return Err(Reason::InsufficientHistory);
    }
    if newest(years, YearDebt::Blank).is_some() {
        return Err(Reason::MissingFigure);
    }
    Ok(None)
}

fn newest(years: &[(i32, YearDebt)], wanted: YearDebt) -> Option<i32> {
    years
        .iter()
        .rev()
        .find(|(_, debt)| *debt == wanted)
        .map(|(year, _)| *year)
}

/// A maior dívida líquida sobre o EBITDA dos cinco últimos exercícios.
pub(super) fn debt(c: &CompanyFacts, limits: &Limits, today: Date) -> CriterionReading {
    let window = window(c, DEBT_WINDOW);
    let mut reading = CriterionReading::new(
        Criterion::Debt,
        SealUnit::Multiple,
        SealSource::CvmAnnual,
        limits,
    );
    reading.period = period(window);
    if let Some(exemption) = c.debt_exemption {
        reading.state = State::NotApplicable;
        reading.reason = Some(match exemption {
            DebtExemption::Financial => Reason::FinancialTemplate,
            DebtExemption::Holding => Reason::Holding,
        });
        return reading;
    }
    let years: Vec<(i32, YearDebt)> = window.iter().map(|y| (y.year, YearDebt::of(y))).collect();
    let pair = limits.pair(Criterion::Debt).filter(|_| !years.is_empty());
    let verdict = match pair {
        _ if stale(window, today) => Err(Reason::StaleData),
        Some(pair) => debt_verdict(&years, &pair),
        None => Err(Reason::InsufficientHistory),
    };
    let decides = verdict.as_ref().ok().map(|v| v.year);
    reading.facts = window
        .iter()
        .map(|y| {
            SealFact::number(y.year.to_string(), y.leverage, SealUnit::Multiple)
                .keyed(decides == Some(y.year))
        })
        .collect();
    match verdict {
        Ok(verdict) => {
            reading.note = verdict.ratio.is_none().then_some(Note::NegativeEbitda);
            reading.answered(verdict.state, verdict.ratio)
        }
        Err(reason) => reading.missing(reason),
    }
}

// ----------------------------------------------------------- tag along --

/// O tag along que o papel garante, em percentual, e se é o mínimo da lei.
/// `None`: depende do estatuto.
fn guaranteed(g: &Governance) -> Option<(i64, Option<Note>)> {
    match (g.level, g.share) {
        (GovernanceLevel::NovoMercado | GovernanceLevel::Level2, _) => Some((FULL_TAG_ALONG, None)),
        (_, ShareType::Common) => Some((LEGAL_TAG_ALONG, Some(Note::LegalMinimum))),
        _ => None,
    }
}

/// O tag along pelo nível de governança do papel na B3.
pub(super) fn tag_along(c: &CompanyFacts, limits: &Limits) -> CriterionReading {
    let mut reading = CriterionReading::new(
        Criterion::TagAlong,
        SealUnit::Percent,
        SealSource::B3Governance,
        limits,
    );
    let known = c.governance.as_ref();
    reading.facts = vec![
        SealFact::code("governance", known.map(|g| g.level.as_str())).keyed(known.is_some()),
        SealFact::code("share_type", known.map(|g| g.share.as_str())),
    ];
    reading.period = known.and_then(|g| Period::day(g.seen_on));
    let Some(governance) = known else {
        return reading.missing(Reason::NoGovernanceData);
    };
    let pair = limits.pair(Criterion::TagAlong);
    match (guaranteed(governance), pair) {
        (Some((percent, note)), Some(pair)) => {
            let percent = Decimal::from(percent);
            reading.note = note;
            reading.answered(pair.state(percent), Some(percent))
        }
        _ => reading.missing(Reason::NoTagAlongData),
    }
}
