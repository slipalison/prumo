//! O capital que leva um objetivo de renda à meta (proposta §§ 3.2, 3.3 e
//! 4.1): a conta fechada da média (`ΔK = 12·falta ÷ y`, a de
//! `projection::need`, a mesma dos objetivos), a do piso pelo calendário da
//! estratégia, e a busca
//! monótona quando a divisão do aporte muda com o valor (o balanceado e o
//! direcionado, em que o motor reparte diferente para cada `x`).
//!
//! Todo "quanto é preciso" arredonda **para cima** no centavo, para o número de
//! fato alcançar a meta.

use rust_decimal::Decimal;

pub use crate::domain::projection::need::{capital_for_average, ceil_cents};

/// Acima disto a busca desiste: "não fecha" (R$ 10^9).
pub const MAX_CAPITAL: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);

const CENT: Decimal = Decimal::from_parts(1, 0, 0, false, 2);
/// A folga de arredondamento da busca (R$ 10^-12): `1,20 ÷ 142` em `Decimal`
/// é uma dízima cortada na 28ª casa, e sem folga o capital que paga a meta
/// exata sairia um centavo acima da conta fechada.
const SLACK: Decimal = Decimal::from_parts(1, 0, 0, false, 12);

/// O que a renda "todo mês" pede (§ 3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorNeed {
    /// `x* = max_k (M − I[k]) ÷ q[k]` sobre os meses abaixo da meta; `None`
    /// quando algum mês abaixo não recebe nada da estratégia.
    pub capital: Option<Decimal>,
    /// Os meses (1 a 12) que mandam: os do máximo.
    pub binding_months: Vec<u8>,
    /// Meses abaixo da meta em que R$ 1 na estratégia não paga nada.
    pub uncovered_months: Vec<u8>,
}

/// O capital do piso com o calendário da carteira `income` (`I[k]`, reais por
/// mês) e o que R$ 1 na estratégia paga em cada mês (`q[k]`).
pub fn capital_for_floor(income: &[Decimal; 12], q: &[Decimal; 12], target: Decimal) -> FloorNeed {
    let mut best = Decimal::ZERO;
    let mut binding: Vec<u8> = Vec::new();
    let mut uncovered: Vec<u8> = Vec::new();
    for (k, (i, rate)) in income.iter().zip(q).enumerate() {
        let month = u8::try_from(k + 1).unwrap_or(12);
        if *i >= target {
            continue;
        }
        if *rate <= Decimal::ZERO {
            uncovered.push(month);
            continue;
        }
        let needed = ceil_cents((target - *i) / *rate);
        if needed > best {
            best = needed;
            binding = vec![month];
        } else if needed == best {
            binding.push(month);
        }
    }
    FloorNeed {
        capital: uncovered.is_empty().then_some(best),
        binding_months: if uncovered.is_empty() {
            binding
        } else {
            Vec::new()
        },
        uncovered_months: uncovered,
    }
}

/// O menor centavo `x` em `[0, MAX_CAPITAL]` com `reach(x) ≥ target`, para
/// `reach` não decrescente: dobra `x` até chegar, depois bisseção no centavo, e
/// confere o achado. `None` quando nem o teto chega.
pub fn solve_capital(reach: impl Fn(Decimal) -> Decimal, target: Decimal) -> Option<Decimal> {
    let reach = |x: Decimal| reach(x) + SLACK;
    if reach(Decimal::ZERO) >= target {
        return Some(Decimal::ZERO);
    }
    let mut high = Decimal::ONE_HUNDRED;
    while reach(high) < target {
        if high >= MAX_CAPITAL {
            return None;
        }
        high = (high * Decimal::TWO).min(MAX_CAPITAL);
    }
    // Em centavos inteiros: `low` não chega, `high` chega.
    let mut low: i64 = 0;
    let mut high_cents: i64 = (high / CENT).trunc().try_into().ok()?;
    let cents = |c: i64| Decimal::new(c, 2);
    while high_cents - low > 1 {
        let mid = low + (high_cents - low) / 2;
        if reach(cents(mid)) >= target {
            high_cents = mid;
        } else {
            low = mid;
        }
    }
    let found = cents(high_cents);
    (reach(found) >= target).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn capital_for_500_a_month_by_net_yield() {
        let k = |y| capital_for_average(dec!(500), y).unwrap();
        assert_eq!(k(dec!(9.6)), dec!(62500.00));
        assert_eq!(k(dec!(6)), dec!(100000.00));
        assert_eq!(k(dec!(5.475)), dec!(109589.05));
        assert_eq!(k(dec!(2.1)), dec!(285714.29));
    }

    #[test]
    fn missing_capital_uses_todays_capacity() {
        let k = |y| capital_for_average(dec!(500) - dec!(180), y).unwrap();
        assert_eq!(k(dec!(9.6)), dec!(40000.00));
        assert_eq!(k(dec!(6)), dec!(64000.00));
        assert_eq!(k(dec!(5.475)), dec!(70136.99));
        assert_eq!(k(dec!(2.1)), dec!(182857.15));
        assert_eq!(capital_for_average(dec!(0), dec!(1)), Some(dec!(0)));
        assert_eq!(capital_for_average(dec!(10), dec!(0)), None);
    }

    /// A carteira do § 3.3: o calendário de hoje e um FII que paga 0,8% ao
    /// mês.
    fn floor_portfolio() -> [Decimal; 12] {
        [
            dec!(176),
            dec!(176),
            dec!(270.5),
            dec!(836),
            dec!(506),
            dec!(270.5),
            dec!(176),
            dec!(726),
            dec!(270.5),
            dec!(176),
            dec!(396),
            dec!(710.5),
        ]
    }

    #[test]
    fn floor_capital_is_set_by_the_weakest_month() {
        let need = capital_for_floor(&floor_portfolio(), &[dec!(0.008); 12], dec!(500));
        assert_eq!(need.capital, Some(dec!(40500.00)));
        assert_eq!(need.binding_months, vec![1, 2, 7, 10]);
        assert!(need.uncovered_months.is_empty());
        // A média depois: a de hoje mais 0,8% de 40.500.
        let average: Decimal = floor_portfolio().iter().copied().sum::<Decimal>() / dec!(12);
        assert_eq!(
            (average + dec!(40500) * dec!(0.008)).round_dp(2),
            dec!(714.83)
        );
    }

    #[test]
    fn floor_is_unreachable_when_a_short_month_never_pays() {
        let mut q = [Decimal::ZERO; 12];
        q[4] = dec!(0.03);
        q[10] = dec!(0.03);
        let need = capital_for_floor(&floor_portfolio(), &q, dec!(500));
        assert_eq!(need.capital, None);
        assert_eq!(need.uncovered_months, vec![1, 2, 3, 6, 7, 9, 10]);
    }

    #[test]
    fn floor_with_a_mix() {
        let mut q = [dec!(0.7) * dec!(0.008); 12];
        q[4] += dec!(0.3) * dec!(0.03);
        q[10] += dec!(0.3) * dec!(0.03);
        let need = capital_for_floor(&floor_portfolio(), &q, dec!(500));
        assert_eq!(need.capital, Some(dec!(57857.15)));
        assert_eq!(need.binding_months[0], 1);
    }

    #[test]
    fn solving_finds_the_least_cent() {
        // Renda de hoje 180, 9,6% ao ano: 40.000,00 exatos.
        let reach = |x: Decimal| dec!(180) + x * dec!(0.096) / dec!(12);
        assert_eq!(solve_capital(reach, dec!(500)), Some(dec!(40000.00)));
        assert_eq!(solve_capital(reach, dec!(100)), Some(dec!(0)));
        assert_eq!(solve_capital(|_| dec!(1), dec!(2)), None);
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(300))]

            #[test]
            fn the_floor_capital_reaches_and_a_cent_less_does_not(
                income in prop::collection::vec(0u32..100_000, 12),
                q in prop::collection::vec(1u32..2_000, 12),
                target in 1u32..100_000,
            ) {
                let income: [Decimal; 12] = std::array::from_fn(|k| Decimal::new(i64::from(income[k]), 2));
                let q: [Decimal; 12] = std::array::from_fn(|k| Decimal::new(i64::from(q[k]), 5));
                let target = Decimal::new(i64::from(target), 2);
                let need = capital_for_floor(&income, &q, target);
                let x = need.capital.unwrap();
                let floor = |x: Decimal| (0..12).map(|k| income[k] + x * q[k]).min().unwrap();
                prop_assert!(floor(x) >= target);
                if x > Decimal::ZERO {
                    prop_assert!(floor(x - CENT) < target);
                }
                // Mais rendimento em todo mês nunca pede mais capital.
                let richer: [Decimal; 12] = std::array::from_fn(|k| q[k] * dec!(1.5));
                prop_assert!(capital_for_floor(&income, &richer, target).capital.unwrap() <= x);
            }

            #[test]
            fn solving_returns_the_least_cent_of_a_monotone_function(
                slope in 1u32..100_000, start in 0u32..100_000, target in 0u32..10_000_000,
            ) {
                let slope = Decimal::new(i64::from(slope), 6);
                let start = Decimal::new(i64::from(start), 2);
                let target = Decimal::new(i64::from(target), 2);
                let reach = |x: Decimal| start + x * slope;
                match solve_capital(reach, target) {
                    Some(x) => {
                        prop_assert!(reach(x) + SLACK >= target);
                        if x > Decimal::ZERO {
                            prop_assert!(reach(x - CENT) < target);
                        }
                    }
                    None => prop_assert!(reach(MAX_CAPITAL) + SLACK < target),
                }
            }
        }
    }
}
