//! Os meses em que um ativo costuma pagar: do histórico de dividendos por cota
//! que o servidor já guarda (`dividend_history`, base da estimativa e da média de
//! 5 anos), quantos dos últimos 5 anos cada mês do calendário teve pagamento, o
//! valor típico e o dia típico da data com.
//!
//! É **histórico**, nunca promessa: a tela diz "pagou em 4 dos últimos 5 anos".
//! O método e os limites estão em `docs/renda.md` (§ "Meses em que costuma
//! pagar").
//!
//! A fonte (Yahoo) dá a data ex e o valor bruto por cota, sem data de pagamento
//! e sem separar o JCP do dividendo. Por isso o mês é o da **data com** (o último
//! pregão antes da data ex; nos EUA a própria data ex) e os valores são brutos,
//! JCP e dividendos juntos.

use rust_decimal::Decimal;
use time::Date;

use super::income::YearMonth;

/// Quantos meses fechados o histórico olha: 5 anos. Cada mês do calendário
/// aparece 5 vezes nessa janela.
pub const WINDOW_MONTHS: i32 = 60;

/// Quantos meses tem cada janela de comparação da cadência (um ano).
const YEAR: i32 = 12;

/// A diferença, em meses com pagamento por ano, a partir da qual a cadência
/// "mudou" (mensal para semestral: 12 para 2).
const CADENCE_CHANGE: u8 = 3;

/// Um pagamento por cota: a data com e o valor em reais (já convertido).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Payment {
    pub record_date: Date,
    pub amount: Decimal,
}

/// O que o histórico diz de um mês do calendário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthStat {
    /// De 1 (janeiro) a 12.
    pub month: u8,
    /// Em quantas vezes que esse mês apareceu na janela houve pagamento.
    pub years_paid: u8,
    /// Quantas vezes esse mês apareceu na janela observada (até 5; menos num
    /// ativo com menos de 5 anos de histórico).
    pub years_observed: u8,
    /// A mediana, por cota, do que o mês pagou nos anos em que pagou (soma do
    /// mês quando houve dois pagamentos). `None` sem pagamento.
    pub typical: Option<Decimal>,
    /// O dia do mês da data com, a mediana dos pagamentos desse mês.
    pub typical_day: Option<u8>,
    /// A data com mais recente desse mês.
    pub last_record_date: Option<Date>,
    /// Houve pagamento no mês de calendário correspondente nos últimos 12
    /// meses fechados: o ritmo de agora, que a média de 5 anos esconde.
    pub paid_last_12m: bool,
}

/// Em quantos meses de cada ano o ativo pagou: o ritmo recente contra o de
/// antes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cadence {
    /// Meses com pagamento nos últimos 12 meses fechados.
    pub recent_months: u8,
    /// A média (arredondada) dos anos completos anteriores; `None` sem eles.
    pub earlier_months: Option<u8>,
    /// Os dois diferem em 3 meses ou mais.
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    /// Quantos meses fechados o histórico cobre, até 60.
    pub history_months: u32,
    /// Quantos pagamentos entraram na conta.
    pub payments: usize,
    /// Janeiro a dezembro.
    pub months: [MonthStat; 12],
    /// `None` com menos de 12 meses de histórico: não há ano completo.
    pub cadence: Option<Cadence>,
}

/// A mediana de uma lista de decimais (a média dos dois do meio, em 4 casas).
fn median(mut values: Vec<Decimal>) -> Option<Decimal> {
    values.sort();
    let n = values.len();
    let middle = n / 2;
    if n == 0 {
        None
    } else if n % 2 == 1 {
        values.get(middle).copied()
    } else {
        let (a, b) = (values.get(middle - 1)?, values.get(middle)?);
        Some(((*a + *b) / Decimal::TWO).round_dp(4))
    }
}

fn median_day(mut days: Vec<u8>) -> Option<u8> {
    days.sort_unstable();
    let n = days.len();
    if n == 0 {
        return None;
    }
    let (a, b) = (days.get((n - 1) / 2)?, days.get(n / 2)?);
    // A média dos dois do meio, para cima: o dia 12 e o 13 dão 13.
    Some(u8::try_from((u16::from(*a) + u16::from(*b)).div_ceil(2)).unwrap_or(*b))
}

/// O histórico de `payments` lido em `today` (dia de Brasília): só os meses
/// **fechados** contam, os 60 anteriores ao de hoje. `None` quando não houve
/// nenhum pagamento nessa janela.
///
/// A janela observada começa no mais novo entre o primeiro dos 60 meses e o mês
/// do primeiro pagamento conhecido: um ativo que só começou a pagar há 2 anos e
/// 8 meses tem 2 ou 3 chances de cada mês (não 5), e a tela diz "pagou em 2 dos
/// 3". Um pagamento anterior à janela diz que o ativo já existia, e a janela
/// começa inteira.
pub fn analyze(payments: &[Payment], today: Date) -> Option<Analysis> {
    let end = YearMonth::of(today).shift(-1);
    let window_start = end.shift(1 - WINDOW_MONTHS);
    let first = payments
        .iter()
        .map(|p| YearMonth::of(p.record_date))
        .min()?;
    let start = first.max(window_start);
    if start > end {
        return None;
    }
    let inside: Vec<&Payment> = payments
        .iter()
        .filter(|p| {
            let month = YearMonth::of(p.record_date);
            month >= start && month <= end
        })
        .collect();
    if inside.is_empty() {
        return None;
    }
    let history_months = u32::try_from(months_between(start, end) + 1).unwrap_or(0);
    let recent_start = end.shift(1 - YEAR);

    let months: [MonthStat; 12] = std::array::from_fn(|index| {
        let month = u8::try_from(index + 1).unwrap_or(1);
        let mut observed = 0u8;
        let mut paid = 0u8;
        let mut sums = Vec::new();
        let mut days = Vec::new();
        let mut last = None;
        let mut recent = false;
        let mut at = start;
        while at <= end {
            if at.month == month {
                observed += 1;
                let here: Vec<&&Payment> = inside
                    .iter()
                    .filter(|p| YearMonth::of(p.record_date) == at)
                    .collect();
                if !here.is_empty() {
                    paid += 1;
                    sums.push(here.iter().map(|p| p.amount).sum::<Decimal>());
                    days.extend(here.iter().map(|p| p.record_date.day()));
                    last = last.max(here.iter().map(|p| p.record_date).max());
                    recent |= at >= recent_start;
                }
            }
            at = at.shift(1);
        }
        MonthStat {
            month,
            years_paid: paid,
            years_observed: observed,
            typical: median(sums),
            typical_day: median_day(days),
            last_record_date: last,
            paid_last_12m: recent,
        }
    });

    Some(Analysis {
        history_months,
        payments: inside.len(),
        months,
        cadence: cadence(&inside, start, end),
    })
}

/// Quantos meses separam `a` de `b` (`b` não antes de `a`).
fn months_between(a: YearMonth, b: YearMonth) -> i32 {
    (b.year - a.year) * 12 + i32::from(b.month) - i32::from(a.month)
}

/// Os meses com pagamento em cada um dos anos completos da janela observada,
/// do mais recente ao mais velho; `None` sem nenhum ano completo.
fn cadence(payments: &[&Payment], start: YearMonth, end: YearMonth) -> Option<Cadence> {
    let mut counts: Vec<u8> = Vec::new();
    for block in 0..(WINDOW_MONTHS / YEAR) {
        let last = end.shift(-block * YEAR);
        let first = last.shift(1 - YEAR);
        if first < start {
            break;
        }
        let paying = (0..YEAR)
            .filter(|offset| {
                let month = first.shift(*offset);
                payments
                    .iter()
                    .any(|p| YearMonth::of(p.record_date) == month)
            })
            .count();
        counts.push(u8::try_from(paying).unwrap_or(0));
    }
    let (recent, earlier) = counts.split_first()?;
    let earlier_months = (!earlier.is_empty()).then(|| {
        let total: usize = earlier.iter().map(|c| usize::from(*c)).sum();
        u8::try_from((total + earlier.len() / 2) / earlier.len()).unwrap_or(0)
    });
    let changed = earlier_months.is_some_and(|before| before.abs_diff(*recent) >= CADENCE_CHANGE);
    Some(Cadence {
        recent_months: *recent,
        earlier_months,
        changed,
    })
}

#[cfg(test)]
mod tests;
