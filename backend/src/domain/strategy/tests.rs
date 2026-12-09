//! O exemplo que atravessa o § 4 da proposta (fictício), conferido com
//! `metas-pesquisa/conferencia/exemplos.py`: carteira de R$ 100.000, meta de
//! R$ 500 por mês na média.

use super::distance::{back_to_target, distance, effect, turning_point};
use super::*;
use crate::domain::asset_class::UnitKind;
use crate::domain::ceiling::Ceiling;
use rust_decimal_macros::dec;
use uuid::Uuid;

fn holding(class: AssetClass, label: &str, value: Decimal) -> Holding {
    Holding {
        asset_id: Uuid::new_v4(),
        asset_class: class,
        label: label.to_owned(),
        value,
        unit_price: Some(Decimal::ONE),
        unit: UnitKind::Value,
        score: Some(0),
        ceiling: Ceiling::None,
        excluded: false,
    }
}

/// Ações 40.000 (meta 35%, 5,5% · 6,0%), FIIs 22.000 (25%, 9,6% · 10,4%),
/// internacionais 18.000 (20%, 2,1% · 2,2%), renda fixa 20.000 (20%, sem
/// renda). Um ativo por classe, comprado ao centavo.
fn example() -> Book {
    let rows = [
        (
            AssetClass::BrStocks,
            "ACAO3",
            dec!(40000),
            3500,
            dec!(0.055),
            dec!(0.060),
        ),
        (
            AssetClass::BrReits,
            "FUND11",
            dec!(22000),
            2500,
            dec!(0.096),
            dec!(0.104),
        ),
        (
            AssetClass::IntlStocks,
            "INTL",
            dec!(18000),
            2000,
            dec!(0.021),
            dec!(0.022),
        ),
        (
            AssetClass::FixedIncome,
            "CDB",
            dec!(20000),
            2000,
            dec!(0),
            dec!(0),
        ),
    ];
    let mut targets = Targets::default();
    let mut holdings = Vec::new();
    let mut yields = Vec::new();
    let (mut income, mut income_recent) = ([Decimal::ZERO; 12], [Decimal::ZERO; 12]);
    for (class, label, value, bp, y, y12) in rows {
        targets.set(class, bp);
        holdings.push(holding(class, label, value));
        let ay = AssetYield::flat(y, y12);
        for k in 0..12 {
            income[k] += value * ay.months[k];
            income_recent[k] += value * ay.months_recent[k];
        }
        yields.push(ay);
    }
    Book {
        holdings,
        yields,
        targets,
        limits: Limits::default(),
        income,
        income_recent,
    }
}

fn reits() -> Strategy {
    Strategy::Directed(vec![ClassShare {
        asset_class: AssetClass::BrReits,
        share: dec!(100),
    }])
}

fn capital(c: Capital) -> Decimal {
    c.amount.unwrap()
}

fn end_of_path(book: &Book, strategy: &Strategy, x: Decimal) -> ClassValues {
    let mut values = book.class_values();
    let added = book.class_added(&book.desired(strategy, x).per_holding);
    for (v, a) in values.iter_mut().zip(added) {
        *v += a;
    }
    values
}

#[test]
fn both_bases_go_side_by_side() {
    let book = example();
    assert_eq!(book.capacity(Basis::Scenario).round_dp(2), dec!(390.83));
    assert_eq!(book.capacity(Basis::Recent).round_dp(2), dec!(423.67));
    assert_eq!(
        (dec!(500) - book.capacity(Basis::Scenario)).round_dp(2),
        dec!(109.17)
    );
    assert_eq!(
        (dec!(500) - book.capacity(Basis::Recent)).round_dp(2),
        dec!(76.33)
    );
}

#[test]
fn capital_by_strategy_in_both_bases() {
    let book = example();
    let balanced =
        capital(book.capital_for_average(&Strategy::Balanced, dec!(500), Basis::Scenario));
    assert!(
        (balanced - dec!(26448.90)).abs() <= dec!(0.05),
        "{balanced}"
    );
    assert_eq!(
        capital(book.capital_for_average(&reits(), dec!(500), Basis::Scenario)),
        dec!(13645.84)
    );
    let balanced_12m =
        capital(book.capital_for_average(&Strategy::Balanced, dec!(500), Basis::Recent));
    assert!(
        (balanced_12m - dec!(16731.52)).abs() <= dec!(0.05),
        "{balanced_12m}"
    );
    assert_eq!(
        capital(book.capital_for_average(&reits(), dec!(500), Basis::Recent)),
        dec!(8807.70)
    );
    // O rendimento do dinheiro novo no caminho do balanceado: 4,95%.
    let y = TWELVE * (dec!(500) - book.capacity(Basis::Scenario)) / balanced;
    assert_eq!((y * HUNDRED).round_dp(2), dec!(4.95));
}

#[test]
fn a_gap_above_ten_percent_goes_to_the_title() {
    let book = example();
    for strategy in [Strategy::Balanced, reits()] {
        let s = capital(book.capital_for_average(&strategy, dec!(500), Basis::Scenario));
        let r = capital(book.capital_for_average(&strategy, dec!(500), Basis::Recent));
        let gap = (r / s - Decimal::ONE) * HUNDRED;
        assert!(gap < dec!(-35) && gap > dec!(-37), "{gap}");
    }
}

#[test]
fn the_goal_of_the_portfolio_along_the_path() {
    let book = example();
    let values = book.class_values();
    assert_eq!(
        distance(&values, book.targets).unwrap().round_dp(2),
        dec!(5.00)
    );
    // (a) no fim do caminho a carteira está na meta.
    let x = capital(book.capital_for_average(&Strategy::Balanced, dec!(500), Basis::Scenario));
    let end = end_of_path(&book, &Strategy::Balanced, x);
    assert_eq!(
        distance(&end, book.targets).unwrap().round_dp(2),
        dec!(0.00)
    );
    assert_eq!(
        back_to_target(&end, book.targets).amount.round_dp(2),
        dec!(0.00)
    );
    // (b) passa da meta de FIIs: 6,56, virada em 4.000, volta com 28.937,50.
    let x = capital(book.capital_for_average(&reits(), dec!(500), Basis::Scenario));
    let end = end_of_path(&book, &reits(), x);
    assert_eq!(
        distance(&end, book.targets).unwrap().round_dp(2),
        dec!(6.56)
    );
    assert_eq!(
        turning_point(&values, book.targets, AssetClass::BrReits),
        Some(dec!(4000.00))
    );
    let back = back_to_target(&end, book.targets).amount;
    assert!((back - dec!(28937.50)).abs() <= dec!(0.05), "{back}");
}

#[test]
fn one_contribution_of_1500_today() {
    let book = example();
    for (strategy, income) in [(Strategy::Balanced, dec!(7.79)), (reits(), dec!(12.00))] {
        let plan = book.plan(&strategy, dec!(1500));
        assert_eq!(plan.invested, dec!(1500));
        let mut added = [Decimal::ZERO; 7];
        let mut per_holding = vec![Decimal::ZERO; book.holdings.len()];
        for item in &plan.items {
            added[class_index(item.asset_class)] += item.value;
            let i = book
                .holdings
                .iter()
                .position(|h| h.asset_id == item.asset_id)
                .unwrap();
            per_holding[i] += item.value;
        }
        let e = effect(&book.class_values(), &added, book.targets).unwrap();
        assert_eq!(e.distance_after.round_dp(2), dec!(4.41));
        assert_eq!(
            book.income_added(&per_holding, Basis::Scenario).round_dp(2),
            income
        );
    }
}

#[test]
fn a_directed_plan_reads_classes_against_the_real_goal() {
    let book = example();
    let strategy = Strategy::Directed(shares_by_target(
        &[AssetClass::BrStocks, AssetClass::BrReits],
        book.targets,
    ));
    assert_eq!(
        strategy,
        Strategy::Directed(vec![
            ClassShare {
                asset_class: AssetClass::BrStocks,
                share: dec!(58.33)
            },
            ClassShare {
                asset_class: AssetClass::BrReits,
                share: dec!(41.67)
            },
        ])
    );
    let plan = book.plan(&strategy, dec!(1000));
    assert_eq!(plan.invested, dec!(1000));
    let by_class = |c: AssetClass| plan.classes[class_index(c)].clone();
    assert_eq!(by_class(AssetClass::BrStocks).allocated, dec!(583.30));
    assert_eq!(by_class(AssetClass::BrReits).allocated, dec!(416.70));
    assert_eq!(
        by_class(AssetClass::BrStocks).status,
        ClassStatus::Receiving
    );
    assert_eq!(by_class(AssetClass::BrStocks).target_percent, dec!(35));
    assert_eq!(
        by_class(AssetClass::IntlStocks).status,
        ClassStatus::BelowTarget
    );
    assert_eq!(by_class(AssetClass::IntlStocks).percent_after, dec!(17.82));
    assert!(plan.notices.is_empty(), "{:?}", plan.notices);
    // O contínuo e o plano fecham.
    let d = book.desired(&strategy, dec!(1000));
    assert_eq!(d.per_holding.iter().copied().sum::<Decimal>(), dec!(1000));
    // Uma classe sem ativo: bloqueada, com a parte dela sem destino.
    let crypto = Strategy::Directed(vec![ClassShare {
        asset_class: AssetClass::Crypto,
        share: dec!(100),
    }]);
    let blocked = book.plan(&crypto, dec!(1000));
    assert_eq!(blocked.unallocated, dec!(1000));
    assert!(matches!(
        blocked.notices.as_slice(),
        [Notice::ClassBlocked { asset_class: AssetClass::Crypto, amount, .. }] if *amount == dec!(1000)
    ));
    assert_eq!(
        book.capital_for_average(&crypto, dec!(500), Basis::Scenario)
            .amount,
        Err(NoCapital::NothingToBuy)
    );
    let fixed = Strategy::Directed(vec![ClassShare {
        asset_class: AssetClass::FixedIncome,
        share: dec!(100),
    }]);
    assert_eq!(
        book.capital_for_average(&fixed, dec!(500), Basis::Scenario)
            .amount,
        Err(NoCapital::NoYield)
    );
}

#[test]
fn the_floor_by_strategy() {
    // A carteira do § 3.3 numa classe só, e a estratégia num FII que paga
    // 0,8% ao mês: x* = 40.500,00, mandam jan, fev, jul e out.
    let months = [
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
    ];
    let mut targets = Targets::default();
    targets.set(AssetClass::BrReits, 10_000);
    let book = Book {
        holdings: vec![holding(AssetClass::BrReits, "FUND11", dec!(50000))],
        yields: vec![AssetYield::flat(dec!(0.096), dec!(0.096))],
        targets,
        limits: Limits::default(),
        income: months,
        income_recent: months,
    };
    let c = book.capital_for_floor(&reits(), dec!(500), Basis::Scenario);
    assert_eq!(c.amount, Ok(dec!(40500.00)));
    assert_eq!(c.binding_months, vec![1, 2, 7, 10]);
    assert_eq!(book.floor(Basis::Scenario), dec!(176));
    // Quem só paga em maio e novembro não sobe os meses fracos.
    let mut semi = AssetYield::flat(dec!(0.06), dec!(0.06));
    semi.months = [Decimal::ZERO; 12];
    semi.months[4] = dec!(0.03);
    semi.months[10] = dec!(0.03);
    let book = Book {
        yields: vec![semi],
        ..book
    };
    let c = book.capital_for_floor(&reits(), dec!(500), Basis::Scenario);
    assert_eq!(c.amount, Err(NoCapital::UncoveredMonths));
    assert_eq!(c.uncovered_months, vec![1, 2, 3, 6, 7, 9, 10]);
}

#[test]
fn value_goals_cost_the_same_in_every_strategy() {
    let book = example();
    for strategy in [Strategy::Balanced, reits()] {
        assert_eq!(
            book.capital_for_value(&strategy, None, dec!(150000)).amount,
            Ok(dec!(50000.00))
        );
    }
    // Numa classe: o direcionado põe tudo nela; o balanceado, a parte dela.
    assert_eq!(
        book.capital_for_value(&reits(), Some(AssetClass::BrReits), dec!(30000))
            .amount,
        Ok(dec!(8000.00))
    );
    let balanced = capital(book.capital_for_value(
        &Strategy::Balanced,
        Some(AssetClass::BrReits),
        dec!(30000),
    ));
    assert!(balanced > dec!(8000));
}

/// Duas classes do direcionado que param no limite por ativo dão um aviso de
/// limite só (os ativos e o que ficou sem destino somados), e os avisos de
/// ativo saem só das classes escolhidas.
#[test]
fn directed_merges_the_limit_and_keeps_only_the_chosen_notices() {
    use AssetClass::*;
    let mut targets = Targets::default();
    for (class, bp) in [(BrReits, 2000), (BrStocks, 2000), (FixedIncome, 6000)] {
        targets.set(class, bp);
    }
    let mut unpriced = holding(FixedIncome, "SEMPRECO", dec!(0));
    unpriced.unit_price = None;
    let mut negative = holding(FixedIncome, "NEGATIVA", dec!(100));
    negative.score = Some(-1);
    let book = Book {
        holdings: vec![
            holding(BrReits, "FIIA11", dec!(1000)),
            holding(BrReits, "FIIB11", dec!(1000)),
            holding(BrStocks, "ACAA3", dec!(1000)),
            holding(BrStocks, "ACAB3", dec!(1000)),
            holding(FixedIncome, "CDB", dec!(5900)),
            unpriced,
            negative,
        ],
        yields: vec![AssetYield::flat(Decimal::ZERO, Decimal::ZERO); 7],
        targets,
        limits: Limits {
            max_asset_bp: Some(1000),
        },
        income: [Decimal::ZERO; 12],
        income_recent: [Decimal::ZERO; 12],
    };
    let half = |class| ClassShare {
        asset_class: class,
        share: dec!(50),
    };
    // O limite de cada classe é sobre a carteira mais a parte dela (R$ 15.000,
    // `docs/alocacao.md`): cada ativo cabe até R$ 1.500, R$ 500 a mais. De
    // R$ 5.000 por classe, R$ 4.000 ficam sem destino.
    let both = book.plan(
        &Strategy::Directed(vec![half(BrReits), half(BrStocks)]),
        dec!(10000),
    );
    let limits: Vec<&Notice> = both
        .notices
        .iter()
        .filter(|n| matches!(n, Notice::ConcentrationLimit { .. }))
        .collect();
    assert_eq!(limits.len(), 1, "{:#?}", both.notices);
    let Notice::ConcentrationLimit {
        max_percent,
        assets,
        amount,
    } = limits[0]
    else {
        unreachable!()
    };
    assert_eq!(*max_percent, dec!(10));
    assert_eq!(assets.len(), 4);
    assert_eq!(*amount, dec!(8000));
    assert_eq!(both.unallocated, dec!(8000));
    let asset_notice = |plan: &Plan| {
        plan.notices.iter().any(|n| {
            matches!(
                n,
                Notice::AssetsWithoutPrice { .. } | Notice::AssetsWithNegativeScore { .. }
            )
        })
    };
    assert!(!asset_notice(&both), "{:#?}", both.notices);
    let fixed = book.plan(
        &Strategy::Directed(vec![ClassShare {
            asset_class: FixedIncome,
            share: dec!(100),
        }]),
        dec!(1000),
    );
    assert!(fixed.notices.contains(&Notice::AssetsWithoutPrice {
        labels: vec!["SEMPRECO".into()]
    }));
    assert!(fixed.notices.contains(&Notice::AssetsWithNegativeScore {
        labels: vec!["NEGATIVA".into()]
    }));
}

fn directed_to(class: AssetClass) -> Strategy {
    Strategy::Directed(vec![ClassShare {
        asset_class: class,
        share: dec!(100),
    }])
}

/// O exemplo no objetivo de renda: o CDB (renda fixa, sem renda por cota) não
/// paga provento.
const EXAMPLE_PAYERS: [Payer; 4] = [Payer::Pays, Payer::Young, Payer::Pays, Payer::Unknown];
const CDB: usize = 3;

#[test]
fn in_the_income_goal_no_path_buys_who_pays_nothing() {
    let book = example().paying_only(&EXAMPLE_PAYERS);
    let cdb = book.holdings[CDB].asset_id;
    let half = Strategy::Directed(vec![
        ClassShare {
            asset_class: AssetClass::BrReits,
            share: dec!(50),
        },
        ClassShare {
            asset_class: AssetClass::FixedIncome,
            share: dec!(50),
        },
    ]);
    for strategy in [Strategy::Balanced, reits(), half] {
        let d = book.desired(&strategy, dec!(100000));
        assert_eq!(d.per_holding[CDB], Decimal::ZERO, "{strategy:?}");
        assert!(d.per_holding.iter().any(|v| *v > Decimal::ZERO));
        let plan = book.plan(&strategy, dec!(1500));
        assert!(plan.items.iter().all(|i| i.asset_id != cdb), "{strategy:?}");
        assert!(plan.invested > Decimal::ZERO, "{strategy:?}");
    }
    // O CDB guarda o espaço dele: a renda de hoje e o valor das classes não
    // mudam, e o FII novo (paga há menos de um ano) continua recebendo.
    assert_eq!(
        book.capacity(Basis::Scenario),
        example().capacity(Basis::Scenario)
    );
    assert_eq!(book.class_values(), example().class_values());
    let d = book.desired(&reits(), dec!(1000));
    assert_eq!(d.per_holding[1], dec!(1000));
}

#[test]
fn directed_to_a_class_that_pays_nothing_warns_and_buys_no_income() {
    let book = example().paying_only(&EXAMPLE_PAYERS);
    let fixed = directed_to(AssetClass::FixedIncome);
    let plan = book.plan(&fixed, dec!(1500));
    assert!(plan.items.is_empty());
    assert!(
        plan.notices.iter().any(|n| matches!(
            n,
            Notice::ClassBlocked {
                asset_class: AssetClass::FixedIncome,
                reason: crate::domain::allocation::BlockReason::Excluded,
                ..
            }
        )),
        "{:?}",
        plan.notices
    );
    // Um motivo só, na média e no piso: o caminho não compra renda (os meses
    // sem pagamento são consequência, não a causa).
    let average = book.capital_for_average(&fixed, dec!(500), Basis::Scenario);
    assert_eq!(average.amount, Err(NoCapital::NoYield));
    let floor = book.capital_for_floor(&fixed, dec!(500), Basis::Scenario);
    assert_eq!(floor.amount, Err(NoCapital::NoYield));
    assert_eq!(
        (average.unallocated, floor.unallocated),
        (MAX_CAPITAL, MAX_CAPITAL)
    );
    assert_eq!(
        book.yield_of(&fixed, dec!(1000), Basis::Scenario),
        Some(Decimal::ZERO)
    );
}

/// A meta de renda que a carteira de hoje já paga (I0 = 390,83, o mesmo em
/// todo mês): o direcionado à classe sem pagador continua fora dos caminhos
/// de renda (`no_yield`), em vez de "já chegou"; o direcionado à classe que
/// paga já chegou (capital zero).
#[test]
fn a_covered_income_goal_still_skips_the_class_that_pays_nothing() {
    let book = example().paying_only(&EXAMPLE_PAYERS);
    let fixed = directed_to(AssetClass::FixedIncome);
    let target = dec!(300);
    assert!(book.floor(Basis::Scenario) >= target);
    for basis in [Basis::Scenario, Basis::Recent] {
        let average = book.capital_for_average(&fixed, target, basis);
        assert_eq!(average.amount, Err(NoCapital::NoYield), "{basis:?}");
        let floor = book.capital_for_floor(&fixed, target, basis);
        assert_eq!(floor.amount, Err(NoCapital::NoYield), "{basis:?}");
        assert!(floor.binding_months.is_empty() && floor.uncovered_months.is_empty());
        for strategy in [reits(), Strategy::Balanced] {
            assert_eq!(
                book.capital_for_average(&strategy, target, basis).amount,
                Ok(Decimal::ZERO)
            );
            assert_eq!(
                book.capital_for_floor(&strategy, target, basis).amount,
                Ok(Decimal::ZERO)
            );
        }
    }
    // Fora do objetivo de renda, a renda fixa também já chegou.
    assert_eq!(
        example()
            .capital_for_average(&fixed, target, Basis::Scenario)
            .amount,
        Ok(Decimal::ZERO)
    );
}

#[test]
fn without_the_income_goal_nothing_changes() {
    let book = example();
    let everyone = book.paying_only(&[Payer::Pays; 4]);
    assert!(everyone.holdings.iter().all(|h| !h.excluded));
    let fixed = directed_to(AssetClass::FixedIncome);
    for strategy in [Strategy::Balanced, reits(), fixed.clone()] {
        assert_eq!(
            book.desired(&strategy, dec!(20000)),
            everyone.desired(&strategy, dec!(20000))
        );
        assert_eq!(
            book.plan(&strategy, dec!(1500)),
            everyone.plan(&strategy, dec!(1500))
        );
    }
    // Fora do objetivo de renda, o CDB recebe no direcionado à renda fixa.
    let plan = book.plan(&fixed, dec!(1500));
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.items[0].asset_id, book.holdings[CDB].asset_id);
    assert_eq!(
        book.capital_for_average(&fixed, dec!(500), Basis::Scenario)
            .amount,
        Err(NoCapital::NoYield)
    );
}

mod properties {
    use super::super::Strategy;
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// O capital chega à meta, e um centavo a menos não chega.
        #[test]
        fn the_capital_is_the_least_cent_that_reaches(
            target in 391u32..2_000, directed in any::<bool>(),
        ) {
            let book = example();
            let strategy = if directed { reits() } else { Strategy::Balanced };
            let target = Decimal::from(target);
            let x = capital(book.capital_for_average(&strategy, target, Basis::Scenario));
            let reach = |x: Decimal| book.capacity(Basis::Scenario) + book.income_added(&book.desired(&strategy, x).per_holding, Basis::Scenario);
            prop_assert!(reach(x) + dec!(0.000000000001) >= target);
            prop_assert!(reach(x - CENT) < target);
        }

        /// No objetivo de renda, nenhum caminho (pela meta ou direcionado)
        /// põe um real em quem não paga provento.
        #[test]
        fn no_path_buys_who_pays_nothing(
            pays in proptest::collection::vec(any::<bool>(), 4),
            amount in 1u32..1_000_000,
            class in 0usize..4,
        ) {
            let payers: Vec<Payer> = pays
                .iter()
                .map(|p| if *p { Payer::Pays } else { Payer::Stopped })
                .collect();
            let book = example().paying_only(&payers);
            let class = book.holdings[class].asset_class;
            let amount = Decimal::from(amount);
            for strategy in [Strategy::Balanced, directed_to(class)] {
                let d = book.desired(&strategy, amount);
                let plan = book.plan(&strategy, amount);
                for (i, (h, v)) in book.holdings.iter().zip(&d.per_holding).enumerate() {
                    if !pays[i] {
                        prop_assert_eq!(*v, Decimal::ZERO, "{} recebeu", h.label);
                        prop_assert!(plan.items.iter().all(|it| it.asset_id != h.asset_id));
                    }
                }
            }
        }

        /// Sem limite, a renda que o balanceado compra é monótona no aporte.
        #[test]
        fn balanced_income_is_monotone(a in 0u32..1_000_000, extra in 0u32..1_000_000) {
            let book = example();
            let a = Decimal::from(a);
            let b = a + Decimal::from(extra);
            let income = |x| book.income_added(&book.desired(&Strategy::Balanced, x).per_holding, Basis::Scenario);
            prop_assert!(income(a) <= income(b) + dec!(0.000001));
        }
    }
}
