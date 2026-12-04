//! A conta inversa dos objetivos: **quanto falta** e **quanto aportar por mês
//! para chegar num prazo**, mais a tabela "e se" (a mesma conta com outra
//! rentabilidade, outro rendimento ou outro aporte). Regra pura, como o resto
//! de `projection`; o método está em `docs/projecao.md` e na proposta de
//! metas (§ 3.2 e § 3.4).
//!
//! O aporte para o prazo sai por **busca binária no centavo sobre a mesma
//! simulação** de [`goal::months_to`](super::goal::months_to), não pela
//! fórmula fechada: assim o número é coerente, por construção, com a data que
//! a tela mostra em todos os modos (valor, renda média e piso), e a fórmula
//! fechada fica como oráculo dos testes:
//!
//! ```text
//! valor  A(n) = (VF_n − P0·(1+i)^n)·i ÷ ((1+i)^n − 1)          (i = 0: (VF_n − P0)/n)
//! renda  A(n) = (M_n − I0·a^n)·(a − 1) ÷ (a^n − 1) × 12 ÷ y     a = 1 + g_m + ρ·y/12
//!        VF_n, M_n = a meta (reais de hoje) ou a meta ÷ (1+π)^(n/12) (reais da época)
//! ```
//!
//! O aporte da busca é o **menor centavo** que chega até o mês `n`: com ele a
//! meta chega em `n` meses ou antes; com um centavo a menos, depois. Todo
//! "quanto é preciso" arredonda para cima no centavo.

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::Serialize;

use super::goal::{
    arrived, ceiling, measure_series, months_to, simulate, target_today, Measure, Premises, Start,
    TargetBasis,
};
use super::{to_decimal, Scenario};
use crate::domain::income::YearMonth;
use crate::domain::objectives::Eta;

/// O maior aporte por mês que a busca considera: R$ 10^15, o teto de
/// dinheiro das rotas. Acima disso a resposta é [`NoContribution::OutOfReach`].
pub const MAX_CONTRIBUTION_CENTS: i64 = 100_000_000_000_000_000;

/// As rentabilidades reais da tabela "e se" do patrimônio e da classe, em
/// fração ao ano (proposta § 3.4: 0, 2, 4, 6 e 8%).
pub const REAL_RETURN_STEPS: [f64; 5] = [0.0, 0.02, 0.04, 0.06, 0.08];

/// Os rendimentos do dinheiro novo da tabela "e se" da renda, em fração ao
/// ano (4, 6, 8, 10 e 12%, como a calculadora de renda): na renda a
/// rentabilidade real não muda a conta, o rendimento muda.
pub const INCOME_YIELD_STEPS: [f64; 5] = [0.04, 0.06, 0.08, 0.10, 0.12];

/// Os múltiplos do aporte de hoje da tabela "se o aporte for outro".
pub const CONTRIBUTION_FACTORS: [f64; 4] = [0.5, 1.0, 1.5, 2.0];

/// Um mês no formato `AAAA-MM` (o prazo do objetivo e o da consulta).
/// `None` em qualquer outro formato ou mês fora de 1 a 12.
pub fn parse_month(value: &str) -> Option<YearMonth> {
    let (year, month) = value.split_once('-')?;
    let digits = |s: &str, len: usize| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(year, 4) || !digits(month, 2) {
        return None;
    }
    let month: u8 = month.parse().ok()?;
    (1..=12).contains(&month).then_some(YearMonth {
        year: year.parse().ok()?,
        month,
    })
}

/// Quantos meses vão do mês de hoje até o prazo: o prazo de dez/2034 visto em
/// dez/2026 está a 96 meses (a simulação conta o fim de cada mês). Zero ou
/// negativo: o prazo é o mês de hoje ou já passou.
pub fn months_until(today: YearMonth, deadline: YearMonth) -> i32 {
    (deadline.year - today.year) * 12 + i32::from(deadline.month) - i32::from(today.month)
}

/// Arredonda para cima no centavo: o que é preciso nunca fica um centavo
/// abaixo do que a conta pede.
pub fn ceil_cents(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(2, RoundingStrategy::ToPositiveInfinity)
}

/// Quanto falta: `max(0, meta − atual)`, no centavo (para cima).
pub fn missing(current: Decimal, target: Decimal) -> Decimal {
    ceil_cents((target - current).max(Decimal::ZERO))
}

/// A meta lida em reais de hoje no mês `months`: igual à meta em
/// [`TargetBasis::Today`]; em [`TargetBasis::Nominal`] (reais da época), a
/// meta ÷ `(1 + inflação)^(meses/12)`, o número fixo que a inflação come.
pub fn target_in_todays_money(
    target: Decimal,
    basis: TargetBasis,
    inflation: f64,
    months: u32,
) -> Decimal {
    let value = target.to_f64().unwrap_or(0.0);
    to_decimal(target_today(value, basis, inflation, months), 2)
}

/// O capital à vista que paga `missing_monthly` por mês a um rendimento
/// líquido de `net_yield_percent` ao ano: `12 · falta ÷ y`, para cima no
/// centavo (proposta § 3.2). `None` sem rendimento positivo: não há capital
/// que pague renda a zero.
pub fn capital_for_average(
    missing_monthly: Decimal,
    net_yield_percent: Decimal,
) -> Option<Decimal> {
    if net_yield_percent <= Decimal::ZERO {
        return None;
    }
    let missing = missing_monthly.max(Decimal::ZERO);
    Some(ceil_cents(
        missing * Decimal::from(12) * Decimal::ONE_HUNDRED / net_yield_percent,
    ))
}

/// Acima disto a busca do capital desiste: "não fecha" (R$ 10^9).
pub const MAX_CAPITAL: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);

const CENT: Decimal = Decimal::from_parts(1, 0, 0, false, 2);
/// A folga de arredondamento da busca do capital (R$ 10^-12): `1,20 ÷ 142` em
/// `Decimal` é uma dízima cortada na 28ª casa, e sem folga o capital que paga a
/// meta exata sairia um centavo acima da conta fechada.
const SLACK: Decimal = Decimal::from_parts(1, 0, 0, false, 12);

/// O que a renda "todo mês" pede (proposta § 3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorNeed {
    /// `x* = max_k (M − I[k]) ÷ q[k]` sobre os meses abaixo da meta; `None`
    /// quando algum mês abaixo não recebe nada do dinheiro novo.
    pub capital: Option<Decimal>,
    /// Os meses (1 a 12) que mandam: os do máximo.
    pub binding_months: Vec<u8>,
    /// Meses abaixo da meta em que R$ 1 de dinheiro novo não paga nada.
    pub uncovered_months: Vec<u8>,
}

/// O capital do piso com o calendário da carteira `income` (`I[k]`, reais por
/// mês) e o que R$ 1 de dinheiro novo paga em cada mês (`q[k]`): o menor `x`
/// com `I[k] + x·q[k] ≥ M` em todo mês, para cima no centavo.
pub fn capital_for_floor(income: &[Decimal; 12], q: &[Decimal; 12], target: Decimal) -> FloorNeed {
    let mut best = Decimal::ZERO;
    let mut binding: Vec<u8> = Vec::new();
    let mut uncovered: Vec<u8> = Vec::new();
    for (k, (i, rate)) in income.iter().zip(q).enumerate() {
        let month = u8::try_from(k + 1).unwrap_or(12);
        if *i >= target {
            continue;
        }
        if *rate <= Decimal::ZERO {
            uncovered.push(month);
            continue;
        }
        let needed = ceil_cents((target - *i) / *rate);
        if needed > best {
            best = needed;
            binding = vec![month];
        } else if needed == best {
            binding.push(month);
        }
    }
    if !uncovered.is_empty() {
        binding.clear();
    }
    FloorNeed {
        capital: uncovered.is_empty().then_some(best),
        binding_months: binding,
        uncovered_months: uncovered,
    }
}

/// O menor centavo `x` em `[0, MAX_CAPITAL]` com `reach(x) ≥ target`, para
/// `reach` não decrescente: dobra `x` até chegar, depois bisseção no centavo, e
/// confere o achado. `None` quando nem o teto chega. É a busca do capital
/// quando a divisão do aporte muda com o valor (as estratégias).
pub fn solve_capital(reach: impl Fn(Decimal) -> Decimal, target: Decimal) -> Option<Decimal> {
    let reach = |x: Decimal| reach(x) + SLACK;
    if reach(Decimal::ZERO) >= target {
        return Some(Decimal::ZERO);
    }
    let mut high = Decimal::ONE_HUNDRED;
    while reach(high) < target {
        if high >= MAX_CAPITAL {
            return None;
        }
        high = (high * Decimal::TWO).min(MAX_CAPITAL);
    }
    // Em centavos inteiros: `low` não chega, `high` chega.
    let mut low: i64 = 0;
    let mut high_cents: i64 = (high / CENT).trunc().try_into().ok()?;
    let cents = |c: i64| Decimal::new(c, 2);
    while high_cents - low > 1 {
        let mid = low + (high_cents - low) / 2;
        if reach(cents(mid)) >= target {
            high_cents = mid;
        } else {
            low = mid;
        }
    }
    let found = cents(high_cents);
    (reach(found) >= target).then_some(found)
}

/// O capital à vista para a meta de renda no modo dela, com o dinheiro novo
/// pagando no calendário da carteira (o modelo da projeção de hoje): na média,
/// [`capital_for_average`] da falta; no piso, [`capital_for_floor`] com
/// `I[k] = renda de hoje × peso do mês` e `q[k] = y/12 × peso do mês` (que dá
/// `(meta ÷ peso do pior mês − renda de hoje) · 12 ÷ y`). `None` no valor, sem
/// rendimento, ou com um mês do ano que a carteira nunca paga.
pub fn capital_for_income(
    start_monthly: f64,
    target: f64,
    measure: Measure,
    net_yield: f64,
) -> Option<Decimal> {
    let target = to_decimal(target, 6);
    let start = to_decimal(start_monthly, 6);
    match measure {
        Measure::Value => None,
        Measure::IncomeAverage => {
            capital_for_average(missing(start, target), to_decimal(net_yield * 100.0, 6))
        }
        Measure::IncomeFloor { shape, .. } => {
            if net_yield <= 0.0 {
                return None;
            }
            let rate = to_decimal(net_yield, 9) / Decimal::from(12);
            let weights = shape.weights().map(|w| to_decimal(w, 9));
            let income = weights.map(|w| start * w);
            let q = weights.map(|w| rate * w);
            capital_for_floor(&income, &q, target).capital
        }
    }
}

/// O aporte por mês que o prazo pede.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Required {
    /// Reais de hoje por mês, o menor centavo que chega até o prazo. Zero
    /// quando a meta chega no prazo sem aporte novo (ou já chegou).
    pub amount: Decimal,
    /// O aporte das premissas já basta para o prazo (`amount` ≤ o aporte de
    /// hoje).
    pub already_enough: bool,
}

/// Por que não há aporte que chegue ao prazo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoContribution {
    /// Meta de renda com rendimento do dinheiro novo zero: aporte não compra
    /// renda.
    NoYield,
    /// Meta de renda todo mês com um mês do ano que a carteira nunca paga: o
    /// piso não sai do zero, com aporte nenhum.
    UncoveredMonth,
    /// Nem R$ 10^15 por mês chega (ou o prazo é o mês de hoje).
    OutOfReach,
}

/// Chega até o mês `months` (inclusive): a mesma régua de
/// [`goal::months_to`](super::goal::months_to), sem simular além do prazo.
pub fn arrives_by(
    start: Start,
    target: f64,
    measure: Measure,
    premises: &Premises,
    scenario: Scenario,
    basis: TargetBasis,
    months: u32,
) -> bool {
    if target <= 0.0 {
        return true;
    }
    let extra = match measure {
        Measure::IncomeFloor { .. } => 11,
        _ => 0,
    };
    let states = simulate(start, premises, scenario, months + extra);
    measure_series(&states, measure)
        .iter()
        .take(months as usize + 1)
        .enumerate()
        .any(|(m, value)| {
            arrived(
                *value,
                target,
                basis,
                premises.inflation,
                u32::try_from(m).unwrap_or(u32::MAX),
            )
        })
}

fn cents(value: f64) -> i64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    (value * 100.0).round().min(MAX_CONTRIBUTION_CENTS as f64) as i64
}

/// O menor centavo por mês (reais de hoje) com que `reaches` vale até o
/// prazo, com as outras premissas como estão (o aporte delas só decide
/// `already_enough`). `blocked` diz, depois de conferir que sem aporte não
/// chega, por que nenhum aporte chegaria. A busca de toda conta inversa: a do
/// objetivo ([`required_contribution`]) e a do piso com dois calendários
/// (`strategy::timeline`).
pub fn least_contribution(
    premises: &Premises,
    months: u32,
    blocked: impl FnOnce() -> Option<NoContribution>,
    reaches: impl Fn(&Premises) -> bool,
) -> Result<Required, NoContribution> {
    let premise_cents = cents(premises.monthly_contribution);
    let reaches = |amount: i64| {
        reaches(&Premises {
            monthly_contribution: amount as f64 / 100.0,
            ..*premises
        })
    };
    let answer = |amount: i64| Required {
        amount: Decimal::new(amount, 2),
        already_enough: amount <= premise_cents,
    };
    if reaches(0) {
        return Ok(answer(0));
    }
    if months == 0 {
        return Err(NoContribution::OutOfReach);
    }
    if let Some(reason) = blocked() {
        return Err(reason);
    }
    // Dobra até chegar; o último que não chegou é o piso da bisseção.
    let (mut low, mut high) = (0_i64, 100_i64);
    while !reaches(high) {
        if high >= MAX_CONTRIBUTION_CENTS {
            return Err(NoContribution::OutOfReach);
        }
        low = high;
        high = high.saturating_mul(2).min(MAX_CONTRIBUTION_CENTS);
    }
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if reaches(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Ok(answer(high))
}

/// O menor aporte por mês (reais de hoje) com que a meta chega até `months`
/// meses, num cenário e numa leitura da meta. As outras premissas ficam como
/// estão; o aporte delas só decide `already_enough`.
///
/// Propriedades (proptest): com `amount` a meta chega até `months`; com um
/// centavo a menos, não (salvo `amount = 0`); não cresce com o prazo; o
/// otimista não pede mais que o base, nem o base mais que o pessimista; igual
/// à fórmula fechada no centavo.
pub fn required_contribution(
    start: Start,
    target: f64,
    measure: Measure,
    premises: &Premises,
    scenario: Scenario,
    basis: TargetBasis,
    months: u32,
) -> Result<Required, NoContribution> {
    let blocked = || match measure {
        Measure::Value => None,
        Measure::IncomeAverage | Measure::IncomeFloor { .. } if premises.income_yield <= 0.0 => {
            Some(NoContribution::NoYield)
        }
        Measure::IncomeFloor { shape, .. } if shape.min() <= 0.0 => {
            Some(NoContribution::UncoveredMonth)
        }
        Measure::IncomeAverage | Measure::IncomeFloor { .. } => None,
    };
    least_contribution(premises, months, blocked, |with| {
        arrives_by(start, target, measure, with, scenario, basis, months)
    })
}

/// O que a tabela "e se" varia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lever {
    /// A rentabilidade real (patrimônio e classe).
    RealReturn,
    /// O rendimento líquido do dinheiro novo (renda).
    IncomeYield,
}

impl Lever {
    /// A rentabilidade não muda a renda; o rendimento não muda o valor.
    pub fn of(measure: Measure) -> Self {
        match measure {
            Measure::Value => Lever::RealReturn,
            _ => Lever::IncomeYield,
        }
    }

    pub fn steps(self) -> [f64; 5] {
        match self {
            Lever::RealReturn => REAL_RETURN_STEPS,
            Lever::IncomeYield => INCOME_YIELD_STEPS,
        }
    }

    fn premise(self, premises: &Premises) -> f64 {
        match self {
            Lever::RealReturn => premises.real_return,
            Lever::IncomeYield => premises.income_yield,
        }
    }

    fn with(self, premises: &Premises, rate: f64) -> Premises {
        match self {
            Lever::RealReturn => Premises {
                real_return: rate,
                ..*premises
            },
            Lever::IncomeYield => Premises {
                income_yield: rate,
                ..*premises
            },
        }
    }
}

/// Uma linha da tabela "e se", no cenário base.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensitivityRow {
    /// A taxa da linha, em fração ao ano.
    pub rate: f64,
    /// A linha é a premissa da pessoa.
    pub premise: bool,
    /// O aporte por mês para o prazo; `None` sem prazo.
    pub required: Option<Result<Required, NoContribution>>,
    /// Quando chega com o aporte das premissas.
    pub eta: Eta,
    /// Onde a conta estaciona, se estaciona (só serve em `Unreachable`).
    pub ceiling: Option<f64>,
    /// Na renda: o capital à vista para a meta a esse rendimento.
    pub capital: Option<Decimal>,
}

/// A tabela "e se": a mesma conta com cada taxa de [`Lever::steps`] e a da
/// premissa (na ordem das taxas; a da premissa marcada, sem repetir quando
/// coincide com um degrau no centésimo de ponto), no cenário base e na
/// leitura `basis`.
pub fn sensitivity(
    start: Start,
    target: f64,
    measure: Measure,
    premises: &Premises,
    basis: TargetBasis,
    months: Option<u32>,
) -> Vec<SensitivityRow> {
    let lever = Lever::of(measure);
    let premise = lever.premise(premises);
    let same = |a: f64, b: f64| (a * 10_000.0).round() == (b * 10_000.0).round();
    let mut rates: Vec<f64> = lever.steps().to_vec();
    if !rates.iter().any(|r| same(*r, premise)) {
        rates.push(premise);
    }
    rates.sort_by(f64::total_cmp);
    rates
        .into_iter()
        .map(|rate| {
            let at = lever.with(premises, rate);
            SensitivityRow {
                rate,
                premise: same(rate, premise),
                required: months.map(|n| {
                    required_contribution(start, target, measure, &at, Scenario::Base, basis, n)
                }),
                eta: months_to(start, target, measure, &at, Scenario::Base, basis),
                ceiling: ceiling(start, measure, &at, Scenario::Base),
                capital: capital_for_income(start.monthly_income, target, measure, at.income_yield),
            }
        })
        .collect()
}

/// Uma linha da tabela "se o aporte for outro".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContributionRow {
    /// O múltiplo do aporte de hoje.
    pub factor: f64,
    /// O aporte da linha, reais de hoje por mês.
    pub monthly_contribution: f64,
    pub eta: Eta,
    pub ceiling: Option<f64>,
}

/// Quando a meta chega com 0,5×, 1×, 1,5× e 2× o aporte das premissas, no
/// cenário base e na leitura `basis`.
pub fn eta_by_contribution(
    start: Start,
    target: f64,
    measure: Measure,
    premises: &Premises,
    basis: TargetBasis,
) -> Vec<ContributionRow> {
    CONTRIBUTION_FACTORS
        .iter()
        .map(|factor| {
            let at = Premises {
                monthly_contribution: premises.monthly_contribution.max(0.0) * factor,
                ..*premises
            };
            ContributionRow {
                factor: *factor,
                monthly_contribution: at.monthly_contribution,
                eta: months_to(start, target, measure, &at, Scenario::Base, basis),
                ceiling: ceiling(start, measure, &at, Scenario::Base),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::income::YearMonth;
    use crate::domain::projection::growth;
    use crate::domain::projection::income::Shape;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;

    const NOV: YearMonth = YearMonth {
        year: 2026,
        month: 11,
    };

    /// Proposta § 3.4: R$ 250 mil → R$ 1 milhão, 5% real, R$ 2.400 por mês,
    /// inflação de 4%, amplitude de 2 pontos.
    fn net_worth() -> (Start, Premises) {
        (
            Start {
                value: 250_000.0,
                monthly_income: 0.0,
            },
            Premises {
                monthly_contribution: 2400.0,
                real_return: 0.05,
                inflation: 0.04,
                reinvest: true,
                income_growth: 0.0,
                income_yield: 0.0,
                spread: 0.02,
            },
        )
    }

    /// Proposta § 3.2: renda de hoje R$ 180, meta R$ 500, R$ 1.500 por mês,
    /// rendimento do dinheiro novo de 9,6%, reinvestindo, inflação de 4,25%.
    fn income(income_yield: f64) -> (Start, Premises) {
        (
            Start {
                value: 0.0,
                monthly_income: 180.0,
            },
            Premises {
                monthly_contribution: 1500.0,
                real_return: 0.05,
                inflation: 0.0425,
                reinvest: true,
                income_growth: 0.0,
                income_yield,
                spread: 0.0,
            },
        )
    }

    fn amount(result: Result<Required, NoContribution>) -> Decimal {
        result.expect("tem aporte").amount
    }

    fn value_need(p: &Premises, scenario: Scenario, basis: TargetBasis, months: u32) -> Decimal {
        let (start, _) = net_worth();
        amount(required_contribution(
            start,
            1e6,
            Measure::Value,
            p,
            scenario,
            basis,
            months,
        ))
    }

    #[test]
    fn net_worth_months_and_payment() {
        let (start, p) = net_worth();
        assert_eq!(
            months_to(
                start,
                1e6,
                Measure::Value,
                &p,
                Scenario::Base,
                TargetBasis::Today
            ),
            Eta::In(158)
        );
        let today = |n| value_need(&p, Scenario::Base, TargetBasis::Today, n);
        assert_eq!(today(60), dec!(10041.18));
        assert_eq!(today(120), dec!(3840.15));
        assert_eq!(today(180), dec!(1813.54));
        // R$ 2.400 não bastam para 120 meses; bastam para 180.
        let need = |n| {
            required_contribution(
                start,
                1e6,
                Measure::Value,
                &p,
                Scenario::Base,
                TargetBasis::Today,
                n,
            )
            .unwrap()
        };
        assert!(!need(120).already_enough);
        assert!(need(180).already_enough);
    }

    #[test]
    fn payment_by_scenario_and_reading() {
        let (_, p) = net_worth();
        assert_eq!(
            value_need(&p, Scenario::Pessimistic, TargetBasis::Today, 120),
            dec!(4761.79)
        );
        assert_eq!(
            value_need(&p, Scenario::Optimistic, TargetBasis::Today, 120),
            dec!(2971.11)
        );
        assert_eq!(
            value_need(&p, Scenario::Base, TargetBasis::Nominal, 120),
            dec!(1738.38)
        );
        assert_eq!(
            target_in_todays_money(dec!(1000000), TargetBasis::Nominal, 0.04, 120),
            dec!(675564.17)
        );
        assert_eq!(
            target_in_todays_money(dec!(1000000), TargetBasis::Today, 0.04, 120),
            dec!(1000000)
        );
    }

    #[test]
    fn sensitivity_table() {
        let (start, p) = net_worth();
        let rows = sensitivity(
            start,
            1e6,
            Measure::Value,
            &p,
            TargetBasis::Today,
            Some(120),
        );
        let rates: Vec<f64> = rows.iter().map(|r| r.rate).collect();
        assert_eq!(rates, [0.0, 0.02, 0.04, 0.05, 0.06, 0.08]);
        let amounts: Vec<Decimal> = rows.iter().map(|r| amount(r.required.unwrap())).collect();
        assert_eq!(
            amounts,
            [
                dec!(6250.00),
                dec!(5243.35),
                dec!(4294.19),
                dec!(3840.15),
                dec!(3399.26),
                dec!(2555.29)
            ]
        );
        let premise: Vec<bool> = rows.iter().map(|r| r.premise).collect();
        assert_eq!(premise, [false, false, false, true, false, false]);
        // A coluna da data com R$ 2.400 (docs/projecao.md: 313, 222, 174, 158,
        // 144 e 124 meses).
        let etas: Vec<Eta> = rows.iter().map(|r| r.eta).collect();
        assert_eq!(
            etas,
            [
                Eta::In(313),
                Eta::In(222),
                Eta::In(174),
                Eta::In(158),
                Eta::In(144),
                Eta::In(124)
            ]
        );
        assert!(rows.iter().all(|r| r.capital.is_none()));
        // A premissa que coincide com um degrau não repete a linha.
        let on_step = Premises {
            real_return: 0.04,
            ..p
        };
        let rows = sensitivity(
            start,
            1e6,
            Measure::Value,
            &on_step,
            TargetBasis::Today,
            None,
        );
        assert_eq!(rows.len(), 5);
        assert!(rows[2].premise && rows.iter().filter(|r| r.premise).count() == 1);
        assert!(rows.iter().all(|r| r.required.is_none()));
    }

    #[test]
    fn contribution_for_a_deadline_is_the_least_that_arrives() {
        for (y, expected) in [(0.096, dec!(783.19)), (0.06, dec!(1447.01))] {
            let (start, p) = income(y);
            let found = amount(required_contribution(
                start,
                500.0,
                Measure::IncomeAverage,
                &p,
                Scenario::Base,
                TargetBasis::Today,
                36,
            ));
            assert_eq!(found, expected, "y {y}");
            let with = |c: f64| Premises {
                monthly_contribution: c,
                ..p
            };
            let eta = |c| {
                months_to(
                    start,
                    500.0,
                    Measure::IncomeAverage,
                    &with(c),
                    Scenario::Base,
                    TargetBasis::Today,
                )
            };
            let found = found.to_f64().unwrap();
            assert_eq!(eta(found), Eta::In(36));
            assert_eq!(eta(found - 0.01), Eta::In(37));
        }
        let (start, p) = income(0.096);
        assert_eq!(
            amount(required_contribution(
                start,
                500.0,
                Measure::IncomeAverage,
                &p,
                Scenario::Base,
                TargetBasis::Nominal,
                36,
            )),
            dec!(606.53)
        );
    }

    #[test]
    fn contribution_for_a_deadline_without_new_money_or_already_there() {
        let (start, p) = income(0.096);
        // Já chegou: zero, e o aporte de hoje basta.
        let reached = required_contribution(
            start,
            150.0,
            Measure::IncomeAverage,
            &p,
            Scenario::Base,
            TargetBasis::Today,
            12,
        );
        assert_eq!(
            reached,
            Ok(Required {
                amount: dec!(0),
                already_enough: true
            })
        );
        // Chega no prazo só pelo crescimento dos proventos: sem aporte novo.
        let growing = Premises {
            income_growth: 0.5,
            ..p
        };
        assert_eq!(
            amount(required_contribution(
                start,
                200.0,
                Measure::IncomeAverage,
                &growing,
                Scenario::Base,
                TargetBasis::Today,
                12,
            )),
            dec!(0)
        );
        // Rendimento zero: aporte não compra renda.
        let flat = Premises {
            income_yield: 0.0,
            ..p
        };
        assert_eq!(
            required_contribution(
                start,
                500.0,
                Measure::IncomeAverage,
                &flat,
                Scenario::Base,
                TargetBasis::Today,
                36,
            ),
            Err(NoContribution::NoYield)
        );
        // O prazo no mês de hoje não tem aporte que chegue.
        assert_eq!(
            required_contribution(
                start,
                500.0,
                Measure::IncomeAverage,
                &p,
                Scenario::Base,
                TargetBasis::Today,
                0,
            ),
            Err(NoContribution::OutOfReach)
        );
        // Piso com um mês que a carteira nunca paga.
        let may_only = Shape::from_payments([(time::macros::date!(2026 - 05 - 10), 1.0)]);
        assert_eq!(
            required_contribution(
                start,
                500.0,
                Measure::IncomeFloor {
                    shape: may_only,
                    start: NOV
                },
                &p,
                Scenario::Base,
                TargetBasis::Today,
                36,
            ),
            Err(NoContribution::UncoveredMonth)
        );
        // O valor cabe no teto: a meta de 10^20 em um mês, não.
        let (value_start, value_premises) = net_worth();
        assert_eq!(
            required_contribution(
                value_start,
                1e20,
                Measure::Value,
                &value_premises,
                Scenario::Base,
                TargetBasis::Today,
                1,
            ),
            Err(NoContribution::OutOfReach)
        );
    }

    #[test]
    fn the_floor_deadline_follows_the_weakest_month() {
        // Paga 0,8 em dez meses e 2 em novembro e dezembro (média 1).
        let mut weights = [0.8_f64; 12];
        weights[10] = 2.0;
        weights[11] = 2.0;
        let shape = Shape::from_payments(weights.iter().enumerate().map(|(i, w)| {
            (
                time::Date::from_calendar_date(
                    2026,
                    time::Month::try_from(u8::try_from(i + 1).unwrap()).unwrap(),
                    1,
                )
                .unwrap(),
                *w,
            )
        }));
        let floor = Measure::IncomeFloor { shape, start: NOV };
        let (start, p) = income(0.096);
        let need = amount(required_contribution(
            start,
            300.0,
            floor,
            &p,
            Scenario::Base,
            TargetBasis::Today,
            24,
        ));
        let with = |c: f64| Premises {
            monthly_contribution: c,
            ..p
        };
        let eta = |c| {
            months_to(
                start,
                300.0,
                floor,
                &with(c),
                Scenario::Base,
                TargetBasis::Today,
            )
        };
        let need = need.to_f64().unwrap();
        assert!(matches!(eta(need), Eta::In(m) if m <= 24));
        assert!(matches!(eta(need - 0.01), Eta::In(m) if m > 24));
        // O capital do piso: a média que põe o pior mês (0,8) em 300 é 375.
        assert_eq!(
            capital_for_income(180.0, 300.0, floor, 0.096),
            Some(dec!(24375.00))
        );
    }

    #[test]
    fn capital_for_500_a_month_by_net_yield() {
        let expected = [
            (dec!(9.6), dec!(62500.00)),
            (dec!(6), dec!(100000.00)),
            (dec!(5.475), dec!(109589.05)),
            (dec!(2.1), dec!(285714.29)),
        ];
        for (y, k) in expected {
            assert_eq!(capital_for_average(dec!(500), y), Some(k), "y {y}");
        }
        assert_eq!(capital_for_average(dec!(500), dec!(0)), None);
        assert_eq!(capital_for_average(dec!(-3), dec!(5)), Some(dec!(0)));
    }

    #[test]
    fn missing_capital_uses_todays_capacity() {
        let falta = missing(dec!(180), dec!(500));
        assert_eq!(falta, dec!(320));
        let expected = [
            (dec!(9.6), dec!(40000.00)),
            (dec!(6), dec!(64000.00)),
            (dec!(5.475), dec!(70136.99)),
            (dec!(2.1), dec!(182857.15)),
        ];
        for (y, k) in expected {
            assert_eq!(capital_for_average(falta, y), Some(k), "y {y}");
        }
        assert_eq!(
            capital_for_income(180.0, 500.0, Measure::IncomeAverage, 0.096),
            Some(dec!(40000.00))
        );
        assert_eq!(
            capital_for_income(180.0, 500.0, Measure::Value, 0.096),
            None
        );
        assert_eq!(missing(dec!(600), dec!(500)), dec!(0));
    }

    #[test]
    fn months_to_income_goal_match_the_closed_form() {
        let (start, p) = income(0.096);
        let eta = |p: &Premises, basis| {
            months_to(
                start,
                500.0,
                Measure::IncomeAverage,
                p,
                Scenario::Base,
                basis,
            )
        };
        // Fechada: n = ln[(M + b/(a−1)) ÷ (I0 + b/(a−1))] ÷ ln a = 21,88 → 22.
        let (a, b): (f64, f64) = (1.0 + 0.096 / 12.0, 1500.0 * 0.096 / 12.0);
        let closed = ((500.0 + b / (a - 1.0)) / (180.0 + b / (a - 1.0))).ln() / a.ln();
        assert_eq!(eta(&p, TargetBasis::Today), Eta::In(closed.ceil() as u32));
        assert_eq!(eta(&p, TargetBasis::Today), Eta::In(22));
        assert_eq!(eta(&p, TargetBasis::Nominal), Eta::In(20));
        let keep = Premises {
            reinvest: false,
            ..p
        };
        assert_eq!(eta(&keep, TargetBasis::Today), Eta::In(27));
    }

    #[test]
    fn the_contribution_table_doubles_and_halves() {
        let (start, p) = net_worth();
        let rows = eta_by_contribution(start, 1e6, Measure::Value, &p, TargetBasis::Today);
        let contributions: Vec<f64> = rows.iter().map(|r| r.monthly_contribution).collect();
        assert_eq!(contributions, [1200.0, 2400.0, 3600.0, 4800.0]);
        assert_eq!(rows[1].eta, Eta::In(158));
        let months: Vec<u32> = rows
            .iter()
            .map(|r| match r.eta {
                Eta::In(m) => m,
                other => panic!("{other:?}"),
            })
            .collect();
        assert!(months.windows(2).all(|w| w[1] < w[0]), "{months:?}");
    }

    #[test]
    fn the_income_table_moves_the_yield() {
        let (start, p) = income(0.05);
        let rows = sensitivity(
            start,
            500.0,
            Measure::IncomeAverage,
            &p,
            TargetBasis::Today,
            Some(36),
        );
        let rates: Vec<f64> = rows.iter().map(|r| r.rate).collect();
        assert_eq!(rates, [0.04, 0.05, 0.06, 0.08, 0.10, 0.12]);
        assert_eq!(rows[3].capital, Some(dec!(48000.00)));
        let amounts: Vec<Decimal> = rows.iter().map(|r| amount(r.required.unwrap())).collect();
        assert!(amounts.windows(2).all(|w| w[1] < w[0]), "{amounts:?}");
    }

    // ------------------------------------------------------------ oráculo --

    /// `A(n)` da fórmula fechada do valor (proposta § 3.4), reinvestindo.
    fn closed_value(p0: f64, vf: f64, real: f64, n: u32) -> f64 {
        let i = super::super::monthly_rate(real);
        let u = (1.0 + i).powi(i32::try_from(n).unwrap());
        if i.abs() < 1e-15 {
            (vf - p0) / f64::from(n)
        } else {
            (vf - p0 * u) * i / (u - 1.0)
        }
    }

    /// `A(n)` da fórmula fechada da renda média (proposta § 3.2).
    fn closed_income(i0: f64, m: f64, y: f64, g: f64, reinvest: bool, n: u32) -> f64 {
        let a = 1.0 + super::super::monthly_rate(g) + if reinvest { y / 12.0 } else { 0.0 };
        let an = a.powi(i32::try_from(n).unwrap());
        let per_month = if (a - 1.0).abs() < 1e-15 {
            (m - i0) / f64::from(n)
        } else {
            (m - i0 * an) * (a - 1.0) / (an - 1.0)
        };
        per_month * 12.0 / y
    }

    fn close_to(found: Decimal, closed: f64) -> bool {
        let found = found.to_f64().unwrap();
        let closed = closed.max(0.0);
        // O centavo de cima, com folga de 1e-6 relativo para o f64.
        found + 1e-6 * closed.abs() + 1e-9 >= closed
            && found <= closed + 0.01 + 1e-6 * closed.abs() + 1e-9
    }

    fn rank(eta: Eta) -> (u8, u32) {
        match eta {
            Eta::Reached => (0, 0),
            Eta::In(m) => (1, m),
            Eta::Beyond => (2, 0),
            Eta::Unreachable => (3, 0),
        }
    }

    proptest! {
        /// O valor: a busca é a fórmula fechada no centavo de cima, nas duas
        /// leituras; com ela chega no prazo e com um centavo a menos, não.
        #[test]
        fn value_matches_the_closed_form_and_is_the_least(
            p0 in 0u32..1_000_000,
            gap in 1u32..4_000_000,
            real in -50i32..=120,
            inflation in 0u32..=80,
            n in 1u32..=480,
            nominal in any::<bool>(),
        ) {
            let p = Premises {
                monthly_contribution: 0.0,
                real_return: f64::from(real) / 1000.0,
                inflation: f64::from(inflation) / 1000.0,
                reinvest: true,
                income_growth: 0.0,
                income_yield: 0.0,
                spread: 0.0,
            };
            let start = Start { value: f64::from(p0), monthly_income: 0.0 };
            let vf = f64::from(p0) + f64::from(gap);
            let basis = if nominal { TargetBasis::Nominal } else { TargetBasis::Today };
            let found = required_contribution(start, vf, Measure::Value, &p, Scenario::Base, basis, n)
                .unwrap().amount;
            let vf_n = target_today(vf, basis, p.inflation, n);
            prop_assert!(close_to(found, closed_value(f64::from(p0), vf_n, p.real_return, n)),
                "{} contra {}", found, closed_value(f64::from(p0), vf_n, p.real_return, n));
            let eta = |c: f64| rank(months_to(start, vf, Measure::Value,
                &Premises { monthly_contribution: c, ..p }, Scenario::Base, basis));
            let amount = found.to_f64().unwrap();
            prop_assert!(eta(amount) <= (1, n));
            if found > Decimal::ZERO {
                prop_assert!(eta(amount - 0.01) > (1, n));
            }
        }

        /// A renda média: a busca é a fórmula fechada no centavo de cima.
        #[test]
        fn income_matches_the_closed_form_and_is_the_least(
            i0 in 0u32..2_000,
            gap in 1u32..20_000,
            y in 10u32..=150,
            g in -50i32..=50,
            reinvest in any::<bool>(),
            n in 1u32..=360,
        ) {
            let p = Premises {
                monthly_contribution: 0.0,
                real_return: 0.0,
                inflation: 0.0,
                reinvest,
                income_growth: f64::from(g) / 1000.0,
                income_yield: f64::from(y) / 1000.0,
                spread: 0.0,
            };
            let start = Start { value: 0.0, monthly_income: f64::from(i0) };
            let m = f64::from(i0) + f64::from(gap) / 10.0;
            let found = required_contribution(start, m, Measure::IncomeAverage, &p, Scenario::Base, TargetBasis::Today, n)
                .unwrap().amount;
            let closed = closed_income(f64::from(i0), m, p.income_yield, p.income_growth, reinvest, n);
            prop_assert!(close_to(found, closed), "{} contra {}", found, closed);
            let eta = |c: f64| rank(months_to(start, m, Measure::IncomeAverage,
                &Premises { monthly_contribution: c, ..p }, Scenario::Base, TargetBasis::Today));
            let amount = found.to_f64().unwrap();
            prop_assert!(eta(amount) <= (1, n));
            if found > Decimal::ZERO {
                prop_assert!(eta(amount - 0.01) > (1, n));
            }
        }

        /// Prazo maior nunca pede mais; o otimista nunca pede mais que o
        /// base, nem o base mais que o pessimista; em todas as medidas.
        #[test]
        fn longer_deadlines_and_better_scenarios_never_ask_more(
            value in 0u32..1_000_000,
            income in 0u32..3_000,
            target in 1u32..3_000_000,
            real in -50i32..=100,
            y in 10u32..=150,
            g in -30i32..=30,
            spread in 0u32..=300,
            kind in 0usize..3,
            n in 1u32..=300,
            more in 1u32..=120,
        ) {
            let p = Premises {
                monthly_contribution: 1000.0,
                real_return: f64::from(real) / 1000.0,
                inflation: 0.03,
                reinvest: true,
                income_growth: f64::from(g) / 1000.0,
                income_yield: f64::from(y) / 1000.0,
                spread: f64::from(spread) / 10_000.0,
            };
            let measure = match kind {
                0 => Measure::Value,
                1 => Measure::IncomeAverage,
                _ => Measure::IncomeFloor { shape: Shape::uniform(), start: NOV },
            };
            let target = f64::from(target) / if kind == 0 { 1.0 } else { 100.0 };
            let start = Start { value: f64::from(value), monthly_income: f64::from(income) };
            let need = |scenario, months| {
                required_contribution(start, target, measure, &p, scenario, TargetBasis::Today, months)
                    .unwrap().amount
            };
            prop_assert!(need(Scenario::Base, n + more) <= need(Scenario::Base, n));
            prop_assert!(need(Scenario::Optimistic, n) <= need(Scenario::Base, n));
            prop_assert!(need(Scenario::Base, n) <= need(Scenario::Pessimistic, n));
        }
    }

    #[test]
    fn deadlines_are_months_ahead() {
        let dec_2026 = YearMonth {
            year: 2026,
            month: 12,
        };
        let deadline = parse_month("2034-12").unwrap();
        assert_eq!(months_until(dec_2026, deadline), 96);
        assert_eq!(months_until(dec_2026, parse_month("2027-01").unwrap()), 1);
        assert_eq!(months_until(dec_2026, dec_2026), 0);
        assert_eq!(months_until(dec_2026, parse_month("2026-03").unwrap()), -9);
        for bad in [
            "2034-13",
            "2034-00",
            "34-12",
            "2034-1",
            "2034/12",
            "",
            "abcd-ef",
            "2034-12-01",
        ] {
            assert_eq!(parse_month(bad), None, "{bad}");
        }
    }

    #[test]
    fn growth_is_the_reading_of_the_epoch() {
        // A meta em reais da época encolhe pela inflação composta.
        let today = target_in_todays_money(dec!(500), TargetBasis::Nominal, 0.0425, 36);
        assert_eq!(today, to_decimal(500.0 / growth(0.0425, 36.0), 2));
    }

    /// A carteira do § 3.3: o calendário de hoje e um FII que paga 0,8% ao
    /// mês.
    fn floor_portfolio() -> [Decimal; 12] {
        [
            dec!(176),
            dec!(176),
            dec!(270.5),
            dec!(836),
            dec!(506),
            dec!(270.5),
            dec!(176),
            dec!(726),
            dec!(270.5),
            dec!(176),
            dec!(396),
            dec!(710.5),
        ]
    }

    #[test]
    fn floor_capital_is_set_by_the_weakest_month() {
        let need = capital_for_floor(&floor_portfolio(), &[dec!(0.008); 12], dec!(500));
        assert_eq!(need.capital, Some(dec!(40500.00)));
        assert_eq!(need.binding_months, vec![1, 2, 7, 10]);
        assert!(need.uncovered_months.is_empty());
        // A média depois: a de hoje mais 0,8% de 40.500.
        let average: Decimal = floor_portfolio().iter().copied().sum::<Decimal>() / dec!(12);
        assert_eq!(
            (average + dec!(40500) * dec!(0.008)).round_dp(2),
            dec!(714.83)
        );
    }

    #[test]
    fn floor_is_unreachable_when_a_short_month_never_pays() {
        let mut q = [Decimal::ZERO; 12];
        q[4] = dec!(0.03);
        q[10] = dec!(0.03);
        let need = capital_for_floor(&floor_portfolio(), &q, dec!(500));
        assert_eq!(need.capital, None);
        assert_eq!(need.uncovered_months, vec![1, 2, 3, 6, 7, 9, 10]);
    }

    #[test]
    fn floor_with_a_mix() {
        let mut q = [dec!(0.7) * dec!(0.008); 12];
        q[4] += dec!(0.3) * dec!(0.03);
        q[10] += dec!(0.3) * dec!(0.03);
        let need = capital_for_floor(&floor_portfolio(), &q, dec!(500));
        assert_eq!(need.capital, Some(dec!(57857.15)));
        assert_eq!(need.binding_months[0], 1);
    }

    #[test]
    fn solving_finds_the_least_cent() {
        // Renda de hoje 180, 9,6% ao ano: 40.000,00 exatos.
        let reach = |x: Decimal| dec!(180) + x * dec!(0.096) / dec!(12);
        assert_eq!(solve_capital(reach, dec!(500)), Some(dec!(40000.00)));
        assert_eq!(solve_capital(reach, dec!(100)), Some(dec!(0)));
        assert_eq!(solve_capital(|_| dec!(1), dec!(2)), None);
    }

    #[test]
    fn the_income_floor_capital_is_the_floor_formula_on_the_portfolio_calendar() {
        // Calendário que paga só em maio e novembro: os outros meses nunca chegam.
        let mut months = [0.0; 12];
        months[4] = 6.0;
        months[10] = 6.0;
        let measure = Measure::IncomeFloor {
            shape: Shape::from_months(months),
            start: NOV,
        };
        assert_eq!(capital_for_income(100.0, 500.0, measure, 0.096), None);
        // Calendário plano: o piso é a média, e o capital é o da média.
        let flat = Measure::IncomeFloor {
            shape: Shape::from_months([1.0; 12]),
            start: NOV,
        };
        assert_eq!(
            capital_for_income(180.0, 500.0, flat, 0.096),
            Some(dec!(40000.00))
        );
        assert_eq!(capital_for_income(180.0, 500.0, flat, 0.0), None);
    }

    mod capital_properties {
        use super::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(300))]

            #[test]
            fn the_floor_capital_reaches_and_a_cent_less_does_not(
                income in prop::collection::vec(0u32..100_000, 12),
                q in prop::collection::vec(1u32..2_000, 12),
                target in 1u32..100_000,
            ) {
                let income: [Decimal; 12] = std::array::from_fn(|k| Decimal::new(i64::from(income[k]), 2));
                let q: [Decimal; 12] = std::array::from_fn(|k| Decimal::new(i64::from(q[k]), 5));
                let target = Decimal::new(i64::from(target), 2);
                let need = capital_for_floor(&income, &q, target);
                let x = need.capital.unwrap();
                let floor = |x: Decimal| (0..12).map(|k| income[k] + x * q[k]).min().unwrap();
                prop_assert!(floor(x) >= target);
                if x > Decimal::ZERO {
                    prop_assert!(floor(x - CENT) < target);
                }
                // Mais rendimento em todo mês nunca pede mais capital.
                let richer: [Decimal; 12] = std::array::from_fn(|k| q[k] * dec!(1.5));
                prop_assert!(capital_for_floor(&income, &richer, target).capital.unwrap() <= x);
            }

            #[test]
            fn solving_returns_the_least_cent_of_a_monotone_function(
                slope in 1u32..100_000, start in 0u32..100_000, target in 0u32..10_000_000,
            ) {
                let slope = Decimal::new(i64::from(slope), 6);
                let start = Decimal::new(i64::from(start), 2);
                let target = Decimal::new(i64::from(target), 2);
                let reach = |x: Decimal| start + x * slope;
                match solve_capital(reach, target) {
                    Some(x) => {
                        prop_assert!(reach(x) + SLACK >= target);
                        if x > Decimal::ZERO {
                            prop_assert!(reach(x - CENT) < target);
                        }
                    }
                    None => prop_assert!(reach(MAX_CAPITAL) + SLACK < target),
                }
            }
        }
    }
}
