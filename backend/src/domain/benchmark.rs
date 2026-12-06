//! Ganhar de um índice: o objetivo de desempenho relativo (CDI, IPCA + x,
//! Ibovespa, IFIX, S&P 500 em reais). Regra pura: sem banco, sem rede. O
//! método está em `docs/estrategias.md` § "Ganhar de um índice" e em
//! `docs/desempenho.md`.
//!
//! O Prumo não estima retorno de ativo nem de classe; aqui só há quatro
//! leituras: o **placar** (o excesso composto e a carteira-sombra), o **retorno
//! para empatar** nos próximos 12 meses (com o caminho do Focus, só CDI e IPCA),
//! a **conta de empate** por composição (renda fixa × o resto) e a **frequência
//! histórica** dos índices em janelas móveis (fato sobre índices, não sobre
//! ativos). Todas as taxas são frações (0,05 = 5%), salvo onde o nome diz "%".

use rust_decimal::{Decimal, MathematicalOps, RoundingStrategy};
use time::{Date, Duration};

use super::allocation::round_cents;
use super::performance::Accrued;

const HUNDRED: Decimal = Decimal::ONE_HUNDRED;
const DAYS_IN_YEAR: Decimal = Decimal::from_parts(365, 0, 0, false, 0);
/// Dias úteis num ano, a convenção do CDI.
pub const BUSINESS_DAYS_IN_YEAR: u32 = 252;
/// Dias úteis num mês do caminho do Focus (252 ÷ 12).
const BUSINESS_DAYS_IN_MONTH: u32 = 21;

/// Abaixo disto (em fração: 0,005 ponto percentual), o placar é empate: o
/// número que a tela mostra com duas casas é 0,00%.
pub const TIE_TOLERANCE: Decimal = Decimal::from_parts(5, 0, 0, false, 5);

/// A regra do alvo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Uma porcentagem do CDI, composta dia útil a dia útil: `k` = 1,10 para
    /// 110% do CDI.
    PercentOfCdi(Decimal),
    /// O índice mais `s` ao ano (fração): IPCA + 6 é `s` = 0,06; "ganhar do
    /// Ibovespa" é `s` = 0.
    Spread(Decimal),
}

/// `Π_d (1 + k·cdi_d) − 1` de um fechamento a outro: a taxa da data `d` (em %
/// ao dia) rende de `d` para o dia útil seguinte, então entram as datas
/// `from <= d < to`. Com `k` = 1 é exatamente
/// [`super::performance::daily_rate_accrued`], o CDI da tela Desempenho.
pub fn percent_of_daily(rates: &[(Date, Decimal)], k: Decimal, from: Date, to: Date) -> Accrued {
    let mut factor = Decimal::ONE;
    let mut as_of = None;
    for (date, rate) in rates.iter().filter(|(d, _)| *d >= from && *d < to) {
        factor *= Decimal::ONE + k * rate / HUNDRED;
        as_of = Some(*date);
    }
    Accrued {
        ret: factor - Decimal::ONE,
        as_of: as_of.map(|d: Date| d.next_day().unwrap_or(d)),
    }
}

/// `(1 + R_índice)·(1 + s)^(dias/365) − 1`: o índice mais `s` ao ano numa
/// janela de `days` dias corridos.
pub fn with_spread(index_return: Decimal, spread: Decimal, days: i64) -> Decimal {
    (Decimal::ONE + index_return) * growth(spread, days) - Decimal::ONE
}

/// `(1 + s)^(dias/365)`.
fn growth(rate: Decimal, days: i64) -> Decimal {
    if rate.is_zero() || days <= 0 {
        return Decimal::ONE;
    }
    let exponent = Decimal::from(days) / DAYS_IN_YEAR;
    (Decimal::ONE + rate)
        .checked_powd(exponent)
        .unwrap_or(Decimal::ONE)
}

/// O excesso composto: `(1 + carteira) ÷ (1 + alvo) − 1`. É o "x% acima do
/// alvo" (geométrico: 11,20% contra 13,65% dá −2,16%, não −2,45 pontos).
pub fn excess(portfolio: Decimal, target: Decimal) -> Decimal {
    let base = Decimal::ONE + target;
    if base <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    (Decimal::ONE + portfolio) / base - Decimal::ONE
}

/// O excesso ao ano, `(1 + e)^(365/dias) − 1`, só em janela de mais de 365
/// dias (numa janela curta, anualizar inventa o resto do ano).
pub fn annualized(excess: Decimal, days: i64) -> Option<Decimal> {
    if days <= 365 || excess <= -Decimal::ONE {
        return None;
    }
    (Decimal::ONE + excess)
        .checked_powd(DAYS_IN_YEAR / Decimal::from(days))
        .map(|f| f - Decimal::ONE)
}

/// "% do índice" (`R_carteira ÷ R_índice`), só com os dois positivos: com a
/// carteira negativa, "−42% do CDI" não diz nada (ressalva R2 da proposta).
pub fn percent_of_index(portfolio: Decimal, index: Decimal) -> Option<Decimal> {
    (portfolio > Decimal::ZERO && index > Decimal::ZERO).then(|| portfolio / index)
}

/// O placar em uma palavra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Above,
    Tie,
    Below,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Above => "above",
            Verdict::Tie => "tie",
            Verdict::Below => "below",
        }
    }
}

/// Acima, empate (menos de [`TIE_TOLERANCE`] para qualquer lado) ou abaixo.
pub fn verdict(excess: Decimal) -> Verdict {
    if excess.abs() < TIE_TOLERANCE {
        Verdict::Tie
    } else if excess > Decimal::ZERO {
        Verdict::Above
    } else {
        Verdict::Below
    }
}

/// Um passo da carteira-sombra: o quanto o alvo rendeu do passo anterior até
/// `date` (fração) e o dinheiro que entrou (+) ou saiu (−) no dia, já sem os
/// proventos (o mesmo fluxo da cota: aporte menos o provento recebido).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShadowStep {
    pub date: Date,
    pub growth: Decimal,
    pub flow: Decimal,
}

/// O fim da carteira-sombra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shadow {
    /// Em centavos; zero quando acabou.
    pub value: Decimal,
    /// O dia em que as retiradas passaram do saldo (`shadow_exhausted`): dali
    /// em diante não há o que comparar.
    pub exhausted_on: Option<Date>,
}

/// A carteira-sombra: `S_0` = o patrimônio na base; `S_t = S_{t−1}·(1 + b_t) +
/// F_t`. É "o que você teria se cada real tivesse rendido o alvo": os mesmos
/// fluxos da carteira, no mesmo dia, rendendo o alvo em vez do que rendeu.
pub fn shadow(start: Decimal, steps: &[ShadowStep]) -> Shadow {
    let mut value = start;
    for step in steps {
        value = value * (Decimal::ONE + step.growth) + step.flow;
        if value < Decimal::ZERO {
            return Shadow {
                value: Decimal::ZERO,
                exhausted_on: Some(step.date),
            };
        }
    }
    Shadow {
        value: round_cents(value),
        exhausted_on: None,
    }
}

/// O retorno que a carteira precisa nos próximos 12 meses para empatar com o
/// alvo na mesma janela estendida: `(1 + R_alvo)·(1 + b_frente) ÷ (1 +
/// R_carteira) − 1`. `None` com a carteira em −100%.
pub fn catch_up(
    target_so_far: Decimal,
    portfolio_so_far: Decimal,
    forward: Decimal,
) -> Option<Decimal> {
    let base = Decimal::ONE + portfolio_so_far;
    (base > Decimal::ZERO)
        .then(|| (Decimal::ONE + target_so_far) * (Decimal::ONE + forward) / base - Decimal::ONE)
}

/// O alvo dos próximos 12 meses em % do CDI pelo caminho de CDI ao ano de
/// cada mês (o do Focus): `Π_m (1 + k·d_m)^21 − 1`, com `d_m = (1 + cdi_m)^(1/252) − 1`.
/// Com o CDI parado em 12,6%, 110% dele dá 13,94%.
pub fn forward_percent_of(cdi_months: &[Decimal], k: Decimal) -> Decimal {
    let day = Decimal::ONE / Decimal::from(BUSINESS_DAYS_IN_YEAR);
    let mut factor = Decimal::ONE;
    for cdi in cdi_months {
        let daily = (Decimal::ONE + cdi)
            .checked_powd(day)
            .map_or(Decimal::ZERO, |f| f - Decimal::ONE);
        factor *= (Decimal::ONE + k * daily).powu(u64::from(BUSINESS_DAYS_IN_MONTH));
    }
    factor - Decimal::ONE
}

/// O alvo dos próximos 12 meses no índice mais `s`: `(1 + índice_12m)·(1 + s) − 1`.
pub fn forward_spread(index_12m: Decimal, spread: Decimal) -> Decimal {
    (Decimal::ONE + index_12m) * (Decimal::ONE + spread) - Decimal::ONE
}

/// A conta de empate por composição: com `fixed_share` da carteira em renda
/// fixa rendendo `fixed_rate` (premissa), quanto o resto precisa render nos
/// 12 meses para a carteira inteira dar `target_12m`:
/// `r_resto = (alvo − w_f·r_f) ÷ (1 − w_f)`. `None` com tudo em renda fixa
/// (aí a carteira é a própria premissa de renda fixa).
pub fn break_even(
    target_12m: Decimal,
    fixed_share: Decimal,
    fixed_rate: Decimal,
) -> Option<Decimal> {
    let rest = Decimal::ONE - fixed_share;
    (rest > Decimal::ZERO).then(|| (target_12m - fixed_share * fixed_rate) / rest)
}

/// Como uma série de índice anda, para fazer as marcas de fim de mês.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesKind {
    /// Taxa ao dia, em % (CDI).
    DailyRate,
    /// Variação no mês, em %, datada no dia 1º (IPCA).
    MonthlyRate,
    /// Nível em pontos (Ibovespa, IFIX, S&P 500 em reais).
    Level,
}

/// O último dia do mês de `date`.
pub fn month_end(date: Date) -> Date {
    let last = time::util::days_in_month(date.month(), date.year());
    date.replace_day(last).unwrap_or(date)
}

/// O fator acumulado da série no fim de cada mês **completo** (um número que
/// só vale na razão entre duas marcas). Taxa diária: `Π (1 + k·taxa)` das datas
/// antes do último dia do mês, a mesma regra de [`percent_of_daily`]; o mês só
/// entra quando a série já passou dele. Taxa mensal: o produto dos meses
/// publicados até ele. Nível: o último fechamento do mês, quando a série já
/// passou dele. `k` só vale na taxa diária (o 110% do CDI); nas outras, 1.
pub fn month_marks(
    kind: SeriesKind,
    values: &[(Date, Decimal)],
    k: Decimal,
) -> Vec<(Date, Decimal)> {
    let mut out = Vec::new();
    let Some((first, _)) = values.first().copied() else {
        return out;
    };
    let mut end = month_end(first);
    let mut factor = Decimal::ONE;
    for (date, value) in values {
        match kind {
            SeriesKind::DailyRate => {
                // `factor` é o produto das taxas antes de `date`: com `date` no
                // fim do mês ou depois, é o das datas antes do fim do mês.
                while end <= *date {
                    out.push((end, factor));
                    end = next_month_end(end);
                }
                factor *= Decimal::ONE + k * value / HUNDRED;
            }
            SeriesKind::MonthlyRate => {
                factor *= Decimal::ONE + value / HUNDRED;
                out.push((month_end(*date), factor));
            }
            SeriesKind::Level => {
                // `factor` é o último fechamento antes de `date`.
                while end < *date {
                    out.push((end, factor));
                    end = next_month_end(end);
                }
                factor = *value;
            }
        }
    }
    out
}

/// O último dia do mês seguinte ao de `end`.
fn next_month_end(end: Date) -> Date {
    month_end(end.next_day().unwrap_or(end))
}

/// As marcas do alvo "índice + s": as do índice vezes `(1 + s)^(dias/365)`
/// desde a primeira marca, para a razão entre duas marcas dar
/// [`with_spread`] na janela.
pub fn with_spread_marks(index: &[(Date, Decimal)], spread: Decimal) -> Vec<(Date, Decimal)> {
    let Some((origin, _)) = index.first().copied() else {
        return Vec::new();
    };
    index
        .iter()
        .map(|(date, factor)| {
            (
                *date,
                *factor * growth(spread, (*date - origin).whole_days()),
            )
        })
        .collect()
}

/// A frequência histórica em janelas móveis de `months` meses, mês a mês.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rolling {
    pub months: u32,
    /// Quantas janelas a série cobre.
    pub windows: usize,
    /// Em quantas o outro índice ficou acima do alvo (empate não conta).
    pub above: usize,
    /// O excesso ao ano do outro índice sobre o alvo: mínimo, mediana, máximo.
    pub min: Decimal,
    pub median: Decimal,
    pub max: Decimal,
    /// O fim da primeira e da última janela.
    pub first_end: Date,
    pub last_end: Date,
}

/// Em janelas móveis de `months` meses terminando em cada fim de mês que as
/// duas séries cobrem: em quantas `other` ficou acima de `target`, e o mínimo,
/// a mediana e o máximo do excesso ao ano. As marcas vêm de [`month_marks`]
/// (ou [`with_spread_marks`]). `None` quando nenhuma janela cabe.
pub fn rolling(
    target: &[(Date, Decimal)],
    other: &[(Date, Decimal)],
    months: u32,
) -> Option<Rolling> {
    if months == 0 {
        return None;
    }
    let find = |marks: &[(Date, Decimal)], date: Date| {
        marks
            .binary_search_by_key(&date, |(d, _)| *d)
            .ok()
            .map(|i| marks[i].1)
    };
    let exponent = Decimal::from(12) / Decimal::from(months);
    let mut excesses = Vec::new();
    let mut above = 0;
    let mut ends = Vec::new();
    for (end, other_end) in other {
        let start = month_end(super::performance::months_before(*end, months));
        let (Some(other_start), Some(target_start), Some(target_end)) =
            (find(other, start), find(target, start), find(target, *end))
        else {
            continue;
        };
        if other_start <= Decimal::ZERO || target_start <= Decimal::ZERO {
            continue;
        }
        let e = excess(
            *other_end / other_start - Decimal::ONE,
            target_end / target_start - Decimal::ONE,
        );
        let yearly = (Decimal::ONE + e)
            .checked_powd(exponent)
            .map_or(e, |f| f - Decimal::ONE);
        if verdict(e) == Verdict::Above {
            above += 1;
        }
        excesses.push(yearly);
        ends.push(*end);
    }
    let (first_end, last_end) = (*ends.first()?, *ends.last()?);
    let windows = excesses.len();
    excesses.sort_unstable();
    let median = if windows % 2 == 1 {
        excesses[windows / 2]
    } else {
        (excesses[windows / 2 - 1] + excesses[windows / 2]) / Decimal::TWO
    };
    Some(Rolling {
        months,
        windows,
        above,
        min: excesses[0],
        median,
        max: excesses[windows - 1],
        first_end,
        last_end,
    })
}

/// Se o índice cobre o começo da janela: a primeira data guardada até uma
/// semana depois de `from` (fim de semana e feriado no começo não contam).
/// Sem isso, a conta acumularia só o pedaço que existe e pareceria a janela
/// inteira.
pub fn covers_start(first: Option<Date>, from: Date) -> bool {
    first.is_some_and(|first| first <= from + Duration::days(7))
}

/// Fração → percentual (0 a 100) com `dp` casas, como a tela Desempenho.
pub fn to_percent(fraction: Decimal, dp: u32) -> Decimal {
    (fraction * HUNDRED).round_dp_with_strategy(dp, RoundingStrategy::MidpointAwayFromZero)
}

#[cfg(test)]
mod tests;
