//! O que saiu perto de um pregão: a que pregão uma data conta, a que distância
//! ela está do pregão da leitura e que dias entram na janela. O calendário é o da
//! B3 que o app já usa (`income_auto::trading_session`).

use time::{Date, Duration};

use crate::domain::income_auto::trading_session;

/// Quantos pregões depois do dia ainda contam como "perto dele".
const SESSIONS_AFTER: usize = 3;
/// A janela longa, em dias corridos.
const MONTH_DAYS: i64 = 30;
/// O mais que se anda no calendário atrás de um pregão (o maior vão da B3 tem
/// menos de uma semana).
const MAX_STEPS: usize = 15;

/// Os dias que uma lista cobre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Days {
    /// Por extenso na tela: na janela do pregão, a véspera.
    pub from: Date,
    pub to: Date,
    /// O primeiro dia que conta: antes de `from`, os dias sem pregão que contam
    /// na véspera (o fato do sábado, quando a véspera é segunda).
    pub first: Date,
}

impl Days {
    pub fn contain(&self, date: Date) -> bool {
        (self.first..=self.to).contains(&date)
    }
}

fn walk(from: Date, step: Duration) -> Date {
    let mut day = from;
    for _ in 0..MAX_STEPS {
        day = day.saturating_add(step);
        if trading_session(day) {
            break;
        }
    }
    day
}

fn session_before(date: Date) -> Date {
    walk(date, Duration::days(-1))
}

fn session_after(date: Date) -> Date {
    walk(date, Duration::DAY)
}

/// O pregão em que conta o que saiu em `date`: o do dia ou, sem pregão, o
/// seguinte.
fn counted_in(date: Date) -> Date {
    if trading_session(date) {
        date
    } else {
        session_after(date)
    }
}

/// A quantos pregões de `session` está o que saiu em `date`: −1 na véspera, 0 no
/// dia, 1 um pregão depois.
pub fn sessions_from(session: Date, date: Date) -> i32 {
    let counted = counted_in(date);
    let between = |after: Date, until: Date| {
        let days = (until - after).whole_days();
        let open = (1..=days)
            .filter(|n| trading_session(after.saturating_add(Duration::days(*n))))
            .count();
        i32::try_from(open).unwrap_or(i32::MAX)
    };
    if counted >= session {
        between(session, counted)
    } else {
        -between(counted, session)
    }
}

/// Perto do dia: da véspera a três pregões depois.
pub fn near(session: Date) -> Days {
    let from = session_before(session);
    let to = (0..SESSIONS_AFTER).fold(session, |day, _| session_after(day));
    Days {
        from,
        to,
        first: session_before(from).saturating_add(Duration::DAY),
    }
}

/// Os últimos 30 dias até `today`.
pub fn last_month(today: Date) -> Days {
    let from = today.saturating_sub(Duration::days(MONTH_DAYS));
    Days {
        from,
        to: today,
        first: from,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    /// A terça antes do Natal de 2026: 24 e 25 sem pregão, 26 e 27 fim de semana.
    const SESSION: Date = date!(2026 - 12 - 22);

    #[test]
    fn a_day_without_a_session_counts_in_the_next_one() {
        for (date, expected) in [
            (date!(2026 - 12 - 18), -2),
            // O sábado e o domingo contam na segunda, que é a véspera.
            (date!(2026 - 12 - 19), -1),
            (date!(2026 - 12 - 20), -1),
            (date!(2026 - 12 - 21), -1),
            (SESSION, 0),
            (date!(2026 - 12 - 23), 1),
            (date!(2026 - 12 - 24), 2),
            (date!(2026 - 12 - 25), 2),
            (date!(2026 - 12 - 28), 2),
            (date!(2026 - 12 - 29), 3),
        ] {
            assert_eq!(sessions_from(SESSION, date), expected, "{date}");
        }
    }

    #[test]
    fn near_goes_from_the_day_before_to_three_sessions_after() {
        let days = near(SESSION);
        assert_eq!(
            (days.first, days.from, days.to),
            (
                date!(2026 - 12 - 19),
                date!(2026 - 12 - 21),
                date!(2026 - 12 - 29)
            )
        );
        // Tudo o que entra está de −1 a 3, e nada disso fica de fora.
        for n in -15..=15 {
            let day = SESSION + Duration::days(n);
            let near = (-1..=3).contains(&sessions_from(SESSION, day));
            assert_eq!(days.contain(day), near, "{day}");
        }
        // Depois de um feriado comprido, a véspera é o último pregão antes dele.
        let after_carnival = near(date!(2026 - 02 - 18));
        assert_eq!(after_carnival.from, date!(2026 - 02 - 13));
    }

    #[test]
    fn the_last_month_is_by_the_calendar() {
        let days = last_month(date!(2026 - 12 - 23));
        assert_eq!(
            (days.first, days.from, days.to),
            (
                date!(2026 - 11 - 23),
                date!(2026 - 11 - 23),
                date!(2026 - 12 - 23)
            )
        );
        assert!(days.contain(date!(2026 - 11 - 23)));
        assert!(!days.contain(date!(2026 - 11 - 22)));
    }
}
