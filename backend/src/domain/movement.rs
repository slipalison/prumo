//! De quantos negócios saiu o preço do dia (docs/movimento.md): a conta,
//! pura.
//!
//! O fechamento é o preço de um negócio só. A leitura diz se o movimento foi
//! fora do comum **para aquele papel** e quanto mercado havia atrás dele, com
//! o que a B3 publica do pregão: fechamento, preço médio, número de negócios,
//! quantidade e volume em reais. Descreve o que aconteceu; não prevê o que
//! vem depois.
//!
//! - [`adjusted`]: dos pregões crus e dos eventos aos dias que a conta lê.
//! - [`coverage`]: que papéis têm leitura, e o que os outros são.
//! - [`issued`]: quantos títulos da espécie do papel existem.
//! - [`moment`]: o pregão de hoje em andamento, à espera do arquivo, ou nada.
//! - [`names`]: a classe da regra, a leitura que a tela mostra e os motivos.
//! - [`reading`]: a série de um papel e o que cada pregão dela diz.
//! - [`period`]: a mesma pergunta sobre os últimos 5 e 20 pregões.
//! - [`market`]: o mercado do dia (a mediana do grupo), o setor e as
//!   contagens.
//! - [`panel`]: todos os papéis juntos, na ordem em que a conta anda.
//! - [`trade_count`]: o contador de negócios da B3, que recomeça em 100 mil.
//!
//! As fronteiras e as janelas são as da pesquisa que congelou a regra: mudar
//! uma delas muda a leitura de todo papel e pede prova nova
//! (`tests/movement_measure.rs`).

pub mod adjusted;
pub mod coverage;
pub mod issued;
pub mod market;
pub mod moment;
pub mod names;
pub mod panel;
pub mod period;
pub mod reading;
pub mod trade_count;

pub use coverage::Coverage;
pub use issued::{Capital, IssuedGap};
pub use market::{Counts, Crowd, CrowdDay};
pub use moment::{session_state, SessionState};
pub use names::{Class, Group, Reading, Reason};
pub use panel::{CrowdHistory, Panel, PanelPaper};
pub use period::{PeriodGap, PeriodReading};
pub use reading::{Outlook, PaperDay, Series, StockEvent, TradedDay};

/// A versão da conta: subir quando a conta mudar faz a tarefa refazer tudo.
pub const RULE_VERSION: i32 = 2;

/// Os pregões da janela do "normal do próprio papel".
pub const WINDOW: usize = 60;
/// Os dias válidos que a janela precisa ter para haver oscilação normal.
pub const MIN_DAYS: usize = 30;
/// O movimento é fora do comum a partir daqui, em oscilações normais.
pub const UNUSUAL_Z: f64 = 2.0;
/// Com menos negócios que isto no dia, o preço é frágil.
pub const FRAGILE_TRADES: f64 = 20.0;
/// A partir destes negócios no dia, o preço tem gente atrás.
pub const FIRM_TRADES: f64 = 100.0;
/// Quanto do movimento o preço médio do dia precisa mostrar.
pub const CONFIRMED: f64 = 0.25;
/// O volume que faz do movimento com lastro euforia ou pânico, em vezes o
/// normal.
pub const HEAVY_VOLUME: f64 = 3.0;
/// Os pregões dos dois períodos.
pub const SHORT_PERIOD: usize = 5;
pub const LONG_PERIOD: usize = 20;
/// Até quantos pregões antes do começo do período vale o último negócio (e,
/// antes dele, a última oscilação normal).
pub const STALE_SESSIONS: usize = 5;

/// Os pregões que o Prumo guarda.
pub const KEPT_SESSIONS: usize = 60;
/// Quantos pregões antes de um dia a leitura dele alcança: o período de 20,
/// a folga do começo dele e a da oscilação, a janela da oscilação e, antes
/// dela, a janela do número normal de negócios (que diz quem conta na mediana
/// do mercado).
pub const LOOKBACK_SESSIONS: usize = LONG_PERIOD + 2 * STALE_SESSIONS + 2 * WINDOW;
/// Os pregões de entrada para os guardados saírem inteiros.
pub const INPUT_SESSIONS: usize = KEPT_SESSIONS + LOOKBACK_SESSIONS;

/// O desvio-padrão de uma normal sobre a média do valor absoluto dela
/// (`√(π/2)`, com as casas da pesquisa).
const SWING_OF_MEAN: f64 = 1.2533;

/// A mediana; `None` na lista vazia. Com número par, a média dos dois do
/// meio.
pub fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable_by(f64::total_cmp);
    let half = values.len() / 2;
    let upper = values[half];
    if values.len() % 2 == 1 {
        return Some(upper);
    }
    Some((values[half - 1] + upper) / 2.0)
}

/// A oscilação normal: 1,2533 × a média do valor absoluto, com pelo menos
/// [`MIN_DAYS`] dias e maior que zero.
fn usual_swing(moves: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, days) = moves.fold((0.0, 0_usize), |(sum, days), m| (sum + m.abs(), days + 1));
    if days < MIN_DAYS {
        return None;
    }
    // Contagem de pregões: cabe exata em `f64`.
    let swing = SWING_OF_MEAN * sum / days as f64;
    (swing > 0.0).then_some(swing)
}

/// `value ÷ base`, só com base positiva.
fn ratio(value: f64, base: Option<f64>) -> Option<f64> {
    base.filter(|b| *b > 0.0).map(|b| value / b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_and_the_swing() {
        assert_eq!(median(&mut []), None);
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&mut [4.0, 1.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(usual_swing(std::iter::repeat_n(0.01, 29)), None);
        let swing = usual_swing(std::iter::repeat_n(-0.01, 30)).unwrap();
        assert!((swing - 0.012_533).abs() < 1e-12);
        // O papel que nunca saiu do lugar não tem régua.
        assert_eq!(usual_swing(std::iter::repeat_n(0.0, 60)), None);
        assert_eq!(ratio(3.0, Some(2.0)), Some(1.5));
        assert_eq!(ratio(3.0, Some(0.0)), None);
        assert_eq!(ratio(3.0, None), None);
    }

    #[test]
    fn the_input_covers_the_oldest_kept_day() {
        assert_eq!(LOOKBACK_SESSIONS, 150);
        assert_eq!(INPUT_SESSIONS, 210);
    }
}
