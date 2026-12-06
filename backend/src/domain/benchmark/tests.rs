//! Os cinco exemplos de índice do § 3.7 da proposta (`metas-pesquisa/
//! conferencia/exemplos.py`), as marcas de fim de mês, as janelas móveis e as
//! propriedades. Números fictícios.

use proptest::prelude::*;
use rust_decimal::{Decimal, MathematicalOps};
use rust_decimal_macros::dec;
use time::macros::date;
use time::{Date, Duration};

use super::*;
use crate::domain::performance::{advance, daily_rate_accrued};

fn pct(fraction: Decimal) -> Decimal {
    to_percent(fraction, 2)
}

/// Taxa ao mês equivalente a `annual` ao ano.
fn monthly(annual: Decimal) -> Decimal {
    (Decimal::ONE + annual).powd(Decimal::ONE / dec!(12)) - Decimal::ONE
}

#[test]
fn excess_is_geometric() {
    let e = excess(dec!(0.1120), dec!(0.1365));
    assert_eq!(to_percent(e, 4), dec!(-2.1557));
    assert_eq!(
        to_percent(percent_of_index(dec!(0.1120), dec!(0.1365)).unwrap(), 2),
        dec!(82.05)
    );
    assert_eq!(verdict(e), Verdict::Below);
    // Com a carteira negativa, "% do índice" não diz nada (R2).
    assert_eq!(percent_of_index(dec!(-0.05), dec!(0.1365)), None);
    assert_eq!(percent_of_index(dec!(0.05), dec!(-0.01)), None);
}

#[test]
fn shadow_portfolio() {
    let steps = |annual: Decimal| -> Vec<ShadowStep> {
        let rate = monthly(annual);
        (1..=12)
            .map(|k| ShadowStep {
                date: date!(2026 - 01 - 31) + Duration::days(30 * (k - 1)),
                growth: rate,
                flow: dec!(2000),
            })
            .collect()
    };
    let target = shadow(dec!(100000), &steps(dec!(0.1365)));
    let actual = shadow(dec!(100000), &steps(dec!(0.1120)));
    assert_eq!(target.value, dec!(139116.82));
    assert_eq!(actual.value, dec!(136408.39));
    assert_eq!(actual.value - target.value, dec!(-2708.43));
    assert_eq!(target.exhausted_on, None);
}

#[test]
fn shadow_exhausted_when_withdrawals_pass_the_balance() {
    let steps = [
        ShadowStep {
            date: date!(2026 - 03 - 02),
            growth: dec!(0.01),
            flow: dec!(-500),
        },
        ShadowStep {
            date: date!(2026 - 03 - 03),
            growth: dec!(0.01),
            flow: dec!(-600),
        },
    ];
    let result = shadow(dec!(1000), &steps);
    assert_eq!(result.exhausted_on, Some(date!(2026 - 03 - 03)));
    assert_eq!(result.value, Decimal::ZERO);
}

#[test]
fn catch_up_return() {
    let x = catch_up(dec!(0.1365), dec!(0.1120), dec!(0.126)).unwrap();
    assert_eq!(pct(x), dec!(15.08));
    assert_eq!(catch_up(dec!(0.10), dec!(-1), dec!(0.1)), None);
}

#[test]
fn break_even_by_composition() {
    let target = forward_spread(dec!(0.126), dec!(0.02));
    assert_eq!(to_percent(target, 3), dec!(14.852));
    let rest = break_even(target, dec!(0.40), dec!(0.126)).unwrap();
    assert_eq!(pct(rest), dec!(16.35));
    // Tudo em renda fixa: a carteira é a premissa.
    assert_eq!(break_even(target, Decimal::ONE, dec!(0.126)), None);
}

#[test]
fn percent_of_cdi_compounds_daily() {
    // Pelo caminho mensal do Focus (CDI parado em 12,6% por 12 meses)…
    let forward = forward_percent_of(&[dec!(0.126); 12], dec!(1.10));
    assert_eq!(pct(forward), dec!(13.94));
    // …e pelos 252 dias úteis guardados, como a tela Desempenho acumula.
    let day = (Decimal::ONE + dec!(0.126)).powd(Decimal::ONE / dec!(252)) - Decimal::ONE;
    let start = date!(2025 - 01 - 01);
    let rates: Vec<(Date, Decimal)> = (0..252)
        .map(|i| (start + Duration::days(i), day * dec!(100)))
        .collect();
    let end = start + Duration::days(252);
    let accrued = percent_of_daily(&rates, dec!(1.10), start, end);
    assert_eq!(pct(accrued.ret), dec!(13.94));
    assert_eq!(accrued.as_of, Some(end));
    // 100% do CDI é o CDI da tela Desempenho, número por número.
    assert_eq!(
        percent_of_daily(&rates, Decimal::ONE, start, end),
        daily_rate_accrued(&rates, start, end)
    );
    assert_eq!(
        pct(forward_percent_of(&[dec!(0.126); 12], Decimal::ONE)),
        dec!(12.60)
    );
}

#[test]
fn spread_compounds_by_calendar_days() {
    // IPCA de 4,5% em um ano, mais 6 ao ano: 10,77%.
    assert_eq!(pct(with_spread(dec!(0.045), dec!(0.06), 365)), dec!(10.77));
    // Ganhar do Ibovespa é o próprio Ibovespa.
    assert_eq!(with_spread(dec!(0.123), Decimal::ZERO, 200), dec!(0.123));
    // Dois anos: o spread compõe.
    assert_eq!(
        pct(with_spread(Decimal::ZERO, dec!(0.06), 730)),
        dec!(12.36)
    );
}

#[test]
fn annualized_only_past_a_year() {
    assert_eq!(annualized(dec!(0.05), 300), None);
    assert_eq!(annualized(dec!(0.05), 365), None);
    let two_years = annualized(dec!(0.21), 730).unwrap();
    assert_eq!(pct(two_years), dec!(10.00));
}

#[test]
fn a_tie_is_below_half_a_hundredth() {
    assert_eq!(verdict(dec!(0.00004)), Verdict::Tie);
    assert_eq!(verdict(dec!(-0.00004)), Verdict::Tie);
    assert_eq!(verdict(dec!(0.00006)), Verdict::Above);
    assert_eq!(verdict(dec!(-0.0001)), Verdict::Below);
}

#[test]
fn daily_marks_close_each_month_like_the_accrual() {
    // 0,05% ao dia, todo dia, de 10/01 a 05/04.
    let rates: Vec<(Date, Decimal)> = (0..86)
        .map(|i| (date!(2026 - 01 - 10) + Duration::days(i), dec!(0.05)))
        .collect();
    let marks = month_marks(SeriesKind::DailyRate, &rates, Decimal::ONE);
    let ends: Vec<Date> = marks.iter().map(|(d, _)| *d).collect();
    assert_eq!(
        ends,
        vec![
            date!(2026 - 01 - 31),
            date!(2026 - 02 - 28),
            date!(2026 - 03 - 31)
        ]
    );
    // A razão entre duas marcas é o acumulado da janela pela regra da tela.
    let ratio = marks[2].1 / marks[0].1 - Decimal::ONE;
    let accrued = daily_rate_accrued(&rates, date!(2026 - 01 - 31), date!(2026 - 03 - 31));
    assert_eq!(ratio.round_dp(12), accrued.ret.round_dp(12));
}

#[test]
fn level_marks_take_the_last_close_of_each_finished_month() {
    let levels = [
        (date!(2026 - 01 - 05), dec!(100)),
        (date!(2026 - 01 - 30), dec!(110)),
        (date!(2026 - 03 - 02), dec!(121)),
        (date!(2026 - 03 - 31), dec!(130)),
    ];
    let marks = month_marks(SeriesKind::Level, &levels, Decimal::ONE);
    // Fevereiro sem pregão repete o de janeiro; março ainda não fechou na série.
    assert_eq!(
        marks,
        vec![
            (date!(2026 - 01 - 31), dec!(110)),
            (date!(2026 - 02 - 28), dec!(110)),
        ]
    );
}

#[test]
fn monthly_marks_compound_the_published_months() {
    let ipca = [
        (date!(2026 - 01 - 01), dec!(0.5)),
        (date!(2026 - 02 - 01), dec!(0.4)),
    ];
    let marks = month_marks(SeriesKind::MonthlyRate, &ipca, Decimal::ONE);
    assert_eq!(marks[0], (date!(2026 - 01 - 31), dec!(1.005)));
    assert_eq!(marks[1], (date!(2026 - 02 - 28), dec!(1.005) * dec!(1.004)));
}

/// Marcas mensais de um índice que rende `annual` ao ano, de jan/2015 a dez/2020.
fn steady(annual: Decimal) -> Vec<(Date, Decimal)> {
    let rate = monthly(annual);
    let mut factor = Decimal::ONE;
    let mut out = Vec::new();
    let mut end = date!(2015 - 01 - 31);
    while end <= date!(2020 - 12 - 31) {
        out.push((end, factor));
        factor *= Decimal::ONE + rate;
        end = month_end(end + Duration::days(1));
    }
    out
}

#[test]
fn rolling_windows_count_and_summarize() {
    let target = steady(dec!(0.10));
    let other = steady(dec!(0.12));
    let twelve = rolling(&target, &other, 12).unwrap();
    // 72 marcas: 60 janelas de 12 meses, todas acima, excesso de 1,82% ao ano.
    assert_eq!(twelve.windows, 60);
    assert_eq!(twelve.above, 60);
    assert_eq!(pct(twelve.median), dec!(1.82));
    assert_eq!(pct(twelve.min), dec!(1.82));
    assert_eq!(twelve.first_end, date!(2016 - 01 - 31));
    assert_eq!(twelve.last_end, date!(2020 - 12 - 31));
    // Com o mesmo índice dos dois lados, tudo é empate.
    let same = rolling(&target, &target, 36).unwrap();
    assert_eq!((same.windows, same.above), (36, 0));
    assert_eq!(pct(same.max), Decimal::ZERO);
    // Janela maior que a série: nada.
    assert_eq!(rolling(&target, &other, 120), None);
    // O alvo com spread: 10% + 2 contra 12% é quase empate (12,2% > 12%).
    let spread = with_spread_marks(&target, dec!(0.02));
    let against = rolling(&spread, &other, 12).unwrap();
    assert_eq!(against.above, 0);
}

#[test]
fn the_index_must_cover_the_start() {
    assert!(covers_start(
        Some(date!(2026 - 01 - 05)),
        date!(2026 - 01 - 01)
    ));
    assert!(!covers_start(
        Some(date!(2026 - 02 - 05)),
        date!(2026 - 01 - 01)
    ));
    assert!(!covers_start(None, date!(2026 - 01 - 01)));
}

fn rate() -> impl Strategy<Value = Decimal> {
    (-300i64..600).prop_map(|bp| Decimal::new(bp, 4))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Com a carteira rendendo exatamente o alvo, o excesso pela cota é zero e
    /// a carteira-sombra é o patrimônio.
    #[test]
    fn a_portfolio_at_the_target_ties_and_matches_the_shadow(
        growths in prop::collection::vec(-200i64..300, 1..40),
        flows in prop::collection::vec(0i64..5_000, 40),
        start in 1_000i64..200_000,
    ) {
        let start = Decimal::from(start);
        let mut value = start;
        let mut quota = advance(None, value, value);
        let first = quota.value;
        let mut target = Decimal::ONE;
        let mut steps = Vec::new();
        for (i, g) in growths.iter().enumerate() {
            let growth = Decimal::new(*g, 4);
            let flow = Decimal::from(flows[i]);
            value = value * (Decimal::ONE + growth) + flow;
            quota = advance(Some(quota), value, flow);
            target *= Decimal::ONE + growth;
            steps.push(ShadowStep { date: date!(2026 - 01 - 01) + Duration::days(i as i64), growth, flow });
        }
        let e = excess(quota.value / first - Decimal::ONE, target - Decimal::ONE);
        prop_assert!(e.abs() < dec!(0.000001), "{e}");
        prop_assert_eq!(verdict(e), Verdict::Tie);
        let s = shadow(start, &steps);
        prop_assert!((s.value - value).abs() <= dec!(0.01), "{} {}", s.value, value);
    }

    /// A sombra é linear nos fluxos: somar dois fluxos soma as sombras.
    #[test]
    fn the_shadow_is_linear_in_the_flows(
        growths in prop::collection::vec(-100i64..200, 1..30),
        a in prop::collection::vec(0i64..3_000, 30),
        b in prop::collection::vec(0i64..3_000, 30),
        start in 0i64..100_000,
    ) {
        let make = |flows: &[i64]| -> Vec<ShadowStep> {
            growths.iter().enumerate().map(|(i, g)| ShadowStep {
                date: date!(2026 - 01 - 01) + Duration::days(i as i64),
                growth: Decimal::new(*g, 4),
                flow: Decimal::from(flows[i]),
            }).collect()
        };
        let sum: Vec<i64> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
        let both = shadow(Decimal::from(start), &make(&sum)).value;
        let split = shadow(Decimal::from(start), &make(&a)).value + shadow(Decimal::ZERO, &make(&b)).value;
        prop_assert!((both - split).abs() <= dec!(0.02), "{both} {split}");
    }

    /// Trocar carteira e alvo troca o sinal do excesso.
    #[test]
    fn swapping_flips_the_sign(p in rate(), t in rate()) {
        let forward = excess(p, t);
        let back = excess(t, p);
        prop_assert_eq!(forward.is_sign_positive() && !forward.is_zero(), back.is_sign_negative() && !back.is_zero());
        prop_assert_eq!(verdict(forward) == Verdict::Above, verdict(back) == Verdict::Below);
    }

    /// Com a renda fixa rendendo o próprio alvo, o resto precisa do alvo.
    #[test]
    fn break_even_is_the_target_when_fixed_income_is_the_target(t in rate(), w in 0i64..99) {
        let share = Decimal::new(w, 2);
        let rest = break_even(t, share, t).unwrap();
        prop_assert!((rest - t).abs() < dec!(0.0000000001), "{rest} {t}");
    }

    /// Mais renda fixa a uma taxa abaixo do alvo pede mais do resto.
    #[test]
    fn more_fixed_income_below_the_target_asks_more_of_the_rest(t in 500i64..2_000, w in 0i64..90) {
        let target = Decimal::new(t, 4);
        let fixed = target - dec!(0.02);
        let less = break_even(target, Decimal::new(w, 2), fixed).unwrap();
        let more = break_even(target, Decimal::new(w + 5, 2), fixed).unwrap();
        prop_assert!(more > less);
    }
}
