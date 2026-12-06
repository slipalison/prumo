//! O placar sobre uma série fictícia: bate com o "acima do CDI" da tela
//! Desempenho, a sombra fecha com o aplicado do gráfico de patrimônio, e os
//! estados de borda (carteira nova, índice sem dado, acima, abaixo, empate).

use rust_decimal::{Decimal, MathematicalOps};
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
    let goal = objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100));
    let report = report(&goal, &ctx, None);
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
    assert_eq!(month_end_achievement(&goal, &ctx, NOW), None);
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
    let goal = objective(IndexCode::Cdi, BenchmarkRule::PercentOf, dec!(100));
    let ctx_at = |percent: Decimal| {
        context(
            points.clone(),
            vec![(IndexCode::Cdi, cdi(TODAY - Duration::days(900), percent))],
        )
    };
    let score = |percent: Decimal| report(&goal, &ctx_at(percent), None);
    let below = score(dec!(0.045));
    let main = window(&below, BenchmarkWindow::Months12);
    assert_eq!(main.verdict, Some(Verdict::Below));
    assert!(main.shadow.unwrap().difference.unwrap() < Decimal::ZERO);
    assert_eq!(
        month_end_achievement(&goal, &ctx_at(dec!(0.045)), NOW),
        None
    );
    let above = score(dec!(0.035));
    let main = window(&above, BenchmarkWindow::Months12);
    assert_eq!(main.verdict, Some(Verdict::Above));
    assert!(main.shadow.unwrap().difference.unwrap() > Decimal::ZERO);
    // A conquista é a do fim de mês fechado (30/11), não a do placar de hoje.
    let achieved = month_end_achievement(&goal, &ctx_at(dec!(0.035)), NOW).unwrap();
    assert_eq!(achieved.to, date!(2026 - 11 - 30));
    assert_eq!(achieved.from, date!(2025 - 11 - 30));
    assert!(achieved.portfolio_return > achieved.target_return);
    assert_eq!(achieved.goal.index, IndexCode::Cdi);
    assert_eq!(achieved.goal.value, dec!(100));
    assert_eq!(achieved.goal.main_window, BenchmarkWindow::Months12);
    let tie = score(dec!(0.04));
    let main = window(&tie, BenchmarkWindow::Months12);
    assert_eq!(main.verdict, Some(Verdict::Tie));
    assert_eq!(month_end_achievement(&goal, &ctx_at(dec!(0.04)), NOW), None);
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
    let report = report(&target, &ctx, None);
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
    let report = report(&target, &ctx, None);
    let since = window(&report, BenchmarkWindow::SinceCreated);
    assert_eq!(since.from, Some(date!(2026 - 06 - 01)));
    // Criado hoje: a janela não tem dia nenhum.
    target.created_at = NOW;
    let today = super::report(&target, &ctx, None);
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

// ------------------------------------------- conferência da frente E --
// Os casos do validador (conferencia-f2.md § Frente E), com 06/12/2026 como
// hoje: o IPCA publicado até outubro e a foto parcial do pregão.

const FABLE_TODAY: Date = date!(2026 - 12 - 06);
const FABLE_NOW: OffsetDateTime = datetime!(2026-12-06 17:00 UTC);

/// Uma foto por dia sem aporte, rendendo `annual` ao ano até `last`;
/// `intraday` soma a foto parcial do dia seguinte.
fn annual_series(
    days: i64,
    annual: Decimal,
    last: Date,
    intraday: Option<Decimal>,
) -> Vec<SeriesPoint> {
    let daily = (Decimal::ONE + annual).powd(Decimal::ONE / Decimal::from(365)) - Decimal::ONE;
    let mut out = Vec::new();
    let mut value = dec!(100000);
    let mut quota = None;
    let mut push = |date: Date, value: Decimal, flow: Decimal, partial: bool| {
        let next = advance(quota, value, flow);
        quota = Some(next);
        out.push(SeriesPoint {
            date,
            market_value: value.round_dp(2),
            net_flow: flow,
            income: Decimal::ZERO,
            purchase_cost: Decimal::ZERO,
            quota_value: next.value,
            partial,
        });
    };
    for i in 0..days {
        if i > 0 {
            value *= Decimal::ONE + daily;
        }
        let flow = if i == 0 { value } else { Decimal::ZERO };
        push(last - Duration::days(days - 1 - i), value, flow, false);
    }
    if let Some(jump) = intraday {
        value *= Decimal::ONE + jump;
        push(last + Duration::days(1), value, Decimal::ZERO, true);
    }
    out
}

/// O IPCA de `percent` ao mês, de jan/2024 até o mês de `until` (no dia 1º).
fn monthly_ipca(percent: Decimal, until: Date) -> Series {
    let mut out = Vec::new();
    let mut month = date!(2024 - 01 - 01);
    while month <= until {
        out.push((month, percent));
        let days = time::util::days_in_month(month.month(), month.year());
        month += Duration::days(i64::from(days));
    }
    out
}

/// Um índice de nível rendendo `annual` ao ano, um fechamento por dia até `last`.
fn level(annual: Decimal, last: Date) -> Series {
    let daily = (Decimal::ONE + annual).powd(Decimal::ONE / Decimal::from(365)) - Decimal::ONE;
    let mut out = Vec::new();
    let mut value = dec!(100000);
    let mut day = date!(2024 - 01 - 01);
    while day <= last {
        out.push((day, value));
        value *= Decimal::ONE + daily;
        day += Duration::days(1);
    }
    out
}

fn fable_context(points: Vec<SeriesPoint>, index: IndexCode, values: Series) -> Context {
    Context {
        today: FABLE_TODAY,
        ..context(points, vec![(index, values)])
    }
}

fn ipca_plus_six() -> BenchmarkObjective {
    objective(IndexCode::Ipca, BenchmarkRule::Spread, dec!(6))
}

#[test]
fn ipca_plus_x_stops_both_sides_where_the_ipca_stops() {
    // E-2: carteira +10,50% ao ano, IPCA de 0,3675% ao mês publicado até
    // outubro. Antes, a carteira ia até hoje e o IPCA até 31/10: +0,19%, acima.
    // Com os doze meses de IPCA dos dois lados, a conta é −0,24%, abaixo.
    let points = annual_series(500, dec!(0.105), FABLE_TODAY, None);
    let goal = ipca_plus_six();
    let published = fable_context(
        points.clone(),
        IndexCode::Ipca,
        monthly_ipca(dec!(0.3675), date!(2026 - 10 - 01)),
    );
    let main = window(&report(&goal, &published, None), BenchmarkWindow::Months12);
    assert_eq!(main.state, WindowState::Scored);
    assert!(main.cut_to_index);
    assert_eq!(main.to, Some(date!(2026 - 10 - 31)));
    assert_eq!(main.from, Some(date!(2025 - 10 - 31)));
    assert_eq!(main.index_as_of, main.to);
    assert_eq!(main.verdict, Some(Verdict::Below));
    assert_eq!(rules::to_percent(main.excess.unwrap(), 2), dec!(-0.24));
    assert_eq!(rules::to_percent(main.target.unwrap(), 2), dec!(10.77));
    assert!(main.shadow.unwrap().difference.unwrap() < Decimal::ZERO);
    // Com o IPCA publicado até o fim do mês de hoje, a janela vai até hoje.
    let current = fable_context(
        points,
        IndexCode::Ipca,
        monthly_ipca(dec!(0.3675), date!(2026 - 12 - 01)),
    );
    let main = window(&report(&goal, &current, None), BenchmarkWindow::Months12);
    assert!(!main.cut_to_index);
    assert_eq!(main.to, Some(FABLE_TODAY));
    assert_eq!(main.verdict, Some(Verdict::Below));
}

#[test]
fn no_conquest_before_the_ipca_covers_the_month_end() {
    // Carteira +12% ao ano bate IPCA + 6 (10,77%). Em 06/12, o IPCA de
    // novembro ainda não saiu: o fechamento de 30/11 não grava. Quando sai, grava.
    let points = annual_series(500, dec!(0.12), FABLE_TODAY, None);
    let goal = ipca_plus_six();
    let october = fable_context(
        points.clone(),
        IndexCode::Ipca,
        monthly_ipca(dec!(0.3675), date!(2026 - 10 - 01)),
    );
    assert_eq!(
        window(&report(&goal, &october, None), BenchmarkWindow::Months12).verdict,
        Some(Verdict::Above)
    );
    assert_eq!(month_end_achievement(&goal, &october, FABLE_NOW), None);
    let november = fable_context(
        points,
        IndexCode::Ipca,
        monthly_ipca(dec!(0.3675), date!(2026 - 11 - 01)),
    );
    let achieved = month_end_achievement(&goal, &november, FABLE_NOW).unwrap();
    assert_eq!(achieved.to, date!(2026 - 11 - 30));
    assert_eq!(achieved.goal.index, IndexCode::Ipca);
    assert_eq!(achieved.goal.rule, BenchmarkRule::Spread);
    assert_eq!(achieved.goal.value, dec!(6));
}

#[test]
fn the_partial_photo_of_today_never_makes_a_conquest() {
    // E-3: carteira +10,0% e Ibovespa +10,5% ao ano até ontem; hoje, às 14h,
    // a carteira sobe 1,2%. O placar do dia mostra acima (leitura, com a data),
    // mas o fechamento do mês estava abaixo: nada é gravado.
    let yesterday = FABLE_TODAY - Duration::days(1);
    let goal = objective(IndexCode::Ibov, BenchmarkRule::Spread, Decimal::ZERO);
    let index = level(dec!(0.105), yesterday);
    let intraday = fable_context(
        annual_series(500, dec!(0.10), yesterday, Some(dec!(0.012))),
        IndexCode::Ibov,
        index.clone(),
    );
    let live = window(&report(&goal, &intraday, None), BenchmarkWindow::Months12);
    assert_eq!(live.to, Some(FABLE_TODAY));
    assert_eq!(live.verdict, Some(Verdict::Above));
    assert_eq!(month_end_achievement(&goal, &intraday, FABLE_NOW), None);
    let closed = fable_context(
        annual_series(500, dec!(0.10), yesterday, None),
        IndexCode::Ibov,
        index,
    );
    assert_eq!(
        window(&report(&goal, &closed, None), BenchmarkWindow::Months12).verdict,
        Some(Verdict::Below)
    );
}

#[test]
fn the_month_end_needs_a_closed_photo_and_the_index_published() {
    let goal = objective(IndexCode::Ibov, BenchmarkRule::Spread, Decimal::ZERO);
    let close = date!(2026 - 11 - 30);
    // A carteira (+15% ao ano) bate o Ibovespa (+5%) no fechamento de novembro.
    let mut points = annual_series(500, dec!(0.15), FABLE_TODAY, None);
    let ctx = fable_context(
        points.clone(),
        IndexCode::Ibov,
        level(dec!(0.05), FABLE_TODAY),
    );
    assert_eq!(
        month_end_achievement(&goal, &ctx, FABLE_NOW).unwrap().to,
        close
    );
    // O Ibovespa guardado só até 28/11: o fim da janela não está publicado.
    let stale = fable_context(
        points.clone(),
        IndexCode::Ibov,
        level(dec!(0.05), date!(2026 - 11 - 28)),
    );
    assert_eq!(month_end_achievement(&goal, &stale, FABLE_NOW), None);
    // A foto do fim do mês ainda parcial também não serve.
    if let Some(point) = points.iter_mut().find(|p| p.date == close) {
        point.partial = true;
    }
    let partial = fable_context(points, IndexCode::Ibov, level(dec!(0.05), FABLE_TODAY));
    assert_eq!(month_end_achievement(&goal, &partial, FABLE_NOW), None);
    assert_eq!(last_month_end(date!(2026 - 03 - 01)), date!(2026 - 02 - 28));
}
