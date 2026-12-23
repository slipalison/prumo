//! A série de um papel e o que cada pregão dela diz.

use serde::Serialize;

use super::period::{PeriodGap, PeriodReading};
use super::{
    median, ratio, usual_swing, Class, Group, Reading, Reason, CONFIRMED, FIRM_TRADES,
    FRAGILE_TRADES, HEAVY_VOLUME, LONG_PERIOD, LOOKBACK_SESSIONS, SHORT_PERIOD, UNUSUAL_Z, WINDOW,
};

/// O evento em ações com fator conhecido, que a variação do dia já desconta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StockEvent {
    Split,
    ReverseSplit,
    Bonus,
}

impl StockEvent {
    pub const ALL: [StockEvent; 3] = [
        StockEvent::Split,
        StockEvent::ReverseSplit,
        StockEvent::Bonus,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            StockEvent::Split => "split",
            StockEvent::ReverseSplit => "reverse_split",
            StockEvent::Bonus => "bonus",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        StockEvent::ALL.into_iter().find(|e| e.as_str() == value)
    }
}

/// Um pregão em que o papel negociou, com o preço cru do dia e o que o ajuste
/// sabe do passo que chega a ele (`domain::b3_history::SessionStep`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TradedDay {
    /// A posição do pregão na janela lida (0 é o mais antigo).
    pub session: usize,
    pub close: f64,
    /// O preço médio do dia, ponderado pela quantidade.
    pub average: f64,
    pub trades: f64,
    pub quantity: f64,
    /// O volume, em reais.
    pub value: f64,
    /// Quantas ações uma ação do pregão anterior virou, e o dinheiro que ela
    /// recebeu.
    pub multiplier: f64,
    pub cash: f64,
    pub event: Option<StockEvent>,
    /// O passo tem evento que o Prumo não ajusta.
    pub broken: bool,
}

/// O passo do negócio anterior a este.
#[derive(Debug, Clone, Copy)]
pub(super) struct Step {
    /// Os pregões desde o negócio anterior; vazio no primeiro.
    pub(super) gap: Option<usize>,
    /// O que virou cada real, com proventos; vazio na quebra e no primeiro.
    pub(super) growth: Option<f64>,
    pub(super) broken: bool,
}

/// A série de um papel na janela.
#[derive(Debug, Clone)]
pub struct Series {
    group: Group,
    days: Vec<TradedDay>,
}

/// O último negócio antes de um pregão.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastTrade {
    pub session: usize,
    /// O fechamento cru daquele dia.
    pub close: f64,
}

/// O que um pregão do papel diz. Variações em fração (0,05 é 5%).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaperDay {
    pub session: usize,
    /// A classe da regra, como a pesquisa a dá, e a leitura que a tela
    /// mostra.
    pub class: Class,
    pub reading: Reading,
    pub reasons: [Option<Reason>; 2],
    /// Vazio no primeiro negócio, ou com o anterior além de
    /// [`LOOKBACK_SESSIONS`].
    pub last_trade: Option<LastTrade>,
    /// Os dias válidos nos 60 pregões anteriores.
    pub valid_days: usize,
    /// Vazios sem negócio no pregão. `adjusted_close`: na base de ações e
    /// proventos do último pregão da janela.
    pub close: Option<f64>,
    pub average: Option<f64>,
    pub adjusted_close: Option<f64>,
    pub trades: Option<f64>,
    pub quantity: Option<f64>,
    pub value: Option<f64>,
    /// O retorno do acionista desde a véspera, com proventos, e quanto o
    /// preço médio do dia andou desde o mesmo ponto; vazios sem negócio na
    /// véspera e na quebra.
    pub change: Option<f64>,
    pub average_change: Option<f64>,
    /// O que o mercado andou no pregão, e o que o papel andou além dele.
    pub market: f64,
    pub beyond_market: Option<f64>,
    /// A oscilação normal do papel, e quantas delas ele andou além do
    /// mercado (com sinal).
    pub usual_move: Option<f64>,
    pub z: Option<f64>,
    /// A parte do movimento que o preço médio do dia mostra.
    pub follow_through: Option<f64>,
    /// O normal do papel: a mediana dos 60 pregões anteriores, em que o dia
    /// sem negócio conta como zero. A quantidade, na base de ações do dia.
    pub usual_trades: Option<f64>,
    pub usual_quantity: Option<f64>,
    pub usual_value: Option<f64>,
    pub value_ratio: Option<f64>,
    /// A parte dos títulos emitidos que trocou de mão, e a normal.
    pub turnover: Option<f64>,
    pub usual_turnover: Option<f64>,
    /// O que o setor andou sem este papel, e quantos papéis dizem isso.
    pub sector_change: Option<f64>,
    pub sector_papers: usize,
    pub short_period: PeriodReading,
    pub long_period: PeriodReading,
    /// O dinheiro que a ação da véspera recebeu na abertura do dia, e o
    /// evento em ações.
    pub cash: f64,
    pub event: Option<StockEvent>,
}

/// O que é normal para o papel no pregão que ainda não aconteceu, para
/// comparar com o dia em andamento.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Outlook {
    pub usual_move: Option<f64>,
    pub usual_quantity: Option<f64>,
    pub usual_value: Option<f64>,
    pub usual_turnover: Option<f64>,
}

/// A classe de um dia com leitura. Toda fronteira é "maior ou igual". `up`: o
/// papel ficou acima do mercado.
fn classify(
    z: f64,
    trades: f64,
    follow_through: f64,
    value_ratio: f64,
    up: bool,
) -> (Class, [Option<Reason>; 2]) {
    if z.abs() < UNUSUAL_Z {
        return (Class::Common, [None; 2]);
    }
    let few = trades < FRAGILE_TRADES;
    let far = follow_through < CONFIRMED;
    if few || far {
        let reasons = [
            few.then_some(Reason::FewTradesUnder20),
            far.then_some(Reason::CloseFarFromAverage),
        ];
        return (Class::Fragile, reasons);
    }
    let class = match (trades < FIRM_TRADES, value_ratio >= HEAVY_VOLUME, up) {
        (true, _, _) => Class::FewTrades,
        (false, false, _) => Class::Backed,
        (false, true, true) => Class::Euphoria,
        (false, true, false) => Class::Panic,
    };
    (class, [None; 2])
}

/// O passo até `day` a partir de `previous`.
pub(super) fn step(previous: Option<&TradedDay>, day: &TradedDay) -> Step {
    let near = previous.filter(|p| day.session - p.session <= LOOKBACK_SESSIONS);
    let Some(previous) = near else {
        return Step {
            gap: None,
            growth: None,
            // O negócio anterior longe demais vale como nenhum: a leitura de
            // um dia não muda quando ele sai da janela.
            broken: previous.is_none() && day.broken,
        };
    };
    let growth = (day.multiplier * day.close + day.cash) / previous.close;
    let broken = day.broken || !(0.5..=2.0).contains(&growth);
    Step {
        gap: Some(day.session - previous.session),
        growth: (!broken).then_some(growth),
        broken,
    }
}

impl Series {
    /// `days` em ordem de pregão, com preço positivo.
    pub fn new(group: Group, days: Vec<TradedDay>) -> Self {
        Self { group, days }
    }

    pub fn group(&self) -> Group {
        self.group
    }

    pub fn days(&self) -> &[TradedDay] {
        &self.days
    }

    fn step(&self, i: usize) -> Step {
        step(i.checked_sub(1).map(|p| &self.days[p]), &self.days[i])
    }

    /// O retorno do dia `i`, se ele é válido: negócio na véspera e passo sem
    /// quebra.
    fn valid_change(&self, i: usize) -> Option<f64> {
        let step = self.step(i);
        step.growth
            .filter(|_| step.gap == Some(1))
            .map(|growth| growth - 1.0)
    }

    /// O pregão e o retorno dos dias válidos.
    pub fn valid_changes(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        (0..self.days.len()).filter_map(|i| self.valid_change(i).map(|c| (self.days[i].session, c)))
    }

    /// Onde fica o primeiro dia negociado de `session` em diante.
    fn at(&self, session: usize) -> usize {
        self.days.partition_point(|d| d.session < session)
    }

    /// Os dias negociados nos 60 pregões antes de `session`; vazio: não há 60
    /// pregões antes dele.
    fn window(&self, session: usize) -> Option<std::ops::Range<usize>> {
        Some(self.at(session.checked_sub(WINDOW)?)..self.at(session))
    }

    /// A mediana de `value` nos 60 pregões antes de `session`: o dia sem
    /// negócio conta como zero.
    fn usual(&self, session: usize, value: impl Fn(&TradedDay) -> f64) -> Option<f64> {
        let mut values = [0.0; WINDOW];
        for (slot, day) in values.iter_mut().zip(&self.days[self.window(session)?]) {
            *slot = value(day);
        }
        median(&mut values)
    }

    /// O número normal de negócios num pregão.
    pub fn usual_trades(&self, session: usize) -> Option<f64> {
        self.usual(session, |day| day.trades)
    }

    /// O volume normal num pregão, em reais.
    fn usual_value(&self, session: usize) -> Option<f64> {
        self.usual(session, |day| day.value)
    }

    /// A quantidade normal num pregão, na base de ações dele: os
    /// desdobramentos no meio da janela multiplicam os dias de antes.
    fn usual_quantity(&self, session: usize) -> Option<f64> {
        let window = self.window(session)?;
        let mut multiplier = self
            .days
            .get(window.end)
            .filter(|day| day.session == session)
            .map_or(1.0, |day| day.multiplier);
        let mut values = [0.0; WINDOW];
        for (slot, day) in values.iter_mut().zip(self.days[window].iter().rev()) {
            *slot = day.quantity * multiplier;
            multiplier *= day.multiplier;
        }
        median(&mut values)
    }

    /// O que cada pregão de `from` em diante diz, inclusive os sem negócio.
    /// `market`: o que o mercado do grupo andou em cada pregão da janela;
    /// `shares`: os títulos emitidos, na base do último; `listed`: o pregão
    /// da estreia (0: antes da janela).
    pub fn read(
        &self,
        market: &[f64],
        shares: Option<f64>,
        listed: usize,
        from: usize,
    ) -> Vec<PaperDay> {
        let lens = Lens::new(self, market, shares, listed);
        (from.max(listed)..market.len())
            .map(|session| lens.day(session))
            .collect()
    }

    /// O normal do papel para o pregão seguinte ao último de `market`.
    pub fn outlook(&self, market: &[f64], shares: Option<f64>) -> Outlook {
        let next = market.len();
        let usual_quantity = self.usual_quantity(next);
        Outlook {
            usual_move: Lens::new(self, market, shares, 0).usual_move(next),
            usual_quantity,
            usual_value: self.usual_value(next),
            usual_turnover: usual_quantity.and_then(|q| ratio(q, shares)),
        }
    }
}

/// A série contra o mercado do grupo.
pub(super) struct Lens<'a> {
    series: &'a Series,
    market: &'a [f64],
    listed: usize,
    /// O retorno além do mercado dos dias válidos.
    beyond: Vec<Option<f64>>,
    /// Por quanto o preço de cada dia se divide para ficar na base do último,
    /// e os títulos emitidos na base de cada dia.
    price_base: Vec<f64>,
    shares: Vec<Option<f64>>,
}

impl<'a> Lens<'a> {
    fn new(series: &'a Series, market: &'a [f64], shares: Option<f64>, listed: usize) -> Self {
        let days = &series.days;
        let mut price_base = vec![1.0; days.len()];
        let mut by_day = vec![shares.filter(|s| *s > 0.0); days.len()];
        for i in (1..days.len()).rev() {
            let next = &days[i];
            price_base[i - 1] = price_base[i] * (next.multiplier + next.cash / next.close);
            by_day[i - 1] = by_day[i].and_then(|s| ratio(s, Some(next.multiplier)));
        }
        Self {
            series,
            market,
            listed,
            beyond: (0..days.len())
                .map(|i| Some(series.valid_change(i)? - market.get(days[i].session)?))
                .collect(),
            price_base,
            shares: by_day,
        }
    }

    pub(super) fn days(&self) -> &[TradedDay] {
        &self.series.days
    }

    /// O que virou cada real no passo do dia `i`; vazio na quebra.
    pub(super) fn growth(&self, i: usize) -> Option<f64> {
        self.series.step(i).growth
    }

    /// O que o mercado virou de um pregão a outro (`(from, to]`).
    pub(super) fn market_growth(&self, from: usize, to: usize) -> f64 {
        self.market
            .get(from + 1..=to)
            .map_or(1.0, |moves| moves.iter().map(|m| 1.0 + m).product())
    }

    pub(super) fn usual_value(&self, session: usize) -> Option<f64> {
        self.series.usual_value(session)
    }

    /// Os retornos além do mercado dos dias válidos nos 60 pregões antes de
    /// `session`.
    fn beyond_before(&self, session: usize) -> impl Iterator<Item = f64> + '_ {
        let window = self.series.window(session).unwrap_or_default();
        self.beyond[window].iter().copied().flatten()
    }

    /// A oscilação normal do papel num pregão, pelos 60 anteriores.
    pub(super) fn usual_move(&self, session: usize) -> Option<f64> {
        usual_swing(self.beyond_before(session))
    }

    fn day(&self, session: usize) -> PaperDay {
        let i = self.series.at(session);
        match self.series.days.get(i).filter(|d| d.session == session) {
            Some(day) => self.traded(i, day),
            None => self.idle(session, i),
        }
    }

    /// O último negócio antes do dia `i`, até onde a leitura alcança.
    fn last_trade(&self, i: usize, session: usize) -> Option<LastTrade> {
        let day = &self.series.days[i.checked_sub(1)?];
        (session - day.session <= LOOKBACK_SESSIONS).then_some(LastTrade {
            session: day.session,
            close: day.close,
        })
    }

    /// O pregão sem negócio; `i`: o primeiro dia negociado depois dele.
    fn idle(&self, session: usize, i: usize) -> PaperDay {
        let usual_quantity = self.series.usual_quantity(session);
        let shares = i.checked_sub(1).and_then(|last| self.shares[last]);
        PaperDay {
            session,
            class: Class::NoBase,
            reading: Reading::NoTrade,
            reasons: [None; 2],
            last_trade: self.last_trade(i, session),
            valid_days: self.beyond_before(session).count(),
            close: None,
            average: None,
            adjusted_close: None,
            trades: None,
            quantity: None,
            value: None,
            change: None,
            average_change: None,
            market: self.market.get(session).copied().unwrap_or_default(),
            beyond_market: None,
            usual_move: self.usual_move(session),
            z: None,
            follow_through: None,
            usual_trades: self.series.usual_trades(session),
            usual_quantity,
            usual_value: self.usual_value(session),
            value_ratio: None,
            turnover: None,
            usual_turnover: usual_quantity.and_then(|q| ratio(q, shares)),
            sector_change: None,
            sector_papers: 0,
            short_period: PeriodReading::missing(PeriodGap::FewSessions),
            long_period: PeriodReading::missing(PeriodGap::FewSessions),
            cash: 0.0,
            event: None,
        }
    }

    /// Por que o dia não tem leitura.
    fn missing(&self, session: usize, step: Step, usual_value: Option<f64>) -> Reason {
        if step.broken {
            Reason::CorporateEvent
        } else if step.gap != Some(1) {
            Reason::NoPriorTrade
        } else if session - self.listed >= WINDOW && usual_value == Some(0.0) {
            Reason::ZeroNormalVolume
        } else {
            Reason::ShortHistory
        }
    }

    /// O pregão com negócio: em branco e, se houver base, com a leitura.
    fn traded(&self, i: usize, day: &TradedDay) -> PaperDay {
        let idle = self.idle(day.session, i);
        let reason = self.missing(day.session, self.series.step(i), idle.usual_value);
        let period = PeriodReading::missing(reason.period_gap());
        let change = self.series.valid_change(i);
        let blank = PaperDay {
            reading: Reading::NoReading,
            reasons: [Some(reason), None],
            close: Some(day.close),
            average: (day.average > 0.0).then_some(day.average),
            adjusted_close: Some(day.close / self.price_base[i]),
            trades: Some(day.trades),
            quantity: Some(day.quantity),
            value: Some(day.value),
            change,
            average_change: change
                .filter(|_| day.average > 0.0)
                .map(|c| (1.0 + c) / (day.close / day.average) - 1.0),
            value_ratio: ratio(day.value, idle.usual_value),
            turnover: ratio(day.quantity, self.shares[i]),
            usual_turnover: idle.usual_quantity.and_then(|q| ratio(q, self.shares[i])),
            short_period: period,
            long_period: period,
            cash: day.cash,
            event: day.event,
            ..idle
        };
        self.reading(i, blank).unwrap_or(blank)
    }

    /// A leitura do dia; vazia: falta alguma base.
    fn reading(&self, i: usize, blank: PaperDay) -> Option<PaperDay> {
        let (beyond, change) = (self.beyond[i]?, blank.change?);
        let usual_move = blank.usual_move?;
        let value_ratio = blank.value_ratio?;
        let follow_through = if beyond == 0.0 {
            1.0
        } else {
            // Sem preço médio, nada confirma o fechamento.
            blank
                .average_change
                .map_or(0.0, |average| (average - blank.market) / beyond)
        };
        let z = beyond / usual_move;
        let trades = blank.trades.unwrap_or_default();
        let (class, reasons) = classify(z, trades, follow_through, value_ratio, beyond > 0.0);
        Some(PaperDay {
            class,
            reading: Reading::shown(class, change, blank.market, usual_move),
            reasons,
            beyond_market: Some(beyond),
            z: Some(z),
            follow_through: Some(follow_through),
            short_period: self.period(i, SHORT_PERIOD),
            long_period: self.period(i, LONG_PERIOD),
            ..blank
        })
    }
}

/// Séries inventadas para os testes da conta.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn traded(session: usize, close: f64) -> TradedDay {
        TradedDay {
            session,
            close,
            average: close,
            trades: 200.0,
            quantity: 100.0,
            value: 1_000.0,
            multiplier: 1.0,
            cash: 0.0,
            event: None,
            broken: false,
        }
    }

    /// Um papel parado no preço.
    pub fn flat_series(group: Group, sessions: usize, trades: f64, value: f64) -> Series {
        let days = (0..sessions).map(|session| TradedDay {
            trades,
            value,
            ..traded(session, 10.0)
        });
        Series::new(group, days.collect())
    }

    /// Um papel que oscila 1% por pregão em volta de R$ 100.
    pub fn swinging(sessions: usize) -> Vec<TradedDay> {
        (0..sessions)
            .map(|session| traded(session, if session % 2 == 0 { 100.0 } else { 101.0 }))
            .collect()
    }

    /// A leitura do último dia de um papel antigo, com o mercado parado.
    pub fn last(days: Vec<TradedDay>) -> PaperDay {
        let at = days.last().unwrap().session;
        Series::new(Group::Stocks, days).read(&vec![0.0; at + 1], None, 0, at)[0]
    }

    /// Sessenta e um pregões de 1% e mais um, o de prova.
    pub fn with_last(change: impl FnOnce(&mut TradedDay)) -> PaperDay {
        let mut days = swinging(62);
        change(days.last_mut().unwrap());
        last(days)
    }
}

#[cfg(test)]
mod tests;
