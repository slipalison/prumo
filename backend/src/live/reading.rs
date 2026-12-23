//! O preço de agora de um papel, para a página que alguém abriu: o que se sabe
//! dele e se dá para confiar que é o de agora. A regra pura; quem lê o banco é
//! `store::live`, e quem junta os dois é [`crate::service::QuoteService`].

use rust_decimal::Decimal;
use time::macros::{offset, time};
use time::{Date, Duration, OffsetDateTime};

use super::DayVolume;
use crate::domain::income::today_in_brazil;

/// Quanto tempo sem nenhum volume novo da B3 diz que ninguém está ouvindo o
/// streamer: os 15 minutos de atraso da fonte e uma folga. Num pregão, algum
/// papel acompanhado negocia a cada segundo.
const SILENCE: Duration = Duration::minutes(25);

/// Como o Prumo acompanha um papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracking {
    /// Está numa carteira ou é seguido.
    Always,
    /// A página dele está aberta desde esta hora.
    Since(OffsetDateTime),
    No,
}

/// O que o banco sabe de um papel, na hora da pergunta.
#[derive(Debug, Clone, PartialEq)]
pub struct LivePaper {
    pub tracking: Tracking,
    pub quote: Option<LastTrade>,
    /// O negócio mais novo que o streamer trouxe de qualquer papel da B3, por
    /// qualquer réplica.
    pub feed_at: Option<OffsetDateTime>,
}

/// O último negócio gravado de um papel.
#[derive(Debug, Clone, PartialEq)]
pub struct LastTrade {
    pub price: Decimal,
    /// A hora do negócio; `None` quando a fonte não disse.
    pub traded_at: Option<OffsetDateTime>,
    /// Quando a fonte foi ouvida pela última vez sobre este papel.
    pub fetched_at: OffsetDateTime,
    pub volume: Option<DayVolume>,
}

/// Se o preço que se tem é o de agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveStatus {
    /// Negociou hoje, e o preço chega.
    Live,
    /// O preço chega, e hoje o papel ainda não negociou.
    NoTrade,
    /// Não é acompanhado, ou acabou de ser e a fonte ainda não respondeu.
    NotTracked,
    /// Ninguém está ouvindo a fonte: o que há é o de antes.
    Offline,
}

impl LiveStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            LiveStatus::Live => "live",
            LiveStatus::NoTrade => "no_trade",
            LiveStatus::NotTracked => "not_tracked",
            LiveStatus::Offline => "offline",
        }
    }
}

/// O preço de agora de um papel da B3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveReading {
    pub status: LiveStatus,
    /// O preço do último negócio, de hoje ou de antes (`as_of` diz). `None` em
    /// `NotTracked`: o que o banco tem pode ser de outro dia.
    pub price: Option<Decimal>,
    /// A hora do negócio que formou o preço.
    pub as_of: Option<OffsetDateTime>,
    /// Quantos títulos negociaram hoje, com a hora: pode ser um pouco mais velho
    /// que o preço (a mensagem nem sempre traz o volume). `None`: não chegou.
    pub volume: Option<DayVolume>,
}

/// Se alguma réplica ouvia o streamer até há pouco. Depois do pregão a régua
/// para no fim dele, no horário mais curto da B3: com a bolsa fechada, nada novo
/// é o esperado.
fn feed_is_heard(feed_at: Option<OffsetDateTime>, now: OffsetDateTime) -> bool {
    let end = today_in_brazil(now)
        .with_time(time!(16:55))
        .assume_offset(offset!(-3));
    feed_at.is_some_and(|at| now.min(end) - at <= SILENCE)
}

/// O preço de agora do papel. `connected`: esta réplica está ouvindo o streamer.
pub fn reading(paper: &LivePaper, connected: bool, now: OffsetDateTime) -> LiveReading {
    const UNKNOWN: LiveReading = LiveReading {
        status: LiveStatus::NotTracked,
        price: None,
        as_of: None,
        volume: None,
    };
    let Some(quote) = &paper.quote else {
        return UNKNOWN;
    };
    let heard_since = match paper.tracking {
        Tracking::Always => true,
        Tracking::Since(since) => quote.fetched_at >= since,
        Tracking::No => false,
    };
    let Some(traded_at) = quote.traded_at.filter(|_| heard_since) else {
        return UNKNOWN;
    };
    let today: Date = today_in_brazil(now);
    let status = if !connected && !feed_is_heard(paper.feed_at, now) {
        LiveStatus::Offline
    } else if today_in_brazil(traded_at) == today {
        LiveStatus::Live
    } else {
        LiveStatus::NoTrade
    };
    LiveReading {
        status,
        price: Some(quote.price),
        as_of: Some(traded_at),
        volume: quote.volume.filter(|v| v.day == today),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::datetime;

    const NOW: OffsetDateTime = datetime!(2026-12-23 14:32 -3);

    fn paper(tracking: Tracking, traded_at: OffsetDateTime) -> LivePaper {
        LivePaper {
            tracking,
            quote: Some(LastTrade {
                price: dec!(4.14),
                traded_at: Some(traded_at),
                fetched_at: NOW - Duration::seconds(10),
                volume: DayVolume::new(20_600, traded_at),
            }),
            feed_at: Some(NOW - Duration::minutes(15)),
        }
    }

    fn status(paper: &LivePaper, connected: bool) -> LiveStatus {
        reading(paper, connected, NOW).status
    }

    #[test]
    fn a_trade_of_today_is_live_and_one_of_before_is_no_trade() {
        let at = datetime!(2026-12-23 14:17 -3);
        let live = reading(&paper(Tracking::Always, at), true, NOW);
        assert_eq!(live.status, LiveStatus::Live);
        assert_eq!((live.price, live.as_of), (Some(dec!(4.14)), Some(at)));
        assert_eq!(live.volume.map(|v| v.shares), Some(20_600));

        // O último negócio é de ontem: o preço e a hora dele, sem o volume de lá.
        let yesterday = datetime!(2026-12-22 17:50 -3);
        let quiet = reading(&paper(Tracking::Always, yesterday), true, NOW);
        assert_eq!(quiet.status, LiveStatus::NoTrade);
        assert_eq!(
            (quiet.price, quiet.as_of),
            (Some(dec!(4.14)), Some(yesterday))
        );
        assert_eq!(quiet.volume, None);
    }

    #[test]
    fn a_page_just_opened_waits_for_the_source() {
        let at = datetime!(2026-12-23 10:30 -3);
        // A cotação gravada é de antes de a página abrir: não é a de agora.
        let mut opened = paper(Tracking::Since(NOW), at);
        assert_eq!(status(&opened, true), LiveStatus::NotTracked);
        assert_eq!(reading(&opened, true, NOW).price, None);
        // A fonte respondeu depois.
        opened.tracking = Tracking::Since(NOW - Duration::seconds(30));
        assert_eq!(status(&opened, true), LiveStatus::Live);
        // Sem cotação, sem a hora do negócio, ou sem ninguém acompanhando.
        let unknown = LivePaper {
            quote: None,
            ..opened.clone()
        };
        assert_eq!(status(&unknown, true), LiveStatus::NotTracked);
        assert_eq!(
            status(&paper(Tracking::No, at), true),
            LiveStatus::NotTracked
        );
        if let Some(quote) = &mut opened.quote {
            quote.traded_at = None;
        }
        assert_eq!(status(&opened, true), LiveStatus::NotTracked);
    }

    #[test]
    fn nobody_listening_is_offline_with_what_there_is() {
        let at = datetime!(2026-12-23 13:10 -3);
        let mut old = paper(Tracking::Always, at);
        // Esta réplica caiu e a outra ouve: chega preço do mesmo jeito.
        assert_eq!(status(&old, false), LiveStatus::Live);
        // Nenhuma das duas: o último negócio de qualquer papel é das 13h10.
        old.feed_at = Some(at);
        let offline = reading(&old, false, NOW);
        assert_eq!(offline.status, LiveStatus::Offline);
        assert_eq!((offline.price, offline.as_of), (Some(dec!(4.14)), Some(at)));
        old.feed_at = None;
        assert_eq!(status(&old, false), LiveStatus::Offline);
        // Ouvindo de novo, o papel sem negócio desde então está ao vivo.
        assert_eq!(status(&old, true), LiveStatus::Live);
        // Fora do ar não se diz que o papel não negociou hoje.
        let yesterday = LivePaper {
            feed_at: None,
            ..paper(Tracking::Always, datetime!(2026-12-22 17:50 -3))
        };
        assert_eq!(status(&yesterday, false), LiveStatus::Offline);
    }

    #[test]
    fn after_the_session_the_silence_is_expected() {
        let close = datetime!(2026-12-23 16:58 -3);
        let mut closed = paper(Tracking::Always, close);
        closed.feed_at = Some(close);
        let evening = datetime!(2026-12-23 20:10 -3);
        assert_eq!(reading(&closed, false, evening).status, LiveStatus::Live);
        // Caiu no meio do pregão e não voltou: o preço da noite não é o do fim.
        closed.feed_at = Some(datetime!(2026-12-23 13:10 -3));
        assert_eq!(reading(&closed, false, evening).status, LiveStatus::Offline);
    }

    #[test]
    fn the_names_are_the_ones_of_the_contract() {
        let names = [
            LiveStatus::Live,
            LiveStatus::NoTrade,
            LiveStatus::NotTracked,
            LiveStatus::Offline,
        ]
        .map(LiveStatus::as_str);
        assert_eq!(names, ["live", "no_trade", "not_tracked", "offline"]);
    }
}
