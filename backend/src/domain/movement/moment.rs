//! Em que momento do dia a bolsa está para quem abre a leitura: o pregão de
//! hoje em andamento, fechado à espera do arquivo da B3, ou nada a esperar.

use serde::Serialize;
use time::macros::time;
use time::{Date, OffsetDateTime, Time, UtcOffset, Weekday};

use super::WINDOW;
use crate::domain::tax::calendar::{trading_closures, Closure};

/// O pregão no relógio de Brasília. A B3 muda o fechamento em uma hora
/// conforme o horário de verão dos Estados Unidos: vale o mais tarde.
const OPENS: Time = time!(10:00);
const CLOSES: Time = time!(18:00);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketState {
    /// O pregão de hoje está em andamento.
    Open,
    /// O de hoje fechou, e a leitura dele ainda não saiu.
    AwaitingFile,
    Idle,
}

/// Por que hoje não tem pregão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSession {
    Weekend,
    Holiday(Closure),
}

impl Serialize for NoSession {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            NoSession::Weekend => serializer.serialize_str("weekend"),
            NoSession::Holiday(closure) => closure.serialize(serializer),
        }
    }
}

/// O começo de tudo: quantos pregões o histórico já tem dos que a primeira
/// leitura precisa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Computing {
    pub sessions_read: usize,
    pub sessions_needed: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionState {
    pub state: MarketState,
    pub today: Date,
    pub closure: Option<NoSession>,
    /// O último pregão com leitura; vazio só antes da primeira.
    pub last_session: Option<Date>,
    pub computing: Option<Computing>,
}

fn no_session(date: Date) -> Option<NoSession> {
    if matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
        return Some(NoSession::Weekend);
    }
    trading_closures(date, date)
        .first()
        .map(|(_, closure)| NoSession::Holiday(*closure))
}

/// O momento em `now`. `last_session`: o último pregão lido; `known`: quantos
/// pregões o histórico tem.
pub fn session_state(
    now: OffsetDateTime,
    last_session: Option<Date>,
    known: usize,
) -> SessionState {
    let brazil = UtcOffset::from_hms(-3, 0, 0).map_or(now, |offset| now.to_offset(offset));
    let (today, clock) = (brazil.date(), brazil.time());
    let closure = no_session(today);
    let read = last_session.is_some_and(|last| last >= today);
    let state = if closure.is_some() || read || clock < OPENS {
        MarketState::Idle
    } else if clock < CLOSES {
        MarketState::Open
    } else {
        MarketState::AwaitingFile
    };
    SessionState {
        state,
        today,
        closure,
        last_session,
        computing: last_session.is_none().then_some(Computing {
            sessions_read: known.min(WINDOW),
            sessions_needed: WINDOW,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{date, datetime};

    const EVE: Option<Date> = Some(date!(2026 - 12 - 22));

    fn state(now: OffsetDateTime, last: Option<Date>) -> MarketState {
        session_state(now, last, 200).state
    }

    #[test]
    fn the_day_goes_from_idle_to_open_to_awaiting_and_back() {
        assert_eq!(
            state(datetime!(2026-12-23 09:59 -3), EVE),
            MarketState::Idle
        );
        assert_eq!(
            state(datetime!(2026-12-23 10:00 -3), EVE),
            MarketState::Open
        );
        assert_eq!(
            state(datetime!(2026-12-23 17:59 -3), EVE),
            MarketState::Open
        );
        assert_eq!(
            state(datetime!(2026-12-23 18:00 -3), EVE),
            MarketState::AwaitingFile
        );
        let read = Some(date!(2026 - 12 - 23));
        assert_eq!(
            state(datetime!(2026-12-23 20:40 -3), read),
            MarketState::Idle
        );
        // O relógio é o de Brasília: 22h30 em UTC ainda é o dia 23 aqui.
        let late = session_state(datetime!(2026-12-24 01:30 UTC), EVE, 200);
        assert_eq!(late.today, date!(2026 - 12 - 23));
        assert_eq!(late.state, MarketState::AwaitingFile);
    }

    #[test]
    fn a_day_without_session_says_why() {
        let closure = |now| session_state(now, EVE, 200).closure;
        assert_eq!(
            closure(datetime!(2026-12-26 14:00 -3)),
            Some(NoSession::Weekend)
        );
        let christmas = session_state(datetime!(2026-12-25 14:00 -3), EVE, 200);
        assert_eq!(christmas.state, MarketState::Idle);
        assert_eq!(
            christmas.closure,
            Some(NoSession::Holiday(Closure::Christmas))
        );
        assert_eq!(
            serde_json::to_value(christmas.closure).unwrap(),
            serde_json::json!("christmas")
        );
        assert_eq!(
            serde_json::to_value(NoSession::Weekend).unwrap(),
            serde_json::json!("weekend")
        );
        assert_eq!(closure(datetime!(2026-12-23 14:00 -3)), None);
    }

    #[test]
    fn before_the_first_round_it_counts_the_sessions() {
        let at = datetime!(2026-12-23 14:00 -3);
        let first = session_state(at, None, 34);
        assert_eq!(
            first.computing,
            Some(Computing {
                sessions_read: 34,
                sessions_needed: 60
            })
        );
        assert_eq!(first.state, MarketState::Open);
        assert_eq!(
            session_state(at, None, 210)
                .computing
                .unwrap()
                .sessions_read,
            60
        );
        assert_eq!(session_state(at, EVE, 210).computing, None);
    }
}
