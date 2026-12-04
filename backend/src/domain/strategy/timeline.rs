//! O prazo e o aporte da renda **todo mês** com dois calendários (proposta
//! § 3.3, P4): a renda da carteira de hoje paga no calendário dela, e a renda
//! que o dinheiro novo compra paga no calendário da estratégia.
//!
//! ```text
//! velha[m] = velha[m−1]·(1 + g_m)                         média mensal da carteira de hoje
//! nova[m]  = nova[m−1]·(1 + g_m) + (A + ρ·(velha[m−1] + nova[m−1]))·y/12
//! pago[m]  = velha[m]·s0[mês(m)] + nova[m]·s1[mês(m)]     s0, s1 com média 1
//! chega no primeiro m em que min(pago[m … m+11]) ≥ M_m
//! ```
//!
//! `velha + nova` é exatamente a renda de `goal::simulate`; com `s1 = s0` a
//! série é a de `goal::measure_series` no piso (teste de propriedade). O
//! aporte para um prazo sai por busca binária no centavo sobre esta mesma
//! simulação, como `projection::need::required_contribution` faz com uma.

use crate::domain::income::YearMonth;
use crate::domain::objectives::{Eta, MAX_MONTHS};
use crate::domain::projection::goal::{
    arrived, ceiling, target_today, Measure, Premises, Start, TargetBasis,
};
use crate::domain::projection::income::Shape;
use crate::domain::projection::need::{NoContribution, Required, MAX_CONTRIBUTION_CENTS};
use crate::domain::projection::{monthly_rate, Scenario};

/// Os dois calendários, cada um com média 1 (peso de cada mês, janeiro a
/// dezembro).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Calendars {
    /// `s0`: o da carteira de hoje.
    pub portfolio: [f64; 12],
    /// `s1`: o do dinheiro novo na estratégia (`q[k]·12 ÷ y`).
    pub strategy: [f64; 12],
}

impl Calendars {
    /// Normaliza um calendário em reais para média 1; sem pagamento nenhum,
    /// o uniforme (quem não paga não tem calendário, e a conta zera pelo
    /// rendimento).
    pub fn weights(months: &[f64; 12]) -> [f64; 12] {
        Shape::from_months(*months).weights()
    }

    fn max_weight(&self) -> f64 {
        self.portfolio
            .iter()
            .chain(&self.strategy)
            .copied()
            .fold(0.0, f64::max)
    }
}

/// Um mês da simulação: as duas partes da renda média mensal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoParts {
    pub old: f64,
    pub new: f64,
}

/// `months + 1` estados: hoje e o fim de cada mês.
pub fn simulate_two(
    start_income: f64,
    premises: &Premises,
    scenario: Scenario,
    months: u32,
) -> Vec<TwoParts> {
    let growth = monthly_rate(premises.income_growth + scenario.shift(premises.spread));
    let yield_month = premises.income_yield.max(0.0) / 12.0;
    let contribution = premises.monthly_contribution.max(0.0);
    let mut state = TwoParts {
        old: start_income.max(0.0),
        new: 0.0,
    };
    let mut out = Vec::with_capacity(months as usize + 1);
    out.push(state);
    for _ in 0..months {
        let reinvested = if premises.reinvest {
            state.old + state.new
        } else {
            0.0
        };
        state = TwoParts {
            old: (state.old * (1.0 + growth)).max(0.0),
            new: (state.new * (1.0 + growth) + (contribution + reinvested) * yield_month).max(0.0),
        };
        out.push(state);
    }
    out
}

/// O piso de cada mês de `states`: o menor pago dos 12 seguintes (ele
/// inclusive). A série sai 11 meses mais curta.
pub fn floor_series(states: &[TwoParts], calendars: &Calendars, start: YearMonth) -> Vec<f64> {
    let paid: Vec<f64> = states
        .iter()
        .enumerate()
        .map(|(m, s)| {
            let month = usize::from(
                start
                    .shift(i32::try_from(m).unwrap_or(0))
                    .month
                    .clamp(1, 12),
            ) - 1;
            s.old * calendars.portfolio[month] + s.new * calendars.strategy[month]
        })
        .collect();
    paid.windows(12)
        .map(|w| w.iter().copied().fold(f64::INFINITY, f64::min))
        .collect()
}

/// O que a conta do piso precisa, junto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloorGoal {
    /// A renda média de hoje da carteira (`I0`).
    pub start_income: f64,
    /// A meta por mês.
    pub target: f64,
    pub calendars: Calendars,
    /// O mês de hoje.
    pub start: YearMonth,
}

fn arrives_within(
    goal: &FloorGoal,
    premises: &Premises,
    scenario: Scenario,
    basis: TargetBasis,
    months: u32,
) -> Option<u32> {
    let states = simulate_two(goal.start_income, premises, scenario, months + 11);
    floor_series(&states, &goal.calendars, goal.start)
        .iter()
        .take(months as usize + 1)
        .enumerate()
        .find(|(m, value)| {
            arrived(
                **value,
                goal.target,
                basis,
                premises.inflation,
                u32::try_from(*m).unwrap_or(u32::MAX),
            )
        })
        .map(|(m, _)| u32::try_from(m).unwrap_or(u32::MAX))
}

/// Os meses até o piso chegar à meta num cenário, com a mesma régua de
/// `goal::months_to`: `Unreachable` quando nem o teto da renda vezes o maior
/// peso chega (ou a conta não anda); `Beyond` quando chega depois de
/// [`MAX_MONTHS`].
pub fn months_to_floor(
    goal: &FloorGoal,
    premises: &Premises,
    scenario: Scenario,
    basis: TargetBasis,
) -> Eta {
    if goal.target <= 0.0 {
        return Eta::Reached;
    }
    if let Some(m) = arrives_within(goal, premises, scenario, basis, MAX_MONTHS) {
        return if m == 0 { Eta::Reached } else { Eta::In(m) };
    }
    let shrinking_target = basis == TargetBasis::Nominal && premises.inflation > 0.0;
    let start = Start {
        value: 0.0,
        monthly_income: goal.start_income,
    };
    let top = ceiling(start, Measure::IncomeAverage, premises, scenario)
        .map(|c| c * goal.calendars.max_weight());
    if !shrinking_target && top.is_some_and(|top| top < goal.target * (1.0 - 1e-12)) {
        return Eta::Unreachable;
    }
    let states = simulate_two(goal.start_income, premises, scenario, MAX_MONTHS + 11);
    let series = floor_series(&states, &goal.calendars, goal.start);
    let ratio = |m: u32, v: f64| v / target_today(goal.target, basis, premises.inflation, m);
    let first = series.first().map_or(0.0, |v| ratio(0, *v));
    let last = series
        .get(MAX_MONTHS as usize)
        .map_or(first, |v| ratio(MAX_MONTHS, *v));
    if last <= first + 1e-9 {
        Eta::Unreachable
    } else {
        Eta::Beyond
    }
}

fn cents(value: f64) -> i64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    (value * 100.0).round().min(MAX_CONTRIBUTION_CENTS as f64) as i64
}

/// O menor aporte por mês (reais de hoje) com que o piso chega até `months`
/// meses. As regras de `need::required_contribution`, com dois calendários.
pub fn required_floor_contribution(
    goal: &FloorGoal,
    premises: &Premises,
    scenario: Scenario,
    basis: TargetBasis,
    months: u32,
) -> Result<Required, NoContribution> {
    let premise_cents = cents(premises.monthly_contribution);
    let reaches = |amount: i64| {
        let with = Premises {
            monthly_contribution: amount as f64 / 100.0,
            ..*premises
        };
        goal.target <= 0.0 || arrives_within(goal, &with, scenario, basis, months).is_some()
    };
    let answer = |amount: i64| Required {
        amount: rust_decimal::Decimal::new(amount, 2),
        already_enough: amount <= premise_cents,
    };
    if reaches(0) {
        return Ok(answer(0));
    }
    if months == 0 {
        return Err(NoContribution::OutOfReach);
    }
    if premises.income_yield <= 0.0 {
        return Err(NoContribution::NoYield);
    }
    // Um mês em que nem a carteira nem a estratégia pagam nunca sai do zero.
    let uncovered =
        (0..12).any(|k| goal.calendars.portfolio[k] <= 0.0 && goal.calendars.strategy[k] <= 0.0);
    if uncovered || goal.calendars.strategy.iter().all(|w| *w <= 0.0) {
        return Err(NoContribution::UncoveredMonth);
    }
    let (mut low, mut high) = (0_i64, 100_i64);
    while !reaches(high) {
        if high >= MAX_CONTRIBUTION_CENTS {
            return Err(NoContribution::OutOfReach);
        }
        low = high;
        high = high.saturating_mul(2).min(MAX_CONTRIBUTION_CENTS);
    }
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if reaches(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Ok(answer(high))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::projection::goal::{measure_series, simulate};

    const MONTHS: [f64; 12] = [
        176.0, 176.0, 270.5, 836.0, 506.0, 270.5, 176.0, 726.0, 270.5, 176.0, 396.0, 710.5,
    ];

    fn premises(reinvest: bool) -> Premises {
        Premises {
            monthly_contribution: 1500.0,
            real_return: 0.05,
            inflation: 0.0425,
            reinvest,
            income_growth: 0.0,
            income_yield: 0.096,
            spread: 0.02,
        }
    }

    fn goal(strategy: [f64; 12]) -> FloorGoal {
        FloorGoal {
            start_income: MONTHS.iter().sum::<f64>() / 12.0,
            target: 500.0,
            calendars: Calendars {
                portfolio: Calendars::weights(&MONTHS),
                strategy,
            },
            start: YearMonth {
                year: 2026,
                month: 12,
            },
        }
    }

    #[test]
    fn floor_timeline_uses_two_calendars() {
        let fii = goal([1.0; 12]);
        assert_eq!(
            months_to_floor(&fii, &premises(true), Scenario::Base, TargetBasis::Today),
            Eta::In(20)
        );
        assert_eq!(
            months_to_floor(&fii, &premises(false), Scenario::Base, TargetBasis::Today),
            Eta::In(27)
        );
        // Com um calendário só (o dinheiro novo pagando como a carteira), o
        // modelo de hoje: 39 meses. O § 3.7 diz 41 porque `exemplos.py` olha
        // o piso do próprio mês; a régua do Prumo (`goal::measure_series`) é
        // o menor dos 12 meses seguintes, e a renda subindo chega antes.
        let one = goal(Calendars::weights(&MONTHS));
        assert_eq!(
            months_to_floor(&one, &premises(true), Scenario::Base, TargetBasis::Today),
            Eta::In(39)
        );
    }

    #[test]
    fn the_floor_contribution_is_the_least_that_arrives() {
        let fii = goal([1.0; 12]);
        let p = premises(true);
        let need =
            required_floor_contribution(&fii, &p, Scenario::Base, TargetBasis::Today, 20).unwrap();
        assert!(need.already_enough);
        let with = |amount: rust_decimal::Decimal| Premises {
            monthly_contribution: rust_decimal::prelude::ToPrimitive::to_f64(&amount).unwrap(),
            ..p
        };
        let eta = |amount| months_to_floor(&fii, &with(amount), Scenario::Base, TargetBasis::Today);
        assert!(matches!(eta(need.amount), Eta::In(m) if m <= 20));
        assert!(
            matches!(eta(need.amount - rust_decimal::Decimal::new(1, 2)), Eta::In(m) if m > 20)
        );
        // Sem rendimento, nada compra renda.
        let none = Premises {
            income_yield: 0.0,
            ..p
        };
        assert_eq!(
            required_floor_contribution(&fii, &none, Scenario::Base, TargetBasis::Today, 20),
            Err(NoContribution::NoYield)
        );
        // A estratégia que só paga em maio e novembro não cobre os meses fracos.
        let mut semi = [0.0; 12];
        semi[4] = 6.0;
        semi[10] = 6.0;
        let mut empty = goal(semi);
        empty.calendars.portfolio[0] = 0.0;
        assert_eq!(
            required_floor_contribution(&empty, &p, Scenario::Base, TargetBasis::Today, 20),
            Err(NoContribution::UncoveredMonth)
        );
        assert_eq!(
            months_to_floor(&empty, &p, Scenario::Base, TargetBasis::Today),
            Eta::Unreachable
        );
    }

    #[test]
    fn weights_have_mean_one() {
        let w = Calendars::weights(&MONTHS);
        assert!((w.iter().sum::<f64>() - 12.0).abs() < 1e-9);
        assert_eq!(Calendars::weights(&[0.0; 12]), [1.0; 12]);
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(200))]

            /// Com `s1 = s0`, a série é a do piso de hoje.
            #[test]
            fn one_calendar_is_the_floor_of_today(
                months in prop::collection::vec(0.0f64..1000.0, 12),
                income in 0.0f64..5000.0,
                contribution in 0.0f64..5000.0,
                y in 0.0f64..0.15,
                reinvest in any::<bool>(),
                start_month in 1u8..=12,
            ) {
                let months: [f64; 12] = std::array::from_fn(|k| months[k]);
                let w = Calendars::weights(&months);
                let p = Premises { monthly_contribution: contribution, income_yield: y, reinvest, ..premises(true) };
                let start = YearMonth { year: 2026, month: start_month };
                let two = floor_series(&simulate_two(income, &p, Scenario::Base, 60), &Calendars { portfolio: w, strategy: w }, start);
                let shape = Shape::from_months(months);
                let one = measure_series(&simulate(Start { value: 0.0, monthly_income: income }, &p, Scenario::Base, 60), Measure::IncomeFloor { shape, start });
                prop_assert_eq!(two.len(), one.len());
                for (a, b) in two.iter().zip(&one) {
                    prop_assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} != {b}");
                }
            }

            /// Mais aporte nunca atrasa o piso.
            #[test]
            fn a_bigger_contribution_never_delays_the_floor(
                a in 0.0f64..5000.0, extra in 0.0f64..5000.0, reinvest in any::<bool>(),
            ) {
                let g = goal([1.0; 12]);
                let eta = |c: f64| months_to_floor(&g, &Premises { monthly_contribution: c, reinvest, ..premises(true) }, Scenario::Base, TargetBasis::Today);
                let rank = |e: Eta| match e { Eta::Reached => 0, Eta::In(m) => m, Eta::Beyond => MAX_MONTHS + 1, Eta::Unreachable => MAX_MONTHS + 2 };
                prop_assert!(rank(eta(a + extra)) <= rank(eta(a)));
            }
        }
    }
}
