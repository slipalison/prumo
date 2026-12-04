//! A distância da meta da carteira, antes e depois de um aporte (proposta
//! § 4.4, `docs/estrategias.md`).
//!
//! ```text
//! fatia_c = valor_c ÷ Σ valor        meta_c = bp_c ÷ Σ bp
//! D       = ½ · Σ_c |fatia_c − meta_c|      em p.p., de 0 a 100
//! ```
//!
//! É a "Soma" do painel de hoje (`docs/painel.md`): quanto da carteira teria de
//! mudar de lugar para todas as classes ficarem na meta. O "depois" é medido
//! sobre o que foi de fato investido (sem a sobra nem o troco).
//!
//! Três propriedades, provadas por teste de propriedade:
//!
//! - **P1.** O aporte pela meta da carteira sem sobra nunca afasta.
//! - **P2.** Direcionar a uma classe já na meta, ou acima, nunca aproxima.
//! - **P3.** Direcionar a uma classe abaixo da meta, sem passar do ponto de
//!   virada `x_v = (meta·V − valor) ÷ (1 − meta)`, nunca afasta.

use rust_decimal::Decimal;
use serde::Serialize;

use crate::domain::allocation::{class_index, Targets};
use crate::domain::analysis::contribution_to_grow;
use crate::domain::asset_class::AssetClass;

const HUNDRED: Decimal = Decimal::ONE_HUNDRED;

/// Abaixo disto (em p.p.) a distância "não muda".
pub const UNCHANGED_BELOW: Decimal = Decimal::from_parts(5, 0, 0, false, 2);

/// O valor de cada classe, na ordem de [`AssetClass::ALL`].
pub type ClassValues = [Decimal; 7];

/// O que o aporte faz com a distância.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Closer,
    Farther,
    Unchanged,
}

impl Verdict {
    /// `|ΔD| < 0,05 p.p.` não muda; `ΔD < 0` aproxima; `ΔD > 0` afasta.
    pub fn of(before: Decimal, after: Decimal) -> Self {
        let delta = after - before;
        if delta.abs() < UNCHANGED_BELOW {
            Verdict::Unchanged
        } else if delta < Decimal::ZERO {
            Verdict::Closer
        } else {
            Verdict::Farther
        }
    }
}

/// Quanto aporte nas outras classes traz de volta à meta quem ficou acima dela:
/// `max_c (valor_c ÷ meta_c − patrimônio)` sobre as classes acima da meta com
/// meta maior que zero. A classe acima da meta com meta zero não volta sem
/// vender: fica em `needs_selling`, fora da conta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackToTarget {
    pub amount: Decimal,
    pub needs_selling: Vec<AssetClass>,
}

/// O antes e o depois de um aporte na meta da carteira.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalEffect {
    pub distance_before: Decimal,
    pub distance_after: Decimal,
    pub verdict: Verdict,
    pub back_to_target_before: BackToTarget,
    pub back_to_target_after: BackToTarget,
}

/// A meta de cada classe em fração (`bp ÷ Σ bp`); `None` sem meta nenhuma.
fn shares_of_target(targets: Targets) -> Option<[Decimal; 7]> {
    let sum = targets.sum();
    if sum == 0 {
        return None;
    }
    let mut out = [Decimal::ZERO; 7];
    for class in AssetClass::ALL {
        out[class_index(class)] = Decimal::from(targets.get(class)) / Decimal::from(sum);
    }
    Some(out)
}

/// `D` em p.p. (sem arredondar; a tela mostra duas casas). `None` sem metas
/// por classe ou com a carteira vazia: não há distância para medir.
pub fn distance(values: &ClassValues, targets: Targets) -> Option<Decimal> {
    let target = shares_of_target(targets)?;
    let total: Decimal = values.iter().copied().sum();
    if total <= Decimal::ZERO {
        return None;
    }
    let sum: Decimal = values
        .iter()
        .zip(target)
        .map(|(value, meta)| (*value / total - meta).abs())
        .sum();
    Some((sum * HUNDRED / Decimal::TWO).min(HUNDRED))
}

/// Ver [`BackToTarget`]. Sem metas, ou com a carteira vazia, nada a trazer.
pub fn back_to_target(values: &ClassValues, targets: Targets) -> BackToTarget {
    let mut out = BackToTarget {
        amount: Decimal::ZERO,
        needs_selling: Vec::new(),
    };
    let Some(target) = shares_of_target(targets) else {
        return out;
    };
    let total: Decimal = values.iter().copied().sum();
    if total <= Decimal::ZERO {
        return out;
    }
    for class in AssetClass::ALL {
        let i = class_index(class);
        let (value, meta) = (values[i], target[i]);
        if value <= Decimal::ZERO || value / total <= meta {
            continue;
        }
        if meta.is_zero() {
            out.needs_selling.push(class);
        } else {
            out.amount = out.amount.max(value / meta - total);
        }
    }
    out
}

/// A distância antes e depois de somar `added` (o que foi de fato investido,
/// por classe) à carteira `before`. `None` sem metas ou com a carteira vazia
/// nos dois momentos.
pub fn effect(before: &ClassValues, added: &ClassValues, targets: Targets) -> Option<GoalEffect> {
    let mut after = *before;
    for (slot, plus) in after.iter_mut().zip(added) {
        *slot += *plus;
    }
    let distance_before = distance(before, targets).or_else(|| distance(&after, targets))?;
    let distance_after = distance(&after, targets)?;
    Some(GoalEffect {
        distance_before,
        distance_after,
        verdict: Verdict::of(distance_before, distance_after),
        back_to_target_before: back_to_target(before, targets),
        back_to_target_after: back_to_target(&after, targets),
    })
}

/// O ponto de virada de um direcionado a `class`: até quanto o aporte nela
/// ainda aproxima a carteira da meta (`contribution_to_grow`, a conta que leva
/// a fatia à meta). `None` quando a classe já está na meta ou acima (afasta
/// desde o primeiro real), sem meta, ou com meta de 100% (nunca passa).
pub fn turning_point(values: &ClassValues, targets: Targets, class: AssetClass) -> Option<Decimal> {
    let target = shares_of_target(targets)?;
    let meta = target[class_index(class)];
    let total: Decimal = values.iter().copied().sum();
    let value = values[class_index(class)];
    if meta.is_zero() || total <= Decimal::ZERO || value / total >= meta {
        return None;
    }
    contribution_to_grow(value, total, meta * HUNDRED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    /// A carteira do § 4.0: ações 40.000 (meta 35%), FIIs 22.000 (25%),
    /// internacionais 18.000 (20%), renda fixa 20.000 (20%).
    pub(crate) fn example() -> (ClassValues, Targets) {
        let mut values = [Decimal::ZERO; 7];
        values[class_index(AssetClass::BrStocks)] = dec!(40000);
        values[class_index(AssetClass::BrReits)] = dec!(22000);
        values[class_index(AssetClass::IntlStocks)] = dec!(18000);
        values[class_index(AssetClass::FixedIncome)] = dec!(20000);
        let mut targets = Targets::default();
        targets.set(AssetClass::BrStocks, 3500);
        targets.set(AssetClass::BrReits, 2500);
        targets.set(AssetClass::IntlStocks, 2000);
        targets.set(AssetClass::FixedIncome, 2000);
        (values, targets)
    }

    fn added(class: AssetClass, value: Decimal) -> ClassValues {
        let mut out = [Decimal::ZERO; 7];
        out[class_index(class)] = value;
        out
    }

    #[test]
    fn the_example_starts_five_points_away() {
        let (values, targets) = example();
        assert_eq!(distance(&values, targets).unwrap().round_dp(2), dec!(5.00));
        let back = back_to_target(&values, targets);
        assert_eq!(back.amount.round_dp(2), dec!(14285.71));
        assert!(back.needs_selling.is_empty());
        assert_eq!(
            turning_point(&values, targets, AssetClass::BrReits),
            Some(dec!(4000.00))
        );
        // Ações já estão acima da meta: afasta desde o primeiro real.
        assert_eq!(turning_point(&values, targets, AssetClass::BrStocks), None);
    }

    #[test]
    fn ten_thousand_in_reits_moves_away() {
        let (values, targets) = example();
        let e = effect(&values, &added(AssetClass::BrReits, dec!(10000)), targets).unwrap();
        assert_eq!(e.distance_after.round_dp(2), dec!(5.45));
        assert_eq!(e.verdict, Verdict::Farther);
        assert_eq!(e.back_to_target_after.amount.round_dp(2), dec!(18000.00));
        // Os mesmos 1.500 só em FIIs aproximam (estão antes da virada).
        let once = effect(&values, &added(AssetClass::BrReits, dec!(1500)), targets).unwrap();
        assert_eq!(once.distance_after.round_dp(2), dec!(4.41));
        assert_eq!(once.verdict, Verdict::Closer);
    }

    #[test]
    fn a_class_without_target_needs_selling() {
        let (mut values, targets) = example();
        values[class_index(AssetClass::Crypto)] = dec!(5000);
        let back = back_to_target(&values, targets);
        assert_eq!(back.needs_selling, vec![AssetClass::Crypto]);
        assert!(back.amount > Decimal::ZERO);
    }

    #[test]
    fn nothing_to_measure_without_targets_or_money() {
        let (values, _) = example();
        assert_eq!(distance(&values, Targets::default()), None);
        let (_, targets) = example();
        assert_eq!(distance(&[Decimal::ZERO; 7], targets), None);
        assert_eq!(
            back_to_target(&values, Targets::default()),
            BackToTarget {
                amount: Decimal::ZERO,
                needs_selling: Vec::new()
            }
        );
        assert_eq!(Verdict::of(dec!(5), dec!(5.04)), Verdict::Unchanged);
        assert_eq!(Verdict::of(dec!(5), dec!(5.05)), Verdict::Farther);
        assert_eq!(Verdict::of(dec!(5), dec!(4.95)), Verdict::Closer);
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        fn arb_values() -> impl Strategy<Value = ClassValues> {
            prop::collection::vec(prop::option::weighted(0.7, 1u32..1_000_000), 7).prop_map(|v| {
                let mut out = [Decimal::ZERO; 7];
                for (slot, cents) in out.iter_mut().zip(v) {
                    *slot = Decimal::new(i64::from(cents.unwrap_or(0)), 2);
                }
                out
            })
        }

        fn arb_targets() -> impl Strategy<Value = Targets> {
            prop::collection::vec(0u32..100, 7).prop_map(|weights| {
                let mut t = Targets::default();
                for (i, w) in weights.iter().enumerate() {
                    t.0[i] = *w * 100;
                }
                t
            })
        }

        const EPS: Decimal = Decimal::from_parts(1, 0, 0, false, 9);

        /// O aporte pela meta, contínuo: cada classe recebe na proporção do
        /// que falta nela em `N = V + x` (o motor sem cotas e com todas as
        /// classes elegíveis).
        fn balanced(values: &ClassValues, targets: Targets, amount: Decimal) -> ClassValues {
            let target = shares_of_target(targets).unwrap();
            let total: Decimal = values.iter().copied().sum::<Decimal>() + amount;
            let gaps: Vec<Decimal> = (0..7)
                .map(|i| (target[i] * total - values[i]).max(Decimal::ZERO))
                .collect();
            let sum: Decimal = gaps.iter().copied().sum();
            let mut out = [Decimal::ZERO; 7];
            if sum > Decimal::ZERO {
                for i in 0..7 {
                    out[i] = amount * gaps[i] / sum;
                }
            }
            out
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(400))]

            #[test]
            fn distance_is_between_zero_and_a_hundred(values in arb_values(), targets in arb_targets()) {
                if let Some(d) = distance(&values, targets) {
                    prop_assert!(d >= Decimal::ZERO && d <= HUNDRED, "{d}");
                    let back = back_to_target(&values, targets);
                    // Zero só com toda classe na meta; aporte de volta zero só
                    // com nenhuma acima.
                    let total: Decimal = values.iter().copied().sum();
                    let target = shares_of_target(targets).unwrap();
                    let above = (0..7).any(|i| values[i] / total > target[i]);
                    prop_assert_eq!(back.amount.is_zero() && back.needs_selling.is_empty(), !above);
                    if d.is_zero() {
                        prop_assert!(!above);
                    }
                    if !above {
                        prop_assert!(d < EPS, "todas na meta e D = {d}");
                    }
                }
            }

            /// P1: o balanceado sem sobra nunca afasta.
            #[test]
            fn balanced_without_leftover_never_moves_away(
                values in arb_values(), targets in arb_targets(), amount_cents in 1u32..100_000_000,
            ) {
                prop_assume!(targets.sum() > 0);
                let amount = Decimal::new(i64::from(amount_cents), 2);
                let plus = balanced(&values, targets, amount);
                if let Some(e) = effect(&values, &plus, targets) {
                    prop_assert!(e.distance_after <= e.distance_before + EPS, "{} > {}", e.distance_after, e.distance_before);
                }
            }

            /// P2: direcionar a uma classe na meta ou acima nunca aproxima.
            #[test]
            fn directing_to_a_class_at_or_above_target_never_gets_closer(
                values in arb_values(), targets in arb_targets(), class in 0usize..7, amount_cents in 1u32..100_000_000,
            ) {
                let total: Decimal = values.iter().copied().sum();
                prop_assume!(targets.sum() > 0 && total > Decimal::ZERO);
                let target = shares_of_target(targets).unwrap();
                prop_assume!(values[class] / total >= target[class]);
                let class = AssetClass::ALL[class];
                let e = effect(&values, &added(class, Decimal::new(i64::from(amount_cents), 2)), targets).unwrap();
                prop_assert!(e.distance_after + EPS >= e.distance_before, "{} < {}", e.distance_after, e.distance_before);
            }

            /// P3: direcionar a uma classe abaixo da meta, até a virada, nunca afasta.
            #[test]
            fn directing_below_target_up_to_the_turning_point_never_moves_away(
                values in arb_values(), targets in arb_targets(), class in 0usize..7, fraction in 0u32..=1000,
            ) {
                let class = AssetClass::ALL[class];
                let Some(turn) = turning_point(&values, targets, class) else { return Ok(()); };
                // A virada arredonda para cima no centavo: um centavo de folga.
                let amount = ((turn - dec!(0.01)).max(Decimal::ZERO) * Decimal::from(fraction) / dec!(1000)).round_dp(2);
                let e = effect(&values, &added(class, amount), targets).unwrap();
                prop_assert!(e.distance_after <= e.distance_before + EPS, "{} > {}", e.distance_after, e.distance_before);
            }
        }
    }
}
