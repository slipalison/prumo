//! A renda fixa pelo indexador: a conta do índice, não um produto. Sem IR,
//! IOF, FGC, carência nem prazo; o dia útil é o dia com CDI publicado (o
//! calendário do Banco Central), e o ano tem 252 dias úteis.
//!
//! - **CDI** a `percent`% (110 = 110% do CDI): cada dia útil rende
//!   `1 + CDI do dia × percent/100`, a convenção dos CDBs atrelados ao CDI.
//! - **Selic**: cada dia útil rende a Selic do dia.
//! - **IPCA + `spread`% ao ano**: a inflação de cada mês se espalha pelos dias
//!   úteis do mês (`(1 + IPCA)^(1/dias úteis do mês)`), vezes
//!   `(1 + spread)^(1/252)` por dia útil. Mês sem IPCA publicado ainda (o
//!   corrente) não tem inflação, e a resposta diz quais.
//! - **Prefixado a `rate`% ao ano**: `(1 + rate)^(1/252)` por dia útil.
//!
//! O fator de um dia rende até o dia útil seguinte, como o índice do
//! `get_price_history` ([`levels`]).

use rust_decimal::Decimal;
use time::Date;

use crate::domain::price_history::{month_start, to_f64};
use crate::domain::retro::Series;

/// Dias úteis num ano.
pub const BUSINESS_DAYS_PER_YEAR: f64 = 252.0;

/// O indexador e o parâmetro dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indexer {
    /// Percentual do CDI (100 = o CDI).
    Cdi {
        percent: Decimal,
    },
    Selic,
    /// IPCA mais `spread` % ao ano.
    Ipca {
        spread: Decimal,
    },
    /// Prefixado a `rate` % ao ano.
    Pre {
        rate: Decimal,
    },
}

impl Indexer {
    /// O nome que a resposta mostra: "110% do CDI", "IPCA + 6% a.a.".
    pub fn label(self) -> String {
        match self {
            Indexer::Cdi { percent } => format!("{}% do CDI", percent.normalize()),
            Indexer::Selic => "Selic".to_owned(),
            Indexer::Ipca { spread } => format!("IPCA + {}% a.a.", spread.normalize()),
            Indexer::Pre { rate } => format!("Prefixado {}% a.a.", rate.normalize()),
        }
    }
}

/// Uma taxa anual (em %) por dia útil, como fator.
fn per_business_day(rate_percent: Decimal) -> Option<Decimal> {
    let yearly = 1.0 + to_f64(rate_percent)? / 100.0;
    if yearly <= 0.0 {
        return None;
    }
    Decimal::from_f64_retain(yearly.powf(1.0 / BUSINESS_DAYS_PER_YEAR)).map(|d| d.round_dp(16))
}

/// O fator do IPCA em cada dia útil de cada mês: a taxa do mês espalhada
/// pelos dias úteis dele. Os meses do calendário sem IPCA vêm à parte.
fn ipca_per_day(calendar: &[Date], ipca: &[(Date, Decimal)]) -> (Vec<Decimal>, Vec<Date>) {
    let mut factors = Vec::with_capacity(calendar.len());
    let mut missing: Vec<Date> = Vec::new();
    let mut i = 0;
    while i < calendar.len() {
        let month = month_start(calendar[i]);
        let days = calendar[i..]
            .iter()
            .take_while(|d| month_start(**d) == month)
            .count();
        let rate = ipca
            .iter()
            .find(|(d, _)| month_start(*d) == month)
            .map(|(_, r)| *r);
        let factor = match rate {
            Some(rate) => month_factor(rate, days),
            None => {
                missing.push(month);
                Decimal::ONE
            }
        };
        factors.extend(std::iter::repeat_n(factor, days));
        i += days;
    }
    (factors, missing)
}

/// `(1 + rate%)^(1/days)`.
fn month_factor(rate_percent: Decimal, days: usize) -> Decimal {
    let monthly = to_f64(rate_percent).map_or(1.0, |r| 1.0 + r / 100.0);
    Decimal::from_f64_retain(monthly.powf(1.0 / days.max(1) as f64))
        .map_or(Decimal::ONE, |d| d.round_dp(16))
}

/// O fator de cada dia útil do `calendar` (as datas com CDI, ou com Selic no
/// indexador Selic) e os meses sem IPCA (só no indexador IPCA). `rates` são
/// as taxas diárias do CDI ou da Selic, em % ao dia; `ipca`, as mensais,
/// datadas no dia 1º, cobrindo os meses inteiros do calendário.
pub fn factors(
    indexer: Indexer,
    rates: &[(Date, Decimal)],
    ipca: &[(Date, Decimal)],
) -> (Series, Vec<Date>) {
    let calendar: Vec<Date> = rates.iter().map(|(d, _)| *d).collect();
    match indexer {
        Indexer::Cdi { percent } => {
            let share = percent / Decimal::ONE_HUNDRED;
            let out = rates
                .iter()
                .map(|(d, r)| (*d, Decimal::ONE + r / Decimal::ONE_HUNDRED * share))
                .collect();
            (out, Vec::new())
        }
        Indexer::Selic => {
            let out = rates
                .iter()
                .map(|(d, r)| (*d, Decimal::ONE + r / Decimal::ONE_HUNDRED))
                .collect();
            (out, Vec::new())
        }
        Indexer::Pre { rate } => {
            let daily = per_business_day(rate).unwrap_or(Decimal::ONE);
            (calendar.iter().map(|d| (*d, daily)).collect(), Vec::new())
        }
        Indexer::Ipca { spread } => {
            let real = per_business_day(spread).unwrap_or(Decimal::ONE);
            let (inflation, missing) = ipca_per_day(&calendar, ipca);
            let out = calendar
                .iter()
                .zip(inflation)
                .map(|(d, f)| (*d, (f * real).round_dp(16)))
                .collect();
            (out, missing)
        }
    }
}

/// O valor de 1 aplicado no primeiro dia útil: em cada dia útil, o produto
/// dos fatores dos dias anteriores; e, se `end` passa do último dia útil, um
/// ponto a mais no dia seguinte a ele (no máximo `end`), já com o fator do
/// último dia. Só os dias até `end`.
pub fn levels(factors: &[(Date, Decimal)], end: Date) -> Series {
    let mut out: Series = Vec::with_capacity(factors.len() + 1);
    let mut level = Decimal::ONE;
    let mut last: Option<Date> = None;
    for (date, factor) in factors.iter().filter(|(d, _)| *d <= end) {
        out.push((*date, level.round_dp(12)));
        level *= factor;
        last = Some(*date);
    }
    if let Some(next) = last.and_then(Date::next_day).filter(|d| *d <= end) {
        out.push((next, level.round_dp(12)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn calendar(rate: Decimal) -> Vec<(Date, Decimal)> {
        vec![
            (date!(2026 - 01 - 29), rate),
            (date!(2026 - 01 - 30), rate),
            (date!(2026 - 02 - 02), rate),
            (date!(2026 - 02 - 03), rate),
        ]
    }

    /// CDI de 1% ao dia: a 100%, R$ 1 vira 1,01⁴ = 1,04060401 em quatro dias
    /// úteis; a 110%, 1,011⁴ = 1,044731338641.
    #[test]
    fn cdi_at_100_and_110_percent() {
        let rates = calendar(dec!(1));
        let end = date!(2026 - 02 - 04);
        let (f, missing) = factors(Indexer::Cdi { percent: dec!(100) }, &rates, &[]);
        assert!(missing.is_empty());
        let full = levels(&f, end);
        assert_eq!(full.first(), Some(&(date!(2026 - 01 - 29), dec!(1))));
        assert_eq!(
            full.last(),
            Some(&(date!(2026 - 02 - 04), dec!(1.04060401)))
        );
        let (f, _) = factors(Indexer::Cdi { percent: dec!(110) }, &rates, &[]);
        assert_eq!(
            levels(&f, end).last(),
            Some(&(date!(2026 - 02 - 04), dec!(1.044731338641)))
        );
        // A Selic é a taxa do dia, sem percentual.
        let (f, _) = factors(Indexer::Selic, &rates, &[]);
        assert_eq!(f[0].1, dec!(1.01));
        // Sem o dia seguinte: o fim no último dia útil não ganha a taxa dele.
        assert_eq!(
            levels(&f, date!(2026 - 02 - 03)).last(),
            Some(&(date!(2026 - 02 - 03), dec!(1.030301)))
        );
    }

    /// 10% ao ano prefixado: 252 dias úteis dão 1,10.
    #[test]
    fn a_fixed_rate_compounds_over_252_business_days() {
        let start = date!(2026 - 01 - 01);
        let rates: Vec<(Date, Decimal)> = (0..252)
            .map(|i| (start + time::Duration::days(i), Decimal::ZERO))
            .collect();
        let (f, _) = factors(Indexer::Pre { rate: dec!(10) }, &rates, &[]);
        let end = start + time::Duration::days(252);
        let last = levels(&f, end).last().unwrap().1;
        assert!((last - dec!(1.10)).abs() < dec!(0.000000001), "{last}");
        assert_eq!(
            Indexer::Pre { rate: dec!(10) }.label(),
            "Prefixado 10% a.a."
        );
        assert_eq!(per_business_day(dec!(-100)), None);
    }

    /// IPCA de 1% em janeiro (2 dias úteis no calendário) e fevereiro sem
    /// IPCA, mais 6% ao ano: janeiro rende 1,01 × 1,06^(2/252); fevereiro só
    /// 1,06^(2/252), e fica na lista dos meses sem IPCA.
    #[test]
    fn ipca_spreads_the_month_over_its_business_days_plus_the_spread() {
        let rates = calendar(dec!(0.05));
        let ipca = [(date!(2026 - 01 - 01), dec!(1))];
        let (f, missing) = factors(Indexer::Ipca { spread: dec!(6) }, &rates, &ipca);
        assert_eq!(missing, vec![date!(2026 - 02 - 01)]);
        let feb = levels(&f, date!(2026 - 02 - 02)).last().unwrap().1;
        let expected = 1.01 * 1.06_f64.powf(2.0 / 252.0);
        assert!((to_f64(feb).unwrap() - expected).abs() < 1e-12, "{feb}");
        let end = levels(&f, date!(2026 - 02 - 04)).last().unwrap().1;
        let expected = 1.01 * 1.06_f64.powf(4.0 / 252.0);
        assert!((to_f64(end).unwrap() - expected).abs() < 1e-12, "{end}");
        assert_eq!(Indexer::Ipca { spread: dec!(6) }.label(), "IPCA + 6% a.a.");
        assert_eq!(Indexer::Cdi { percent: dec!(110) }.label(), "110% do CDI");
        assert_eq!(Indexer::Selic.label(), "Selic");
    }
}
