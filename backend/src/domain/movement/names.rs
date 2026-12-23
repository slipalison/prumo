//! Os nomes da leitura: a classe da regra, o que a tela mostra e os motivos.

use serde::Serialize;

use super::{PeriodGap, UNUSUAL_Z};
use crate::domain::b3_history::HistoryKind;

/// Quanto da variação do papel o mercado precisa explicar para o dia ser
/// "com o mercado".
const MARKET_PART: f64 = 0.5;

/// Quem é comparado com quem: o mercado do dia é a mediana do grupo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// Ações e units.
    Stocks,
    /// FIIs.
    Funds,
}

impl Group {
    pub const ALL: [Group; 2] = [Group::Stocks, Group::Funds];

    /// O grupo do papel; `None`: a regra não foi provada no tipo dele. O fundo
    /// de índice e o BDR seguem um preço de fora; o Fiagro não estava nos
    /// dados da pesquisa.
    pub fn of(kind: HistoryKind) -> Option<Self> {
        match kind {
            HistoryKind::Stock | HistoryKind::Unit => Some(Group::Stocks),
            HistoryKind::Fii => Some(Group::Funds),
            HistoryKind::Fiagro | HistoryKind::Etf | HistoryKind::Bdr => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Group::Stocks => "stocks",
            Group::Funds => "funds",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Group::ALL.into_iter().find(|g| g.as_str() == value)
    }
}

/// A classe do dia como a regra da pesquisa a dá, com o lado do que o papel
/// andou **além do mercado**. É ela que se compara com a prova; a tela mostra
/// a [`Reading`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    NoBase,
    Common,
    Fragile,
    FewTrades,
    Backed,
    /// Com lastro, volume de três vezes o normal ou mais, acima do mercado.
    Euphoria,
    /// O mesmo, abaixo do mercado.
    Panic,
}

impl Class {
    pub fn as_str(self) -> &'static str {
        match self {
            Class::NoBase => "no_base",
            Class::Common => "common",
            Class::Fragile => "fragile",
            Class::FewTrades => "few_trades",
            Class::Backed => "backed",
            Class::Euphoria => "euphoria",
            Class::Panic => "panic",
        }
    }
}

/// O que o dia do papel foi, como a tela e os assistentes dizem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// Alta com lastro e volume de três vezes o normal ou mais.
    Euphoria,
    /// Queda com lastro e volume de três vezes o normal ou mais.
    Panic,
    /// 100 negócios ou mais, e o preço médio do dia foi junto.
    Backed,
    /// De 20 a 99 negócios.
    FewTrades,
    /// Menos de 20 negócios, ou o fechamento ficou longe do preço médio.
    Fragile,
    /// Mexeu bastante, e o mercado responde por metade ou mais.
    WithMarket,
    /// Dentro do que costuma se mexer.
    Common,
    /// Negociou, mas falta base para comparar: o motivo diz qual.
    NoReading,
    NoTrade,
}

impl Reading {
    /// Na ordem da tela: de mais para menos negócios.
    pub const ALL: [Reading; 9] = [
        Reading::Euphoria,
        Reading::Panic,
        Reading::Backed,
        Reading::FewTrades,
        Reading::Fragile,
        Reading::WithMarket,
        Reading::Common,
        Reading::NoReading,
        Reading::NoTrade,
    ];

    /// A leitura mostrada, da classe da regra. Duas trocas: quem olha o
    /// fechamento só vê euforia no papel que subiu e pânico no que caiu (a
    /// regra mede o lado contra o mercado: no dia em que o mercado cai 20%, o
    /// papel que cai 9% está "acima"); e o dia comum de quem andou bastante
    /// com o mercado diz que foi o mercado.
    ///
    /// `change`: a variação do fechamento; `usual`: a oscilação normal.
    pub(super) fn shown(class: Class, change: f64, market: f64, usual: f64) -> Self {
        match class {
            Class::NoBase => Reading::NoReading,
            Class::Fragile => Reading::Fragile,
            Class::FewTrades => Reading::FewTrades,
            Class::Euphoria if change > 0.0 => Reading::Euphoria,
            Class::Panic if change < 0.0 => Reading::Panic,
            Class::Backed | Class::Euphoria | Class::Panic => Reading::Backed,
            Class::Common
                if change.abs() >= UNUSUAL_Z * usual && market / change >= MARKET_PART =>
            {
                Reading::WithMarket
            }
            Class::Common => Reading::Common,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Reading::Euphoria => "euphoria",
            Reading::Panic => "panic",
            Reading::Backed => "backed",
            Reading::FewTrades => "few_trades",
            Reading::Fragile => "fragile",
            Reading::WithMarket => "with_market",
            Reading::Common => "common",
            Reading::NoReading => "no_reading",
            Reading::NoTrade => "no_trade",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Reading::ALL.into_iter().find(|r| r.as_str() == value)
    }

    /// Se o dia tem base de comparação.
    pub fn has_base(self) -> bool {
        !matches!(self, Reading::NoReading | Reading::NoTrade)
    }

    /// Se o dia saiu do que o papel costuma se mexer.
    pub fn is_unusual(self) -> bool {
        matches!(
            self,
            Reading::Euphoria
                | Reading::Panic
                | Reading::Backed
                | Reading::FewTrades
                | Reading::Fragile
        )
    }
}

/// Por que o dia não tem leitura, ou por que o movimento é frágil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Sem negócio na véspera (ou o primeiro negócio do papel).
    NoPriorTrade,
    /// Evento que o Prumo não ajusta, ou o preço mais que dobrou ou caiu a
    /// menos da metade.
    CorporateEvent,
    /// Menos de 60 pregões de histórico ou de 30 dias válidos neles.
    ShortHistory,
    /// O papel não negocia em mais da metade dos pregões: o volume normal é
    /// zero.
    ZeroNormalVolume,
    /// Frágil: menos de 20 negócios.
    #[serde(rename = "few_trades_under_20")]
    FewTradesUnder20,
    /// Frágil: o preço médio do dia não acompanhou o fechamento.
    CloseFarFromAverage,
}

impl Reason {
    pub const ALL: [Reason; 6] = [
        Reason::NoPriorTrade,
        Reason::CorporateEvent,
        Reason::ShortHistory,
        Reason::ZeroNormalVolume,
        Reason::FewTradesUnder20,
        Reason::CloseFarFromAverage,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Reason::NoPriorTrade => "no_prior_trade",
            Reason::CorporateEvent => "corporate_event",
            Reason::ShortHistory => "short_history",
            Reason::ZeroNormalVolume => "zero_normal_volume",
            Reason::FewTradesUnder20 => "few_trades_under_20",
            Reason::CloseFarFromAverage => "close_far_from_average",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Reason::ALL.into_iter().find(|r| r.as_str() == value)
    }

    /// O que o motivo de um dia sem leitura diz dos períodos que acabam nele.
    pub(super) fn period_gap(self) -> PeriodGap {
        match self {
            Reason::CorporateEvent => PeriodGap::CorporateEvent,
            Reason::ShortHistory => PeriodGap::ShortHistory,
            _ => PeriodGap::FewSessions,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_reads_back_and_is_the_one_the_json_carries() {
        for reading in Reading::ALL {
            assert_eq!(Reading::parse(reading.as_str()), Some(reading));
            assert_eq!(serde_json::json!(reading), reading.as_str());
        }
        for reason in Reason::ALL {
            assert_eq!(Reason::parse(reason.as_str()), Some(reason));
            assert_eq!(serde_json::json!(reason), reason.as_str());
        }
        for group in Group::ALL {
            assert_eq!(Group::parse(group.as_str()), Some(group));
            assert_eq!(serde_json::json!(group), group.as_str());
        }
        assert_eq!(Reading::parse("x"), None);
        assert_eq!(Reason::parse("x"), None);
        assert_eq!(Group::parse("x"), None);
    }

    #[test]
    fn stocks_go_with_units_and_only_reits_are_the_other_group() {
        assert_eq!(Group::of(HistoryKind::Stock), Some(Group::Stocks));
        assert_eq!(Group::of(HistoryKind::Unit), Some(Group::Stocks));
        assert_eq!(Group::of(HistoryKind::Fii), Some(Group::Funds));
        assert_eq!(Group::of(HistoryKind::Fiagro), None);
        assert_eq!(Group::of(HistoryKind::Etf), None);
        assert_eq!(Group::of(HistoryKind::Bdr), None);
    }

    #[test]
    fn euphoria_needs_a_rise_and_panic_a_fall() {
        let shown = |class, change| Reading::shown(class, change, -0.20, 0.02);
        assert_eq!(shown(Class::Euphoria, 0.05), Reading::Euphoria);
        // O mercado caiu 20% e o papel, 9%: acima do mercado, mas caiu.
        assert_eq!(shown(Class::Euphoria, -0.09), Reading::Backed);
        assert_eq!(shown(Class::Euphoria, 0.0), Reading::Backed);
        assert_eq!(shown(Class::Panic, -0.40), Reading::Panic);
        assert_eq!(shown(Class::Panic, 0.01), Reading::Backed);
        assert_eq!(shown(Class::Panic, 0.0), Reading::Backed);
        assert_eq!(shown(Class::Backed, -0.3), Reading::Backed);
        // As outras classes não mudam de nome com o lado.
        assert_eq!(shown(Class::Fragile, -0.3), Reading::Fragile);
        assert_eq!(shown(Class::FewTrades, 0.3), Reading::FewTrades);
        assert_eq!(shown(Class::NoBase, 0.3), Reading::NoReading);
    }

    #[test]
    fn with_the_market_is_a_big_common_day_the_market_explains() {
        let shown = |change, market| Reading::shown(Class::Common, change, market, 0.02);
        // Duas oscilações normais exatas, com o mercado em metade exata.
        assert_eq!(shown(-0.04, -0.02), Reading::WithMarket);
        assert_eq!(shown(-0.039_999, -0.03), Reading::Common);
        assert_eq!(shown(-0.04, -0.019_999), Reading::Common);
        assert_eq!(shown(0.05, 0.04), Reading::WithMarket);
        // O mercado para o outro lado não explica nada; nem o dia parado.
        assert_eq!(shown(0.05, -0.04), Reading::Common);
        assert_eq!(shown(0.0, -0.04), Reading::Common);
        // Só o dia comum troca de nome.
        assert_eq!(
            Reading::shown(Class::FewTrades, -0.10, -0.06, 0.02),
            Reading::FewTrades
        );
    }

    #[test]
    fn what_counts_as_unusual() {
        let unusual: Vec<Reading> = Reading::ALL
            .into_iter()
            .filter(|r| r.is_unusual())
            .collect();
        assert_eq!(unusual, Reading::ALL[..5]);
        assert!(Reading::WithMarket.has_base());
        assert!(!Reading::NoReading.has_base());
        assert!(!Reading::NoTrade.has_base());
    }
}
