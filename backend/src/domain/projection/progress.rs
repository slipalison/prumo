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

/// O recebido em cada um dos 12 meses fechados antes do mês de `today`, do
/// mais velho para o mais novo.
pub fn closed_received(entries: &[Entry], today: Date) -> [Decimal; 12] {
    let (months, _) = closed_months(entries, today);
    let values: Vec<Decimal> = months.values().copied().collect();
    std::array::from_fn(|k| values.get(k).copied().unwrap_or(Decimal::ZERO))
}

/// A medida da meta numa janela de 12 meses: a média ou o menor mês.
fn window_measure(window: &[Decimal], mode: IncomeMode) -> Decimal {
    match mode {
        IncomeMode::Average => {
            round_cents(window.iter().copied().sum::<Decimal>() / Decimal::from(FLOOR_MONTHS))
        }
        IncomeMode::Floor => window.iter().copied().min().unwrap_or(Decimal::ZERO),
    }
}

/// Quando o **recebido** chega à meta só com os ativos de hoje, sem aporte
/// (decisão do dono, 2026-12-04: o objetivo de renda conta pelo recebido). A
/// janela começa nos 12 meses fechados de verdade (`closed`, do mais velho
/// para o mais novo) e anda um mês por vez: cada mês a partir do de `today`
/// recebe o que as cotas de hoje pagam naquele mês do calendário
/// (`calendar[k]`, janeiro a dezembro). Devolve quantos meses depois do de
/// hoje fecha a primeira janela que chega à meta (0 = o próprio mês de hoje),
/// ou `None` se nem 12 meses só com o calendário chegam (a estimativa não
/// cobre a meta). É o [`received_reaches_along`] de 12 meses do calendário.
pub fn received_reaches(
    closed: &[Decimal; 12],
    calendar: &[Decimal; 12],
    today: Date,
    mode: IncomeMode,
    target: Decimal,
) -> Option<u32> {
    let current = YearMonth::of(today);
    let projected: Vec<Decimal> = (0..FLOOR_MONTHS)
        .map(|m| calendar[usize::from(current.shift(m).month) - 1])
        .collect();
    received_reaches_along(closed, &projected, mode, target)
}

/// Quando o **recebido** chega à meta ao longo de uma série projetada: a
/// janela começa nos 12 meses fechados (`closed`, do mais velho para o mais
/// novo) e cada mês a partir do de hoje entra com o que a série diz que ele
/// paga (`projected[0]` é o mês de hoje). Devolve quantos meses depois do de
/// hoje fecha a primeira janela que chega à meta, ou `None` se a série acaba
/// antes. A série de um caminho de estratégia sai da simulação dele, com o
/// aporte (`http::strategy::board`); a dos ativos de hoje, do calendário
/// ([`received_reaches`]).
pub fn received_reaches_along(
    closed: &[Decimal; 12],
    projected: &[Decimal],
    mode: IncomeMode,
    target: Decimal,
) -> Option<u32> {
    let mut window: std::collections::VecDeque<Decimal> = closed.iter().copied().collect();
    projected.iter().enumerate().find_map(|(m, paid)| {
        window.pop_front();
        window.push_back(*paid);
        let (front, back) = window.as_slices();
        let all: Vec<Decimal> = front.iter().chain(back).copied().collect();
        (window_measure(&all, mode) >= target).then(|| u32::try_from(m).unwrap_or(u32::MAX))
    })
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
    fn received_reaches_along_a_path_that_grows() {
        // Recebeu 300 por mês nos 12 fechados; o caminho paga 400 no mês de
        // hoje e 50 a mais a cada mês (o aporte comprando renda).
        let closed = [dec!(300); 12];
        let growing: Vec<Decimal> = (0..60)
            .map(|m| dec!(400) + dec!(50) * Decimal::from(m))
            .collect();
        // Média: (12 − k) × 300 + Σ 400..400+50(k−1) ≥ 12 × 500 no 9º mês
        // (m = 8): 3 × 300 + 9 × 400 + 50 × 36 = 6.300.
        let average = received_reaches_along(&closed, &growing, IncomeMode::Average, dec!(500));
        assert_eq!(average, Some(8));
        // Piso: o menor mês da janela é o mais velho; os 300 saem todos no
        // 12º mês (m = 11), e o menor dos novos já é 400 < 500. Chega quando o
        // mês mais velho da janela paga 500: o 3º novo (m = 2) é o mais velho
        // da janela em m = 13.
        let floor = received_reaches_along(&closed, &growing, IncomeMode::Floor, dec!(500));
        assert_eq!(floor, Some(13));
        // A série constante de hoje é o caso particular do calendário.
        let flat = [dec!(600); 12];
        assert_eq!(
            received_reaches_along(&closed, &flat, IncomeMode::Average, dec!(500)),
            received_reaches(&closed, &flat, TODAY, IncomeMode::Average, dec!(500))
        );
        // A série que não chega, ou que acaba antes: `None`.
        assert_eq!(
            received_reaches_along(&closed, &[dec!(400); 120], IncomeMode::Average, dec!(500)),
            None
        );
        assert_eq!(
            received_reaches_along(&closed, &growing[..5], IncomeMode::Average, dec!(500)),
            None
        );
        // Já recebido acima da meta, e o mês de hoje também: ele mesmo.
        assert_eq!(
            received_reaches_along(&[dec!(600); 12], &flat, IncomeMode::Floor, dec!(500)),
            Some(0)
        );
    }

    #[test]
    fn received_reaches_the_target_when_todays_calendar_fills_the_window() {
        // Recebeu 300 por mês nos 12 fechados (a carteira era menor); as cotas
        // de hoje pagam 600 todo mês. A média de 12 meses passa de 500 quando
        // 8 meses novos entram: (4 × 300 + 8 × 600) ÷ 12 = 500, no 8º mês
        // contando o de hoje (m = 7).
        let closed = [dec!(300); 12];
        let calendar = [dec!(600); 12];
        assert_eq!(
            received_reaches(&closed, &calendar, TODAY, IncomeMode::Average, dec!(500)),
            Some(7)
        );
        // No menor mês, só quando a janela inteira for das cotas de hoje.
        assert_eq!(
            received_reaches(&closed, &calendar, TODAY, IncomeMode::Floor, dec!(500)),
            Some(11)
        );
        // Calendário que não cobre a meta: nunca chega só com os ativos de hoje.
        assert_eq!(
            received_reaches(
                &closed,
                &[dec!(400); 12],
                TODAY,
                IncomeMode::Average,
                dec!(500)
            ),
            None
        );
    }

    #[test]
    fn received_reaches_follows_the_calendar_month() {
        // Só dezembro paga (1.200 por cota de hoje): a janela recebe dezembro
        // no mês 1 (hoje é novembro) e a média vai a 100.
        let closed = [Decimal::ZERO; 12];
        let mut calendar = [Decimal::ZERO; 12];
        calendar[11] = dec!(1200);
        assert_eq!(
            received_reaches(&closed, &calendar, TODAY, IncomeMode::Average, dec!(100)),
            Some(1)
        );
    }

    #[test]
    fn closed_received_runs_from_the_oldest_month() {
        let entries = vec![
            paid(date!(2025 - 11 - 10), dec!(10)),
            paid(date!(2026 - 10 - 10), dec!(30)),
            paid(date!(2026 - 11 - 10), dec!(99)),
        ];
        let months = closed_received(&entries, TODAY);
        assert_eq!(months[0], dec!(10));
        assert_eq!(months[11], dec!(30));
        assert_eq!(months.iter().copied().sum::<Decimal>(), dec!(40));
    }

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
