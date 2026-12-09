//! Se um ativo paga proventos (`docs/estrategias.md`, "Quem paga
//! proventos"): **uma regra só**, lida do mesmo cenário do rendimento. A
//! cesta de renda, os caminhos do objetivo de renda, a régua e "De onde vem
//! o rendimento" perguntam aqui.
//!
//! ```text
//! sem cenário                                  → Unknown    (provento não lido, renda fixa, cripto)
//! marca never_paid                             → NeverPaid
//! marca stopped                                → Stopped    (inclui "só no ano passado")
//! no_source_history ou sources_disagree, 12m=0 → Unknown    (C-6: a B3 calada sem a marca stopped)
//! 12m > 0 com insufficient_history             → Young      (paga há menos de um ano)
//! 12m > 0                                      → Pays
//! o resto (zero sem marca)                     → Stopped
//! ```
//!
//! Pagam `Pays` e `Young`. O "12 meses" é `u12`, o líquido por cota pago nos
//! 12 meses: `Pays` e `Young` sempre têm `u12 > 0`.

use rust_decimal::Decimal;
use serde::Serialize;

use super::yields::{Mark, ScenarioIncome};

/// Se o ativo paga proventos, pela leitura do cenário (a mesma do rendimento).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Payer {
    /// Pagou nos 12 meses fechados (valor por cota > 0).
    Pays,
    /// Paga há menos de um ano (`insufficient_history` com 12 meses > 0).
    Young,
    /// Já pagou, mas nada nos 12 meses (`stopped`, inclui "só no ano
    /// passado"), ou zero sem marca.
    Stopped,
    /// Nunca pagou: ETF de acumulação, ação que não distribui.
    NeverPaid,
    /// Não dá para dizer: provento não lido, sem fonte, fontes discordando
    /// com zero, ou sem renda por cota (renda fixa, cripto).
    Unknown,
}

impl Payer {
    /// Paga provento: entra nos caminhos do objetivo de renda.
    pub fn pays(self) -> bool {
        matches!(self, Payer::Pays | Payer::Young)
    }
}

fn marked(income: &ScenarioIncome, wanted: fn(&Mark) -> bool) -> bool {
    income.marks.iter().any(wanted)
}

/// Se o ativo paga proventos. `None`: sem cenário (o provento ainda não foi
/// lido, ou o ativo não tem renda por cota).
pub fn payer(income: Option<&ScenarioIncome>) -> Payer {
    let Some(income) = income else {
        return Payer::Unknown;
    };
    let paid = income.unit_12m > Decimal::ZERO;
    if marked(income, |m| matches!(m, Mark::NeverPaid)) {
        return Payer::NeverPaid;
    }
    if marked(income, |m| matches!(m, Mark::Stopped)) {
        return Payer::Stopped;
    }
    let unsure = marked(income, |m| {
        matches!(m, Mark::NoSourceHistory | Mark::SourcesDisagree { .. })
    });
    match (paid, unsure) {
        (false, true) => Payer::Unknown,
        (false, false) => Payer::Stopped,
        (true, _) if marked(income, |m| matches!(m, Mark::InsufficientHistory)) => Payer::Young,
        (true, _) => Payer::Pays,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::income::{IncomeKind, TRAILING_DAYS};
    use crate::domain::strategy::yields::{contract, scenario, Payout, Sources, TaxOrigin};
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;
    use time::{Date, Duration};

    const TODAY: Date = date!(2026 - 12 - 04);

    /// Um provento no meio da janela `k` (100 dias depois do começo dela).
    fn mid(k: i64) -> Date {
        TODAY - Duration::days(TRAILING_DAYS * k + 100)
    }

    fn payout(ex_date: Date, gross: Decimal) -> Payout {
        Payout {
            ex_date,
            pay_date: None,
            gross,
            kind: IncomeKind::Dividend,
        }
    }

    /// O histórico do Yahoo: `gross` no meio de cada janela, da mais nova
    /// para a mais velha, e um centavo depois da mais velha (a primeira data
    /// conhecida, para as janelas dadas serem inteiras).
    fn history(windows: &[Decimal]) -> Vec<Payout> {
        let mut out: Vec<Payout> = (0_i64..)
            .zip(windows)
            .filter(|(_, g)| **g > Decimal::ZERO)
            .map(|(k, g)| payout(mid(k), *g))
            .collect();
        let after = i64::try_from(windows.len()).unwrap();
        out.push(payout(mid(after), dec!(0.01)));
        out
    }

    fn from_history(history: &[Payout], origin: TaxOrigin) -> ScenarioIncome {
        scenario(
            Sources {
                labeled: None,
                history: Some(history),
                history_as_of: Some(TODAY),
            },
            origin,
            TODAY,
        )
        .unwrap()
    }

    #[test]
    fn a_reit_paying_for_years_pays() {
        let s = from_history(&history(&[dec!(1.20); 5]), TaxOrigin::BrazilReit);
        assert_eq!(payer(Some(&s)), Payer::Pays);
    }

    /// FII novo: o primeiro provento tem menos de um ano. Fica nos caminhos
    /// (paga), e só a cesta o tira pela regra do histórico.
    #[test]
    fn a_young_reit_pays_for_less_than_a_year() {
        let young = [
            payout(TODAY - Duration::days(90), dec!(0.10)),
            payout(TODAY - Duration::days(30), dec!(0.10)),
        ];
        let s = from_history(&young, TaxOrigin::BrazilReit);
        assert!(s.has("insufficient_history"), "{:?}", s.marks);
        assert_eq!(payer(Some(&s)), Payer::Young);
        assert!(payer(Some(&s)).pays());
    }

    /// Ação que pagou só no ano anterior: a média dá zero e a marca é
    /// `stopped`.
    #[test]
    fn a_stock_that_paid_only_last_year_stopped() {
        let s = from_history(
            &history(&[dec!(0), dec!(1.00), dec!(1.00)]),
            TaxOrigin::BrazilStock,
        );
        assert!(s.has("stopped"), "{:?}", s.marks);
        assert_eq!(payer(Some(&s)), Payer::Stopped);
        assert!(!payer(Some(&s)).pays());
    }

    /// BDR: o IR da declaração não está descontado (a marca continua), mas
    /// pagou nos 12 meses.
    #[test]
    fn a_bdr_that_paid_pays() {
        let s = from_history(&history(&[dec!(0.40); 3]), TaxOrigin::B3Other);
        assert!(s.has("tax_not_deducted"), "{:?}", s.marks);
        assert_eq!(payer(Some(&s)), Payer::Pays);
    }

    /// ETF de acumulação: nenhum provento, com o histórico lido.
    #[test]
    fn an_accumulating_etf_never_paid() {
        let s = from_history(&[], TaxOrigin::b3_etf(false));
        assert!(s.has("never_paid"), "{:?}", s.marks);
        assert_eq!(payer(Some(&s)), Payer::NeverPaid);
        assert!(!payer(Some(&s)).pays());
    }

    #[test]
    fn a_distributing_etf_pays() {
        let equity = from_history(&history(&[dec!(0.50); 5]), TaxOrigin::b3_etf(false));
        let fixed = from_history(&history(&[dec!(0.50); 5]), TaxOrigin::b3_etf(true));
        assert_eq!(payer(Some(&equity)), Payer::Pays);
        assert_eq!(payer(Some(&fixed)), Payer::Pays);
    }

    /// Sem cenário: o provento ainda não foi lido, ou o ativo não tem renda
    /// por cota (Tesouro, CDB, LCI, cripto). Não paga neste objetivo.
    #[test]
    fn without_a_scenario_it_is_unknown() {
        assert_eq!(payer(None), Payer::Unknown);
        assert!(!payer(None).pays());
    }

    /// O provedor não tem o papel e não há outra fonte: sem número.
    #[test]
    fn no_source_history_is_unknown() {
        let s = scenario(
            Sources {
                labeled: None,
                history: None,
                history_as_of: Some(TODAY),
            },
            TaxOrigin::UsEquity,
            TODAY,
        )
        .unwrap();
        assert!(s.has("no_source_history"), "{:?}", s.marks);
        assert_eq!(payer(Some(&s)), Payer::Unknown);
    }

    /// Conferência C-6: a B3 calada com o Yahoo pagando não é "parou": as
    /// fontes não fecham, a conta fica nos 12 meses (zero), e não dá para
    /// dizer se paga.
    #[test]
    fn a_silent_b3_disagreeing_with_the_history_is_unknown() {
        let long = history(&[dec!(1.00); 5]);
        let s = scenario(
            Sources {
                labeled: Some(&[]),
                history: Some(&long),
                history_as_of: Some(TODAY),
            },
            TaxOrigin::BrazilStock,
            TODAY,
        )
        .unwrap();
        assert!(
            s.has("sources_disagree") && !s.has("stopped"),
            "{:?}",
            s.marks
        );
        assert_eq!(payer(Some(&s)), Payer::Unknown);
    }

    /// As fontes discordam, mas a B3 tem pagamento nos 12 meses: paga.
    #[test]
    fn disagreeing_sources_with_a_payment_pay() {
        let labeled = [payout(mid(0), dec!(0.30))];
        let long = history(&[dec!(1.00); 5]);
        let s = scenario(
            Sources {
                labeled: Some(&labeled),
                history: Some(&long),
                history_as_of: Some(TODAY),
            },
            TaxOrigin::BrazilStock,
            TODAY,
        )
        .unwrap();
        assert!(s.has("sources_disagree"), "{:?}", s.marks);
        assert_eq!(payer(Some(&s)), Payer::Pays);
    }

    /// O Treasury americano paga por contrato; sem cupom nos 12 meses, é zero
    /// sem marca: não paga.
    #[test]
    fn a_us_treasury_pays_by_contract_and_zero_without_a_mark_stopped() {
        let coupons = contract(&[
            (date!(2027 - 02 - 15), dec!(20)),
            (date!(2027 - 08 - 15), dec!(20)),
        ]);
        assert_eq!(payer(Some(&coupons)), Payer::Pays);
        let none = contract(&[]);
        assert!(none.marks.is_empty());
        assert_eq!(payer(Some(&none)), Payer::Stopped);
    }

    fn any_mark() -> impl Strategy<Value = Mark> {
        prop_oneof![
            Just(Mark::NeverPaid),
            Just(Mark::Stopped),
            Just(Mark::InsufficientHistory),
            Just(Mark::NoSourceHistory),
            Just(Mark::HistoryPending),
            Just(Mark::TaxNotDeducted),
            Just(Mark::SourcesDisagree {
                yahoo: dec!(1),
                b3: dec!(0),
            }),
        ]
    }

    proptest! {
        /// Quem paga (`Pays` ou `Young`) pagou nos 12 meses: `u12 > 0`, com
        /// qualquer combinação de marcas.
        #[test]
        fn who_pays_paid_in_the_twelve_months(
            cents in 0u32..100_000,
            marks in proptest::collection::vec(any_mark(), 0..4),
        ) {
            let mut s = contract(&[]);
            s.unit_12m = Decimal::new(i64::from(cents), 2);
            s.marks = marks;
            let found = payer(Some(&s));
            if found.pays() {
                prop_assert!(s.unit_12m > Decimal::ZERO, "{found:?} com {s:?}");
            }
            if found == Payer::Pays {
                prop_assert!(!s.has("never_paid") && !s.has("stopped"));
            }
        }
    }
}
