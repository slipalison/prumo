//! Os testes de unidade da entrada das estratégias (consulta e partes).

use super::board::{parse_query, percent_decode};
use super::*;
use rust_decimal_macros::dec;

#[test]
fn the_query_reads_repeated_classes_and_the_mix() {
    let q = parse_query(Some(
        "directed=br_reits&directed=br_stocks&mix=br_reits%3A60%2Cbr_stocks%3A40&amount=1500&deadline=2028-12",
    ))
    .unwrap();
    assert_eq!(q.directed, vec![AssetClass::BrReits, AssetClass::BrStocks]);
    assert_eq!(q.amount, Some(dec!(1500)));
    assert_eq!(q.deadline.as_deref(), Some("2028-12"));
    assert_eq!(
        q.mix,
        Some(vec![
            ClassShare {
                asset_class: AssetClass::BrReits,
                share: dec!(60)
            },
            ClassShare {
                asset_class: AssetClass::BrStocks,
                share: dec!(40)
            },
        ])
    );
    assert!(parse_query(Some("mix=br_reits:60,br_stocks:30")).is_err());
    assert!(parse_query(Some("directed=gold")).is_err());
    assert!(parse_query(Some("other=1")).is_err());
    assert!(parse_query(Some("deadline=2028-13")).is_err());
    assert_eq!(percent_decode("a%2Cb+c%"), "a,b c%");
}

#[test]
fn shares_are_checked() {
    let share = |c, s| ShareRequest {
        asset_class: c,
        share: s,
    };
    assert_eq!(
        checked_shares(vec![]).unwrap_err().code,
        "strategy_class_required"
    );
    assert_eq!(
        checked_shares(vec![share(AssetClass::BrReits, dec!(90))])
            .unwrap_err()
            .code,
        "shares_must_sum_100"
    );
    assert!(checked_shares(vec![share(AssetClass::BrReits, dec!(33.333))]).is_err());
    assert!(checked_shares(vec![
        share(AssetClass::BrReits, dec!(50)),
        share(AssetClass::BrReits, dec!(50))
    ])
    .is_err());
    assert!(checked_shares(vec![
        share(AssetClass::BrReits, dec!(58.33)),
        share(AssetClass::BrStocks, dec!(41.67))
    ])
    .is_ok());
    // A cesta pede as classes, como o direcionado, e sai sem membros (quem
    // faz a conta a monta com o dado de agora).
    let basket = |classes| StrategyRequest {
        kind: StrategyKind::Basket,
        classes,
        objective_id: None,
    };
    assert_eq!(
        checked_strategy(Some(basket(None))).unwrap_err().code,
        "strategy_class_required"
    );
    let (Strategy::Basket(mix), _) = checked_strategy(Some(basket(Some(vec![share(
        AssetClass::BrReits,
        dec!(100),
    )]))))
    .unwrap() else {
        panic!("cesta");
    };
    assert_eq!(mix.shares.len(), 1);
    assert!(mix.members.is_empty() && mix.symbols.is_empty());
}
