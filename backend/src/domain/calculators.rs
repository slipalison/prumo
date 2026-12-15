//! As calculadoras de Planejar (juros compostos, reserva de emergência, renda
//! com proventos e número mágico do FII): a mesma conta de
//! `frontend/src/lib/calculators.ts`, que a tela faz no navegador, trazida para
//! cá para o assistente (`calculate`, pelo MCP) dar o mesmo número. Contas
//! puras em `f64`, como as do navegador: aritmética com as premissas que a
//! pessoa escolheu, nunca promessa (docs/projecao.md, "Calculadoras"). Os
//! testes são os de `calculators.test.ts`, os mesmos exemplos.

/// O mais longe que uma conta olha, em meses (100 anos): além disso, "mais de
/// 100 anos" (`MAX_MONTHS`).
pub const MAX_MONTHS: u32 = 1200;

// ------------------------------------------------------- juros compostos --

/// O que a pessoa já tem e aporta (`CompoundInput`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompoundInput {
    /// O que a pessoa já tem, em reais.
    pub initial: f64,
    /// Quanto aporta por mês (no fim de cada mês), em reais.
    pub monthly: f64,
    /// A taxa efetiva ao ano, em %.
    pub annual_rate: f64,
}

/// A taxa mensal equivalente à taxa efetiva anual em % (`monthlyRate`).
pub fn monthly_rate(annual_percent: f64) -> f64 {
    (1.0 + annual_percent / 100.0).powf(1.0 / 12.0) - 1.0
}

/// O saldo depois de `months` meses: o que já tem rende, e cada aporte entra
/// no fim do mês (`futureValue`).
pub fn future_value(input: CompoundInput, months: u32) -> f64 {
    let rate = monthly_rate(input.annual_rate);
    if rate == 0.0 {
        return input.initial + input.monthly * f64::from(months);
    }
    let growth = (1.0 + rate).powf(f64::from(months));
    input.initial * growth + (input.monthly * (growth - 1.0)) / rate
}

/// O primeiro palpite de meses, pela fórmula fechada; `None` quando a taxa
/// não é positiva e não há aporte (a conta vai mês a mês).
fn closed_form_months(input: CompoundInput, target: f64, rate: f64) -> Option<Option<f64>> {
    if rate > 0.0 {
        // Resolve initial·g + monthly·(g−1)/rate = target para g = (1+rate)^n.
        let base = input.initial + input.monthly / rate;
        if base <= 0.0 || target + input.monthly / rate <= 0.0 {
            return Some(None);
        }
        let months = (((target + input.monthly / rate) / base).ln() / (1.0 + rate).ln()).ceil();
        return Some(Some(months));
    }
    if input.monthly > 0.0 && rate == 0.0 {
        return Some(Some(((target - input.initial) / input.monthly).ceil()));
    }
    None
}

/// Em quantos meses o saldo chega a `target` (`monthsToTarget`): `Some(0)` se
/// já chegou, `None` se não chega em [`MAX_MONTHS`].
pub fn months_to_target(input: CompoundInput, target: f64) -> Option<u32> {
    if target.is_nan() || target <= 0.0 {
        return None;
    }
    if input.initial >= target {
        return Some(0);
    }
    let rate = monthly_rate(input.annual_rate);
    let guess = match closed_form_months(input, target, rate) {
        Some(guess) => guess?,
        None => return steps_to_target(input, target),
    };
    if !guess.is_finite() || guess < 0.0 || guess > f64::from(u32::MAX) {
        return None;
    }
    // A conta com logaritmo pode errar por um mês na borda: confere de fato.
    let mut months = guess as u32;
    while months > 0 && future_value(input, months - 1) >= target {
        months -= 1;
    }
    while months <= MAX_MONTHS && future_value(input, months) < target {
        months += 1;
    }
    (months <= MAX_MONTHS).then_some(months)
}

/// Mês a mês, para a taxa que não é positiva (o saldo pode até encolher).
fn steps_to_target(input: CompoundInput, target: f64) -> Option<u32> {
    let rate = monthly_rate(input.annual_rate);
    let mut balance = input.initial;
    for month in 1..=MAX_MONTHS {
        let next = balance * (1.0 + rate) + input.monthly;
        if next >= target {
            return Some(month);
        }
        if next <= balance {
            return None;
        }
        balance = next;
    }
    None
}

/// O saldo ao fim de um ano (`YearRow`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct YearRow {
    pub year: u32,
    /// O que a pessoa pôs: o que já tinha mais os aportes até o fim do ano.
    pub invested: f64,
    pub balance: f64,
    /// Os juros acumulados (saldo menos o que pôs).
    pub interest: f64,
}

/// O saldo ao fim de cada ano, do 1.º até `years` (`yearByYear`).
pub fn year_by_year(input: CompoundInput, years: u32) -> Vec<YearRow> {
    (1..=years)
        .map(|year| {
            let balance = future_value(input, year * 12);
            let invested = input.initial + input.monthly * f64::from(year * 12);
            YearRow {
                year,
                invested,
                balance,
                interest: balance - invested,
            }
        })
        .collect()
}

/// Os anos que a tabela da tela mostra: todos até 15; depois, de 5 em 5 e o
/// último (`shownYears` de `CompoundCalculator.tsx`).
pub fn shown_years(rows: Vec<YearRow>) -> Vec<YearRow> {
    let last = u32::try_from(rows.len()).unwrap_or(u32::MAX);
    if last <= 15 {
        return rows;
    }
    rows.into_iter()
        .filter(|row| row.year % 5 == 0 || row.year == last)
        .collect()
}

fn count_text(count: u32, words: [&str; 2]) -> String {
    match count {
        0 => String::new(),
        1 => format!("1 {}", words[0]),
        n => format!("{n} {}", words[1]),
    }
}

/// "7 anos e 3 meses", "11 meses", "1 ano" (`durationText`).
pub fn duration_text(months: u32) -> String {
    let years = count_text(months / 12, ["ano", "anos"]);
    let rest = count_text(months % 12, ["mês", "meses"]);
    match (years.is_empty(), rest.is_empty()) {
        (false, false) => format!("{years} e {rest}"),
        (false, true) => years,
        (true, false) => rest,
        (true, true) => "0 meses".to_owned(),
    }
}

// ------------------------------------------------- reserva de emergência --

/// As premissas da reserva (`ReserveInput`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReserveInput {
    /// Quanto a pessoa gasta por mês, em reais.
    pub monthly_expense: f64,
    /// Quantos meses de gasto a reserva cobre.
    pub months: f64,
    /// O que já guardou para isso, em reais.
    pub saved: f64,
    /// Quanto separa por mês para completar, em reais.
    pub monthly_saving: f64,
}

/// A reserva (`Reserve`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reserve {
    pub target: f64,
    /// O que falta (zero se já cobre).
    pub missing: f64,
    /// A parte da meta que já está guardada, de 0 a 1.
    pub covered: f64,
    /// Quantos meses de gasto o que já guardou cobre.
    pub months_covered: f64,
    /// Em quantos meses completa com o que separa por mês; `None` sem aporte.
    pub months_to_complete: Option<f64>,
}

/// A meta da reserva, o que falta e em quanto tempo completa (`reserve`).
pub fn reserve(input: ReserveInput) -> Reserve {
    let target = input.monthly_expense * input.months;
    let missing = (target - input.saved).max(0.0);
    let months_to_complete = if missing == 0.0 {
        Some(0.0)
    } else if input.monthly_saving > 0.0 {
        Some((missing / input.monthly_saving).ceil())
    } else {
        None
    };
    Reserve {
        target,
        missing,
        covered: if target > 0.0 {
            (input.saved / target).min(1.0)
        } else {
            0.0
        },
        months_covered: if input.monthly_expense > 0.0 {
            input.saved / input.monthly_expense
        } else {
            0.0
        },
        months_to_complete,
    }
}

// --------------------------------------------------- renda com proventos --

/// O patrimônio que paga a renda (`IncomeNeed`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IncomeNeed {
    /// O patrimônio que, ao rendimento escolhido, paga a renda.
    pub required: f64,
    /// O que falta do que já tem (zero se já paga).
    pub missing: f64,
    /// A renda mensal que o patrimônio de hoje daria a esse rendimento.
    pub income_today: f64,
    /// A parte da renda que o patrimônio de hoje já cobre, de 0 a 1.
    pub covered: f64,
}

/// Quanto patrimônio paga `monthly_income` por mês a um rendimento de
/// `yield_percent` ao ano (proventos de 12 meses ÷ patrimônio) (`incomeNeed`).
/// `None` com rendimento que não é positivo ou renda negativa.
pub fn income_need(monthly_income: f64, yield_percent: f64, current: f64) -> Option<IncomeNeed> {
    let positive_yield = yield_percent > 0.0;
    let valid_income = monthly_income >= 0.0;
    if !positive_yield || !valid_income {
        return None;
    }
    let rate = yield_percent / 100.0;
    let required = (monthly_income * 12.0) / rate;
    let income_today = (current * rate) / 12.0;
    Some(IncomeNeed {
        required,
        missing: (required - current).max(0.0),
        income_today,
        covered: if monthly_income > 0.0 {
            (income_today / monthly_income).min(1.0)
        } else {
            1.0
        },
    })
}

/// O patrimônio da renda a cada rendimento da lista (`incomeByYield`).
pub fn income_by_yield(monthly_income: f64, yields: &[f64]) -> Vec<(f64, f64)> {
    yields
        .iter()
        .filter_map(|y| income_need(monthly_income, *y, 0.0).map(|need| (*y, need.required)))
        .collect()
}

/// Os rendimentos da tabela "A mesma renda a outros rendimentos" da tela
/// (`COMPARED_YIELDS` e o escolhido, sem repetir, do menor para o maior).
pub fn compared_yields(chosen: f64) -> Vec<f64> {
    let mut yields = vec![4.0, 6.0, 8.0, 10.0, 12.0];
    if !yields.contains(&chosen) {
        yields.push(chosen);
    }
    yields.sort_by(f64::total_cmp);
    yields
}

// ------------------------------------------------ número mágico do FII --

/// As casas que o preço e o rendimento por cota têm: a conta é em inteiros.
const SCALE: f64 = 1_000_000.0;

/// O número mágico (`MagicNumber`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagicNumber {
    /// Quantas cotas fazem o rendimento do mês comprar uma cota nova.
    pub needed: f64,
    /// Quantas cotas a pessoa tem (`None` fora da carteira).
    pub owned: Option<f64>,
    /// Quantas faltam (`None` fora da carteira; zero se já tem).
    pub missing: Option<f64>,
    /// O que as cotas que faltam custariam ao preço dado.
    pub cost: Option<f64>,
}

/// `⌈preço ÷ rendimento por cota⌉` (`magicNumber`): com tantas cotas, o
/// rendimento de um mês paga uma cota nova. Em inteiros (escala de 6 casas),
/// para `1,1 ÷ 0,1` dar 11 e não 12. `None` com preço ou rendimento que não
/// são positivos.
pub fn magic_number(price: f64, monthly_yield: f64, owned: Option<f64>) -> Option<MagicNumber> {
    let valid = price > 0.0 && monthly_yield > 0.0;
    if !valid {
        return None;
    }
    let needed = ((price * SCALE).round() / (monthly_yield * SCALE).round()).ceil();
    if !needed.is_finite() || needed <= 0.0 {
        return None;
    }
    let Some(owned) = owned else {
        return Some(MagicNumber {
            needed,
            owned: None,
            missing: None,
            cost: None,
        });
    };
    let missing = (needed - owned.floor()).max(0.0);
    Some(MagicNumber {
        needed,
        owned: Some(owned),
        missing: Some(missing),
        cost: Some(missing * price),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, places: i32) {
        assert!(
            (a - b).abs() < 10f64.powi(-places) / 2.0,
            "{a} não é {b} com {places} casas"
        );
    }

    fn input(initial: f64, monthly: f64, annual_rate: f64) -> CompoundInput {
        CompoundInput {
            initial,
            monthly,
            annual_rate,
        }
    }

    #[test]
    fn the_annual_rate_becomes_the_equivalent_monthly_rate() {
        assert_eq!(monthly_rate(0.0), 0.0);
        close((1.0 + monthly_rate(12.0)).powi(12), 1.12, 10);
    }

    #[test]
    fn the_balance_matches_the_screen_examples() {
        assert_eq!(future_value(input(1000.0, 100.0, 0.0), 12), 2200.0);
        close(future_value(input(10_000.0, 0.0, 12.0), 24), 12_544.0, 6);
        let annual = (1.005f64.powi(12) - 1.0) * 100.0;
        close(future_value(input(0.0, 1000.0, annual), 12), 12_335.56, 2);
    }

    #[test]
    fn the_first_month_that_reaches_the_target() {
        for case in [
            input(0.0, 1000.0, 8.0),
            input(50_000.0, 0.0, 10.0),
            input(5000.0, 500.0, 0.0),
            input(100_000.0, 2500.0, 6.5),
        ] {
            let target = 500_000.0;
            let months = months_to_target(case, target).unwrap();
            assert!(future_value(case, months) >= target);
            assert!(future_value(case, months - 1) < target);
        }
    }

    #[test]
    fn a_reached_target_is_zero_and_an_unreachable_one_is_none() {
        assert_eq!(months_to_target(input(2000.0, 0.0, 5.0), 1000.0), Some(0));
        assert_eq!(months_to_target(input(0.0, 0.0, 5.0), 1000.0), None);
        assert_eq!(months_to_target(input(1000.0, 0.0, 0.0), 2000.0), None);
        assert_eq!(months_to_target(input(1000.0, 0.0, -5.0), 2000.0), None);
        // Passa de 100 anos.
        assert_eq!(months_to_target(input(0.0, 1.0, 0.0), 1_000_000.0), None);
        assert_eq!(months_to_target(input(1.0, 0.0, 1.0), 0.0), None);
        assert_eq!(months_to_target(input(1.0, 1.0, 1.0), f64::NAN), None);
    }

    #[test]
    fn with_a_negative_rate_the_contribution_can_still_reach() {
        let case = input(0.0, 1000.0, -2.0);
        let months = months_to_target(case, 10_000.0).unwrap();
        assert!(future_value(case, months) >= 10_000.0);
        assert!(future_value(case, months - 1) < 10_000.0);
    }

    #[test]
    fn the_balance_year_by_year_and_the_years_shown() {
        let rows = year_by_year(input(1000.0, 100.0, 0.0), 3);
        assert_eq!(rows.iter().map(|r| r.year).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(
            rows[2],
            YearRow {
                year: 3,
                invested: 4600.0,
                balance: 4600.0,
                interest: 0.0
            }
        );
        assert_eq!(shown_years(rows).len(), 3);
        let long = shown_years(year_by_year(input(1000.0, 100.0, 8.0), 22));
        let years: Vec<u32> = long.iter().map(|r| r.year).collect();
        assert_eq!(years, [5, 10, 15, 20, 22]);
    }

    #[test]
    fn the_duration_in_words() {
        assert_eq!(duration_text(0), "0 meses");
        assert_eq!(duration_text(1), "1 mês");
        assert_eq!(duration_text(12), "1 ano");
        assert_eq!(duration_text(15), "1 ano e 3 meses");
        assert_eq!(duration_text(87), "7 anos e 3 meses");
    }

    #[test]
    fn the_reserve_target_what_is_missing_and_when_it_completes() {
        let r = reserve(ReserveInput {
            monthly_expense: 4000.0,
            months: 6.0,
            saved: 9000.0,
            monthly_saving: 1000.0,
        });
        assert_eq!(r.target, 24_000.0);
        assert_eq!(r.missing, 15_000.0);
        close(r.covered, 0.375, 10);
        close(r.months_covered, 2.25, 10);
        assert_eq!(r.months_to_complete, Some(15.0));
    }

    #[test]
    fn the_reserve_rounds_up_and_handles_the_edges() {
        let of = |expense, months, saved, saving| {
            reserve(ReserveInput {
                monthly_expense: expense,
                months,
                saved,
                monthly_saving: saving,
            })
        };
        assert_eq!(of(1000.0, 3.0, 0.0, 700.0).months_to_complete, Some(5.0));
        assert_eq!(of(1000.0, 3.0, 0.0, 0.0).months_to_complete, None);
        let done = of(1000.0, 3.0, 5000.0, 0.0);
        assert_eq!(done.missing, 0.0);
        assert_eq!(done.months_to_complete, Some(0.0));
        assert_eq!(done.covered, 1.0);
        assert_eq!(of(0.0, 6.0, 0.0, 0.0).covered, 0.0);
    }

    #[test]
    fn the_wealth_that_pays_the_income() {
        let need = income_need(5000.0, 8.0, 300_000.0).unwrap();
        close(need.required, 750_000.0, 6);
        close(need.missing, 450_000.0, 6);
        close(need.income_today, 2000.0, 6);
        close(need.covered, 0.4, 10);
        let paid = income_need(1000.0, 10.0, 500_000.0).unwrap();
        assert_eq!(paid.missing, 0.0);
        assert_eq!(paid.covered, 1.0);
    }

    #[test]
    fn a_yield_that_is_not_positive_has_no_answer() {
        assert_eq!(income_need(1000.0, 0.0, 0.0), None);
        assert_eq!(income_need(1000.0, -3.0, 0.0), None);
        assert_eq!(income_need(-1.0, 8.0, 0.0), None);
        assert_eq!(income_need(f64::NAN, 8.0, 0.0), None);
        assert_eq!(income_need(1000.0, f64::NAN, 0.0), None);
        assert_eq!(income_need(0.0, 8.0, 10.0).unwrap().covered, 1.0);
    }

    #[test]
    fn the_same_income_at_other_yields() {
        let rows = income_by_yield(1000.0, &[6.0, 12.0, 0.0]);
        assert_eq!(rows.len(), 2);
        close(rows[0].1, 200_000.0, 6);
        close(rows[1].1, 100_000.0, 6);
        assert_eq!(compared_yields(8.0), [4.0, 6.0, 8.0, 10.0, 12.0]);
        assert_eq!(compared_yields(7.5), [4.0, 6.0, 7.5, 8.0, 10.0, 12.0]);
    }

    #[test]
    fn the_magic_number_is_the_ceiling_of_price_over_yield() {
        assert_eq!(
            magic_number(100.0, 0.9, None),
            Some(MagicNumber {
                needed: 112.0,
                owned: None,
                missing: None,
                cost: None
            })
        );
        assert_eq!(magic_number(8.37, 0.09, Some(0.0)).unwrap().needed, 93.0);
        assert_eq!(magic_number(0.0, 0.9, None), None);
        assert_eq!(magic_number(100.0, -1.0, None), None);
        assert_eq!(magic_number(f64::NAN, 0.9, None), None);
        assert_eq!(magic_number(100.0, f64::NAN, None), None);
    }

    #[test]
    fn the_magic_number_does_not_fail_on_floating_point() {
        for (price, y, needed) in [
            (0.07, 0.01, 7.0),
            (0.27, 0.09, 3.0),
            (140.8, 1.1, 128.0),
            (1.1, 0.1, 11.0),
            (0.7, 0.1, 7.0),
        ] {
            assert_eq!(magic_number(price, y, None).unwrap().needed, needed);
        }
    }

    #[test]
    fn the_magic_number_says_what_is_missing_and_what_it_costs() {
        assert_eq!(
            magic_number(142.0, 0.95, Some(10.0)),
            Some(MagicNumber {
                needed: 150.0,
                owned: Some(10.0),
                missing: Some(140.0),
                cost: Some(19_880.0)
            })
        );
        let past = magic_number(8.37, 0.09, Some(100.0)).unwrap();
        assert_eq!(past.missing, Some(0.0));
        assert_eq!(past.cost, Some(0.0));
        for (price, y) in [(9.87, 0.0953), (102.35, 0.8), (8.37, 0.08), (55.5, 0.5)] {
            let needed = magic_number(price, y, None).unwrap().needed;
            assert!(needed * y >= price - 1e-9);
            assert!((needed - 1.0) * y < price);
        }
    }
}
