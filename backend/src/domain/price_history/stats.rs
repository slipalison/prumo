//! As estatísticas de uma série num intervalo, sempre dos pontos diários (não
//! dos agregados por semana ou mês): a mesma janela dá o mesmo número com
//! qualquer `interval`.
//!
//! - **Preço ou pontos** ([`price_stats`]): primeiro, último, mínimo e máximo
//!   (o primeiro dia em que o extremo aparece), média simples e mediana dos
//!   valores, variação no período, variação anualizada (só com um ano ou mais:
//!   menos que isso a conta extrapola), volatilidade anualizada (desvio-padrão
//!   amostral dos retornos logarítmicos entre pontos seguidos, vezes a raiz de
//!   quantos pontos a série tem por ano) e a maior queda, do pico ao vale.
//! - **Taxa** ([`rate_stats`]): os mesmos extremos, média e mediana das taxas
//!   publicadas, a taxa acumulada do período e a equivalente ao ano (252 dias
//!   úteis ou 12 meses).

use rust_decimal::Decimal;
use time::Date;

use super::to_f64;

/// Quantos dias, no mínimo, para anualizar uma variação.
pub const MIN_ANNUALIZE_DAYS: i64 = 365;

/// O ano médio, em dias, para anualizar pelo calendário.
pub const DAYS_PER_YEAR: f64 = 365.25;

/// Um valor numa data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extreme {
    pub date: Date,
    pub value: Decimal,
}

impl Extreme {
    fn of((date, value): (Date, Decimal)) -> Self {
        Self { date, value }
    }
}

/// A maior queda de um pico ao vale seguinte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drawdown {
    pub peak: Extreme,
    pub trough: Extreme,
    /// Fração negativa (`-0.25` = caiu 25% do pico).
    pub fraction: Decimal,
    /// O primeiro dia depois do vale em que a série voltou ao pico; `None`:
    /// não voltou dentro do intervalo.
    pub recovered_on: Option<Date>,
}

/// As estatísticas de um preço (ou dos pontos de um índice).
#[derive(Debug, Clone, PartialEq)]
pub struct PriceStats {
    pub first: Extreme,
    pub last: Extreme,
    pub min: Extreme,
    pub max: Extreme,
    pub mean: Decimal,
    pub median: Decimal,
    /// Do primeiro ao último, em fração.
    pub change: Decimal,
    /// A variação ao ano, em fração; `None` com menos de um ano.
    pub annualized: Option<f64>,
    /// Em fração ao ano; `None` com menos de três pontos.
    pub volatility: Option<f64>,
    /// `None`: a série nunca ficou abaixo de um pico anterior.
    pub max_drawdown: Option<Drawdown>,
    pub points: usize,
}

/// As estatísticas de uma taxa.
#[derive(Debug, Clone, PartialEq)]
pub struct RateStats {
    pub first: Extreme,
    pub last: Extreme,
    pub min: Extreme,
    pub max: Extreme,
    pub mean: Decimal,
    pub median: Decimal,
    /// O produto de `1 + taxa` menos 1, em fração.
    pub accumulated: Decimal,
    /// A taxa equivalente ao ano, em fração.
    pub annualized: Option<f64>,
    pub observations: usize,
}

/// O mínimo e o máximo (no primeiro dia em que aparecem).
fn extremes(points: &[(Date, Decimal)]) -> Option<(Extreme, Extreme)> {
    let first = *points.first()?;
    Some(points.iter().skip(1).fold(
        (Extreme::of(first), Extreme::of(first)),
        |(min, max), &(date, value)| {
            let min = if value < min.value {
                Extreme { date, value }
            } else {
                min
            };
            let max = if value > max.value {
                Extreme { date, value }
            } else {
                max
            };
            (min, max)
        },
    ))
}

/// A média simples e a mediana dos valores.
fn mean_median(points: &[(Date, Decimal)]) -> Option<(Decimal, Decimal)> {
    if points.is_empty() {
        return None;
    }
    let count = Decimal::from(points.len());
    let mean = points.iter().map(|(_, v)| *v).sum::<Decimal>() / count;
    let mut values: Vec<Decimal> = points.iter().map(|(_, v)| *v).collect();
    values.sort_unstable();
    let middle = values.len() / 2;
    let median = if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / Decimal::TWO
    } else {
        values[middle]
    };
    Some((mean.round_dp(8), median.round_dp(8)))
}

/// A variação de `first` a `last` ao ano, em fração, pelo calendário; `None`
/// com menos de [`MIN_ANNUALIZE_DAYS`] dias ou valor que não é positivo.
pub fn annualized(first: Decimal, last: Decimal, days: i64) -> Option<f64> {
    if days < MIN_ANNUALIZE_DAYS || first <= Decimal::ZERO || last <= Decimal::ZERO {
        return None;
    }
    let ratio = to_f64(last)? / to_f64(first)?;
    Some(ratio.powf(DAYS_PER_YEAR / days as f64) - 1.0)
}

/// A volatilidade anualizada, em fração: o desvio-padrão amostral dos
/// retornos logarítmicos entre pontos seguidos, vezes a raiz de quantos
/// pontos a série tem por ano (o pregão da B3, o dos EUA e o dia corrido da
/// cripto, cada um no seu ritmo). `None` com menos de dois retornos.
pub fn volatility(points: &[(Date, Decimal)]) -> Option<f64> {
    let values: Vec<f64> = points
        .iter()
        .map(|(_, v)| to_f64(*v).filter(|v| *v > 0.0))
        .collect::<Option<Vec<f64>>>()?;
    let returns: Vec<f64> = values.windows(2).map(|w| (w[1] / w[0]).ln()).collect();
    if returns.len() < 2 {
        return None;
    }
    let (first, last) = (points.first()?.0, points.last()?.0);
    let days = (last - first).whole_days() as f64;
    if days <= 0.0 {
        return None;
    }
    let n = returns.len() as f64;
    let mean = returns.iter().sum::<f64>() / n;
    let variance = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let per_year = n / (days / DAYS_PER_YEAR);
    Some(variance.sqrt() * per_year.sqrt())
}

/// A maior queda de um pico ao vale seguinte (o pico é o maior valor até ali).
pub fn max_drawdown(points: &[(Date, Decimal)]) -> Option<Drawdown> {
    let mut peak = Extreme::of(*points.first()?);
    let mut worst: Option<Drawdown> = None;
    for &(date, value) in points {
        if value > peak.value {
            peak = Extreme { date, value };
            continue;
        }
        if peak.value <= Decimal::ZERO {
            continue;
        }
        let fraction = value / peak.value - Decimal::ONE;
        if fraction < worst.map_or(Decimal::ZERO, |w| w.fraction) {
            worst = Some(Drawdown {
                peak,
                trough: Extreme { date, value },
                fraction: fraction.round_dp(8),
                recovered_on: None,
            });
        }
    }
    worst.map(|mut w| {
        w.recovered_on = points
            .iter()
            .find(|(date, value)| *date > w.trough.date && *value >= w.peak.value)
            .map(|(date, _)| *date);
        w
    })
}

/// As estatísticas de um preço ou dos pontos de um índice; `None` sem ponto.
pub fn price_stats(points: &[(Date, Decimal)]) -> Option<PriceStats> {
    let first = Extreme::of(*points.first()?);
    let last = Extreme::of(*points.last()?);
    let (min, max) = extremes(points)?;
    let (mean, median) = mean_median(points)?;
    let change = if first.value > Decimal::ZERO {
        (last.value / first.value - Decimal::ONE).round_dp(8)
    } else {
        Decimal::ZERO
    };
    Some(PriceStats {
        first,
        last,
        min,
        max,
        mean,
        median,
        change,
        annualized: annualized(
            first.value,
            last.value,
            (last.date - first.date).whole_days(),
        ),
        volatility: volatility(points),
        max_drawdown: max_drawdown(points),
        points: points.len(),
    })
}

/// As estatísticas de uma taxa (em % por período) publicada `per_year` vezes
/// por ano (252 no CDI e na Selic, 12 no IPCA); `None` sem taxa.
pub fn rate_stats(rates: &[(Date, Decimal)], per_year: f64) -> Option<RateStats> {
    let first = Extreme::of(*rates.first()?);
    let last = Extreme::of(*rates.last()?);
    let (min, max) = extremes(rates)?;
    let (mean, median) = mean_median(rates)?;
    let accumulated = super::accumulated(rates);
    let n = rates.len() as f64;
    let annualized = to_f64(accumulated).map(|acc| (1.0 + acc).powf(per_year / n) - 1.0);
    Some(RateStats {
        first,
        last,
        min,
        max,
        mean,
        median,
        accumulated: accumulated.round_dp(10),
        annualized,
        observations: rates.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    /// Uma série pequena feita à mão: 10, 12, 9, 11, 12, 13.
    fn sample() -> Vec<(Date, Decimal)> {
        vec![
            (date!(2026 - 01 - 02), dec!(10)),
            (date!(2026 - 01 - 05), dec!(12)),
            (date!(2026 - 01 - 06), dec!(9)),
            (date!(2026 - 01 - 07), dec!(11)),
            (date!(2026 - 01 - 08), dec!(12)),
            (date!(2026 - 01 - 09), dec!(13)),
        ]
    }

    /// Média (10+12+9+11+12+13)/6 = 11,1666…; mediana (11+12)/2 = 11,5;
    /// mínimo 9 em 06/01; máximo 13 em 09/01; variação 13/10 − 1 = 30%. O
    /// máximo empatado (12 em 05/01 e 08/01) fica no primeiro dia.
    #[test]
    fn the_simple_numbers_of_a_series() {
        let s = price_stats(&sample()).unwrap();
        assert_eq!(s.first.value, dec!(10));
        assert_eq!(
            s.last,
            Extreme {
                date: date!(2026 - 01 - 09),
                value: dec!(13)
            }
        );
        assert_eq!(
            s.min,
            Extreme {
                date: date!(2026 - 01 - 06),
                value: dec!(9)
            }
        );
        assert_eq!(
            s.max,
            Extreme {
                date: date!(2026 - 01 - 09),
                value: dec!(13)
            }
        );
        assert_eq!(s.mean, dec!(11.16666667));
        assert_eq!(s.median, dec!(11.5));
        assert_eq!(s.change, dec!(0.3));
        assert_eq!(s.points, 6);
        assert_eq!(s.annualized, None, "uma semana não se anualiza");
        let odd = mean_median(&sample()[..5]).unwrap();
        assert_eq!(odd, (dec!(10.8), dec!(11)));
        let tie = extremes(&sample()[..5]).unwrap().1;
        assert_eq!(tie.date, date!(2026 - 01 - 05));
    }

    /// Do pico 12 (05/01) ao vale 9 (06/01): −25%; volta aos 12 em 08/01.
    #[test]
    fn the_largest_fall_goes_from_peak_to_trough() {
        let d = max_drawdown(&sample()).unwrap();
        assert_eq!(
            d.peak,
            Extreme {
                date: date!(2026 - 01 - 05),
                value: dec!(12)
            }
        );
        assert_eq!(
            d.trough,
            Extreme {
                date: date!(2026 - 01 - 06),
                value: dec!(9)
            }
        );
        assert_eq!(d.fraction, dec!(-0.25));
        assert_eq!(d.recovered_on, Some(date!(2026 - 01 - 08)));
        // Só subindo: nenhuma queda.
        let up = [
            (date!(2026 - 01 - 02), dec!(1)),
            (date!(2026 - 01 - 05), dec!(2)),
        ];
        assert_eq!(max_drawdown(&up), None);
        // Uma queda sem volta.
        let down = [
            (date!(2026 - 01 - 02), dec!(10)),
            (date!(2026 - 01 - 05), dec!(8)),
            (date!(2026 - 01 - 06), dec!(6)),
        ];
        let d = max_drawdown(&down).unwrap();
        assert_eq!((d.fraction, d.recovered_on), (dec!(-0.4), None));
        assert_eq!(max_drawdown(&[]), None);
    }

    /// 100 → 121 em dois anos (730 dias): (1,21)^(365,25/730) − 1 ≈ 10,0%.
    #[test]
    fn the_change_per_year_needs_a_year() {
        let two_years = annualized(dec!(100), dec!(121), 730).unwrap();
        assert!((two_years - 0.10).abs() < 0.0005, "{two_years}");
        assert_eq!(annualized(dec!(100), dec!(121), 364), None);
        assert_eq!(annualized(Decimal::ZERO, dec!(121), 730), None);
    }

    /// Retornos ln 1,1, −ln 1,1 e ln 1,1 (a = ln 1,1) num ano de 4 pontos:
    /// média a/3, desvios 2a/3, −4a/3 e 2a/3, variância amostral
    /// (24a²/9)/2 = 4a²/3, desvio 2a/√3 ≈ 0,11006; 3 retornos em 365 dias são
    /// 3 × 365,25/365 por ano: 0,11006 × √3,00205 ≈ 0,1907.
    #[test]
    fn volatility_is_the_sample_deviation_of_log_returns_per_year() {
        let points = [
            (date!(2025 - 01 - 01), dec!(100)),
            (date!(2025 - 05 - 01), dec!(110)),
            (date!(2025 - 09 - 01), dec!(100)),
            (date!(2026 - 01 - 01), dec!(110)),
        ];
        let v = volatility(&points).unwrap();
        let a = (1.1_f64).ln();
        let expected = 2.0 * a / 3.0_f64.sqrt() * (3.0 * 365.25 / 365.0_f64).sqrt();
        assert!((v - expected).abs() < 1e-9, "{v} {expected}");
        assert!((v - 0.1907).abs() < 0.0005, "{v}");
        // Menos de dois retornos, preço zero: nada.
        assert_eq!(volatility(&points[..2]), None);
        let zero = [
            (date!(2025 - 01 - 01), dec!(0)),
            (date!(2025 - 01 - 02), dec!(1)),
            (date!(2025 - 01 - 03), dec!(2)),
        ];
        assert_eq!(volatility(&zero), None);
        assert_eq!(price_stats(&[]), None);
    }

    /// CDI de 0,05% em 3 dias e 0,04% em 1: acumulado
    /// 1,0005³ × 1,0004 − 1 = 1,001500750125 × 1,0004 − 1 = 0,19013504…%;
    /// média 0,0475; mediana 0,05; ao ano, (1,0019013504)^(252/4) − 1 ≈
    /// 12,713%.
    #[test]
    fn a_rate_has_its_accumulated_and_yearly_numbers() {
        let rates = [
            (date!(2026 - 01 - 02), dec!(0.05)),
            (date!(2026 - 01 - 05), dec!(0.05)),
            (date!(2026 - 01 - 06), dec!(0.04)),
            (date!(2026 - 01 - 07), dec!(0.05)),
        ];
        let s = rate_stats(&rates, 252.0).unwrap();
        assert_eq!(s.accumulated, dec!(0.0019013504));
        assert_eq!(s.mean, dec!(0.0475));
        assert_eq!(s.median, dec!(0.05));
        assert_eq!(s.min.date, date!(2026 - 01 - 06));
        assert_eq!(s.observations, 4);
        let yearly = s.annualized.unwrap();
        assert!((yearly - 0.12713).abs() < 0.0001, "{yearly}");
        assert_eq!(rate_stats(&[], 252.0), None);
    }
}
