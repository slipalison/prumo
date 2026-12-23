//! O contador de negócios da COTAHIST tem cinco dígitos: acima de 99.999 ele
//! recomeça do zero, e o papel mais negociado do dia aparece com 15 negócios
//! e bilhões de reais. A volta se desfaz pelo costume do próprio papel.
//!
//! O sinal é o valor por negócio muito acima do costume. Ele não basta: um
//! bloco combinado num FII de 40 negócios por dia dá o mesmo sinal, e a volta
//! suposta inventaria cem mil negócios. Por isso só entra o papel em que cem
//! mil cabem no costume, e o número de voltas é o que deixa o dia mais perto
//! do esperado para o volume dele.

use super::TradedDay;

/// Uma volta do contador.
const TURN: f64 = 100_000.0;
/// Abaixo deste volume no dia, em reais, o contador não dá a volta (cem mil
/// negócios de R$ 2 mil).
const MIN_VALUE: f64 = 200_000_000.0;
/// Quanto o valor por negócio tem de passar do costume para ser volta do
/// contador, e não um dia de negócios maiores.
const JUMP: f64 = 1.8;
/// Cem mil negócios num dia são no máximo dez vezes o costume.
const MIN_USUAL_TRADES: f64 = TURN / 10.0;
/// O peso do dia no costume (o resto é o que vinha antes).
const TODAY: f64 = 0.2;

/// O costume do papel, em logaritmo: os negócios do dia e o valor de cada um.
#[derive(Debug, Clone, Copy)]
struct Usual {
    trades: f64,
    ticket: f64,
}

impl Usual {
    fn after(previous: Option<Self>, day: &TradedDay) -> Self {
        let today = Self {
            trades: day.trades.ln(),
            ticket: (day.value.max(1.0) / day.trades).ln(),
        };
        let Some(before) = previous else {
            return today;
        };
        let mix = |old: f64, new: f64| (1.0 - TODAY) * old + TODAY * new;
        Self {
            trades: mix(before.trades, today.trades),
            ticket: mix(before.ticket, today.ticket),
        }
    }

    /// Os negócios que o volume do dia pede, em logaritmo: quando o volume
    /// cresce, crescem o número de negócios e o valor de cada um, metade cada.
    fn expected(&self, value: f64) -> f64 {
        self.trades + (value.ln() - self.trades - self.ticket) / 2.0
    }

    /// Quantas voltas o contador deu no dia.
    fn lost_turns(&self, day: &TradedDay) -> f64 {
        let far = (day.value / day.trades).ln() - self.ticket > JUMP.ln();
        if day.value <= MIN_VALUE || !far || self.trades < MIN_USUAL_TRADES.ln() {
            return 0.0;
        }
        let expected = self.expected(day.value);
        let distance = |turns: f64| ((day.trades + TURN * turns).ln() - expected).abs();
        let below = ((expected.exp() - day.trades) / TURN).floor().max(0.0);
        if distance(below + 1.0) < distance(below) {
            below + 1.0
        } else {
            below
        }
    }
}

/// Devolve ao número de negócios as voltas que o contador perdeu. `days` em
/// ordem de pregão.
pub fn restore(days: &mut [TradedDay]) {
    let mut usual: Option<Usual> = None;
    for day in days.iter_mut().filter(|d| d.trades > 0.0) {
        if let Some(usual) = usual {
            day.trades += TURN * usual.lost_turns(day);
        }
        usual = Some(Usual::after(usual, day));
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading::testing::traded;
    use super::*;

    fn restored(days: &[(f64, f64)]) -> Vec<f64> {
        let mut days: Vec<TradedDay> = days
            .iter()
            .enumerate()
            .map(|(session, &(trades, value))| TradedDay {
                trades,
                value,
                ..traded(session, 10.0)
            })
            .collect();
        restore(&mut days);
        days.iter().map(|d| d.trades).collect()
    }

    #[test]
    fn the_counter_that_went_around_gets_its_turn_back() {
        // R$ 20 mil por negócio; no terceiro dia o arquivo diz 15 negócios
        // para R$ 2 bilhões (foram 100.015), e no quarto, 3.517 para R$ 9
        // bilhões (duas voltas).
        let trades = restored(&[
            (80_000.0, 1.6e9),
            (90_000.0, 1.8e9),
            (15.0, 2.0e9),
            (3_517.0, 9.0e9),
            (90_000.0, 1.8e9),
        ]);
        assert_eq!(trades, [80_000.0, 90_000.0, 100_015.0, 203_517.0, 90_000.0]);
    }

    #[test]
    fn a_block_in_a_quiet_paper_is_not_a_turn() {
        // O bloco de R$ 240 milhões num FII de 48 negócios por dia.
        let quiet = [(48.0, 1.5e4), (50.0, 1.5e4), (22.0, 2.4e8)];
        assert_eq!(restored(&quiet), [48.0, 50.0, 22.0]);
        // A oferta num papel de 5 mil negócios por dia: 13 mil, e não 113 mil.
        let offering = [(5_000.0, 5e7), (13_065.0, 3e8)];
        assert_eq!(restored(&offering), [5_000.0, 13_065.0]);
        // O dia grande de quem negocia bastante, com o contador inteiro: o
        // número está perto do que o volume pede.
        let big = [(12_000.0, 1.2e8), (30_000.0, 6e8)];
        assert_eq!(restored(&big), [12_000.0, 30_000.0]);
    }

    #[test]
    fn a_small_day_and_a_bigger_ticket_are_left_alone() {
        // Pouco volume para cem mil negócios.
        assert_eq!(restored(&[(50_000.0, 1e8), (1.0, 1.5e8)]), [50_000.0, 1.0]);
        // Negócios 70% maiores que o costume: dentro da folga.
        let bigger = [(90_000.0, 1.8e9), (90_000.0, 3.06e9)];
        assert_eq!(restored(&bigger), [90_000.0, 90_000.0]);
        // O primeiro dia não tem costume com que comparar, e o dia sem o
        // número de negócios fica como veio.
        assert_eq!(restored(&[(15.0, 2e9), (0.0, 2e9)]), [15.0, 0.0]);
        assert!(restored(&[]).is_empty());
    }
}
