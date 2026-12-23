//! Dos pregões crus de um papel e dos eventos que o Prumo conhece dele aos
//! dias que a conta lê, com o mesmo ajuste do histórico
//! (`domain::b3_history::session_steps`), e onde esse ajuste não basta: a
//! quebra.

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use time::Date;

use super::reading::step;
use super::{trade_count, StockEvent, TradedDay};
use crate::domain::b3_history::{session_steps, PriceEvent, SessionStep, YahooSplit};
use crate::domain::income_auto::StockEventKind;

/// O evento em ações até este tamanho (`|ln|` do fator: +28% ou −22%) cabe
/// num pregão comum: entra no ajuste sem o preço confirmar, e fora dele não
/// quebra a série.
const SMALL_EVENT: f64 = 0.25;
/// Quanto pode sobrar, em `ln`, do passo já ajustado para o preço confirmar o
/// evento grande: menos disto, ou menos da metade do passo cru.
const CONFIRM_REST: f64 = 0.2;
/// O provento acima desta parte do preço anterior (restituição de capital,
/// liquidação) não é um dia de negócios.
const BIG_CASH: f64 = 0.5;

/// Um pregão cru do papel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawDay {
    /// A posição do pregão na janela lida.
    pub session: usize,
    pub date: Date,
    pub close: Decimal,
    pub average: f64,
    pub trades: f64,
    pub quantity: f64,
    /// O volume, em reais.
    pub value: f64,
}

/// Se o preço confirma o evento que multiplica as ações por `multiplier`;
/// `step`: o fechamento cru sobre o anterior. O pequeno não precisa.
fn price_agrees(multiplier: f64, step: f64) -> bool {
    let (event, raw) = (multiplier.ln(), step.ln());
    let rest = (raw + event).abs();
    event.abs() <= SMALL_EVENT || rest < CONFIRM_REST || rest < 0.5 * raw.abs()
}

/// Se o passo não dá retorno que se possa ler. `closes`: o fechamento
/// anterior e o do dia.
fn is_broken(step: &SessionStep, multiplier: f64, cash: f64, closes: (f64, f64)) -> bool {
    let (previous, close) = closes;
    let big_denied = step
        .denied
        .and_then(|factor| factor.to_f64())
        .is_some_and(|factor| factor.ln().abs() > SMALL_EVENT);
    step.unadjusted
        || big_denied
        || cash > BIG_CASH * previous
        || !price_agrees(multiplier, close / previous)
}

/// O nome do evento em ações do passo. O Yahoo só dá o fator: abaixo de 1,5
/// é bonificação.
fn stock_event(step: &SessionStep, multiplier: f64) -> Option<StockEvent> {
    let kind = StockEventKind::of_label(step.label.as_deref()?);
    Some(match kind {
        _ if multiplier < 1.0 => StockEvent::ReverseSplit,
        Some(StockEventKind::Bonus) => StockEvent::Bonus,
        None if multiplier < 1.5 => StockEvent::Bonus,
        _ => StockEvent::Split,
    })
}

/// Os dias de um papel prontos para a conta. `days` em ordem de pregão;
/// `events` e `yahoo`, os do papel (`b3_history::read::known_events`).
pub fn traded_days(days: &[RawDay], events: &[PriceEvent], yahoo: &[YahooSplit]) -> Vec<TradedDay> {
    let closes: Vec<(Date, Decimal)> = days.iter().map(|d| (d.date, d.close)).collect();
    let mut previous: Option<f64> = None;
    let mut out: Vec<TradedDay> = days
        .iter()
        .zip(session_steps(&closes, events, yahoo))
        .filter_map(|(day, step)| {
            let close = day.close.to_f64()?;
            let (multiplier, cash) = (step.multiplier.to_f64()?, step.cash.to_f64()?);
            let broken = previous
                .replace(close)
                .is_some_and(|previous| is_broken(&step, multiplier, cash, (previous, close)));
            Some(TradedDay {
                session: day.session,
                close,
                average: day.average,
                trades: day.trades,
                quantity: day.quantity,
                value: day.value,
                multiplier,
                cash,
                event: stock_event(&step, multiplier),
                broken,
            })
        })
        .collect();
    trade_count::restore(&mut out);
    out
}

/// O preço de agora contra o último fechamento, já sem o provento e o evento em
/// ações que entraram na abertura de hoje.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Underway {
    /// `None`: o evento de hoje, ou um salto grande sem explicação, não deixa
    /// comparar os dois preços.
    pub change: Option<f64>,
    /// Quantos títulos um título de ontem virou.
    pub multiplier: f64,
    pub cash: f64,
    pub event: Option<StockEvent>,
}

/// O pregão que ainda não está no histórico, pelo mesmo ajuste dos outros.
/// `previous`: o último com negócio; `now`: hoje e o preço de agora.
pub fn underway(
    previous: (Date, Decimal),
    now: (Date, Decimal),
    events: &[PriceEvent],
    yahoo: &[YahooSplit],
) -> Option<Underway> {
    if previous.1.min(now.1) <= Decimal::ZERO {
        return None;
    }
    // Só o preço conta: do pregão em andamento o resto ainda não existe.
    let raw = |session, (date, close)| RawDay {
        session,
        date,
        close,
        average: 0.0,
        trades: 0.0,
        quantity: 0.0,
        value: 0.0,
    };
    let days = traded_days(&[raw(0, previous), raw(1, now)], events, yahoo);
    let [before, today] = days.as_slice() else {
        return None;
    };
    Some(Underway {
        change: step(Some(before), today).growth.map(|growth| growth - 1.0),
        multiplier: today.multiplier,
        cash: today.cash,
        event: today.event,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::b3_history::{EventSource, PriceEventKind, StockSource};
    use rust_decimal_macros::dec;
    use time::macros::date;
    use time::Duration;

    const START: Date = date!(2026 - 03 - 02);

    fn day(session: usize) -> Date {
        START + Duration::days(session as i64)
    }

    fn raw(closes: &[Decimal]) -> Vec<RawDay> {
        closes
            .iter()
            .enumerate()
            .map(|(session, &close)| RawDay {
                session,
                date: day(session),
                close,
                average: 10.0,
                trades: 300.0,
                quantity: 10.0,
                value: 100.0,
            })
            .collect()
    }

    fn event(record: usize, kind: PriceEventKind) -> PriceEvent {
        PriceEvent {
            record_date: day(record),
            label: "EVENTO".into(),
            kind,
        }
    }

    fn named(label: &str, record: usize, multiplier: Decimal) -> PriceEvent {
        PriceEvent {
            label: label.into(),
            ..event(
                record,
                PriceEventKind::Split {
                    multiplier,
                    source: StockSource::B3,
                },
            )
        }
    }

    fn split(record: usize, multiplier: Decimal) -> PriceEvent {
        named("DESDOBRAMENTO", record, multiplier)
    }

    fn cash(record: usize, amount: Decimal) -> PriceEvent {
        event(
            record,
            PriceEventKind::Cash {
                amount,
                source: EventSource::B3History,
            },
        )
    }

    fn last(closes: &[Decimal], events: &[PriceEvent], yahoo: &[YahooSplit]) -> TradedDay {
        *traded_days(&raw(closes), events, yahoo).last().unwrap()
    }

    #[test]
    fn the_day_carries_the_step_the_history_adjusts() {
        let days = traded_days(
            &raw(&[dec!(100), dec!(49), dec!(48)]),
            &[split(0, dec!(2)), cash(1, dec!(0.5))],
            &[],
        );
        assert_eq!(
            (days[0].multiplier, days[0].cash, days[0].broken),
            (1.0, 0.0, false)
        );
        assert_eq!((days[1].multiplier, days[1].broken), (2.0, false));
        assert_eq!((days[2].multiplier, days[2].cash), (1.0, 0.5));
        assert_eq!((days[2].session, days[2].close), (2, 48.0));
        assert_eq!((days[2].trades, days[2].quantity), (300.0, 10.0));
        assert!(traded_days(&[], &[], &[]).is_empty());
    }

    #[test]
    fn the_event_the_price_denies_breaks_the_step_only_when_it_is_big() {
        // Desdobramento de 1 para 2 num pregão parado: a data está errada.
        assert!(last(&[dec!(100), dec!(100)], &[split(0, dec!(2))], &[]).broken);
        assert!(!last(&[dec!(100), dec!(60)], &[split(0, dec!(2))], &[]).broken);
        // Bonificação de 10%: entra, confirmada ou não.
        let bonus = last(&[dec!(100), dec!(100)], &[split(0, dec!(1.1))], &[]);
        assert_eq!((bonus.multiplier, bonus.broken), (1.1, false));
        // O do Yahoo que o preço nega fica fora do ajuste; o grande quebra.
        let yahoo = |factor| {
            [YahooSplit {
                ex_date: day(1),
                factor,
            }]
        };
        let small = last(&[dec!(100), dec!(100)], &[], &yahoo(dec!(1.1)));
        assert_eq!((small.multiplier, small.broken), (1.0, false));
        assert!(last(&[dec!(100), dec!(100)], &[], &yahoo(dec!(3))).broken);
        let confirmed = last(&[dec!(90), dec!(30)], &[], &yahoo(dec!(3)));
        assert_eq!((confirmed.multiplier, confirmed.broken), (3.0, false));
    }

    #[test]
    fn the_session_underway_discounts_what_left_the_price_at_the_open() {
        let now = |close, events: &[PriceEvent]| {
            underway((day(0), dec!(100)), (day(1), close), events, &[]).unwrap()
        };
        let plain = now(dec!(95), &[]);
        assert!((plain.change.unwrap() + 0.05).abs() < 1e-12);
        assert_eq!((plain.multiplier, plain.cash), (1.0, 0.0));
        // Caiu só o que pagou: não se mexeu.
        let income = now(dec!(99), &[cash(0, dec!(1))]);
        assert_eq!((income.change, income.cash), (Some(0.0), 1.0));
        let doubled = now(dec!(49), &[split(0, dec!(2))]);
        assert!((doubled.change.unwrap() + 0.02).abs() < 1e-12);
        assert_eq!(doubled.event, Some(StockEvent::Split));
        // O provento de amanhã ainda não saiu do preço.
        assert_eq!(now(dec!(99), &[cash(1, dec!(1))]).cash, 0.0);
        // Pela metade sem explicação: não há o que comparar.
        assert_eq!(now(dec!(40), &[]).change, None);
        let free = (day(0), Decimal::ZERO);
        assert_eq!(underway(free, (day(1), dec!(1)), &[], &[]), None);
    }

    #[test]
    fn the_event_of_the_day_has_its_name() {
        let event = |label: &str, multiplier, close| {
            last(&[dec!(100), close], &[named(label, 0, multiplier)], &[]).event
        };
        let split = event("DESDOBRAMENTO", dec!(1.2), dec!(83));
        assert_eq!(split, Some(StockEvent::Split));
        let bonus = event("BONIFICACAO", dec!(2), dec!(50));
        assert_eq!(bonus, Some(StockEvent::Bonus));
        let reverse = event("GRUPAMENTO", dec!(0.1), dec!(1000));
        assert_eq!(reverse, Some(StockEvent::ReverseSplit));
        let yahoo = |factor, close| {
            let split = YahooSplit {
                ex_date: day(1),
                factor,
            };
            last(&[dec!(100), close], &[], &[split]).event
        };
        assert_eq!(yahoo(dec!(1.1), dec!(91)), Some(StockEvent::Bonus));
        assert_eq!(yahoo(dec!(2), dec!(50)), Some(StockEvent::Split));
        assert_eq!(last(&[dec!(100), dec!(99)], &[], &[]).event, None);
    }

    #[test]
    fn a_spin_off_and_a_capital_return_break_the_step() {
        let spin_off = [event(0, PriceEventKind::Other)];
        assert!(last(&[dec!(100), dec!(90)], &spin_off, &[]).broken);
        assert!(!last(&[dec!(100), dec!(50)], &[cash(0, dec!(50))], &[]).broken);
        assert!(last(&[dec!(100), dec!(49)], &[cash(0, dec!(50.01))], &[]).broken);
    }

    #[test]
    fn the_counter_is_restored_on_the_way() {
        let mut days = raw(&[dec!(10), dec!(10)]);
        (days[0].trades, days[0].value) = (90_000.0, 1.8e9);
        (days[1].trades, days[1].value) = (15.0, 2.0003e9);
        let out = traded_days(&days, &[], &[]);
        assert_eq!(out[1].trades, 100_015.0);
    }
}
