use super::*;
use proptest::prelude::*;
use rust_decimal_macros::dec;
use time::macros::date;
use time::Month;

const TODAY: Date = date!(2026 - 11 - 30);

fn pay(record_date: Date, amount: Decimal) -> Payment {
    Payment {
        record_date,
        amount,
    }
}

fn day(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

/// Um pagamento por mês no dia 27, de `from` a `to` (inclusive), do mesmo valor.
fn monthly(from: YearMonth, to: YearMonth, amount: Decimal) -> Vec<Payment> {
    let mut list = Vec::new();
    let mut at = from;
    while at <= to {
        list.push(pay(day(at.year, at.month, 27), amount));
        at = at.shift(1);
    }
    list
}

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn month(analysis: &Analysis, number: u8) -> &MonthStat {
    &analysis.months[usize::from(number) - 1]
}

#[test]
fn a_monthly_payer_paid_in_every_month_of_all_five_years() {
    // De nov/2021 a out/2026: os 60 meses fechados antes de nov/2026.
    let payments = monthly(ym(2021, 11), ym(2026, 10), dec!(0.85));
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(analysis.history_months, 60);
    assert_eq!(analysis.payments, 60);
    for stat in &analysis.months {
        assert_eq!(
            (stat.years_paid, stat.years_observed),
            (5, 5),
            "mês {}",
            stat.month
        );
        assert_eq!(stat.typical, Some(dec!(0.85)));
        assert_eq!(stat.typical_day, Some(27));
        assert!(stat.paid_last_12m);
    }
    let cadence = analysis.cadence.unwrap();
    assert_eq!(
        cadence,
        Cadence {
            recent_months: 12,
            earlier_months: Some(12),
            changed: false
        }
    );
}

#[test]
fn a_half_yearly_payer_pays_only_in_its_two_months() {
    let mut payments = Vec::new();
    for year in 2020..=2026 {
        payments.push(pay(day(year, 6, 14), dec!(0.40)));
        payments.push(pay(day(year, 12, 18), dec!(0.60)));
    }
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(analysis.history_months, 60);
    // Dez/2026 ainda não fechou: 2020 a 2025 em dezembro e 2021 a 2026 em junho, dentro dos 60 meses.
    assert_eq!(analysis.payments, 10);
    for stat in &analysis.months {
        let pays = stat.month == 6 || stat.month == 12;
        assert_eq!(
            stat.years_paid,
            if pays { 5 } else { 0 },
            "mês {}",
            stat.month
        );
        assert_eq!(stat.years_observed, 5);
        assert_eq!(stat.typical.is_some(), pays);
        assert_eq!(stat.paid_last_12m, pays);
    }
    assert_eq!(month(&analysis, 6).typical, Some(dec!(0.40)));
    assert_eq!(month(&analysis, 6).typical_day, Some(14));
    assert_eq!(
        month(&analysis, 12).last_record_date,
        Some(date!(2025 - 12 - 18))
    );
    assert_eq!(analysis.cadence.unwrap().recent_months, 2);
}

#[test]
fn the_month_of_today_is_not_closed_and_does_not_count() {
    let mut payments = monthly(ym(2025, 11), ym(2026, 10), dec!(1));
    payments.push(pay(day(2026, 11, 12), dec!(1)));
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(analysis.payments, 12);
    assert_eq!(month(&analysis, 11).years_paid, 1);
    assert_eq!(month(&analysis, 11).years_observed, 1);
}

#[test]
fn a_young_payer_reports_how_many_years_it_has() {
    // Primeiro pagamento em mar/2024: de mar/2024 a out/2026, 32 meses.
    let payments = monthly(ym(2024, 3), ym(2026, 10), dec!(1));
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(analysis.history_months, 32);
    // Março aparece em 2024, 2025 e 2026; janeiro, só em 2025 e 2026; novembro, 2024 e 2025.
    assert_eq!(month(&analysis, 3).years_observed, 3);
    assert_eq!(month(&analysis, 1).years_observed, 2);
    assert_eq!(month(&analysis, 11).years_observed, 2);
    for stat in &analysis.months {
        assert_eq!(stat.years_paid, stat.years_observed);
    }
}

#[test]
fn less_than_a_year_has_no_cadence() {
    let payments = monthly(ym(2026, 3), ym(2026, 10), dec!(1));
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(analysis.history_months, 8);
    assert_eq!(analysis.cadence, None);
    assert_eq!(month(&analysis, 3).years_observed, 1);
}

#[test]
fn a_change_from_monthly_to_half_yearly_shows_in_the_cadence() {
    // Mensal até out/2025; depois, só dezembro e junho.
    let mut payments = monthly(ym(2021, 11), ym(2025, 10), dec!(1));
    payments.push(pay(day(2025, 12, 20), dec!(6)));
    payments.push(pay(day(2026, 6, 20), dec!(6)));
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(
        analysis.cadence,
        Some(Cadence {
            recent_months: 2,
            earlier_months: Some(12),
            changed: true
        })
    );
    // A média de 5 anos esconde a mudança; o ritmo de agora, não.
    assert_eq!(month(&analysis, 3).years_paid, 4);
    assert!(!month(&analysis, 3).paid_last_12m);
    assert!(month(&analysis, 6).paid_last_12m);
}

#[test]
fn a_small_change_in_the_number_of_paying_months_is_not_a_change() {
    // Trimestral (4 meses) e depois 6 meses: diferença de 2.
    let mut payments = Vec::new();
    for year in 2021..=2025 {
        for m in [3, 6, 9, 12] {
            payments.push(pay(day(year, m, 10), dec!(1)));
        }
    }
    for m in [1, 3, 5, 7, 9] {
        payments.push(pay(day(2026, m, 10), dec!(1)));
    }
    let cadence = analyze(&payments, TODAY).unwrap().cadence.unwrap();
    assert!(!cadence.changed);
}

#[test]
fn two_payments_in_the_same_month_add_up_and_the_day_is_the_median() {
    let payments = vec![
        pay(day(2024, 12, 10), dec!(0.30)),
        pay(day(2024, 12, 20), dec!(0.20)),
        pay(day(2025, 12, 12), dec!(0.40)),
        pay(day(2025, 12, 22), dec!(0.20)),
        pay(day(2023, 6, 5), dec!(1)),
    ];
    let analysis = analyze(&payments, TODAY).unwrap();
    let december = month(&analysis, 12);
    // Duas somas, 0,50 e 0,60: a mediana é a média delas.
    assert_eq!(december.years_paid, 2);
    assert_eq!(december.typical, Some(dec!(0.55)));
    // Os dias 10, 12, 20 e 22: o do meio é 16.
    assert_eq!(december.typical_day, Some(16));
    assert_eq!(december.last_record_date, Some(date!(2025 - 12 - 22)));
}

#[test]
fn the_median_ignores_a_single_extraordinary_payment() {
    let payments = vec![
        pay(day(2022, 12, 20), dec!(1.00)),
        pay(day(2023, 12, 20), dec!(1.10)),
        pay(day(2024, 12, 20), dec!(9.00)),
        pay(day(2025, 12, 20), dec!(1.20)),
    ];
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(month(&analysis, 12).typical, Some(dec!(1.15)));
}

#[test]
fn nothing_to_say_without_payments_in_the_window() {
    assert_eq!(analyze(&[], TODAY), None);
    // Só pagamentos de antes dos 60 meses: o ativo existia, mas não pagou na janela.
    let old = vec![
        pay(day(2019, 6, 10), dec!(1)),
        pay(day(2020, 6, 10), dec!(1)),
    ];
    assert_eq!(analyze(&old, TODAY), None);
    // Só o mês de hoje, que ainda não fechou.
    assert_eq!(analyze(&[pay(day(2026, 11, 5), dec!(1))], TODAY), None);
}

#[test]
fn a_payment_before_the_window_means_the_asset_already_existed() {
    // O ativo pagou em 2019 e voltou a pagar em jun/2026: as 5 chances de cada mês contam.
    let payments = vec![
        pay(day(2019, 6, 10), dec!(1)),
        pay(day(2026, 6, 10), dec!(1)),
    ];
    let analysis = analyze(&payments, TODAY).unwrap();
    assert_eq!(analysis.history_months, 60);
    assert_eq!(month(&analysis, 6).years_paid, 1);
    assert_eq!(month(&analysis, 6).years_observed, 5);
}

#[test]
fn december_at_the_edge_of_the_year_is_not_lost() {
    // Hoje é 15/01/2027: o último mês fechado é dezembro de 2026.
    let payments = vec![
        pay(day(2026, 12, 30), dec!(1)),
        pay(day(2025, 12, 30), dec!(1)),
    ];
    let analysis = analyze(&payments, date!(2027 - 01 - 15)).unwrap();
    assert_eq!(month(&analysis, 12).years_paid, 2);
}

fn arbitrary_payments() -> impl Strategy<Value = Vec<Payment>> {
    proptest::collection::vec((2012i32..2027, 1u8..=12, 1u8..=28, 1u32..10_000), 0..80).prop_map(
        |raw| {
            raw.into_iter()
                .map(|(year, month, d, cents)| {
                    pay(day(year, month, d), Decimal::new(i64::from(cents), 2))
                })
                .collect()
        },
    )
}

proptest! {
    #[test]
    fn the_counts_always_hold_together(payments in arbitrary_payments()) {
        if let Some(analysis) = analyze(&payments, TODAY) {
            prop_assert!(analysis.history_months >= 1 && analysis.history_months <= 60);
            let mut observed_total = 0u32;
            for stat in &analysis.months {
                prop_assert!(stat.years_paid <= stat.years_observed);
                prop_assert!(stat.years_observed <= 5);
                prop_assert_eq!(stat.typical.is_some(), stat.years_paid > 0);
                prop_assert_eq!(stat.typical_day.is_some(), stat.years_paid > 0);
                prop_assert_eq!(stat.last_record_date.is_some(), stat.years_paid > 0);
                prop_assert!(!stat.paid_last_12m || stat.years_paid > 0);
                observed_total += u32::from(stat.years_observed);
            }
            // Cada mês da janela observada cai em exatamente um mês do calendário.
            prop_assert_eq!(observed_total, analysis.history_months);
            if let Some(cadence) = analysis.cadence {
                prop_assert!(cadence.recent_months <= 12);
                prop_assert!(cadence.earlier_months.is_none_or(|m| m <= 12));
            }
        }
    }
}
