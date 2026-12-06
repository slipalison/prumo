//! O placar sobre uma série fictícia: bate com o "acima do CDI" da tela
//! Desempenho, a sombra fecha com o aplicado do gráfico de patrimônio, e os
//! estados de borda (carteira nova, índice sem dado, acima, abaixo, empate).

use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::*;
use crate::domain::performance::{advance, Period};

const TODAY: Date = date!(2026 - 12 - 04);
const NOW: OffsetDateTime = datetime!(2026-12-04 22:00 UTC);

/// Uma foto por dia por `days` dias até hoje: começa com 100.000, rende
/// `daily` por dia, recebe 2.000 todo dia 1º e um provento de 300 todo dia 15.
fn series(days: i64, daily: Decimal) -> Vec<SeriesPoint> {
    let mut out = Vec::new();
    let mut value = Decimal::ZERO;
    let mut quota = None;
    for i in 0..days {
        let date = TODAY - Duration::days(days - 1 - i);
        let (flow, income) = if i == 0 {
            (dec!(100000), Decimal::ZERO)
        } else if date.day() == 1 {
            (dec!(2000), Decimal::ZERO)
        } else if date.day() == 15 {
            (Decimal::ZERO, dec!(300))
        } else {
            (Decimal::ZERO, Decimal::ZERO)
        };
        value = if i == 0 {
            flow
        } else {
            (value * (Decimal::ONE + daily) + flow - income).round_dp(2)
        };
        let next = advance(quota, value, flow - income);
        quota = Some(next);
        out.push(SeriesPoint {
            date,
            market_value: value,
            net_flow: flow,
            income,
            purchase_cost: Decimal::ZERO,
            quota_value: next.value,
            partial: false,
        });
    }
    out
}

/// O CDI de `percent` ao dia, todo dia, desde `from`.
fn cdi(from: Date, percent: Decimal) -> Series {
    let mut out = Vec::new();
    let mut date = from;
    while date <= TODAY {
        out.push((date, percent));
        date = date.next_day().unwrap();
    }
    out
}

fn forward() -> Forward {
    Forward {
        cdi_months: Some(vec![dec!(0.126); 12]),
        cdi_12m: Some(rules::forward_percent_of(&[dec!(0.126); 12], Decimal::ONE)),
        ipca_12m: dec!(0.045),
        cdi_source: PathSource::Focus,
        ipca_source: PathSource::Focus,
        survey_date: Some(date!(2026 - 11 - 27)),
    }
}

fn context(points: Vec<SeriesPoint>, indexes: Vec<(IndexCode, Series)>) -> Context {
    Context {
        today: TODAY,
        points,
        indexes: indexes.into_iter().collect(),
        forward: forward(),
        fixed_value: dec!(40000),
        total_value: dec!(100000),
    }
}

fn objective(index: IndexCode, rule: BenchmarkRule, value: Decimal) -> BenchmarkObjective {
    BenchmarkObjective {
        id: Uuid::from_u128(1),
        index,
        rule,
        value,
        main_window: BenchmarkWindow::Months12,
        created_at: datetime!(2024-01-10 12:00 UTC),
        achievement: None,
    }
}

fn window(report: &Report, window: BenchmarkWindow) -> WindowReport {
    *report.windows.iter().find(|w| w.window == window).unwrap()
}

#[test]
fn twelve_months_against_the_cdi_is_the_performance_card() {
    let points = series(800, dec!(0.0004));
    let rates = cdi(TODAY - Duration::days(900), dec!(0.045));
    let ctx = context(points.clone(), vec![(IndexCode::Cdi, rates.clone())]);
    let report = report(
        &objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100)),
        &ctx,
        None,
        NOW,
    );
    let twelve = window(&report, BenchmarkWindow::Months12);
    let indexes: performance::Indexes = [(IndexCode::Cdi, rates)].into_iter().collect();
    let screen = performance::performance(&points, Period::TwelveMonths, &[], &indexes, TODAY);
    let card = screen.twelve_months.unwrap();
    assert_eq!(twelve.state, WindowState::Scored);
    assert_eq!(twelve.from, Some(card.window.from));
    assert_eq!(twelve.portfolio, Some(card.window.ret));
    assert_eq!(twelve.target, Some(card.cdi.ret));
    assert_eq!(twelve.excess, Some(card.versus.excess));
    assert_eq!(twelve.percent_of_index, card.versus.relative);
}

#[test]
fn the_shadow_at_zero_closes_with_the_invested() {
    // O IFIX parado: o alvo "IFIX + 0" não rende, e a sombra desde o começo é
    // o aplicado do gráfico de patrimônio menos os proventos recebidos.
    let points = series(400, dec!(0.0003));
    let flat: Series = (0..500)
        .map(|i| (TODAY - Duration::days(499 - i), dec!(3000)))
        .collect();
    let ctx = context(points.clone(), vec![(IndexCode::Ifix, flat)]);
    let report = report(
        &objective(IndexCode::Ifix, BenchmarkRule::Spread, Decimal::ZERO),
        &ctx,
        None,
        NOW,
    );
    let since = window(&report, BenchmarkWindow::SinceStart);
    let shadow = since.shadow.unwrap();
    let last = *performance::net_worth(&points, Period::All, TODAY)
        .last()
        .unwrap();
    assert_eq!(shadow.value, last.invested - last.income);
    assert_eq!(shadow.market_value, last.market_value);
    assert_eq!(shadow.difference, Some(last.market_value - shadow.value));
    // Sem caminho para o IFIX: nem empate em 12 meses, nem conta por composição.
    assert_eq!(since.catch_up, None);
    assert_eq!(report.break_even.gap, Some(BreakEvenGap::NoForwardPath));
}

#[test]
fn a_new_portfolio_has_no_twelve_months() {
    let points = series(120, dec!(0.0004));
    let ctx = context(
        points,
        vec![(
            IndexCode::Cdi,
            cdi(TODAY - Duration::days(400), dec!(0.045)),
        )],
    );
    let report = report(
        &objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100)),
        &ctx,
        None,
        NOW,
    );
    for w in [
        BenchmarkWindow::Months12,
        BenchmarkWindow::Months24,
        BenchmarkWindow::Months36,
        BenchmarkWindow::Months60,
    ] {
        assert_eq!(window(&report, w).state, WindowState::Short, "{w:?}");
    }
    let since = window(&report, BenchmarkWindow::SinceStart);
    assert_eq!(since.state, WindowState::Scored);
    assert_eq!(since.excess_annual, None);
    // Menos de um ano não conquista, mesmo acima.
    assert_eq!(since.verdict, Some(Verdict::Below));
    assert_eq!(report.achievable, None);
}

#[test]
fn an_index_without_data_has_no_score() {
    let points = series(500, dec!(0.0004));
    // O CDI só começa há 100 dias: não cobre a janela de 12 meses.
    let ctx = context(
        points.clone(),
        vec![(
            IndexCode::Cdi,
            cdi(TODAY - Duration::days(100), dec!(0.045)),
        )],
    );
    let percent = report(
        &objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100)),
        &ctx,
        None,
        NOW,
    );
    assert_eq!(
        window(&percent, BenchmarkWindow::Months12).state,
        WindowState::NoIndex
    );
    // IPCA sem nada guardado.
    let none = context(points, vec![]);
    let ipca = report(
        &objective(IndexCode::Ipca, BenchmarkRule::Spread, dec!(6)),
        &none,
        None,
        NOW,
    );
    assert_eq!(
        window(&ipca, BenchmarkWindow::Months12).state,
        WindowState::NoIndex
    );
    // Sem série: nada.
    let empty = context(Vec::new(), vec![]);
    let nothing = report(
        &objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100)),
        &empty,
        None,
        NOW,
    );
    assert!(nothing
        .windows
        .iter()
        .all(|w| w.state == WindowState::NoSeries));
    assert_eq!(nothing.series_start, None);
}

#[test]
fn above_below_and_a_tie() {
    // A carteira rende 0,04% ao dia; o CDI, 0,045% (abaixo), 0,035% (acima) e 0,04% (empate).
    let points = series(800, dec!(0.0004));
    let score = |percent: Decimal| {
        let ctx = context(
            points.clone(),
            vec![(IndexCode::Cdi, cdi(TODAY - Duration::days(900), percent))],
        );
        report(
            &objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100)),
            &ctx,
            None,
            NOW,
        )
    };
    let below = score(dec!(0.045));
    let main = window(&below, BenchmarkWindow::Months12);
    assert_eq!(main.verdict, Some(Verdict::Below));
    assert!(main.shadow.unwrap().difference.unwrap() < Decimal::ZERO);
    assert_eq!(below.achievable, None);
    let above = score(dec!(0.035));
    let main = window(&above, BenchmarkWindow::Months12);
    assert_eq!(main.verdict, Some(Verdict::Above));
    assert!(main.shadow.unwrap().difference.unwrap() > Decimal::ZERO);
    let achieved = above.achievable.unwrap();
    assert_eq!(Some(achieved.from), main.from);
    assert_eq!(Some(achieved.portfolio_return), main.portfolio);
    let tie = score(dec!(0.04));
    let main = window(&tie, BenchmarkWindow::Months12);
    assert_eq!(main.verdict, Some(Verdict::Tie));
    assert_eq!(tie.achievable, None);
    // Mais de um ano: o excesso ao ano existe na janela de 24 meses.
    assert!(window(&above, BenchmarkWindow::Months24)
        .excess_annual
        .is_some());
}

#[test]
fn catch_up_and_break_even_follow_the_focus_path() {
    let points = series(800, dec!(0.0004));
    let ctx = context(
        points,
        vec![(
            IndexCode::Cdi,
            cdi(TODAY - Duration::days(900), dec!(0.045)),
        )],
    );
    let target = objective(IndexCode::Cdi, BenchmarkRule::Spread, dec!(2));
    let report = report(&target, &ctx, None, NOW);
    // CDI do Focus 12,6% + 2: 14,852%; 40% em renda fixa a 12,6% → 16,35% no resto.
    let even = report.break_even;
    assert_eq!(rules::to_percent(even.target_12m.unwrap(), 3), dec!(14.852));
    assert_eq!(rules::to_percent(even.rest_needed.unwrap(), 2), dec!(16.35));
    assert!(!even.fixed_rate_informed);
    let twelve = window(&report, BenchmarkWindow::Months12);
    let expected = rules::catch_up(
        twelve.target.unwrap(),
        twelve.portfolio.unwrap(),
        even.target_12m.unwrap(),
    );
    assert_eq!(twelve.catch_up, expected);
    // A renda fixa informada troca a premissa.
    let informed = break_even_report(&target, &ctx.forward, dec!(0.4), Some(dec!(0.14852)));
    assert!(informed.fixed_rate_informed);
    assert_eq!(
        informed.rest_needed.map(|r| r.round_dp(10)),
        Some(dec!(0.14852))
    );
    // Sem CDI nenhum, o empate fala do que falta.
    let mut blind = ctx.forward.clone();
    blind.cdi_months = None;
    blind.cdi_12m = None;
    let gap = break_even_report(&target, &blind, dec!(0.4), None);
    assert_eq!(gap.gap, Some(BreakEvenGap::NoForwardCdi));
    let ipca = objective(IndexCode::Ipca, BenchmarkRule::Spread, dec!(6));
    let no_cdi = break_even_report(&ipca, &blind, dec!(0.4), None);
    assert_eq!(no_cdi.gap, Some(BreakEvenGap::NoForwardCdi));
    assert_eq!(
        rules::to_percent(no_cdi.target_12m.unwrap(), 2),
        dec!(10.77)
    );
}

#[test]
fn since_created_counts_from_the_creation() {
    let points = series(800, dec!(0.0004));
    let ctx = context(
        points,
        vec![(
            IndexCode::Cdi,
            cdi(TODAY - Duration::days(900), dec!(0.045)),
        )],
    );
    let mut target = objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100));
    target.created_at = datetime!(2026-06-01 15:00 UTC);
    let report = report(&target, &ctx, None, NOW);
    let since = window(&report, BenchmarkWindow::SinceCreated);
    assert_eq!(since.from, Some(date!(2026 - 06 - 01)));
    // Criado hoje: a janela não tem dia nenhum.
    target.created_at = NOW;
    let today = super::report(&target, &ctx, None, NOW);
    assert_eq!(
        window(&today, BenchmarkWindow::SinceCreated).state,
        WindowState::Short
    );
}

#[test]
fn history_compares_the_other_indexes() {
    let points = series(30, dec!(0.0004));
    // Seis anos de CDI e de IFIX: o IFIX sobe 1% ao mês, o CDI 0,8%.
    let start = date!(2019 - 01 - 02);
    let mut rates = Vec::new();
    let mut ifix = Vec::new();
    let mut level = dec!(2000);
    let mut date = start;
    while date <= TODAY {
        rates.push((date, dec!(0.0265)));
        if date.day() == 2 {
            level *= dec!(1.01);
        }
        ifix.push((date, level));
        date = date.next_day().unwrap();
    }
    let ctx = context(
        points,
        vec![(IndexCode::Cdi, rates), (IndexCode::Ifix, ifix)],
    );
    let rows = history(
        &objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100)),
        &ctx,
    );
    // Quatro outros índices × três janelas.
    assert_eq!(rows.len(), 12);
    assert!(rows.iter().all(|r| r.other != IndexCode::Cdi));
    let ifix12 = rows
        .iter()
        .find(|r| r.other == IndexCode::Ifix && r.months == 12)
        .unwrap();
    let rolling = ifix12.rolling.unwrap();
    assert_eq!(rolling.above, rolling.windows);
    assert!(rolling.min > Decimal::ZERO);
    let ibov = rows
        .iter()
        .find(|r| r.other == IndexCode::Ibov && r.months == 60)
        .unwrap();
    assert_eq!(ibov.rolling, None);
    assert_eq!(ibov.since, None);
}
