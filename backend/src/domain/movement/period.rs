//! Os últimos 5 e 20 pregões: a queda ou a alta que se fez em vários dias,
//! nenhum deles fora do comum sozinho.

use serde::{Deserialize, Serialize};

use super::reading::Lens;
use super::{ratio, STALE_SESSIONS, UNUSUAL_Z, WINDOW};

/// A parte dos pregões do período em que o papel precisa ter negociado.
const TRADED_SHARE: f64 = 0.6;

/// O que falta para ler o período.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeriodGap {
    /// Houve evento que o Prumo não ajusta, ou salto de preço, no meio.
    CorporateEvent,
    /// O papel negociou em poucos dos pregões.
    FewSessions,
    /// Não há pregões bastantes antes do começo do período.
    ShortHistory,
}

/// O que o papel andou no período.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodMove {
    /// O retorno do acionista, e o que passou do mercado.
    pub change: f64,
    pub beyond_market: f64,
    /// Quantas oscilações normais de um período desse tamanho isso foi.
    pub z: f64,
    /// O volume médio por pregão, em vezes o normal de antes do período.
    pub value_ratio: f64,
}

impl PeriodMove {
    pub fn is_unusual(&self) -> bool {
        self.z.abs() >= UNUSUAL_Z
    }
}

/// O período que acaba num pregão: o que andou, ou o que falta para dizer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodReading {
    /// O pregão de partida: o último com negócio até o começo do período.
    pub from: Option<usize>,
    pub moved: Option<PeriodMove>,
    pub gap: Option<PeriodGap>,
}

impl PeriodReading {
    pub(super) fn missing(gap: PeriodGap) -> Self {
        Self {
            from: None,
            moved: None,
            gap: Some(gap),
        }
    }
}

impl Lens<'_> {
    /// O período de `width` pregões que acaba no dia `i`. Começa no último
    /// negócio até `width` pregões atrás, no máximo cinco antes disso; vazio
    /// com quebra no meio, com negócio em menos de 60% dos pregões ou sem a
    /// oscilação e o volume normais do começo.
    pub(super) fn period(&self, i: usize, width: usize) -> PeriodReading {
        let end = self.days()[i].session;
        let Some(start) = end.checked_sub(width).filter(|s| *s >= WINDOW) else {
            return PeriodReading::missing(PeriodGap::ShortHistory);
        };
        let traded = self.days().partition_point(|d| d.session <= start);
        let base = traded
            .checked_sub(1)
            .filter(|b| start - self.days()[*b].session <= STALE_SESSIONS);
        let Some(base) = base else {
            return PeriodReading::missing(PeriodGap::FewSessions);
        };
        let from = Some(self.days()[base].session);
        match self.moved(base, i) {
            Ok(moved) => PeriodReading {
                from,
                moved: Some(moved),
                gap: None,
            },
            Err(gap) => PeriodReading {
                from,
                moved: None,
                gap: Some(gap),
            },
        }
    }

    /// Do dia `base` ao dia `i`.
    fn moved(&self, base: usize, i: usize) -> Result<PeriodMove, PeriodGap> {
        let days = self.days();
        let (from, end) = (days[base].session, days[i].session);
        let growth: Option<f64> = (base + 1..=i).map(|j| self.growth(j)).product();
        let growth = growth.ok_or(PeriodGap::CorporateEvent)?;
        // Contagens de pregões: cabem exatas em `f64`.
        let sessions = (end - from) as f64;
        if ((i - base) as f64) < TRADED_SHARE * sessions {
            return Err(PeriodGap::FewSessions);
        }
        let usual_move = (0..=STALE_SESSIONS)
            .filter_map(|back| from.checked_sub(back))
            .find_map(|session| self.usual_move(session))
            .ok_or(PeriodGap::ShortHistory)?;
        let value: f64 = days[base + 1..=i].iter().map(|d| d.value).sum();
        let value_ratio =
            ratio(value / sessions, self.usual_value(from)).ok_or(PeriodGap::FewSessions)?;
        let beyond_market = growth - self.market_growth(from, end);
        Ok(PeriodMove {
            change: growth - 1.0,
            beyond_market,
            z: beyond_market / (usual_move * sessions.sqrt()),
            value_ratio,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading::testing::{last, swinging, traded};
    use super::super::{Group, Series, TradedDay};
    use super::*;

    /// Oitenta pregões de 1% e mais cinco que somam 10%.
    fn climbing() -> Vec<TradedDay> {
        let mut days = swinging(80);
        days.extend((0..5_u32).map(|i| TradedDay {
            value: 3_000.0,
            ..traded(80 + i as usize, 101.0 + 2.0 * f64::from(i + 1))
        }));
        days
    }

    fn without(sessions: std::ops::Range<usize>) -> PeriodReading {
        let mut days = climbing();
        days.retain(|d| !sessions.contains(&d.session));
        last(days).short_period
    }

    #[test]
    fn the_period_adds_the_days_and_takes_the_market_out() {
        let mut market = vec![0.0; 85];
        (market[80], market[84]) = (0.01, 0.01);
        let day = Series::new(Group::Stocks, climbing()).read(&market, None, 0, 84)[0];
        assert_eq!(
            (day.short_period.from, day.short_period.gap),
            (Some(79), None)
        );
        let week = day.short_period.moved.unwrap();
        // De 101 (pregão 79) a 111, menos 1,01² − 1.
        let beyond = 111.0 / 101.0 - 1.01 * 1.01;
        assert!((week.change - 10.0 / 101.0).abs() < 1e-12);
        assert!((week.beyond_market - beyond).abs() < 1e-12);
        let swing = 1.2533 * (0.01 + 1.0 / 101.0) / 2.0;
        assert!((week.z - beyond / (swing * 5.0_f64.sqrt())).abs() < 1e-9);
        assert!((week.value_ratio - 3.0).abs() < 1e-12);
        assert!(week.is_unusual());
        assert!(!PeriodMove { z: -1.999, ..week }.is_unusual());
        assert!(PeriodMove { z: -2.0, ..week }.is_unusual());
        // Vinte pregões antes do 84º há 64: dá para ler o mês também.
        assert_eq!(day.long_period.from, Some(64));
    }

    #[test]
    fn the_period_starts_at_the_last_trade_before_it() {
        // Sem o 78 e o 79: sete pregões, cinco negociados.
        let week = without(78..80);
        assert_eq!(week.from, Some(77));
        let volume = week.moved.unwrap().value_ratio;
        assert!((volume - 15_000.0 / 7.0 / 1_000.0).abs() < 1e-12);
        // Sem negócio de 75 a 79: começa no 74, cinco pregões antes; são dez
        // pregões e só cinco negociados.
        let sparse = without(75..80);
        assert_eq!((sparse.from, sparse.moved), (Some(74), None));
        assert_eq!(sparse.gap, Some(PeriodGap::FewSessions));
        // Sem negócio nos seis de antes, não há começo.
        let none = without(74..80);
        assert_eq!((none.from, none.gap), (None, Some(PeriodGap::FewSessions)));
    }

    #[test]
    fn a_break_or_too_little_history_leaves_the_period_blank() {
        let mut days = climbing();
        days[82].broken = true;
        let day = last(days);
        assert!(day.reading.has_base());
        for period in [day.short_period, day.long_period] {
            assert_eq!(period.gap, Some(PeriodGap::CorporateEvent));
            assert!(period.from.is_some());
        }
        // O período precisa começar com 60 pregões antes.
        let short = Some(PeriodGap::ShortHistory);
        assert_eq!(last(swinging(65)).short_period.gap, short);
        let day = last(swinging(66));
        assert!(day.short_period.moved.is_some());
        assert_eq!(day.long_period.gap, short);
        // Papel novo: 32 dias válidos no fim do período, 27 no começo dele e
        // nenhuma régua nos cinco de antes.
        let day = last(swinging(95).split_off(61));
        assert!(day.reading.has_base());
        assert_eq!(day.short_period.gap, short);
    }

    #[test]
    fn a_missing_swing_at_the_start_comes_from_the_days_before() {
        // O papel parou no preço: a janela do pregão 76 só tem dias parados, e
        // a régua vem do 75, que ainda alcança o último movimento.
        let mut days = swinging(16);
        days.extend((16..76).map(|s| traded(s, 101.0)));
        days.extend((76..82_u32).map(|s| traded(s as usize, 101.0 + f64::from(s - 75))));
        let day = last(days);
        assert!(day.reading.has_base());
        assert!(day.short_period.moved.is_some());
    }

    #[test]
    fn zero_normal_volume_at_the_start_is_few_sessions() {
        let mut days = swinging(66);
        for day in days.iter_mut().take(35) {
            day.value = 0.0;
        }
        let week = last(days).short_period;
        assert_eq!(
            (week.from, week.gap),
            (Some(60), Some(PeriodGap::FewSessions))
        );
    }
}
