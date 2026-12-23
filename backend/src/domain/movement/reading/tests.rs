use super::testing::*;
use super::*;
use crate::domain::movement::PeriodGap;

fn close_to(value: Option<f64>, expected: f64) {
    let value = value.unwrap();
    assert!((value - expected).abs() < 1e-9, "{value} e {expected}");
}

fn reason(day: PaperDay) -> Reason {
    assert_eq!(
        (day.reading, day.class),
        (Reading::NoReading, Class::NoBase)
    );
    assert_eq!(day.reasons[1], None);
    day.reasons[0].unwrap()
}

#[test]
fn the_limits_are_greater_or_equal() {
    let up = |z, trades, follow, volume| classify(z, trades, follow, volume, true).0;
    let why = |z, trades, follow, volume| classify(z, trades, follow, volume, true).1;
    // z = 2,000.
    assert_eq!(up(2.0, 500.0, 1.0, 1.0), Class::Backed);
    assert_eq!(up(1.999_999, 500.0, 1.0, 1.0), Class::Common);
    assert_eq!(up(-2.0, 500.0, 1.0, 1.0), Class::Backed);
    // 19 e 20 negócios.
    assert_eq!(up(2.0, 19.0, 1.0, 1.0), Class::Fragile);
    assert_eq!(
        why(2.0, 19.0, 1.0, 1.0),
        [Some(Reason::FewTradesUnder20), None]
    );
    assert_eq!(up(2.0, 20.0, 1.0, 1.0), Class::FewTrades);
    // 99 e 100.
    assert_eq!(up(2.0, 99.0, 1.0, 9.0), Class::FewTrades);
    assert_eq!(up(2.0, 100.0, 1.0, 1.0), Class::Backed);
    // A confirmação de 0,25.
    assert_eq!(up(2.0, 100.0, 0.25, 1.0), Class::Backed);
    assert_eq!(up(2.0, 100.0, 0.249_999, 9.0), Class::Fragile);
    assert_eq!(
        why(2.0, 100.0, 0.249_999, 9.0),
        [None, Some(Reason::CloseFarFromAverage)]
    );
    assert_eq!(
        why(2.0, 19.0, 0.2, 9.0),
        [
            Some(Reason::FewTradesUnder20),
            Some(Reason::CloseFarFromAverage)
        ]
    );
    // O volume de 3,000.
    assert_eq!(up(2.0, 100.0, 1.0, 3.0), Class::Euphoria);
    assert_eq!(up(2.0, 100.0, 1.0, 2.999_999), Class::Backed);
    assert_eq!(classify(-2.0, 100.0, 1.0, 3.0, false).0, Class::Panic);
    // Os motivos são só do frágil.
    assert_eq!(why(2.0, 20.0, 1.0, 1.0), [None; 2]);
}

#[test]
fn a_day_reads_against_the_market_and_the_paper_itself() {
    let mut days = swinging(62);
    let day = days.last_mut().unwrap();
    // De 100 a 105, com o preço médio em 103 e quatro vezes o volume.
    (day.close, day.average) = (105.0, 103.0);
    (day.value, day.quantity) = (4_000.0, 300.0);
    let mut market = vec![0.0; 62];
    market[61] = 0.01;
    let series = Series::new(Group::Stocks, days);
    assert_eq!(series.group(), Group::Stocks);
    let read = series.read(&market, Some(10_000.0), 0, 61);
    assert_eq!(read.len(), 1);
    let day = read[0];
    assert_eq!((day.session, day.valid_days), (61, 60));
    let before = day.last_trade.unwrap();
    assert_eq!((before.session, before.close), (60, 100.0));
    assert_eq!(
        (day.class, day.reading),
        (Class::Euphoria, Reading::Euphoria)
    );
    close_to(day.change, 0.05);
    close_to(Some(day.market), 0.01);
    close_to(day.beyond_market, 0.04);
    // Trinta altas de 1% e trinta quedas de 1/101.
    let swing = 1.2533 * (0.01 + 1.0 / 101.0) / 2.0;
    close_to(day.usual_move, swing);
    close_to(day.z, 0.04 / swing);
    close_to(day.average_change, 0.03);
    close_to(day.follow_through, 0.5);
    close_to(day.value_ratio, 4.0);
    close_to(day.turnover, 0.03);
    close_to(day.usual_turnover, 0.01);
    assert_eq!(day.usual_trades, Some(200.0));
    assert_eq!(day.usual_quantity, Some(100.0));
}

#[test]
fn the_side_is_the_one_of_the_close() {
    let fall = with_last(|d| (d.close, d.average, d.value) = (95.0, 95.0, 3_000.0));
    assert_eq!((fall.class, fall.reading), (Class::Panic, Reading::Panic));
    // O mercado caiu 20% e o papel, 9%, com quatro vezes o volume: acima do
    // mercado, mas ninguém chama de euforia um papel que caiu.
    let mut days = swinging(62);
    let day = days.last_mut().unwrap();
    (day.close, day.average, day.value) = (91.0, 91.0, 4_000.0);
    let mut market = vec![0.0; 62];
    market[61] = -0.20;
    let day = Series::new(Group::Stocks, days).read(&market, None, 0, 61)[0];
    assert_eq!((day.class, day.reading), (Class::Euphoria, Reading::Backed));
    // Quem caiu com o mercado: dia comum na regra, "com o mercado" na tela.
    let mut days = swinging(62);
    days[61].close = 81.0;
    let day = Series::new(Group::Stocks, days).read(&market, None, 0, 61)[0];
    assert_eq!(
        (day.class, day.reading),
        (Class::Common, Reading::WithMarket)
    );
}

#[test]
fn one_trade_far_away_is_fragile_and_the_average_that_missed_too() {
    let one = with_last(|d| (d.close, d.average, d.trades) = (110.0, 110.0, 1.0));
    assert_eq!(one.reading, Reading::Fragile);
    assert_eq!(one.reasons, [Some(Reason::FewTradesUnder20), None]);
    close_to(one.follow_through, 1.0);
    // Subiu 10% no fechamento e 1% na média.
    let late = with_last(|d| (d.close, d.average) = (110.0, 101.0));
    assert_eq!(late.reading, Reading::Fragile);
    assert_eq!(late.reasons, [None, Some(Reason::CloseFarFromAverage)]);
    // Sem o preço médio, nada confirma.
    let blank = with_last(|d| (d.close, d.average) = (110.0, 0.0));
    assert_eq!(blank.reasons, [None, Some(Reason::CloseFarFromAverage)]);
    assert_eq!((blank.average, blank.average_change), (None, None));
    // Quem andou igual ao mercado não tem movimento a confirmar.
    let still = with_last(|d| (d.close, d.average) = (100.0, 99.0));
    assert_eq!(still.reading, Reading::Common);
    assert_eq!(still.follow_through, Some(1.0));
}

#[test]
fn the_shareholder_return_counts_splits_and_dividends() {
    let split = with_last(|d| {
        (d.close, d.average, d.multiplier) = (51.0, 51.0, 2.0);
        d.event = Some(StockEvent::Split);
    });
    close_to(split.change, 0.02);
    close_to(split.adjusted_close, 51.0);
    assert_eq!(split.event, Some(StockEvent::Split));
    // A quantidade normal, na base de ações de depois do desdobramento.
    assert_eq!(split.usual_quantity, Some(200.0));
    let dividend = with_last(|d| (d.close, d.average, d.cash) = (98.0, 98.0, 3.0));
    close_to(dividend.change, 0.01);
    assert_eq!(dividend.cash, 3.0);
    for event in StockEvent::ALL {
        assert_eq!(StockEvent::parse(event.as_str()), Some(event));
    }
    assert_eq!(StockEvent::parse("x"), None);
}

#[test]
fn the_adjusted_close_carries_the_shareholder_return() {
    let mut days = swinging(62);
    (days[60].close, days[60].cash) = (97.0, 4.0);
    (days[61].close, days[61].multiplier) = (49.0, 2.0);
    let read = Series::new(Group::Stocks, days).read(&[0.0; 62], None, 0, 59);
    let adjusted: Vec<f64> = read.iter().map(|d| d.adjusted_close.unwrap()).collect();
    assert_eq!(adjusted[2], 49.0);
    for i in 1..3 {
        close_to(read[i].change, adjusted[i] / adjusted[i - 1] - 1.0);
    }
}

#[test]
fn a_day_without_a_trade_the_day_before_has_no_reading() {
    let mut days = swinging(62);
    days.remove(60);
    let day = last(days);
    assert_eq!(reason(day), Reason::NoPriorTrade);
    assert_eq!(day.last_trade.unwrap().session, 59);
    assert_eq!((day.change, day.average_change), (None, None));
    assert_eq!(
        (day.z, day.beyond_market, day.follow_through),
        (None, None, None)
    );
    assert_eq!(day.short_period.gap, Some(PeriodGap::FewSessions));
    // O primeiro negócio do papel.
    let first = last(vec![traded(70, 10.0)]);
    assert_eq!(reason(first), Reason::NoPriorTrade);
    assert_eq!(first.last_trade, None);
    // Negócio anterior além do alcance da leitura conta como nenhum.
    let far = last(vec![traded(0, 10.0), traded(151, 90.0)]);
    assert_eq!((reason(far), far.last_trade), (Reason::NoPriorTrade, None));
    let edge = last(vec![traded(0, 10.0), traded(150, 11.0)]);
    assert_eq!(edge.last_trade.unwrap().session, 0);
}

#[test]
fn a_break_is_an_event_out_of_the_adjustment_or_a_jump() {
    let event = with_last(|d| d.broken = true);
    assert_eq!(
        (reason(event), event.change),
        (Reason::CorporateEvent, None)
    );
    assert_eq!(event.long_period.gap, Some(PeriodGap::CorporateEvent));
    // O preço que dobra ou cai à metade exatos ainda é movimento.
    assert!(with_last(|d| d.close = 200.0).reading.has_base());
    assert!(with_last(|d| d.close = 50.0).reading.has_base());
    for close in [200.1, 49.9] {
        assert_eq!(
            reason(with_last(|d| d.close = close)),
            Reason::CorporateEvent
        );
    }
    // O evento vence o motivo da véspera sem negócio.
    let mut days = swinging(62);
    days.remove(60);
    days.last_mut().unwrap().broken = true;
    assert_eq!(reason(last(days)), Reason::CorporateEvent);
    let first = TradedDay {
        broken: true,
        ..traded(0, 10.0)
    };
    assert_eq!(reason(last(vec![first])), Reason::CorporateEvent);
}

#[test]
fn a_short_history_has_no_reading() {
    // O 61º pregão da janela é o primeiro com 60 antes dele.
    let short = last(swinging(60));
    assert_eq!(reason(short), Reason::ShortHistory);
    assert_eq!(short.long_period.gap, Some(PeriodGap::ShortHistory));
    assert!(last(swinging(61)).reading.has_base());
    // Vinte e nove dias válidos, e trinta (o primeiro negócio não é dia
    // válido).
    let recent = last(swinging(62).split_off(31));
    assert_eq!(
        (reason(recent), recent.valid_days),
        (Reason::ShortHistory, 29)
    );
    let enough = last(swinging(62).split_off(30));
    assert_eq!((enough.reading.has_base(), enough.valid_days), (true, 30));
    // O papel que nunca saiu do lugar não tem oscilação normal.
    let still = flat_series(Group::Funds, 62, 200.0, 1_000.0);
    assert_eq!(
        reason(still.read(&[0.0; 62], None, 0, 61)[0]),
        Reason::ShortHistory
    );
}

#[test]
fn a_paper_that_rarely_trades_has_zero_normal_volume() {
    // Negociou nos dois últimos e em um de cada três: 21 de 60.
    let days: Vec<TradedDay> = swinging(62)
        .into_iter()
        .filter(|d| d.session % 3 == 0 || d.session == 61)
        .collect();
    let day = last(days.clone());
    assert_eq!(reason(day), Reason::ZeroNormalVolume);
    assert_eq!((day.usual_value, day.value_ratio), (Some(0.0), None));
    // Listado há menos de 60 pregões, o motivo é a pouca história: os dias de
    // antes da estreia também contam como zero.
    let series = Series::new(Group::Stocks, days);
    let new = series.read(&[0.0; 62], None, 2, 61)[0];
    assert_eq!(reason(new), Reason::ShortHistory);
}

#[test]
fn the_days_without_a_trade_are_there_since_the_listing() {
    let days: Vec<TradedDay> = swinging(65)
        .into_iter()
        .filter(|d| d.session != 62 && d.session != 63)
        .collect();
    let series = Series::new(Group::Stocks, days);
    let mut market = [0.0; 65];
    market[63] = -0.02;
    let read = series.read(&market, Some(1_000.0), 0, 60);
    let names: Vec<Reading> = read.iter().map(|d| d.reading).collect();
    assert_eq!(
        names,
        [
            Reading::Common,
            Reading::Common,
            Reading::NoTrade,
            Reading::NoTrade,
            Reading::NoReading
        ]
    );
    let idle = read[3];
    assert_eq!((idle.session, idle.reasons), (63, [None; 2]));
    assert_eq!((idle.close, idle.trades, idle.value), (None, None, None));
    let before = idle.last_trade.unwrap();
    assert_eq!((before.session, before.close), (61, 101.0));
    // O que era normal continua lá, e o mercado do dia também.
    assert_eq!(idle.usual_trades, Some(200.0));
    assert!(idle.usual_move.is_some());
    close_to(idle.usual_turnover, 0.1);
    assert_eq!(idle.market, -0.02);
    // Antes da estreia não há dia.
    assert_eq!(series.read(&market, None, 64, 60).len(), 1);
}

#[test]
fn the_turnover_walks_the_shares_back_through_the_splits() {
    let mut days = swinging(62);
    // Hoje há 10 mil ações; antes do desdobramento de 1 para 2, 5 mil.
    days[61].multiplier = 2.0;
    days[61].close = 50.0;
    days[61].average = 50.0;
    let series = Series::new(Group::Stocks, days);
    let read = series.read(&[0.0; 62], Some(10_000.0), 0, 60);
    close_to(read[0].turnover, 0.02);
    close_to(read[1].turnover, 0.01);
    close_to(read[1].usual_turnover, 0.02);
    for shares in [None, Some(0.0)] {
        let day = series.read(&[0.0; 62], shares, 0, 61)[0];
        assert_eq!((day.turnover, day.usual_turnover), (None, None));
    }
}

#[test]
fn the_days_without_a_trade_count_as_zero_in_the_usual() {
    let days: Vec<TradedDay> = swinging(62)
        .into_iter()
        .filter(|d| d.session % 4 != 0)
        .collect();
    let series = Series::new(Group::Stocks, days);
    assert_eq!(series.usual_trades(59), None);
    // Quinze pregões sem negócio de sessenta; com mais da metade, zero.
    assert_eq!(series.usual_trades(60), Some(200.0));
    assert_eq!(series.usual_quantity(60), Some(100.0));
    let rare: Vec<TradedDay> = swinging(62)
        .into_iter()
        .filter(|d| d.session % 3 == 0)
        .collect();
    let series = Series::new(Group::Stocks, rare);
    assert_eq!(series.usual_trades(60), Some(0.0));
}

#[test]
fn the_outlook_is_the_normal_of_the_day_that_has_not_come() {
    let mut days = swinging(62);
    days[61].multiplier = 2.0;
    days[61].close = 50.0;
    let series = Series::new(Group::Stocks, days);
    let outlook = series.outlook(&[0.0; 62], Some(10_000.0));
    // Os 60 últimos, na base de hoje: 59 dias de 100 ações velhas (200
    // novas) e o de hoje.
    assert_eq!(outlook.usual_quantity, Some(200.0));
    close_to(outlook.usual_turnover, 0.02);
    assert_eq!(outlook.usual_value, Some(1_000.0));
    assert!(outlook.usual_move.is_some());
    assert_eq!(
        Series::new(Group::Stocks, vec![]).outlook(&[0.0; 3], None),
        Outlook::default()
    );
}

#[test]
fn a_reading_does_not_depend_on_where_the_window_starts() {
    let mut days = swinging(260);
    for (i, day) in days.iter_mut().enumerate() {
        day.close += (i % 7) as f64 * 0.37;
        day.value += (i % 11) as f64 * 31.0;
        day.quantity += (i % 5) as f64 * 7.0;
    }
    (days[230].multiplier, days[245].cash) = (1.1, 0.83);
    let market: Vec<f64> = (0..260).map(|i| f64::from(i % 5) * 0.001 - 0.002).collect();
    let whole = Series::new(Group::Stocks, days.clone()).read(&market, Some(1e6), 0, 200);
    let skip = 200 - LOOKBACK_SESSIONS;
    let cut: Vec<TradedDay> = days
        .into_iter()
        .filter(|d| d.session >= skip)
        .map(|d| TradedDay {
            session: d.session - skip,
            ..d
        })
        .collect();
    let short =
        Series::new(Group::Stocks, cut).read(&market[skip..], Some(1e6), 0, LOOKBACK_SESSIONS);
    assert_eq!(whole.len(), 60);
    assert!(whole.iter().all(|d| d.long_period.moved.is_some()));
    let back = |period: PeriodReading| PeriodReading {
        from: period.from.map(|from| from + skip),
        ..period
    };
    for (a, b) in whole.into_iter().zip(short) {
        let moved = PaperDay {
            session: b.session + skip,
            last_trade: b.last_trade.map(|t| LastTrade {
                session: t.session + skip,
                ..t
            }),
            short_period: back(b.short_period),
            long_period: back(b.long_period),
            ..b
        };
        assert_eq!(a, moved);
    }
}
