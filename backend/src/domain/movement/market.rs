//! O mercado do dia, o setor e as contagens de cada um.
//!
//! O mercado é a **mediana** dos retornos do grupo, não um índice: metade dos
//! papéis andou mais, metade andou menos. O índice que pesa pelo tamanho diz
//! o que fizeram meia dúzia de papéis grandes. O volume segue a mesma regra:
//! a mediana do volume de cada papel contra o normal dele. Na soma em reais,
//! um negócio só, num papel que quase não negocia, faria o setor inteiro
//! parecer agitado.

use super::{median, ratio, usual_swing, PaperDay, Reading, Series, FIRM_TRADES, WINDOW};

/// Os papéis com negócios de sobra no costume que bastam para a mediana sair
/// só deles.
const LIQUID_QUORUM: usize = 10;
/// Os papéis que a mediana precisa ter.
const QUORUM: usize = 5;
/// O volume que conta como forte, em vezes o normal.
const STRONG_VOLUME: f64 = 2.0;

/// Os papéis de um grupo, ou de um setor dele, pregão a pregão.
#[derive(Debug, Clone)]
pub struct Crowd {
    sessions: Vec<CrowdSession>,
}

#[derive(Debug, Clone, Default)]
struct CrowdSession {
    /// Os retornos dos dias válidos dos papéis com 100 negócios ou mais no
    /// costume, e os dos outros.
    liquid: Vec<f64>,
    thin: Vec<f64>,
    /// O volume do dia em vezes o normal de cada papel, na mesma divisão.
    liquid_volume: Vec<f64>,
    thin_volume: Vec<f64>,
    /// O volume de todos os papéis, em reais.
    value: f64,
    counts: Counts,
}

/// Quantos papéis fizeram o quê no pregão. O lado é o da variação do
/// fechamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    /// Os que negociaram, e os que têm leitura.
    pub papers: usize,
    pub with_reading: usize,
    /// Com leitura e 100 negócios ou mais no dia (`strong_base`), quantos
    /// subiram ou caíram duas oscilações normais ou mais com o dobro do
    /// volume normal ou mais. Não desconta o mercado.
    pub strong_base: usize,
    pub strong_up: usize,
    pub strong_down: usize,
    /// Os fora do comum que subiram, caíram e fecharam no mesmo preço.
    pub unusual_up: usize,
    pub unusual_down: usize,
    pub unusual_flat: usize,
    pub euphoria: usize,
    pub panic: usize,
}

impl Counts {
    fn add(&mut self, day: &PaperDay) {
        self.papers += usize::from(day.reading != Reading::NoTrade);
        if !day.reading.has_base() {
            return;
        }
        self.with_reading += 1;
        self.add_strong(day);
        self.euphoria += usize::from(day.reading == Reading::Euphoria);
        self.panic += usize::from(day.reading == Reading::Panic);
        if day.reading.is_unusual() {
            let change = day.change.unwrap_or_default();
            self.unusual_up += usize::from(change > 0.0);
            self.unusual_down += usize::from(change < 0.0);
            self.unusual_flat += usize::from(change == 0.0);
        }
    }

    fn add_strong(&mut self, day: &PaperDay) {
        let (Some(change), Some(usual), Some(volume)) =
            (day.change, day.usual_move, day.value_ratio)
        else {
            return;
        };
        if day.trades.is_none_or(|trades| trades < FIRM_TRADES) {
            return;
        }
        self.strong_base += 1;
        if volume >= STRONG_VOLUME {
            self.strong_up += usize::from(change >= 2.0 * usual);
            self.strong_down += usize::from(change <= -2.0 * usual);
        }
    }

    pub fn unusual(&self) -> usize {
        self.unusual_up + self.unusual_down + self.unusual_flat
    }
}

/// A mediana do pregão e quantos papéis a fizeram: só os que têm 100 negócios
/// ou mais no costume, se forem dez; senão, todos, se forem cinco.
fn middle(liquid: &mut [f64], thin: &[f64]) -> (Option<f64>, usize) {
    if liquid.len() >= LIQUID_QUORUM {
        return (median(liquid), liquid.len());
    }
    let mut all: Vec<f64> = liquid.iter().chain(thin).copied().collect();
    if all.len() < QUORUM {
        return (None, all.len());
    }
    (median(&mut all), all.len())
}

/// O dia de um grupo ou de um setor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrowdDay {
    pub session: usize,
    /// O que andou (a mediana); vazio com menos de 5 papéis.
    pub change: Option<f64>,
    /// Quantas oscilações normais dele mesmo isso foi (com sinal).
    pub z: Option<f64>,
    /// O volume do dia, em reais.
    pub value: f64,
    /// Quantas vezes o normal dele o papel do meio negociou; vazio com menos
    /// de 5 papéis.
    pub value_ratio: Option<f64>,
    pub counts: Counts,
}

fn is_liquid(series: &Series, session: usize) -> bool {
    series
        .usual_trades(session)
        .is_some_and(|trades| trades >= FIRM_TRADES)
}

/// Tira um valor da lista, se ele está nela.
fn take(values: &mut Vec<f64>, value: f64) {
    if let Some(at) = values.iter().position(|v| *v == value) {
        values.swap_remove(at);
    }
}

impl Crowd {
    pub fn new(sessions: usize) -> Self {
        Self {
            sessions: vec![CrowdSession::default(); sessions],
        }
    }

    /// Junta um papel: os retornos dos dias válidos e o volume.
    pub fn add(&mut self, series: &Series) {
        for day in series.days() {
            if let Some(session) = self.sessions.get_mut(day.session) {
                session.value += day.value;
            }
        }
        for (at, change) in series.valid_changes() {
            let Some(session) = self.sessions.get_mut(at) else {
                continue;
            };
            if is_liquid(series, at) {
                session.liquid.push(change);
            } else {
                session.thin.push(change);
            }
        }
    }

    /// O que o grupo andou em cada pregão ([`middle`]).
    pub fn moves(&self) -> Vec<Option<f64>> {
        self.sessions
            .iter()
            .map(|s| middle(&mut s.liquid.clone(), &s.thin).0)
            .collect()
    }

    /// Escreve em cada dia do papel o que o setor andou **sem ele**: num
    /// setor pequeno, o próprio papel puxaria a mediana com que é comparado.
    pub fn place(&self, series: &Series, days: &mut [PaperDay]) {
        for day in days {
            let Some(session) = self.sessions.get(day.session) else {
                continue;
            };
            let (mut liquid, mut thin) = (session.liquid.clone(), session.thin.clone());
            if let Some(own) = day.change {
                let list = if is_liquid(series, day.session) {
                    &mut liquid
                } else {
                    &mut thin
                };
                take(list, own);
            }
            (day.sector_change, day.sector_papers) = middle(&mut liquid, &thin);
        }
    }

    /// Conta os dias de um papel já lido, com o volume dele contra o normal.
    pub fn count(&mut self, days: &[PaperDay]) {
        for day in days {
            let Some(session) = self.sessions.get_mut(day.session) else {
                continue;
            };
            session.counts.add(day);
            let Some(volume) = day.value_ratio else {
                continue;
            };
            if day.usual_trades.is_some_and(|trades| trades >= FIRM_TRADES) {
                session.liquid_volume.push(volume);
            } else {
                session.thin_volume.push(volume);
            }
        }
    }

    /// Os pregões de `from` em diante, com o que o grupo andou em cada um
    /// (`moves`).
    pub fn days(&self, moves: &[Option<f64>], from: usize) -> Vec<CrowdDay> {
        self.sessions
            .iter()
            .enumerate()
            .skip(from)
            .map(|(at, session)| {
                let change = moves.get(at).copied().flatten();
                let before = at.checked_sub(WINDOW).map(|start| start..at);
                let usual_move = before
                    .and_then(|w| moves.get(w))
                    .and_then(|w| usual_swing(w.iter().copied().flatten()));
                CrowdDay {
                    session: at,
                    change,
                    z: change.and_then(|c| ratio(c, usual_move)),
                    value: session.value,
                    value_ratio: middle(&mut session.liquid_volume.clone(), &session.thin_volume).0,
                    counts: session.counts,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading::testing::{flat_series, last, swinging, with_last};
    use super::super::Group;
    use super::*;

    #[test]
    fn the_market_is_the_median_of_the_liquid_ones_when_there_are_ten() {
        let mut liquid: Vec<f64> = (1..=10).map(f64::from).collect();
        let thin = vec![1_000.0; 40];
        assert_eq!(middle(&mut liquid, &thin), (Some(5.5), 10));
        // Com nove, a mediana é a de todos.
        assert_eq!(middle(&mut liquid[..9], &thin), (Some(1_000.0), 49));
        assert_eq!(middle(&mut liquid[..5], &[]), (Some(3.0), 5));
        assert_eq!(middle(&mut liquid[..4], &[]), (None, 4));
    }

    #[test]
    fn a_crowd_adds_the_valid_days_and_all_the_volume() {
        let mut crowd = Crowd::new(70);
        for _ in 0..5 {
            crowd.add(&flat_series(Group::Stocks, 70, 200.0, 1_000.0));
        }
        let moves = crowd.moves();
        // O primeiro pregão não tem véspera: ninguém é válido.
        assert_eq!(moves[0], None);
        assert_eq!(moves[1], Some(0.0));
        assert_eq!(crowd.sessions[65].value, 5_000.0);
        assert_eq!(crowd.sessions[65].liquid.len(), 5);
        // Antes de 60 pregões não há número normal de negócios.
        assert_eq!(crowd.sessions[59].thin.len(), 5);
        // O papel de fora da janela não derruba a conta.
        Crowd::new(1).add(&flat_series(Group::Stocks, 70, 200.0, 1_000.0));
    }

    #[test]
    fn the_sector_of_a_paper_leaves_the_paper_out() {
        let mut crowd = Crowd::new(62);
        let mut days = swinging(62);
        days[61].close = 110.0;
        let own = Series::new(Group::Stocks, days);
        crowd.add(&own);
        for _ in 0..5 {
            crowd.add(&flat_series(Group::Stocks, 62, 20.0, 1_000.0));
        }
        let mut read = own.read(&[0.0; 62], None, 0, 60);
        crowd.place(&own, &mut read);
        assert_eq!(
            (read[1].sector_change, read[1].sector_papers),
            (Some(0.0), 5)
        );
        // Com quatro outros não há setor com que comparar.
        crowd.sessions[61].thin.pop();
        crowd.place(&own, &mut read);
        assert_eq!((read[1].sector_change, read[1].sector_papers), (None, 4));
        // O papel que não negociou não está na lista: nada sai dela.
        let idle = PaperDay {
            change: None,
            ..read[0]
        };
        let mut idle = [idle];
        crowd.place(&own, &mut idle);
        assert_eq!(idle[0].sector_papers, 6);
        // Fora da janela, o dia fica como veio.
        Crowd::new(0).place(&own, &mut idle);
        assert_eq!(idle[0].sector_papers, 6);
    }

    #[test]
    fn the_counts_follow_the_reading_and_the_close() {
        let up = with_last(|d| (d.close, d.average, d.value) = (105.0, 105.0, 4_000.0));
        let down = with_last(|d| (d.close, d.average, d.value) = (95.0, 95.0, 4_000.0));
        let common = with_last(|_| ());
        let mut counts = Counts::default();
        for day in [up, down, common] {
            counts.add(&day);
        }
        // Metade do volume forte: fora do comum, mas não é alta forte; e o
        // papel de 99 negócios não entra na base das fortes.
        counts.add(&with_last(|d| {
            (d.close, d.average, d.value) = (105.0, 105.0, 1_999.0);
        }));
        counts.add(&with_last(|d| {
            (d.close, d.average, d.value, d.trades) = (105.0, 105.0, 4_000.0, 99.0);
        }));
        // Fechou igual e saiu do comum contra o mercado.
        counts.add(&PaperDay {
            change: Some(0.0),
            ..up
        });
        // Sem leitura conta só como papel; sem negócio, nem isso.
        counts.add(&last(swinging(10)));
        counts.add(&PaperDay {
            reading: Reading::NoTrade,
            ..up
        });
        assert_eq!(
            counts,
            Counts {
                papers: 7,
                with_reading: 6,
                strong_base: 5,
                strong_up: 1,
                strong_down: 1,
                unusual_up: 3,
                unusual_down: 1,
                unusual_flat: 1,
                euphoria: 2,
                panic: 1,
            }
        );
        assert_eq!(counts.unusual(), 5);
    }

    #[test]
    fn the_day_of_the_crowd_compares_with_its_own_sixty() {
        let mut crowd = Crowd::new(61);
        crowd.sessions[60].value = 25.0;
        crowd.count(&[PaperDay {
            session: 60,
            ..with_last(|_| ())
        }]);
        crowd.count(&[PaperDay {
            session: 99,
            ..with_last(|_| ())
        }]);
        let mut moves = vec![Some(-0.01); 60];
        moves.push(Some(-0.025_066));
        let day = crowd.days(&moves, 60)[0];
        assert_eq!((day.session, day.change), (60, Some(-0.025_066)));
        assert!((day.z.unwrap() + 2.0).abs() < 1e-9);
        // O volume em reais é a soma; com um papel só, não há papel do meio.
        assert_eq!((day.value, day.value_ratio), (25.0, None));
        assert_eq!(day.counts.papers, 1);
    }

    #[test]
    fn one_block_in_an_idle_paper_does_not_make_the_volume_of_the_crowd() {
        let traded = |value_ratio, usual_trades| PaperDay {
            session: 0,
            value: Some(1_000.0),
            value_ratio,
            usual_trades,
            ..with_last(|_| ())
        };
        let volume = |papers: &[PaperDay]| {
            let mut crowd = Crowd::new(1);
            for paper in papers {
                crowd.count(&[*paper]);
            }
            crowd.days(&[None], 0)[0].value_ratio
        };
        // Um bloco de 94 mil vezes o normal, num papel de dois negócios por
        // dia, não entra enquanto houver dez papéis com negócios de sobra.
        let mut papers = vec![traded(Some(0.5), Some(FIRM_TRADES)); 6];
        papers.extend([traded(Some(1.5), Some(5_000.0)); 4]);
        papers.extend([traded(Some(94_238.0), Some(2.0)); 9]);
        assert_eq!(volume(&papers), Some(0.5));
        // Sem os dez, a mediana é a de todos: o bloco conta como um papel.
        let few = [
            traded(Some(0.5), Some(5_000.0)),
            traded(Some(0.8), Some(99.0)),
            traded(Some(1.0), None),
            traded(Some(1.2), Some(5.0)),
            traded(Some(94_238.0), Some(2.0)),
        ];
        assert_eq!(volume(&few), Some(1.0));
        // O papel sem volume normal não diz quantas vezes; com quatro que
        // dizem, o setor fica sem número.
        let mut unknown = few;
        unknown[0].value_ratio = None;
        assert_eq!(volume(&unknown), None);
    }

    #[test]
    fn without_sixty_sessions_or_a_median_the_day_stays_blank() {
        let crowd = Crowd::new(61);
        let day = crowd.days(&[None; 61], 59)[0];
        assert_eq!((day.session, day.change, day.z), (59, None, None));
        assert_eq!(day.value_ratio, None);
        // Trinta medianas na janela bastam para a oscilação do setor; 29, não.
        let mut moves: Vec<Option<f64>> = vec![None; 61];
        moves[60] = Some(0.012_533);
        moves[1..30].fill(Some(0.01));
        assert_eq!(crowd.days(&moves, 60)[0].z, None);
        moves[30] = Some(0.01);
        assert!((crowd.days(&moves, 60)[0].z.unwrap() - 1.0).abs() < 1e-9);
    }
}
