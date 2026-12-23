//! O pregão de hoje de um papel, em andamento ou fechado à espera do arquivo
//! da B3: o preço e a quantidade que chegam ao vivo, ao lado do que é normal
//! dele. Sem leitura: ela precisa do número de negócios e do preço médio, que
//! só vêm no arquivo.
//!
//! Quem pede faz o papel ser acompanhado (`QuoteService::watch`): o que
//! ninguém tem nem segue responde `not_tracked` até a fonte falar dele.

use std::sync::Arc;

use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, OffsetDateTime};

use super::{notes, percent, ratio, share_percent, NoteDto, SessionStateDto};
use crate::b3_history::read::known_events;
use crate::domain::income::today_in_brazil;
use crate::domain::movement::adjusted::{underway, Underway};
use crate::domain::movement::moment::MarketState;
use crate::live::reading::LiveReading;
use crate::service::QuoteService;
use crate::store::movement::read::{DayRow, PaperRow};
use crate::store::{Store, StoreError};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// O bloco de hoje.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LiveDto {
    /// `live`, `no_trade`, `not_tracked` ou `offline`.
    pub status: &'static str,
    /// A hora do último negócio, de hoje ou de antes.
    #[serde(with = "time::serde::rfc3339::option")]
    pub as_of: Option<OffsetDateTime>,
    pub price: Option<f64>,
    /// Contra o último fechamento, só com negócio hoje.
    pub change_percent: Option<f64>,
    pub previous_close: Option<f64>,
    #[serde(with = "iso_date::option")]
    pub previous_session: Option<Date>,
    /// Os títulos negociados até agora.
    pub quantity: Option<f64>,
    /// De um dia inteiro comum.
    pub normal_quantity: Option<f64>,
    pub usual_move_percent: Option<f64>,
    pub issued_share_percent: Option<f64>,
    pub normal_issued_share_percent: Option<f64>,
    /// O que entrou na abertura de hoje, já descontado em `change_percent`.
    pub notes: Vec<NoteDto>,
}

impl LiveDto {
    /// `previous`: o último fechamento, com o pregão dele; `step`: dele até o
    /// preço de agora.
    fn new(
        paper: &PaperRow,
        reading: &LiveReading,
        previous: Option<(Date, f64)>,
        step: Option<Underway>,
    ) -> Self {
        let multiplier = step.map_or(1.0, |step| step.multiplier);
        let quantity = reading.volume.and_then(|volume| volume.shares.to_f64());
        // Os emitidos são os de antes do desdobramento de hoje.
        let turnover = quantity
            .zip(paper.issued)
            .map(|(quantity, issued)| quantity / multiplier / issued);
        Self {
            status: reading.status.as_str(),
            as_of: reading.as_of,
            price: reading.price.and_then(|price| price.to_f64()),
            change_percent: percent(step.and_then(|step| step.change)),
            previous_close: previous.map(|(_, close)| close),
            previous_session: previous.map(|(session, _)| session),
            quantity,
            normal_quantity: ratio(paper.next_usual_quantity.map(|usual| usual * multiplier)),
            usual_move_percent: percent(paper.next_usual_move),
            issued_share_percent: share_percent(turnover),
            normal_issued_share_percent: share_percent(paper.next_usual_turnover),
            notes: step.map_or_else(Vec::new, |step| notes(step.cash, step.event)),
        }
    }
}

/// O último pregão com negócio, com o fechamento.
fn last_close(days: &[DayRow]) -> Option<(Date, f64)> {
    days.iter()
        .rev()
        .find_map(|day| Some((day.trade_date, day.close?)))
}

/// O passo do último fechamento até o preço de agora, com os eventos que o
/// Prumo conhece do papel.
async fn step_of_today(
    store: &Store,
    isin: &str,
    previous: (Date, f64),
    now: (Date, Decimal),
) -> Result<Option<Underway>, StoreError> {
    let asset = store.b3_history_asset(isin).await?;
    let (Some(asset), Some(close)) = (asset, Decimal::from_f64(previous.1)) else {
        return Ok(None);
    };
    let yahoo = store.b3_history_yahoo_splits(isin).await?;
    let splits = yahoo.as_ref().map(|(_, splits)| splits.as_slice());
    let known = known_events(store, &asset, splits).await?;
    Ok(underway(
        (previous.0, close),
        now,
        &known.events,
        splits.unwrap_or_default(),
    ))
}

/// O bloco de hoje; `None` sem pregão hoje, antes da abertura ou com a leitura
/// de hoje já fora.
pub(super) async fn live_of(
    store: &Store,
    quotes: &Arc<QuoteService>,
    paper: &PaperRow,
    days: &[DayRow],
    moment: SessionStateDto,
    now: OffsetDateTime,
) -> Result<Option<LiveDto>, StoreError> {
    if moment.state == MarketState::Idle {
        return Ok(None);
    }
    quotes.watch(&paper.symbol, now).await?;
    let reading = quotes.live_reading(&paper.symbol, now).await?;
    let previous = last_close(days);
    // O preço de outro dia é o do último fechamento: não há passo.
    let traded_today = |at| today_in_brazil(at) == moment.today;
    let step = match (previous, reading.price) {
        (Some(previous), Some(price)) if reading.as_of.is_some_and(traded_today) => {
            step_of_today(store, &paper.isin, previous, (moment.today, price)).await?
        }
        _ => None,
    };
    Ok(Some(LiveDto::new(paper, &reading, previous, step)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::movement::StockEvent;
    use crate::live::reading::LiveStatus;
    use crate::live::DayVolume;
    use rust_decimal_macros::dec;
    use time::macros::{date, datetime};

    const AT: OffsetDateTime = datetime!(2026-12-23 14:17 -3);
    const PREVIOUS: (Date, f64) = (date!(2026 - 12 - 22), 4.0);

    fn paper() -> PaperRow {
        PaperRow {
            isin: "BRBETAACNOR0".into(),
            symbol: "BETA3".into(),
            kind: "stock".into(),
            crowd: "stocks".into(),
            share_class: Some("ON".into()),
            sector: None,
            sibling: None,
            sibling_isin: None,
            issued: Some(1_000_000.0),
            issued_gap: None,
            next_usual_move: Some(0.024),
            next_usual_quantity: Some(12_900.0),
            next_usual_turnover: Some(0.0129),
            sector_papers: None,
            typical_unusual_days: None,
        }
    }

    fn reading(status: LiveStatus) -> LiveReading {
        LiveReading {
            status,
            price: Some(dec!(3.8)),
            as_of: Some(AT),
            volume: DayVolume::new(20_600, AT),
        }
    }

    #[test]
    fn the_quantity_of_today_stands_beside_a_whole_common_day() {
        let step = Underway {
            change: Some(-0.05),
            multiplier: 1.0,
            cash: 0.0,
            event: None,
        };
        let live = LiveDto::new(
            &paper(),
            &reading(LiveStatus::Live),
            Some(PREVIOUS),
            Some(step),
        );
        assert_eq!(live.status, "live");
        assert_eq!((live.price, live.change_percent), (Some(3.8), Some(-5.0)));
        assert_eq!(live.previous_session, Some(PREVIOUS.0));
        assert_eq!(
            (live.quantity, live.normal_quantity),
            (Some(20_600.0), Some(12_900.0))
        );
        assert_eq!(live.usual_move_percent, Some(2.4));
        assert_eq!(live.issued_share_percent, Some(2.06));
        assert_eq!(live.normal_issued_share_percent, Some(1.29));
        assert_eq!(live.notes, []);

        // Desdobramento de 1 para 2 na abertura: o dia comum vira o dobro de
        // títulos, e a parte dos emitidos é a mesma.
        let split = Underway {
            multiplier: 2.0,
            event: Some(StockEvent::Split),
            ..step
        };
        let live = LiveDto::new(
            &paper(),
            &reading(LiveStatus::Live),
            Some(PREVIOUS),
            Some(split),
        );
        assert_eq!(live.normal_quantity, Some(25_800.0));
        assert_eq!(live.issued_share_percent, Some(1.03));
        assert_eq!(live.notes, [NoteDto::Split]);
    }

    #[test]
    fn what_did_not_arrive_is_empty_and_the_normal_day_stays() {
        let unknown = LiveReading {
            price: None,
            as_of: None,
            volume: None,
            ..reading(LiveStatus::NotTracked)
        };
        let live = LiveDto::new(&paper(), &unknown, Some(PREVIOUS), None);
        assert_eq!(live.status, "not_tracked");
        assert_eq!((live.price, live.change_percent), (None, None));
        assert_eq!((live.quantity, live.issued_share_percent), (None, None));
        assert_eq!(live.normal_quantity, Some(12_900.0));
        assert_eq!(live.previous_close, Some(4.0));
    }
}
