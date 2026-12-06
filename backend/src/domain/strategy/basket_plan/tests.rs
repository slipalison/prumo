//! A parte que não compra, com papéis fictícios: o caso visto em produção em
//! 06/12/2026 (aporte de R$ 1.000, Ações Nacionais 46,48%, FIIs 7,04% e Ações
//! Internacionais 46,48%, com o único membro da carteira em Internacionais a
//! R$ 761,74 e dois membros de fora).

use super::*;
use crate::domain::allocation::{Limits, Targets};
use crate::domain::ceiling::Ceiling;
use crate::domain::strategy::{AssetYield, Strategy};
use proptest::prelude::*;
use rust_decimal_macros::dec;
use uuid::Uuid;

use AssetClass::{BrReits, BrStocks, IntlStocks};

fn paper(class: AssetClass, label: &str, value: Decimal, price: Decimal) -> Holding {
    Holding {
        asset_id: Uuid::new_v4(),
        asset_class: class,
        label: label.to_owned(),
        value,
        unit_price: Some(price),
        unit: UnitKind::Whole,
        score: Some(4),
        ceiling: Ceiling::None,
        excluded: false,
    }
}

/// Um membro de fora: valor zero, sem nota, fora do motor (como
/// `crate::basket::scenario_book` o acrescenta).
fn outsider(class: AssetClass, label: &str, price: Decimal) -> Holding {
    Holding {
        score: None,
        excluded: true,
        ..paper(class, label, Decimal::ZERO, price)
    }
}

fn share(class: AssetClass, share: Decimal) -> ClassShare {
    ClassShare {
        asset_class: class,
        share,
    }
}

/// A carteira do caso: ACAO3 a R$ 20, FUND11 a R$ 10 e INTL a R$ 761,74; os
/// membros de fora FORA11 e FORB11 em Internacionais; NAOM3 (Ações
/// Nacionais) não é membro.
fn case() -> (Book, BasketMix) {
    let holdings = vec![
        paper(BrStocks, "ACAO3", dec!(4000), dec!(20)),
        paper(BrStocks, "NAOM3", dec!(1000), dec!(5)),
        paper(BrReits, "FUND11", dec!(800), dec!(10)),
        paper(IntlStocks, "INTL", dec!(3800), dec!(761.74)),
        outsider(IntlStocks, "FORA11", dec!(90)),
        outsider(IntlStocks, "FORB11", dec!(110)),
    ];
    let n = holdings.len();
    let mut targets = Targets::default();
    for (class, bp) in [(BrStocks, 4648), (BrReits, 704), (IntlStocks, 4648)] {
        targets.set(class, bp);
    }
    let book = Book {
        holdings,
        yields: vec![AssetYield::default(); n],
        targets,
        limits: Limits::default(),
        income: [Decimal::ZERO; 12],
        income_recent: [Decimal::ZERO; 12],
    };
    let mix = BasketMix {
        shares: vec![
            share(BrStocks, dec!(46.48)),
            share(BrReits, dec!(7.04)),
            share(IntlStocks, dec!(46.48)),
        ],
        members: vec![0, 2, 3, 4, 5],
        symbols: ["ACAO3", "FUND11", "INTL", "FORA11", "FORB11"]
            .map(str::to_owned)
            .to_vec(),
    };
    (book, mix)
}

fn moved(plan: &Plan) -> Vec<&Notice> {
    plan.notices
        .iter()
        .filter(|n| matches!(n, Notice::BasketPartMoved { .. }))
        .collect()
}

fn bought(plan: &Plan, book: &Book, label: &str) -> Decimal {
    let id = book
        .holdings
        .iter()
        .find(|h| h.label == label)
        .unwrap()
        .asset_id;
    plan.items
        .iter()
        .filter(|i| i.asset_id == id)
        .map(|i| i.value)
        .sum()
}

#[test]
fn the_part_that_buys_nothing_goes_to_the_other_classes_with_a_notice() {
    let (book, mix) = case();
    let plan = book.plan(&Strategy::Basket(mix), dec!(1000));
    // Internacionais: R$ 464,80 não compram uma INTL (R$ 761,74). A parte vai
    // para Ações Nacionais e FIIs na proporção 46,48 : 7,04 (R$ 868,46 e
    // R$ 131,54), e cada classe compra pela regra de sempre.
    assert_eq!(
        moved(&plan),
        vec![&Notice::BasketPartMoved {
            asset_class: IntlStocks,
            amount: dec!(464.80),
            reason: PartReason::PriceAbovePart {
                label: "INTL".into(),
                price: dec!(761.74),
            },
            to: vec![BrStocks, BrReits],
        }]
    );
    assert_eq!(bought(&plan, &book, "ACAO3"), dec!(860));
    assert_eq!(bought(&plan, &book, "FUND11"), dec!(130));
    assert_eq!(bought(&plan, &book, "INTL"), Decimal::ZERO);
    assert_eq!(plan.invested, dec!(990));
    // Sobra só o troco do arredondamento das cotas, não a parte inteira.
    assert_eq!(plan.change, dec!(10));
    assert_eq!(plan.unallocated, Decimal::ZERO);
    assert_eq!(plan.invested + plan.change + plan.unallocated, plan.amount);
    // Quem não é membro e quem está fora nunca recebem.
    for label in ["NAOM3", "FORA11", "FORB11"] {
        assert_eq!(bought(&plan, &book, label), Decimal::ZERO, "{label}");
    }
}

#[test]
fn a_class_without_a_member_in_the_portfolio_passes_its_part() {
    let (mut book, mut mix) = case();
    // Sem a INTL: em Internacionais só os membros de fora.
    book.holdings[3].excluded = true;
    book.holdings[3].value = Decimal::ZERO;
    mix.members.retain(|i| *i != 3);
    let plan = book.plan(&Strategy::Basket(mix), dec!(1000));
    let notices = moved(&plan);
    assert_eq!(notices.len(), 1, "{:#?}", plan.notices);
    let Notice::BasketPartMoved {
        asset_class,
        amount,
        reason,
        to,
    } = notices[0]
    else {
        unreachable!()
    };
    assert_eq!(*asset_class, IntlStocks);
    assert_eq!(*amount, dec!(464.80));
    assert_eq!(*reason, PartReason::NoMemberInPortfolio);
    assert_eq!(to, &vec![BrStocks, BrReits]);
    // O aviso da cesta substitui o da classe bloqueada do motor.
    assert!(!plan
        .notices
        .iter()
        .any(|n| matches!(n, Notice::ClassBlocked { .. })));
    assert_eq!(plan.invested, dec!(990));
}

#[test]
fn a_member_without_a_score_cannot_receive_and_says_who() {
    let (mut book, mix) = case();
    book.holdings[3].score = None;
    book.holdings[3].unit_price = Some(dec!(50));
    let plan = book.plan(&Strategy::Basket(mix), dec!(1000));
    assert!(plan.notices.contains(&Notice::BasketPartMoved {
        asset_class: IntlStocks,
        amount: dec!(464.80),
        reason: PartReason::MembersCannotReceive {
            labels: vec!["INTL".into()],
        },
        to: vec![BrStocks, BrReits],
    }));
    // O aviso de ativo dele continua (é a classe escolhida).
    assert!(plan.notices.contains(&Notice::AssetsWithoutScore {
        labels: vec!["INTL".into()]
    }));
}

#[test]
fn when_no_class_buys_the_value_stays_out_with_a_notice_per_class() {
    let (mut book, mix) = case();
    book.holdings[0].unit_price = Some(dec!(5000));
    book.holdings[2].unit_price = Some(dec!(5000));
    let plan = book.plan(&Strategy::Basket(mix), dec!(1000));
    assert!(plan.items.is_empty(), "{:#?}", plan.items);
    assert_eq!(plan.invested, Decimal::ZERO);
    assert_eq!(plan.change + plan.unallocated, dec!(1000));
    let notices = moved(&plan);
    assert_eq!(notices.len(), 3, "{:#?}", plan.notices);
    for notice in notices {
        let Notice::BasketPartMoved { to, .. } = notice else {
            unreachable!()
        };
        assert!(to.is_empty());
    }
}

#[test]
fn a_part_that_only_buys_after_the_others_left_is_tried_again() {
    let (mut book, mix) = case();
    // FIIs: R$ 70,40 não compram uma FUND11 a R$ 100; Internacionais não
    // compram a INTL. Ações Nacionais leva o aporte inteiro.
    book.holdings[2].unit_price = Some(dec!(100));
    let plan = book.plan(&Strategy::Basket(mix), dec!(1000));
    let classes: Vec<AssetClass> = moved(&plan)
        .iter()
        .map(|n| match n {
            Notice::BasketPartMoved { asset_class, .. } => *asset_class,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(classes, vec![BrReits, IntlStocks]);
    assert_eq!(bought(&plan, &book, "ACAO3"), dec!(1000));
    assert_eq!(plan.change, Decimal::ZERO);
}

#[test]
fn when_every_class_buys_nothing_changes() {
    let (mut book, mix) = case();
    book.holdings[3].unit_price = Some(dec!(100));
    let basket = book.plan(&Strategy::Basket(mix.clone()), dec!(1000));
    assert!(moved(&basket).is_empty(), "{:#?}", basket.notices);
    let directed = book
        .only_members(&mix)
        .plan(&Strategy::Directed(mix.shares.clone()), dec!(1000));
    assert_eq!(basket, directed);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Em qualquer preço: o dinheiro fecha, quem está fora nunca recebe, e a
    /// classe que passou a parte não compra nada.
    #[test]
    fn the_money_closes_and_outsiders_never_receive(
        prices in proptest::collection::vec(1u32..120_000, 4),
        amount in 0u32..500_000,
    ) {
        let (mut book, mix) = case();
        for (slot, cents) in [0usize, 2, 3, 4].into_iter().zip(&prices) {
            book.holdings[slot].unit_price = Some(Decimal::new(i64::from(*cents), 2));
        }
        let amount = Decimal::new(i64::from(amount), 2);
        let plan = book.plan(&Strategy::Basket(mix), amount);
        prop_assert_eq!(plan.invested + plan.change + plan.unallocated, plan.amount);
        for label in ["NAOM3", "FORA11", "FORB11"] {
            prop_assert_eq!(bought(&plan, &book, label), Decimal::ZERO);
        }
        for notice in moved(&plan) {
            let Notice::BasketPartMoved { asset_class, to, .. } = notice else { unreachable!() };
            prop_assert!(!to.contains(asset_class));
            prop_assert!(plan.items.iter().all(|i| i.asset_class != *asset_class));
        }
    }
}
