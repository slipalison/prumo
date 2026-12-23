//! Que papéis têm leitura, e o que os outros são.

use serde::Serialize;

use super::Group;
use crate::domain::asset_class::Market;
use crate::domain::b3_history::HistoryKind;

/// Se o papel tem leitura; o tipo sem regra diz qual é, para a tela explicar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    Covered,
    Etf,
    Bdr,
    Fiagro,
    Crypto,
    Us,
    Other,
}

impl Coverage {
    /// O papel da B3, pelo tipo dele no histórico.
    pub fn of_kind(kind: HistoryKind) -> Self {
        match kind {
            _ if Group::of(kind).is_some() => Coverage::Covered,
            HistoryKind::Etf => Coverage::Etf,
            HistoryKind::Bdr => Coverage::Bdr,
            HistoryKind::Fiagro => Coverage::Fiagro,
            HistoryKind::Stock | HistoryKind::Unit | HistoryKind::Fii => Coverage::Other,
        }
    }

    /// O ativo de fora do histórico da B3, pelo mercado dele.
    pub fn of_market(market: Market) -> Self {
        match market {
            Market::Crypto => Coverage::Crypto,
            Market::Us => Coverage::Us,
            _ => Coverage::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shares_units_and_real_estate_funds_are_covered() {
        for kind in [HistoryKind::Stock, HistoryKind::Unit, HistoryKind::Fii] {
            assert_eq!(Coverage::of_kind(kind), Coverage::Covered);
        }
        assert_eq!(Coverage::of_kind(HistoryKind::Etf), Coverage::Etf);
        assert_eq!(Coverage::of_kind(HistoryKind::Bdr), Coverage::Bdr);
        assert_eq!(Coverage::of_kind(HistoryKind::Fiagro), Coverage::Fiagro);
        assert_eq!(Coverage::of_market(Market::Crypto), Coverage::Crypto);
        assert_eq!(Coverage::of_market(Market::Us), Coverage::Us);
        assert_eq!(Coverage::of_market(Market::B3), Coverage::Other);
        assert_eq!(Coverage::of_market(Market::Treasury), Coverage::Other);
    }
}
