//! A fatia de cada classe e de cada ativo no fim de cada mês, e a meta que
//! valia em cada um. Regra pura; o método está em `docs/painel.md`
//! ("Distância da meta ao longo do tempo").
//!
//! A foto diária (`portfolio_snapshots.positions`) guarda, por posição, o ativo,
//! a quantidade e o preço em reais do dia, e não a classe: a classe vem do
//! cadastro de hoje. Posição de um ativo que já não está no cadastro sai da
//! conta (da fatia e do total), porque não há classe a que somá-la.

use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;
use time::Date;
use uuid::Uuid;

use super::allocation::Targets;
use super::asset_class::AssetClass;
use super::performance::Position;

/// Casas do percentual (0,1234%).
const PERCENT_DP: u32 = 4;

/// Uma versão das metas: o conjunto das sete classes e o dia em que passou a valer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoalVersion {
    pub from: Date,
    pub targets: Targets,
}

/// As posições de uma foto, o último dia gravado de um mês.
#[derive(Debug, Clone, PartialEq)]
pub struct MonthEnd {
    pub date: Date,
    pub positions: Vec<Position>,
}

/// A fatia de uma classe e a meta dela no mês, em % da carteira (0–100).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassShare {
    pub asset_class: AssetClass,
    pub percent: Decimal,
    pub target_percent: Decimal,
}

/// A fatia de um ativo, em % da carteira (0–100).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetShare {
    pub asset_id: Uuid,
    pub percent: Decimal,
}

/// A carteira no fim de um mês.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationPoint {
    pub date: Date,
    /// As classes com fatia ou com meta, na ordem da interface.
    pub classes: Vec<ClassShare>,
    /// Os ativos com valor, do maior para o menor.
    pub assets: Vec<AssetShare>,
}

/// A meta que valia em `date`: a da última versão que já valia nele; antes da
/// primeira versão, a meta de agora (`current`), a única que se conhece.
pub fn targets_at(versions: &[GoalVersion], current: Targets, date: Date) -> Targets {
    versions
        .iter()
        .rev()
        .find(|v| v.from <= date)
        .map_or(current, |v| v.targets)
}

fn percent_of(part: Decimal, total: Decimal) -> Decimal {
    (part / total * Decimal::ONE_HUNDRED).round_dp(PERCENT_DP)
}

fn target_percent(targets: Targets, class: AssetClass) -> Decimal {
    Decimal::from(targets.get(class)) / Decimal::ONE_HUNDRED
}

/// A carteira de um fim de mês: a fatia por classe e por ativo, com a meta do
/// mês. `None` quando nada com classe conhecida tem valor (carteira vazia ou
/// sem preço): mês sem o que medir não vira ponto.
pub fn point(
    month: &MonthEnd,
    classes_of: &HashMap<Uuid, AssetClass>,
    targets: Targets,
) -> Option<AllocationPoint> {
    let held: Vec<(Uuid, AssetClass, Decimal)> = month
        .positions
        .iter()
        .filter_map(|p| Some((p.asset_id, *classes_of.get(&p.asset_id)?, p.value())))
        .filter(|(_, _, value)| *value > Decimal::ZERO)
        .collect();
    let total: Decimal = held.iter().map(|(_, _, value)| *value).sum();
    if total <= Decimal::ZERO {
        return None;
    }
    let mut by_class: BTreeMap<AssetClass, Decimal> = BTreeMap::new();
    for (_, class, value) in &held {
        *by_class.entry(*class).or_default() += value;
    }
    let classes = AssetClass::ALL
        .into_iter()
        .filter_map(|asset_class| {
            let value = by_class.get(&asset_class).copied().unwrap_or_default();
            let target = target_percent(targets, asset_class);
            (value > Decimal::ZERO || target > Decimal::ZERO).then(|| ClassShare {
                asset_class,
                percent: percent_of(value, total),
                target_percent: target,
            })
        })
        .collect();
    let mut assets: Vec<AssetShare> = held
        .iter()
        .map(|(asset_id, _, value)| AssetShare {
            asset_id: *asset_id,
            percent: percent_of(*value, total),
        })
        .collect();
    assets.sort_by(|a, b| {
        b.percent
            .cmp(&a.percent)
            .then_with(|| a.asset_id.cmp(&b.asset_id))
    });
    Some(AllocationPoint {
        date: month.date,
        classes,
        assets,
    })
}

/// Os fins de mês de uma carteira, com a meta de cada um: o que a rota devolve.
/// Mês sem posição com valor fica de fora.
pub fn history(
    months: &[MonthEnd],
    classes_of: &HashMap<Uuid, AssetClass>,
    versions: &[GoalVersion],
    current: Targets,
) -> Vec<AllocationPoint> {
    months
        .iter()
        .filter_map(|m| point(m, classes_of, targets_at(versions, current, m.date)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn held(asset: u128, quantity: Decimal, price: Decimal) -> Position {
        Position {
            asset_id: id(asset),
            by_value: false,
            quantity,
            unit_price: Some(price),
        }
    }

    fn by_value(asset: u128, value: Decimal) -> Position {
        Position {
            asset_id: id(asset),
            by_value: true,
            quantity: value,
            unit_price: None,
        }
    }

    fn targets(list: &[(AssetClass, u32)]) -> Targets {
        let mut t = Targets::default();
        for (class, bp) in list {
            t.set(*class, *bp);
        }
        t
    }

    fn classes() -> HashMap<Uuid, AssetClass> {
        HashMap::from([
            (id(1), AssetClass::BrStocks),
            (id(2), AssetClass::BrReits),
            (id(3), AssetClass::FixedIncome),
        ])
    }

    #[test]
    fn the_targets_in_force_are_the_last_version_that_already_held() {
        let early = targets(&[
            (AssetClass::BrStocks, 4000),
            (AssetClass::FixedIncome, 6000),
        ]);
        let late = targets(&[
            (AssetClass::BrStocks, 5000),
            (AssetClass::FixedIncome, 5000),
        ]);
        let now = targets(&[
            (AssetClass::BrStocks, 7000),
            (AssetClass::FixedIncome, 3000),
        ]);
        let versions = [
            GoalVersion {
                from: date!(2026 - 03 - 10),
                targets: early,
            },
            GoalVersion {
                from: date!(2026 - 08 - 01),
                targets: late,
            },
        ];
        // Antes da primeira versão: a meta de agora, a única conhecida.
        assert_eq!(targets_at(&versions, now, date!(2026 - 02 - 28)), now);
        // No dia da versão ela já vale.
        assert_eq!(targets_at(&versions, now, date!(2026 - 03 - 10)), early);
        assert_eq!(targets_at(&versions, now, date!(2026 - 07 - 31)), early);
        assert_eq!(targets_at(&versions, now, date!(2026 - 08 - 01)), late);
        assert_eq!(targets_at(&versions, now, date!(2026 - 11 - 30)), late);
        // Sem nenhuma versão: a de agora.
        assert_eq!(targets_at(&[], now, date!(2026 - 11 - 30)), now);
    }

    #[test]
    fn a_month_gives_each_class_and_asset_its_share_and_the_months_target() {
        let month = MonthEnd {
            date: date!(2026 - 10 - 30),
            positions: vec![
                held(1, dec!(100), dec!(10)),
                held(2, dec!(5), dec!(40)),
                by_value(3, dec!(800)),
            ],
        };
        let goal = targets(&[
            (AssetClass::BrStocks, 3000),
            (AssetClass::BrReits, 1000),
            (AssetClass::Crypto, 500),
            (AssetClass::FixedIncome, 5500),
        ]);
        let p = point(&month, &classes(), goal).unwrap();
        assert_eq!(p.date, date!(2026 - 10 - 30));
        // 1.000 + 200 + 800 = 2.000.
        let class = |c| p.classes.iter().find(|s| s.asset_class == c).copied();
        assert_eq!(
            class(AssetClass::BrStocks),
            Some(ClassShare {
                asset_class: AssetClass::BrStocks,
                percent: dec!(50),
                target_percent: dec!(30)
            })
        );
        assert_eq!(class(AssetClass::BrReits).unwrap().percent, dec!(10));
        assert_eq!(class(AssetClass::FixedIncome).unwrap().percent, dec!(40));
        // Classe com meta e sem nada na carteira entra com fatia zero.
        let crypto = class(AssetClass::Crypto).unwrap();
        assert_eq!((crypto.percent, crypto.target_percent), (dec!(0), dec!(5)));
        // Classe sem meta e sem valor não entra.
        assert!(class(AssetClass::UsReits).is_none());
        // Os ativos, do maior para o menor.
        let order: Vec<_> = p.assets.iter().map(|a| a.asset_id).collect();
        assert_eq!(order, vec![id(1), id(3), id(2)]);
        assert_eq!(p.assets[0].percent, dec!(50));
    }

    #[test]
    fn a_class_without_a_target_but_with_value_still_appears() {
        let month = MonthEnd {
            date: date!(2026 - 10 - 30),
            positions: vec![held(1, dec!(1), dec!(10)), held(2, dec!(1), dec!(10))],
        };
        let p = point(
            &month,
            &classes(),
            targets(&[(AssetClass::BrStocks, 10000)]),
        )
        .unwrap();
        let reits = p
            .classes
            .iter()
            .find(|s| s.asset_class == AssetClass::BrReits)
            .unwrap();
        assert_eq!((reits.percent, reits.target_percent), (dec!(50), dec!(0)));
    }

    #[test]
    fn unknown_unpriced_and_empty_positions_are_left_out() {
        let unpriced = Position {
            asset_id: id(2),
            by_value: false,
            quantity: dec!(9),
            unit_price: None,
        };
        let month = MonthEnd {
            date: date!(2026 - 10 - 30),
            positions: vec![
                held(1, dec!(10), dec!(10)),
                unpriced,
                // Ativo que já não está no cadastro: sem classe, fora da conta.
                held(99, dec!(1), dec!(1000)),
            ],
        };
        let p = point(&month, &classes(), Targets::default()).unwrap();
        assert_eq!(p.assets.len(), 1);
        assert_eq!(p.assets[0].percent, dec!(100));
        // Nada com valor: não há ponto.
        let none = MonthEnd {
            date: date!(2026 - 10 - 30),
            positions: vec![held(99, dec!(1), dec!(1000))],
        };
        assert!(point(&none, &classes(), Targets::default()).is_none());
        let empty = MonthEnd {
            date: date!(2026 - 10 - 30),
            positions: vec![],
        };
        assert!(point(&empty, &classes(), Targets::default()).is_none());
    }

    #[test]
    fn the_history_compares_each_month_with_the_target_that_held_then() {
        let before = targets(&[
            (AssetClass::BrStocks, 5000),
            (AssetClass::FixedIncome, 5000),
        ]);
        let after = targets(&[
            (AssetClass::BrStocks, 2000),
            (AssetClass::FixedIncome, 8000),
        ]);
        let versions = [GoalVersion {
            from: date!(2026 - 09 - 15),
            targets: before,
        }];
        let months: Vec<MonthEnd> = [
            date!(2026 - 08 - 31),
            date!(2026 - 09 - 30),
            date!(2026 - 10 - 30),
        ]
        .into_iter()
        .map(|date| MonthEnd {
            date,
            positions: vec![held(1, dec!(1), dec!(10))],
        })
        .collect();
        let points = history(&months, &classes(), &versions, after);
        let stocks = |i: usize| {
            points[i]
                .classes
                .iter()
                .find(|c| c.asset_class == AssetClass::BrStocks)
                .unwrap()
                .target_percent
        };
        // Agosto é anterior ao primeiro registro: a meta de agora (20%); setembro
        // e outubro valem a versão registrada (50%).
        assert_eq!(
            (stocks(0), stocks(1), stocks(2)),
            (dec!(20), dec!(50), dec!(50))
        );
    }

    #[test]
    fn a_month_with_nothing_to_measure_is_not_a_point() {
        let months = vec![
            MonthEnd {
                date: date!(2026 - 08 - 31),
                positions: vec![],
            },
            MonthEnd {
                date: date!(2026 - 09 - 30),
                positions: vec![held(1, dec!(1), dec!(10))],
            },
        ];
        let points = history(&months, &classes(), &[], Targets::default());
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].date, date!(2026 - 09 - 30));
    }

    proptest! {
        /// As fatias fecham em 100% (com a folga do arredondamento) por classe e por ativo.
        #[test]
        fn the_shares_add_up_to_the_whole(
            values in proptest::collection::vec(1u32..1_000_000, 1..4),
        ) {
            let positions: Vec<Position> = values
                .iter()
                .enumerate()
                .map(|(i, v)| by_value(u128::try_from(i + 1).unwrap(), Decimal::from(*v)))
                .collect();
            let month = MonthEnd { date: date!(2026 - 10 - 30), positions };
            let p = point(&month, &classes(), Targets::default()).unwrap();
            let by_class: Decimal = p.classes.iter().map(|c| c.percent).sum();
            let by_asset: Decimal = p.assets.iter().map(|a| a.percent).sum();
            let slack = dec!(0.001);
            prop_assert!((by_class - Decimal::ONE_HUNDRED).abs() <= slack);
            prop_assert!((by_asset - Decimal::ONE_HUNDRED).abs() <= slack);
        }
    }
}
