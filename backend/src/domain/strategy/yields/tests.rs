//! Os exemplos do § 3.7 da proposta (o rendimento do cenário) e as
//! propriedades do § 6.3. Valores fictícios; janelas da mais nova para a mais
//! velha.

use super::*;
use crate::domain::income::estimate::B3_FRESH_FOR;
use rust_decimal_macros::dec;
use time::macros::date;

const TODAY: Date = date!(2026 - 12 - 04);

/// Um provento no meio da janela `k` (100 dias depois do começo dela).
fn mid(k: usize) -> Date {
    TODAY - Duration::days(TRAILING_DAYS * k as i64 + 100)
}

fn payout(ex_date: Date, gross: Decimal, kind: IncomeKind) -> Payout {
    Payout {
        ex_date,
        pay_date: None,
        gross,
        kind,
    }
}

/// O histórico do Yahoo com `windows` inteiras: um provento no meio de cada
/// janela que pagou e um centavo no meio da janela seguinte à mais velha,
/// para ela ser a primeira data conhecida (e a janela dele não ser inteira).
fn history(windows: &[Decimal]) -> Vec<Payout> {
    let mut out: Vec<Payout> = windows
        .iter()
        .enumerate()
        .filter(|(_, g)| **g > Decimal::ZERO)
        .map(|(k, g)| payout(mid(k), *g, IncomeKind::Dividend))
        .collect();
    out.push(payout(mid(windows.len()), dec!(0.01), IncomeKind::Dividend));
    out
}

fn yahoo(windows: &[Decimal], origin: TaxOrigin) -> ScenarioIncome {
    let history = history(windows);
    scenario(
        Sources {
            labeled: None,
            history: Some(&history),
            history_as_of: None,
        },
        origin,
        TODAY,
    )
    .unwrap()
}

fn yield_percent(per_unit: Decimal, price: Decimal) -> Decimal {
    (per_unit / price * dec!(100)).round_dp(2)
}

#[test]
fn scenario_yield_is_the_mean_of_up_to_five_windows() {
    let s = yahoo(
        &[dec!(1.10), dec!(1.05), dec!(1.00), dec!(0.95), dec!(0.90)],
        TaxOrigin::BrazilReit,
    );
    assert_eq!(s.unit, Some(dec!(1.00)));
    assert_eq!(s.count, 5);
    assert_eq!(yield_percent(s.unit.unwrap(), dec!(12.50)), dec!(8.00));
    assert_eq!(yield_percent(s.unit_12m, dec!(12.50)), dec!(8.80));
    assert_eq!(s.marks, vec![Mark::Rising]);
}

#[test]
fn a_cut_is_marked_and_the_mean_stays() {
    let s = yahoo(
        &[dec!(0.60), dec!(0.90), dec!(1.10), dec!(1.20), dec!(1.30)],
        TaxOrigin::BrazilReit,
    );
    assert_eq!(s.unit, Some(dec!(1.02)));
    assert_eq!(yield_percent(s.unit.unwrap(), dec!(10)), dec!(10.20));
    assert_eq!(yield_percent(s.unit_12m, dec!(10)), dec!(6.00));
    assert_eq!(
        s.marks,
        vec![
            Mark::Cut {
                percent: dec!(-46.67)
            },
            Mark::Falling
        ]
    );
}

#[test]
fn a_jump_is_marked() {
    let s = yahoo(
        &[dec!(1.10), dec!(0.60), dec!(0.60), dec!(0.60), dec!(0.60)],
        TaxOrigin::BrazilReit,
    );
    assert_eq!(s.unit, Some(dec!(0.70)));
    assert_eq!(yield_percent(s.unit_12m, dec!(10)), dec!(11.00));
    assert_eq!(
        s.marks,
        vec![Mark::Grew {
            percent: dec!(83.33)
        }]
    );
}

#[test]
fn short_history_averages_what_exists() {
    let s = yahoo(&[dec!(1.10), dec!(1.00), dec!(0.90)], TaxOrigin::BrazilReit);
    assert_eq!(s.unit, Some(dec!(1.00)));
    assert_eq!(s.count, 3);
    assert!(s.marks.contains(&Mark::ShortHistory { years: 3 }));
    assert!(s.marks.contains(&Mark::Rising));
    assert_eq!(s.windows[3], None, "janela antes do primeiro provento");
}

#[test]
fn one_whole_window_is_the_twelve_months() {
    // Paga há mais de 12 e menos de 24 meses.
    let history = vec![
        payout(mid(0), dec!(1.10), IncomeKind::Dividend),
        payout(
            TODAY - Duration::days(400),
            dec!(0.50),
            IncomeKind::Dividend,
        ),
    ];
    let s = scenario(
        Sources {
            labeled: None,
            history: Some(&history),
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert_eq!(s.unit, Some(dec!(1.10)));
    assert_eq!(s.count, 1);
    assert_eq!(s.marks, vec![Mark::ShortHistory { years: 1 }]);
}

#[test]
fn under_a_year_counts_the_twelve_months() {
    // Paga há 200 dias: sem janela inteira para a média, o cenário conta o que
    // a cota pagou nos 12 meses (a regra da decisão 7 do outro lado), com a
    // marca, e o calendário é o dos 12 meses.
    let history = vec![
        Payout {
            pay_date: Some(TODAY - Duration::days(190)),
            ..payout(
                TODAY - Duration::days(200),
                dec!(0.30),
                IncomeKind::Dividend,
            )
        },
        payout(TODAY - Duration::days(20), dec!(0.20), IncomeKind::Dividend),
    ];
    let s = scenario(
        Sources {
            labeled: None,
            history: Some(&history),
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert_eq!(s.unit, Some(dec!(0.50)));
    assert_eq!(s.unit_12m, dec!(0.50));
    assert_eq!(s.count, 0);
    assert_eq!(s.average_gross, Decimal::ZERO);
    assert_eq!(s.marks, vec![Mark::InsufficientHistory]);
    assert_eq!(s.months, s.months_12m);
    assert_eq!(s.months.iter().copied().sum::<Decimal>(), dec!(0.50));
    assert_eq!(s.windows, [Some(dec!(0.50)), None, None, None, None]);
}

#[test]
fn never_paid_counts_zero_with_its_own_mark() {
    // ETF de acumulação: o histórico foi lido e não tem provento nenhum. Não
    // é "menos de um ano": conta zero, com a marca própria e sem a do IR.
    let empty: Vec<Payout> = Vec::new();
    for (labeled, origin) in [
        (None, TaxOrigin::B3Other),
        (Some(empty.as_slice()), TaxOrigin::BrazilStock),
        (None, TaxOrigin::UsEquity),
    ] {
        let s = scenario(
            Sources {
                labeled,
                history: Some(&empty),
                history_as_of: None,
            },
            origin,
            TODAY,
        )
        .unwrap();
        assert_eq!(s.unit, Some(Decimal::ZERO));
        assert_eq!(s.unit_12m, Decimal::ZERO);
        assert_eq!(s.count, 0);
        assert_eq!(s.first_payment, None);
        assert_eq!(s.marks, vec![Mark::NeverPaid], "{origin:?}");
        assert_eq!(s.months, [Decimal::ZERO; 12]);
        assert_eq!(s.windows, [Some(Decimal::ZERO), None, None, None, None]);
    }
}

#[test]
fn never_paid_is_zero_money_in_the_book() {
    // O dinheiro posto em quem nunca pagou compra renda zero, pelas duas bases.
    let empty: Vec<Payout> = Vec::new();
    let s = scenario(
        Sources {
            labeled: None,
            history: Some(&empty),
            history_as_of: None,
        },
        TaxOrigin::B3Other,
        TODAY,
    )
    .unwrap();
    let y = crate::domain::strategy::AssetYield::of(&s, dec!(100));
    assert_eq!(y.scenario, Some(Decimal::ZERO));
    assert_eq!(y.recent, Decimal::ZERO);
}

#[test]
fn stopped_paying_counts_zero() {
    let s = yahoo(
        &[dec!(0), dec!(1.00), dec!(1.00), dec!(1.00), dec!(1.00)],
        TaxOrigin::BrazilReit,
    );
    assert_eq!(s.unit, Some(Decimal::ZERO));
    assert_eq!(s.marks, vec![Mark::Stopped]);
    // A média vai ao lado: 0,80.
    assert_eq!(s.average_gross, dec!(0.80));
}

#[test]
fn a_whole_window_without_payment_counts_zero() {
    let s = yahoo(
        &[dec!(1.00), dec!(1.00), dec!(1.00), dec!(0), dec!(1.00)],
        TaxOrigin::BrazilReit,
    );
    assert_eq!(s.unit, Some(dec!(0.80)));
    assert_eq!(s.windows[3], Some(Decimal::ZERO));
    assert_eq!(
        s.marks,
        vec![Mark::Grew {
            percent: dec!(33.33)
        }]
    );
}

#[test]
fn an_outlier_year_is_marked() {
    let s = yahoo(
        &[dec!(1.00), dec!(1.00), dec!(3.00), dec!(1.00), dec!(1.00)],
        TaxOrigin::BrazilReit,
    );
    assert_eq!(s.unit, Some(dec!(1.40)));
    assert_eq!(
        s.marks,
        vec![
            Mark::Cut {
                percent: dec!(-33.33)
            },
            Mark::OutlierYear { window: 2 }
        ]
    );
}

#[test]
fn net_factor_uses_todays_rule_and_the_recent_mix() {
    let labeled = vec![
        payout(mid(0), dec!(1.20), IncomeKind::Dividend),
        payout(mid(0) + Duration::days(30), dec!(0.80), IncomeKind::Jcp),
    ];
    let history = history(&[dec!(2.00); 5]);
    let s = scenario(
        Sources {
            labeled: Some(&labeled),
            history: Some(&history),
            history_as_of: None,
        },
        TaxOrigin::BrazilStock,
        TODAY,
    )
    .unwrap();
    assert_eq!(s.net_factor, dec!(0.93));
    assert_eq!(s.unit, Some(dec!(1.86)));
    assert_eq!(yield_percent(s.unit.unwrap(), dec!(30)), dec!(6.20));
    assert_eq!(s.unit_12m, dec!(1.86));
    assert!(s.marks.is_empty(), "{:?}", s.marks);
    // O calendário perde o JCP no mês dele: Σ = u12.
    assert_eq!(s.months_12m.iter().copied().sum::<Decimal>(), dec!(1.86));
}

#[test]
fn a_stock_without_labels_counts_jcp_on_everything() {
    let s = yahoo(&[dec!(2.00); 5], TaxOrigin::BrazilStock);
    assert_eq!(s.net_factor, dec!(0.825));
    assert!(s.marks.contains(&Mark::TaxCompositionUnknown));
    let us = yahoo(&[dec!(2.00); 5], TaxOrigin::UsEquity);
    assert_eq!(us.unit, Some(dec!(1.40)));
    let bdr = yahoo(&[dec!(2.00); 5], TaxOrigin::B3Other);
    assert_eq!(bdr.unit, Some(dec!(2.00)));
    assert!(bdr.marks.contains(&Mark::TaxNotDeducted));
}

#[test]
fn a_b3_etf_has_the_withholding_of_its_kind() {
    // Renda variável: 15% na distribuição (Lei 14.754/2023, art. 24).
    let equity = yahoo(&[dec!(2.00); 5], TaxOrigin::b3_etf(false));
    assert_eq!(equity.net_factor, dec!(0.85));
    assert_eq!(equity.unit, Some(dec!(1.70)));
    assert!(equity.marks.is_empty(), "{:?}", equity.marks);
    // Renda fixa: de 15% a 25% pelo prazo médio; a conta usa 25% e diz.
    let fixed = yahoo(&[dec!(2.00); 5], TaxOrigin::b3_etf(true));
    assert_eq!(fixed.unit, Some(dec!(1.50)));
    assert!(fixed.marks.contains(&Mark::EtfTaxByDuration));
}

#[test]
fn the_portfolio_finds_the_b3_etf_by_its_identification_in_any_class() {
    use crate::domain::questionnaire::{
        EtfEvidence, EtfIdentity, EtfType, EtfVenue, Resolution, Why,
    };
    let etf = |evidence, suggested| Resolution {
        questionnaire: None,
        why: Why::Frozen,
        identity: Some(EtfIdentity {
            venue: EtfVenue::B3,
            evidence,
            fund_name: None,
        }),
        suggested,
    };
    let of = |class, r: &Resolution| TaxOrigin::of_asset(class, Market::B3, r);
    let listed = etf(EtfEvidence::B3List, Some(EtfType::Broad));
    assert_eq!(
        of(AssetClass::BrStocks, &listed),
        Some(TaxOrigin::b3_etf(false))
    );
    assert_eq!(
        of(AssetClass::IntlStocks, &listed),
        Some(TaxOrigin::b3_etf(false))
    );
    let rf = etf(EtfEvidence::B3ListFixedIncome, Some(EtfType::FixedIncome));
    assert_eq!(
        of(AssetClass::FixedIncome, &rf),
        Some(TaxOrigin::b3_etf(true))
    );
    let by_name = etf(EtfEvidence::IndexFundName, Some(EtfType::FixedIncome));
    assert_eq!(
        of(AssetClass::BrStocks, &by_name),
        Some(TaxOrigin::b3_etf(true))
    );
    let stock = Resolution {
        identity: None,
        ..listed.clone()
    };
    assert_eq!(
        of(AssetClass::BrStocks, &stock),
        Some(TaxOrigin::BrazilStock)
    );
}

#[test]
fn sources_that_disagree_fall_back_to_the_recent_window() {
    let labeled = vec![payout(mid(0), dec!(1.20), IncomeKind::ReitIncome)];
    let history = history(&[
        dec!(12.00),
        dec!(11.00),
        dec!(12.00),
        dec!(12.50),
        dec!(13.00),
    ]);
    let s = scenario(
        Sources {
            labeled: Some(&labeled),
            history: Some(&history),
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert_eq!(s.count, 1);
    assert_eq!(s.unit, Some(dec!(1.20)));
    assert_eq!(yield_percent(s.unit.unwrap(), dec!(10)), dec!(12.00));
    assert!(s.marks.contains(&Mark::SourcesDisagree {
        yahoo: dec!(12.00),
        b3: dec!(1.20)
    }));
    assert!(s.marks.contains(&Mark::ShortHistory { years: 1 }));
}

#[test]
fn the_calendar_is_the_recent_one_scaled_to_the_mean() {
    let history = vec![
        payout(date!(2026 - 05 - 15), dec!(0.55), IncomeKind::Dividend),
        payout(date!(2026 - 11 - 16), dec!(0.55), IncomeKind::Dividend),
        payout(date!(2025 - 05 - 15), dec!(0.45), IncomeKind::Dividend),
        payout(date!(2025 - 11 - 17), dec!(0.45), IncomeKind::Dividend),
        // Uma janela antes, só para ela ser o começo do histórico.
        payout(date!(2024 - 11 - 18), dec!(0.40), IncomeKind::Dividend),
    ];
    let s = scenario(
        Sources {
            labeled: None,
            history: Some(&history),
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert_eq!((s.unit, s.unit_12m), (Some(dec!(1.00)), dec!(1.10)));
    assert_eq!(s.months_12m[4], dec!(0.55));
    assert_eq!(s.months_12m[10], dec!(0.55));
    assert_eq!(s.months[4], dec!(0.50));
    assert_eq!(s.months[10], dec!(0.50));
    assert_eq!(s.months.iter().copied().sum::<Decimal>(), dec!(1.00));
}

#[test]
fn dividends_above_the_monthly_threshold_lose_ten_percent() {
    assert_eq!(net_dividend(dec!(60000)), dec!(54000));
    assert_eq!(net_dividend(dec!(50000)), dec!(50000));
}

#[test]
fn amortization_stays_out_of_the_recent_window() {
    let labeled = vec![
        payout(mid(0), dec!(1.00), IncomeKind::ReitIncome),
        payout(mid(0), dec!(0.40), IncomeKind::Amortization),
    ];
    let history = history(&[dec!(1.40), dec!(1.00), dec!(1.00), dec!(1.00), dec!(1.00)]);
    let s = scenario(
        Sources {
            labeled: Some(&labeled),
            history: Some(&history),
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert_eq!(s.recent_gross, dec!(1.00));
    assert_eq!(s.unit, Some(dec!(1.00)));
    assert!(s
        .marks
        .contains(&Mark::AmortizationExcluded { amount: dec!(0.40) }));
}

#[test]
fn without_the_long_history_the_twelve_months_go() {
    let labeled = vec![payout(mid(0), dec!(1.00), IncomeKind::ReitIncome)];
    let s = scenario(
        Sources {
            labeled: Some(&labeled),
            history: None,
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert_eq!(s.unit, Some(dec!(1.00)));
    assert_eq!(
        s.marks,
        vec![Mark::HistoryPending, Mark::ShortHistory { years: 1 }]
    );
    assert!(scenario(Sources::default(), TaxOrigin::BrazilReit, TODAY).is_none());
}

#[test]
fn a_contract_pays_what_it_says() {
    let s = contract(&[
        (date!(2027 - 02 - 15), dec!(10)),
        (date!(2027 - 08 - 15), dec!(10)),
    ]);
    assert_eq!((s.unit, s.unit_12m), (Some(dec!(20)), dec!(20)));
    assert_eq!(s.months[1], dec!(10));
    assert!(s.marks.is_empty());
}

#[test]
fn origins_follow_class_and_market() {
    assert_eq!(
        TaxOrigin::of(AssetClass::BrStocks, Market::B3),
        Some(TaxOrigin::BrazilStock)
    );
    assert_eq!(
        TaxOrigin::of(AssetClass::BrReits, Market::B3),
        Some(TaxOrigin::BrazilReit)
    );
    assert_eq!(
        TaxOrigin::of(AssetClass::IntlStocks, Market::B3),
        Some(TaxOrigin::B3Other)
    );
    assert_eq!(
        TaxOrigin::of(AssetClass::UsReits, Market::Us),
        Some(TaxOrigin::UsEquity)
    );
    assert_eq!(TaxOrigin::of(AssetClass::Crypto, Market::Crypto), None);
    for mark in [
        Mark::ShortHistory { years: 2 },
        Mark::HistoryPending,
        Mark::InsufficientHistory,
        Mark::NeverPaid,
        Mark::Stopped,
        Mark::Cut { percent: dec!(-30) },
        Mark::Grew { percent: dec!(30) },
        Mark::Falling,
        Mark::Rising,
        Mark::OutlierYear { window: 1 },
        Mark::SourcesDisagree {
            yahoo: dec!(1),
            b3: dec!(2),
        },
        Mark::AmortizationExcluded { amount: dec!(1) },
        Mark::TaxCompositionUnknown,
        Mark::TaxNotDeducted,
    ] {
        assert!(!mark.code().is_empty());
    }
}

mod properties {
    use super::*;
    use proptest::prelude::*;

    fn arb_windows() -> impl Strategy<Value = Vec<Decimal>> {
        prop::collection::vec(0u32..400, 1..=5).prop_map(|cents| {
            cents
                .into_iter()
                .map(|c| Decimal::new(i64::from(c), 2))
                .collect()
        })
    }

    fn arb_origin() -> impl Strategy<Value = TaxOrigin> {
        prop_oneof![
            Just(TaxOrigin::BrazilStock),
            Just(TaxOrigin::BrazilReit),
            Just(TaxOrigin::UsEquity),
            Just(TaxOrigin::B3Other),
        ]
    }

    const EPS: Decimal = Decimal::from_parts(1, 0, 0, false, 12);

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]

        #[test]
        fn the_mean_stays_between_the_windows(windows in arb_windows(), origin in arb_origin()) {
            let s = yahoo(&windows, origin);
            let u = s.unit.unwrap();
            let f = s.net_factor;
            prop_assert!(f >= Decimal::ZERO && f <= Decimal::ONE);
            let min = windows.iter().copied().min().unwrap();
            let max = windows.iter().copied().max().unwrap();
            prop_assert!(min * f <= u + EPS && u <= max * f + EPS, "{min} {u} {max}");
            // Σ do calendário = u.
            let sum: Decimal = s.months.iter().copied().sum();
            prop_assert!((sum - u).abs() < EPS, "{sum} != {u}");
            // Parou ⟺ u = 0 com os 12 meses em zero.
            prop_assert_eq!(s.has("stopped"), windows[0].is_zero());
            prop_assert_eq!(u.is_zero(), windows[0].is_zero());
            // Cortou e cresceu nunca juntos.
            prop_assert!(!(s.has("cut") && s.has("grew")));
        }

        #[test]
        fn equal_windows_have_no_divergence(value in 1u32..400, n in 1usize..=5) {
            let windows = vec![Decimal::new(i64::from(value), 2); n];
            let s = yahoo(&windows, TaxOrigin::BrazilReit);
            prop_assert_eq!(s.unit, Some(s.unit_12m));
            for code in ["cut", "grew", "falling", "rising", "outlier_year"] {
                prop_assert!(!s.has(code), "{code}");
            }
        }

        #[test]
        fn shuffling_the_older_windows_keeps_the_mean(windows in arb_windows(), seed in any::<u64>()) {
            let mut shuffled = windows.clone();
            if shuffled.len() > 2 {
                let tail = &mut shuffled[1..];
                let len = tail.len();
                tail.rotate_left((seed as usize) % len);
                tail.swap(0, len - 1);
            }
            let a = yahoo(&windows, TaxOrigin::BrazilReit).unit.unwrap();
            let b = yahoo(&shuffled, TaxOrigin::BrazilReit).unit.unwrap();
            prop_assert!((a - b).abs() < EPS, "{a} != {b}");
        }

        #[test]
        fn a_window_equal_to_the_mean_changes_nothing(windows in prop::collection::vec(1u32..400, 1..=4)) {
            let windows: Vec<Decimal> = windows.into_iter().map(|c| Decimal::new(i64::from(c), 2)).collect();
            let before = yahoo(&windows, TaxOrigin::BrazilReit).unit.unwrap();
            let mean = windows.iter().copied().sum::<Decimal>() / Decimal::from(windows.len());
            let mut longer = windows.clone();
            longer.push(mean.round_dp(12));
            let after = yahoo(&longer, TaxOrigin::BrazilReit).unit.unwrap();
            prop_assert!((before - after).abs() < dec!(0.000000001), "{before} != {after}");
        }

        #[test]
        fn amortization_never_enters_the_recent_window(gross in 1u32..400, amort in 1u32..400) {
            let gross = Decimal::new(i64::from(gross), 2);
            let labeled = vec![payout(mid(0), gross, IncomeKind::ReitIncome)];
            let mut with = labeled.clone();
            with.push(payout(mid(0), Decimal::new(i64::from(amort), 2), IncomeKind::Amortization));
            let sources = |l: &[Payout]| scenario(Sources { labeled: Some(l), history: None, history_as_of: None }, TaxOrigin::BrazilReit, TODAY).unwrap();
            let (a, b) = (sources(&labeled), sources(&with));
            prop_assert_eq!(a.recent_gross, b.recent_gross);
            prop_assert_eq!(a.unit, b.unit);
            prop_assert!(b.has("amortization_excluded"));
        }
    }
}

fn announcement(record: Date, label: &str, rate: Decimal) -> CashAnnouncement {
    CashAnnouncement {
        issuer: "FICT".to_owned(),
        isin: "BRFICTCTF000".to_owned(),
        label: label.to_owned(),
        record_date: record,
        rate,
        pay_date: None,
        approved_on: None,
        related_to: None,
    }
}

#[test]
fn labeled_payouts_split_by_the_later_events_and_keep_the_label() {
    // 1,00 por cota antes de um desdobramento 1:10 (fator 900%) e 0,10 depois:
    // na cota de hoje, os dois são 0,10.
    let cash = [
        announcement(date!(2026 - 03 - 10), "RENDIMENTO", dec!(1.00)),
        announcement(date!(2026 - 09 - 10), "AMORTIZACAO", dec!(0.10)),
    ];
    let stock = [StockAnnouncement {
        issuer: "FICT".to_owned(),
        isin: "BRFICTCTF000".to_owned(),
        label: "DESDOBRAMENTO".to_owned(),
        record_date: date!(2026 - 06 - 01),
        factor: dec!(900),
        approved_on: None,
    }];
    let payouts = labeled_payouts(&cash, &stock, AssetClass::BrReits, TODAY);
    assert_eq!(payouts.len(), 2);
    assert_eq!(payouts[0].gross, dec!(0.10));
    assert_eq!(payouts[0].kind, IncomeKind::ReitIncome);
    assert_eq!(payouts[0].ex_date, date!(2026 - 03 - 11));
    assert_eq!(payouts[1].gross, dec!(0.10));
    assert_eq!(payouts[1].kind, IncomeKind::Amortization);
    let history = history_payouts([(date!(2026 - 05 - 02), dec!(0.20))], dec!(5.5));
    assert_eq!(history[0].gross, dec!(1.1));
    assert_eq!(history[0].kind, IncomeKind::Dividend);
}

#[test]
fn scenario_of_takes_the_fresh_b3_and_falls_back_to_the_history() {
    let now = OffsetDateTime::new_utc(TODAY, time::Time::from_hms(15, 0, 0).unwrap());
    let cash = [announcement(mid(0), "RENDIMENTO", dec!(1.20))];
    let long = history(&[dec!(1.20), dec!(1.00), dec!(1.00), dec!(1.00), dec!(1.00)]);
    let fresh = Announced {
        cash: &cash,
        stock: &[],
        fetched_at: now - Duration::days(1),
        fresh_for: B3_FRESH_FOR,
    };
    let (income, source) = scenario_of(
        Some(fresh),
        YahooRead::Read(long.as_slice(), now),
        AssetClass::BrReits,
        TaxOrigin::BrazilReit,
        TODAY,
        now,
    )
    .unwrap();
    assert_eq!(source, RecentSource::B3);
    assert_eq!(income.recent_gross, dec!(1.20));
    assert_eq!(income.count, 5);
    // A B3 velha (fora do ar há dias) com o Yahoo guardado: o Yahoo.
    let stale = Announced {
        fetched_at: now - Duration::days(4),
        ..fresh
    };
    let (_, source) = scenario_of(
        Some(stale),
        YahooRead::Read(long.as_slice(), now),
        AssetClass::BrReits,
        TaxOrigin::BrazilReit,
        TODAY,
        now,
    )
    .unwrap();
    assert_eq!(source, RecentSource::Yahoo);
    // Sem o Yahoo, a B3 velha vale (e o histórico fica pendente).
    let (income, source) = scenario_of(
        Some(stale),
        YahooRead::NotYet,
        AssetClass::BrReits,
        TaxOrigin::BrazilReit,
        TODAY,
        now,
    )
    .unwrap();
    assert_eq!(source, RecentSource::B3);
    assert!(income.has("history_pending"));
    assert!(scenario_of(
        None,
        YahooRead::NotYet,
        AssetClass::BrReits,
        TaxOrigin::BrazilReit,
        TODAY,
        now
    )
    .is_none());
    assert_eq!(
        RecentSource::parse(RecentSource::Yahoo.as_str()),
        Some(RecentSource::Yahoo)
    );
    assert_eq!(RecentSource::parse("cvm"), None);
}

/// Conferência C-1: o Yahoo lido antes da última data ex não "discorda" da
/// B3. Ação que paga 0,60 por semestre; ficou ex há 185 e há 3 dias; o Yahoo
/// foi lido há 5 dias (só tem o de 185).
#[test]
fn sources_compare_only_the_period_both_cover() {
    let labeled = vec![
        payout(
            TODAY - Duration::days(185),
            dec!(0.60),
            IncomeKind::Dividend,
        ),
        payout(TODAY - Duration::days(3), dec!(0.60), IncomeKind::Dividend),
    ];
    let mut long = history(&[dec!(0), dec!(1.00), dec!(0.90), dec!(0.80), dec!(0.70)]);
    long.push(payout(
        TODAY - Duration::days(185),
        dec!(0.60),
        IncomeKind::Dividend,
    ));
    let read = |as_of| {
        scenario(
            Sources {
                labeled: Some(&labeled),
                history: Some(&long),
                history_as_of: as_of,
            },
            TaxOrigin::BrazilStock,
            TODAY,
        )
        .unwrap()
    };
    let s = read(Some(TODAY - Duration::days(5)));
    assert_eq!(s.count, 5, "{:?}", s.marks);
    assert_eq!(s.unit, Some(dec!(0.92)));
    assert!(!s.has("sources_disagree"));
    // Sem o dia da leitura, a comparação inteira (o defeito de antes).
    assert!(read(None).has("sources_disagree"));
}

/// Conferência C-7: a amortização que o Yahoo não traz não faz as fontes
/// "não fecharem": o Yahoo bate com o recorrente.
#[test]
fn an_amortization_the_history_lacks_still_closes() {
    let mut labeled: Vec<Payout> = (0..12)
        .map(|m| {
            payout(
                TODAY - Duration::days(15 + 30 * m),
                dec!(0.10),
                IncomeKind::ReitIncome,
            )
        })
        .collect();
    labeled.push(payout(mid(0), dec!(5.00), IncomeKind::Amortization));
    let long = history(&[dec!(1.20); 5]);
    let s = scenario(
        Sources {
            labeled: Some(&labeled),
            history: Some(&long),
            history_as_of: Some(TODAY),
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert!(!s.has("sources_disagree"), "{:?}", s.marks);
    assert_eq!(s.count, 5);
    assert_eq!(s.unit, Some(dec!(1.20)));
    assert!(s.has("amortization_excluded"));
}

/// Conferência C-8: FII de 8 meses com o Yahoo vazio é "menos de um ano",
/// não "fontes não fecham".
#[test]
fn a_new_fund_without_history_is_under_a_year_not_a_disagreement() {
    let labeled: Vec<Payout> = (0..8)
        .map(|m| {
            payout(
                TODAY - Duration::days(15 + 30 * m),
                dec!(0.10),
                IncomeKind::ReitIncome,
            )
        })
        .collect();
    let s = scenario(
        Sources {
            labeled: Some(&labeled),
            history: Some(&[]),
            history_as_of: Some(TODAY),
        },
        TaxOrigin::BrazilReit,
        TODAY,
    )
    .unwrap();
    assert!(s.has("insufficient_history"), "{:?}", s.marks);
    assert!(!s.has("sources_disagree"));
    assert_eq!(s.unit, Some(dec!(0.80)));
}

/// Conferência C-6: a B3 sem anúncio do ISIN com o Yahoo pagando não é
/// "parou de pagar": as fontes não fecham, e a conta fica nos 12 meses.
#[test]
fn a_silent_b3_with_a_paying_history_is_a_disagreement_not_a_stop() {
    let long = history(&[dec!(1.00); 5]);
    let s = scenario(
        Sources {
            labeled: Some(&[]),
            history: Some(&long),
            history_as_of: Some(TODAY),
        },
        TaxOrigin::BrazilStock,
        TODAY,
    )
    .unwrap();
    assert!(s.has("sources_disagree"), "{:?}", s.marks);
    assert!(!s.has("stopped"));
    assert_eq!(s.unit, Some(Decimal::ZERO));
}

/// Conferência C-4: no universo, a releitura do emissor que falha não troca
/// a fonte. FII de 0,10 por mês que amortizou 5,00: a B3 lida há 3 dias e 1
/// hora continua valendo (o Yahoo traria a amortização como renda).
#[test]
fn a_failed_reread_keeps_the_last_good_b3_reading_in_the_universe() {
    use crate::market::income::UNIVERSE_B3_FRESH_FOR;
    let now = OffsetDateTime::new_utc(TODAY, time::Time::from_hms(15, 0, 0).unwrap());
    let mut cash: Vec<CashAnnouncement> = (0..12)
        .map(|m| {
            announcement(
                TODAY - Duration::days(20 + 30 * m),
                "RENDIMENTO",
                dec!(0.10),
            )
        })
        .collect();
    cash.push(announcement(mid(0), "AMORTIZACAO", dec!(5.00)));
    let long = history(&[dec!(6.20), dec!(1.20), dec!(1.20), dec!(1.20), dec!(1.20)]);
    let read = |age: Duration, fresh_for| {
        scenario_of(
            Some(Announced {
                cash: &cash,
                stock: &[],
                fetched_at: now - age,
                fresh_for,
            }),
            YahooRead::Read(long.as_slice(), now),
            AssetClass::BrReits,
            TaxOrigin::BrazilReit,
            TODAY,
            now,
        )
        .unwrap()
    };
    let late = Duration::days(3) + Duration::hours(1);
    let (income, source) = read(late, UNIVERSE_B3_FRESH_FOR);
    assert_eq!(source, RecentSource::B3);
    assert_eq!(income.recent_gross, dec!(1.20));
    assert!(income.has("amortization_excluded"));
    assert!(!income.has("outlier_year"), "{:?}", income.marks);
    // B3 de 4 dias (a releitura dos 3 falhou): continua a fonte.
    let (income, source) = read(Duration::days(4), UNIVERSE_B3_FRESH_FOR);
    assert_eq!(source, RecentSource::B3);
    assert_eq!(income.unit, Some(dec!(1.20)));
    // Fora do prazo do universo (dias sem conseguir ler), o Yahoo.
    let (_, source) = read(Duration::days(8), UNIVERSE_B3_FRESH_FOR);
    assert_eq!(source, RecentSource::Yahoo);
    // A carteira lê todo dia: lá o prazo continua o de 3 dias.
    let (_, source) = read(late, B3_FRESH_FOR);
    assert_eq!(source, RecentSource::Yahoo);
}

/// Conferência C-11: ação com 0,60 de dividendo e 0,40 de restituição de
/// capital pela B3: a restituição sai da renda, como a amortização do FII.
#[test]
fn a_capital_return_of_a_stock_is_not_income() {
    let now = OffsetDateTime::new_utc(TODAY, time::Time::from_hms(15, 0, 0).unwrap());
    let cash = vec![
        announcement(mid(0), "DIVIDENDO", dec!(0.60)),
        announcement(
            mid(0) + Duration::days(10),
            "RESTITUICAO DE CAPITAL",
            dec!(0.40),
        ),
    ];
    let (income, _) = scenario_of(
        Some(Announced {
            cash: &cash,
            stock: &[],
            fetched_at: now,
            fresh_for: B3_FRESH_FOR,
        }),
        YahooRead::NotYet,
        AssetClass::BrStocks,
        TaxOrigin::BrazilStock,
        TODAY,
        now,
    )
    .unwrap();
    assert_eq!(income.recent_gross, dec!(0.60), "{:?}", income.marks);
    assert!(income.has("amortization_excluded"));
}

/// Conferência T-3: o provedor sem o papel (404) é uma resposta. Com a B3, a
/// conta fica nos 12 meses e diz por quê; sem a B3, sem rendimento e sem
/// "nunca pagou" nem "em leitura".
#[test]
fn a_paper_the_provider_does_not_have_says_so() {
    let now = OffsetDateTime::new_utc(TODAY, time::Time::from_hms(15, 0, 0).unwrap());
    let cash = vec![announcement(mid(0), "DIVIDENDO", dec!(0.60))];
    let announced = Announced {
        cash: &cash,
        stock: &[],
        fetched_at: now,
        fresh_for: B3_FRESH_FOR,
    };
    let (income, source) = scenario_of(
        Some(announced),
        YahooRead::Missing(now),
        AssetClass::BrStocks,
        TaxOrigin::BrazilStock,
        TODAY,
        now,
    )
    .unwrap();
    assert_eq!(source, RecentSource::B3);
    assert_eq!(income.recent_gross, dec!(0.60));
    assert!(income.has("no_source_history"), "{:?}", income.marks);
    assert!(!income.has("history_pending"));

    let (alone, _) = scenario_of(
        None,
        YahooRead::Missing(now),
        AssetClass::IntlStocks,
        TaxOrigin::UsEquity,
        TODAY,
        now,
    )
    .unwrap();
    assert_eq!(alone.unit, None);
    assert_eq!(alone.count, 0);
    assert_eq!(alone.marks, vec![Mark::NoSourceHistory]);
    assert!(!alone.has("never_paid"));
    // Nada lido ainda: nenhuma linha.
    assert!(scenario_of(
        None,
        YahooRead::NotYet,
        AssetClass::IntlStocks,
        TaxOrigin::UsEquity,
        TODAY,
        now
    )
    .is_none());
}
