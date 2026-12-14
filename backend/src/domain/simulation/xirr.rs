//! A TIR pelo dinheiro (XIRR): a taxa ao ano que zera o valor presente dos
//! aportes (negativos) e do valor final (positivo), cada um na sua data, com
//! o ano de 365 dias (a convenção da planilha).
//!
//! Com os aportes antes do valor final, o valor presente cai sempre que a
//! taxa sobe: há uma raiz só, achada por bisseção (determinística, sem
//! depender de chute inicial).

use time::Date;

/// O ano da conta, em dias.
const YEAR_DAYS: f64 = 365.0;
/// O menor e o maior valor procurados (de −99,9999% a 1.000.000% ao ano).
const LOWEST: f64 = -0.999_999;
const HIGHEST: f64 = 10_000.0;
/// Passos da bisseção: o intervalo cai abaixo de 1e-12.
const STEPS: usize = 200;

/// O valor presente dos fluxos na taxa `rate`.
fn present_value(flows: &[(Date, f64)], start: Date, rate: f64) -> f64 {
    flows
        .iter()
        .map(|(date, amount)| {
            let years = (*date - start).whole_days() as f64 / YEAR_DAYS;
            amount / (1.0 + rate).powf(years)
        })
        .sum()
}

/// A taxa ao ano, em fração. `None` quando não há taxa que zere o valor
/// presente: sem fluxo de cada sinal, ou todos no mesmo dia.
pub fn xirr(flows: &[(Date, f64)]) -> Option<f64> {
    let start = flows.iter().map(|(d, _)| *d).min()?;
    let has_out = flows.iter().any(|(_, a)| *a < 0.0);
    let has_in = flows.iter().any(|(_, a)| *a > 0.0);
    let spread = flows.iter().any(|(d, _)| *d > start);
    if !(has_out && has_in && spread) {
        return None;
    }
    let (mut low, mut high) = (LOWEST, 1.0);
    while present_value(flows, start, high) > 0.0 {
        if high >= HIGHEST {
            return None;
        }
        high = (high * 2.0).min(HIGHEST);
    }
    if present_value(flows, start, low) < 0.0 {
        return None;
    }
    for _ in 0..STEPS {
        let middle = (low + high) / 2.0;
        if present_value(flows, start, middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some((low + high) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;
    use time::Duration;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// R$ 1.000 que viram R$ 1.100 em 365 dias: 10% ao ano.
    #[test]
    fn one_deposit_grows_ten_percent_in_a_year() {
        let start = date!(2025 - 01 - 01);
        let flows = [(start, -1000.0), (start + Duration::days(365), 1100.0)];
        assert!(close(xirr(&flows).unwrap(), 0.10));
    }

    /// R$ 1.000 hoje e R$ 1.000 daqui a 365 dias, R$ 2.310 em 730 dias:
    /// 1.000 × 1,1² + 1.000 × 1,1 = 2.310, então 10% ao ano.
    #[test]
    fn two_deposits_and_the_final_value() {
        let start = date!(2025 - 01 - 01);
        let flows = [
            (start, -1000.0),
            (start + Duration::days(365), -1000.0),
            (start + Duration::days(730), 2310.0),
        ];
        assert!(close(xirr(&flows).unwrap(), 0.10));
    }

    /// Perda: R$ 1.000 que viram R$ 500 em um ano, −50%; tudo perdido fica
    /// no piso da busca.
    #[test]
    fn losses_are_negative_rates() {
        let start = date!(2025 - 01 - 01);
        let half = [(start, -1000.0), (start + Duration::days(365), 500.0)];
        assert!(close(xirr(&half).unwrap(), -0.5));
        let gone = [(start, -1000.0), (start + Duration::days(365), 0.0)];
        assert_eq!(xirr(&gone), None, "sem fluxo positivo não há taxa");
    }

    #[test]
    fn without_time_or_without_both_signs_there_is_no_rate() {
        let day = date!(2025 - 01 - 01);
        assert_eq!(xirr(&[]), None);
        assert_eq!(xirr(&[(day, -1000.0), (day, 1100.0)]), None);
        assert_eq!(
            xirr(&[(day, 1000.0), (day + Duration::days(30), 1100.0)]),
            None
        );
        // Ganho fora do alcance da busca (mais de 1.000.000% ao ano).
        assert_eq!(xirr(&[(day, -1.0), (day + Duration::days(1), 1e12)]), None);
    }
}
