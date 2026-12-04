//! O progresso da meta de renda mensal nos dois modos: a **média** por mês
//! (a regra de sempre, `domain::income::goal_progress`) e o **piso**, o menor
//! mês de 12. Só o recebido conquista a meta; sem nada recebido, a barra usa
//! a estimativa e diz que é estimativa.
//!
//! Nos **dois** modos, o recebido conta pelos 12 meses **fechados** antes do
//! mês de hoje. O mês corrente ainda tem pagamento por vir: no piso seria
//! sempre o pior; na média, no começo do mês ele ainda não recebeu quase nada
//! e o mesmo mês do ano passado já saiu da janela, e o progresso virava uma
//! serra de até 1/12 (R$ 500 todo dia 15: 458,33 no dia 4, 500,00 no dia 20).
//! "Recebido em 12 meses" da tela Renda continua com o mês de hoje
//! (`domain::income::summarize`); só a meta lê os meses fechados. A
//! estimativa do piso é a estimativa da Renda × o peso do pior mês no ano da
//! carteira ([`Shape::min`]).

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use time::Date;

use super::goal::IncomeMode;
use super::income::Shape;
use super::{to_decimal, to_f64};
use crate::domain::allocation::{percent, round_cents};
use crate::domain::income::{goal_progress, Entry, GoalProgress, ProgressBasis, YearMonth};

/// Quantos meses fechados o piso olha.
pub const FLOOR_MONTHS: i32 = 12;

/// O que foi recebido, como a meta lê.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Received {
    /// A média mensal dos 12 meses fechados antes do mês de hoje.
    pub average: Decimal,
    /// O menor mês dos 12 fechados; `None` quando nada foi recebido neles.
    pub floor: Option<Decimal>,
}

/// A estimativa, como a meta lê.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Estimated {
    pub average: Decimal,
    pub floor: Decimal,
}

impl Estimated {
    /// A estimativa mensal da Renda e o piso pelo calendário da carteira.
    pub fn of(monthly: Decimal, shape: &Shape) -> Self {
        Self {
            average: monthly,
            floor: to_decimal(to_f64(monthly) * shape.min(), 2),
        }
    }
}

/// O recebido em cada um dos 12 meses fechados antes do mês de `today`, pela
/// data de pagamento, e se algum provento caiu neles.
fn closed_months(entries: &[Entry], today: Date) -> (BTreeMap<YearMonth, Decimal>, bool) {
    let current = YearMonth::of(today);
    let first = current.shift(-FLOOR_MONTHS);
    let mut months: BTreeMap<YearMonth, Decimal> = (0..FLOOR_MONTHS)
        .map(|i| (first.shift(i), Decimal::ZERO))
        .collect();
    let mut any = false;
    for entry in entries.iter().filter(|e| e.pay_date <= today) {
        if let Some(slot) = months.get_mut(&YearMonth::of(entry.pay_date)) {
            *slot += entry.net;
            any = true;
        }
    }
    (months, any)
}

/// O menor mês recebido nos 12 fechados antes do mês de `today`, pela data de
/// pagamento. `None` sem nenhum recebido nesses meses.
pub fn received_floor(entries: &[Entry], today: Date) -> Option<Decimal> {
    let (months, any) = closed_months(entries, today);
    any.then(|| months.values().copied().min().unwrap_or(Decimal::ZERO))
}

/// A média mensal recebida nos 12 meses fechados antes do mês de `today`,
/// pela data de pagamento (a soma ÷ 12, no centavo). Zero sem nada recebido
/// neles.
pub fn received_average(entries: &[Entry], today: Date) -> Decimal {
    let (months, _) = closed_months(entries, today);
    let total: Decimal = months.values().copied().sum();
    round_cents(total / Decimal::from(FLOOR_MONTHS))
}

/// O progresso da meta no modo dela.
pub fn progress(
    mode: IncomeMode,
    target: Decimal,
    received: Received,
    estimated: Estimated,
) -> GoalProgress {
    match mode {
        IncomeMode::Average => goal_progress(target, received.average, estimated.average),
        IncomeMode::Floor => {
            let (current, basis) = match received.floor {
                Some(floor) => (floor, ProgressBasis::Received),
                None => (estimated.floor, ProgressBasis::Estimate),
            };
            GoalProgress {
                current_monthly: current,
                basis,
                percent: percent(current, target),
                reached: basis == ProgressBasis::Received
                    && target > Decimal::ZERO
                    && current >= target,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn paid(pay_date: Date, net: Decimal) -> Entry {
        Entry {
            pay_date,
            net,
            payer_key: "A".into(),
            payer_label: "A".into(),
        }
    }

    const TODAY: Date = date!(2026 - 11 - 27);

    #[test]
    fn the_floor_is_the_weakest_closed_month() {
        // Um pagamento de 100 em cada mês de nov/2025 a out/2026, e 40 em março.
        let mut entries: Vec<Entry> = (0..12)
            .map(|i| {
                let month = YearMonth {
                    year: 2025,
                    month: 11,
                }
                .shift(i);
                let day = Date::from_calendar_date(
                    month.year,
                    time::Month::try_from(month.month).unwrap(),
                    15,
                )
                .unwrap();
                paid(
                    day,
                    if month.month == 3 {
                        dec!(40)
                    } else {
                        dec!(100)
                    },
                )
            })
            .collect();
        assert_eq!(received_floor(&entries, TODAY), Some(dec!(40)));
        // O mês de hoje (novembro) não conta, nem o que ainda vai cair.
        entries.push(paid(date!(2026 - 11 - 02), dec!(1)));
        entries.push(paid(date!(2026 - 12 - 10), dec!(1)));
        assert_eq!(received_floor(&entries, TODAY), Some(dec!(40)));
        // Um mês sem nada derruba o piso a zero.
        entries.retain(|e| e.pay_date.month() != time::Month::June);
        assert_eq!(received_floor(&entries, TODAY), Some(dec!(0)));
        // Sem nada recebido nos 12 meses fechados: sem piso.
        assert_eq!(
            received_floor(&[paid(date!(2024 - 01 - 10), dec!(5))], TODAY),
            None
        );
        assert_eq!(received_floor(&[], TODAY), None);
    }

    /// Proposta § 2.3, D3: R$ 500 todo dia 15. Lida no dia 4, a média dos 12
    /// meses que terminam no mês de hoje dava 458,33 (11 pagamentos); a dos
    /// meses fechados dá 500,00, e não muda ao longo do mês.
    #[test]
    fn income_average_ignores_the_open_month() {
        let entries: Vec<Entry> = (0..30)
            .map(|i| {
                let month = YearMonth {
                    year: 2024,
                    month: 9,
                }
                .shift(i);
                let day = Date::from_calendar_date(
                    month.year,
                    time::Month::try_from(month.month).unwrap(),
                    15,
                )
                .unwrap();
                paid(day, dec!(500))
            })
            .collect();
        let day_4 = date!(2026 - 11 - 04);
        let day_20 = date!(2026 - 11 - 20);
        // A regra antiga, a da tela Renda ("Recebido em 12 meses").
        assert_eq!(
            crate::domain::income::summarize(&entries, day_4).monthly_average,
            dec!(458.33)
        );
        assert_eq!(received_average(&entries, day_4), dec!(500.00));
        assert_eq!(received_average(&entries, day_20), dec!(500.00));
        assert_eq!(
            received_average(&entries, date!(2026 - 12 - 04)),
            dec!(500.00)
        );
        // O que ainda vai cair e o que saiu da janela não contam.
        assert_eq!(received_average(&[], day_4), dec!(0));
        assert_eq!(
            received_average(&[paid(date!(2025 - 10 - 31), dec!(1200))], day_4),
            dec!(0)
        );
        assert_eq!(
            received_average(&[paid(date!(2025 - 11 - 01), dec!(1200))], day_4),
            dec!(100)
        );
    }

    #[test]
    fn average_mode_is_the_rule_of_always() {
        let p = progress(
            IncomeMode::Average,
            dec!(1000),
            Received {
                average: dec!(250),
                floor: Some(dec!(10)),
            },
            Estimated::default(),
        );
        assert_eq!(p, goal_progress(dec!(1000), dec!(250), dec!(0)));
    }

    #[test]
    fn floor_mode_prefers_the_received_floor() {
        let received = Received {
            average: dec!(900),
            floor: Some(dec!(600)),
        };
        let estimated = Estimated {
            average: dec!(2000),
            floor: dec!(1500),
        };
        let p = progress(IncomeMode::Floor, dec!(500), received, estimated);
        assert_eq!(p.basis, ProgressBasis::Received);
        assert_eq!((p.current_monthly, p.reached), (dec!(600), true));
        assert_eq!(p.percent, dec!(120.00));

        let none = progress(
            IncomeMode::Floor,
            dec!(500),
            Received {
                average: dec!(0),
                floor: None,
            },
            estimated,
        );
        assert_eq!(none.basis, ProgressBasis::Estimate);
        assert_eq!(none.current_monthly, dec!(1500));
        assert!(!none.reached, "estimativa não conquista meta");
    }

    #[test]
    fn the_estimated_floor_uses_the_weakest_month_of_the_shape() {
        let shape =
            Shape::from_payments([(date!(2026 - 05 - 10), 1.0), (date!(2026 - 06 - 10), 1.0)]);
        let e = Estimated::of(dec!(100), &shape);
        assert_eq!(e.average, dec!(100));
        assert_eq!(e.floor, dec!(0));
        assert_eq!(Estimated::of(dec!(100), &Shape::uniform()).floor, dec!(100));
    }
}
