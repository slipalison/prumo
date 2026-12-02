//! O histórico ano a ano: os indicadores de cada exercício que a CVM tem de
//! uma companhia (DFP desde 2010) e de cada ano de um FII (informes desde
//! 2016), com os indicadores de mercado na data do fim do ano.
//!
//! **De onde sai cada número** (as contas, as fórmulas e os limites estão em
//! `docs/fundamentos.md`, § "Histórico ano a ano"):
//!
//! - margem bruta, EBIT e líquida: DRE 3.03, 3.05 e o lucro dos controladores
//!   sobre a 3.01;
//! - ROIC: `EBIT × (1 − taxa efetiva) ÷ (patrimônio total + dívida líquida)`,
//!   com a taxa efetiva da própria DRE (`−3.08 ÷ 3.07`), nunca uma alíquota
//!   suposta; fora de 0 a 100% (crédito fiscal, prejuízo antes do imposto), sem
//!   número ([`Gap::TaxRateUndefined`]);
//! - payout: juros sobre capital próprio + dividendos da DVA sobre o lucro dos
//!   controladores;
//! - P/L, P/VP, EV/EBIT: o valor de mercado no último pregão até o fim do
//!   exercício (o fechamento real daquele dia × as ações daquele dia);
//! - dividend yield: os proventos por ação com data ex dentro do exercício
//!   sobre o mesmo fechamento.
//!
//! **As ações daquele dia.** O total de hoje (B3) dividido pelos fatores dos
//! desdobramentos, grupamentos e bonificações que vieram depois da data (os
//! eventos que o Yahoo registra, `price_splits`). Emissão, recompra e
//! cancelamento entre a data e hoje não entram: a resposta diz a base
//! (`shares_basis`).

use rust_decimal::Decimal;
use serde::Serialize;
use time::Date;

use super::company::{annual_by_year, not_for_holding, Raw};
use super::{Figure, FilingRef, Gap, Template};

/// Quantos dias antes do fim do ano o último pregão pode estar (feriado,
/// recesso de fim de ano, papel sem negócio).
pub const CLOSE_SLACK_DAYS: i64 = 10;

/// Os números de um exercício da companhia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnualFigures {
    pub period_start: Date,
    pub period_end: Date,
    /// O documento e a coluna de onde saiu.
    pub source: FilingRef,
    pub template: Template,
    pub revenue: Figure,
    /// Lucro dos controladores.
    pub net_income: Figure,
    pub equity_controlling: Figure,
    pub net_debt: Figure,
    pub ebit: Figure,
    /// Juros sobre capital próprio + dividendos do exercício (DVA).
    pub distributions: Figure,
    pub gross_margin: Figure,
    pub ebit_margin: Figure,
    pub net_margin: Figure,
    pub roe: Figure,
    pub roic: Figure,
    pub net_debt_to_ebitda: Figure,
    pub payout: Figure,
}

/// Um exercício da série; `figures: None` quando a CVM não tem o ano (um
/// buraco entre dois exercícios entregues).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnualRow {
    pub year: i32,
    pub figures: Option<AnnualFigures>,
}

/// A taxa efetiva do imposto sobre o lucro: `−IR ÷ resultado antes dos
/// tributos`, só de 0 a 1.
fn effective_tax(raw: &Raw) -> Figure {
    raw.income_tax.zip(raw.pretax_income, |tax, pretax| {
        if pretax <= Decimal::ZERO {
            return Figure::missing(Gap::TaxRateUndefined);
        }
        match (-tax).checked_div(pretax) {
            Some(rate) if (Decimal::ZERO..=Decimal::ONE).contains(&rate) => Figure::known(rate),
            _ => Figure::missing(Gap::TaxRateUndefined),
        }
    })
}

/// `EBIT × (1 − taxa efetiva) ÷ (patrimônio total + dívida bruta − caixa)`.
fn roic(raw: &Raw) -> Figure {
    let nopat = raw.ebit.zip(effective_tax(raw), |ebit, rate| {
        Figure::known(ebit * (Decimal::ONE - rate))
    });
    let capital = raw.equity.add(raw.gross_debt).sub(raw.cash);
    nopat.ratio(capital)
}

pub(super) fn annual_figures(raw: &Raw, source: FilingRef, holding: bool) -> AnnualFigures {
    let ebitda = raw.ebit.add(raw.depreciation);
    let net_debt = raw.gross_debt.sub(raw.cash);
    AnnualFigures {
        period_start: raw.start,
        period_end: raw.end,
        source,
        template: raw.template,
        revenue: raw.revenue,
        net_income: raw.net_income,
        equity_controlling: raw.equity_controlling,
        net_debt,
        ebit: raw.ebit,
        distributions: raw.distributions,
        gross_margin: not_for_holding(raw.gross_profit.ratio(raw.revenue), holding),
        ebit_margin: not_for_holding(raw.ebit.ratio(raw.revenue), holding),
        net_margin: not_for_holding(raw.net_income.ratio(raw.revenue), holding),
        roe: raw.net_income.ratio(raw.equity_controlling),
        roic: not_for_holding(roic(raw), holding),
        net_debt_to_ebitda: not_for_holding(net_debt.ratio(ebitda), holding),
        payout: raw.distributions.ratio(raw.net_income),
    }
}

/// Todos os exercícios que os documentos dão, do mais velho ao mais novo, sem
/// pular ano (o ano que falta vem com `figures: None`). A escolha de cada
/// exercício é a da série de cinco anos (o exercício entregue vence a coluna
/// de comparação do ano seguinte); `holding` é a classificação da companhia
/// (`CompanyMetrics::holding`), a mesma régua para a série inteira.
pub fn annual_history(filings: &[super::Filing], holding: bool) -> Vec<AnnualRow> {
    let by_year = annual_by_year(filings);
    let (Some(first), Some(last)) = (
        by_year.keys().next().copied(),
        by_year.keys().next_back().copied(),
    ) else {
        return Vec::new();
    };
    (first..=last)
        .map(|year| AnnualRow {
            year,
            figures: by_year
                .get(&year)
                .map(|(_, raw, source)| annual_figures(raw, *source, holding)),
        })
        .collect()
}

/// Com que ações o valor de mercado de um ano foi contado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SharesBasis {
    /// O total de hoje da B3, desfeitos os desdobramentos, grupamentos e
    /// bonificações depois da data.
    CurrentAdjustedBySplits,
    /// EUA: a contagem da capa do 10-K de cada exercício (a primeira depois do
    /// fim dele), desfeitos os desdobramentos entre o fim e a capa.
    CoverOfEachYear,
}

/// O produto dos fatores dos eventos (cotas novas por cota antiga) depois de
/// `date`: quanto uma ação daquele dia virou hoje.
pub fn split_factor_after(splits: &[(Date, Decimal)], date: Date) -> Decimal {
    splits
        .iter()
        .filter(|(when, factor)| *when > date && *factor > Decimal::ZERO)
        .map(|(_, factor)| *factor)
        .product()
}

/// O último fechamento em ou antes de `date`, até [`CLOSE_SLACK_DAYS`] antes.
pub fn close_on_or_before(closes: &[(Date, Decimal)], date: Date) -> Option<(Date, Decimal)> {
    closes
        .iter()
        .filter(|(day, close)| {
            *day <= date && (date - *day).whole_days() <= CLOSE_SLACK_DAYS && *close > Decimal::ZERO
        })
        .max_by_key(|(day, _)| *day)
        .copied()
}

/// Os proventos por ação com data ex de `start` a `end`, na base de ações do
/// dia `end` (o Yahoo informa na base de hoje: cada valor volta pelos fatores
/// depois de `end`). Só conta o período inteiro: sem provento conhecido de
/// antes de `start`, a série pode começar no meio dele
/// ([`Gap::InsufficientHistory`]).
pub fn dividends_in(
    dividends: &[(Date, Decimal)],
    splits: &[(Date, Decimal)],
    start: Date,
    end: Date,
) -> Figure {
    if !dividends.iter().any(|(ex, _)| *ex < start) {
        return Figure::missing(Gap::InsufficientHistory);
    }
    let sum: Decimal = dividends
        .iter()
        .filter(|(ex, _)| (start..=end).contains(ex))
        .map(|(_, amount)| *amount)
        .sum();
    Figure::known(
        (sum * split_factor_after(splits, end))
            .round_dp(8)
            .normalize(),
    )
}

/// Os indicadores de mercado de um exercício.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketYear {
    /// O pregão do fechamento usado.
    pub price_date: Option<Date>,
    pub price: Figure,
    pub shares: Figure,
    pub market_cap: Figure,
    pub price_to_earnings: Figure,
    pub price_to_book: Figure,
    pub dividend_yield: Figure,
    pub ev_to_ebit: Figure,
}

/// O que o mercado deu para um exercício: o fechamento real do último pregão
/// até o fim dele, as ações daquele dia e os proventos por ação do exercício
/// na mesma base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketInputs {
    pub close: Option<(Date, Decimal)>,
    pub shares: Option<Decimal>,
    pub dividends_per_share: Figure,
}

pub fn market_year(figures: &AnnualFigures, holding: bool, inputs: &MarketInputs) -> MarketYear {
    let price = inputs
        .close
        .map_or(Figure::missing(Gap::NoQuote), |(_, close)| {
            Figure::known(close)
        });
    let shares = inputs
        .shares
        .filter(|s| *s > Decimal::ZERO)
        .map_or(Figure::missing(Gap::NoShares), Figure::known);
    let market_cap = price.zip(shares, |p, s| {
        Figure::known((p * s).round_dp(2).normalize())
    });
    let ev = market_cap.add(figures.net_debt);
    MarketYear {
        price_date: inputs.close.map(|(day, _)| day),
        price,
        shares,
        market_cap,
        price_to_earnings: market_cap.ratio(figures.net_income),
        price_to_book: market_cap.ratio(figures.equity_controlling),
        dividend_yield: inputs.dividends_per_share.ratio(price),
        ev_to_ebit: not_for_holding(ev.ratio(figures.ebit), holding),
    }
}

/// O que se sabe de um ano de um FII nos informes da CVM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FundYearReport {
    pub year: i32,
    /// O informe mensal mais novo do ano.
    pub nav_reference_date: Option<Date>,
    pub net_assets: Option<Decimal>,
    pub shares: Option<Decimal>,
    /// O informe trimestral mais novo do ano.
    pub vacancy_reference_date: Option<Date>,
    pub vacancy: Option<Figure>,
}

/// Um ano de um FII.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FundYear {
    pub year: i32,
    pub nav_reference_date: Option<Date>,
    pub nav_per_share: Figure,
    pub price_date: Option<Date>,
    pub price: Figure,
    pub price_to_book: Figure,
    /// Proventos por cota com data ex no ano, na base de cotas do fim do ano.
    pub dividends_per_share: Figure,
    pub dividend_yield: Figure,
    pub vacancy_reference_date: Option<Date>,
    pub vacancy: Figure,
}

fn year_end(year: i32) -> Date {
    Date::from_calendar_date(year, time::Month::December, 31).unwrap_or(Date::MIN)
}

fn year_start(year: i32) -> Date {
    Date::from_calendar_date(year, time::Month::January, 1).unwrap_or(Date::MIN)
}

/// Os anos fechados de um FII (até `last_year`), do primeiro com informe ou
/// fechamento ao último, sem pular ano: P/VP com o fechamento real do último
/// pregão do ano sobre o valor patrimonial por cota do informe mensal mais
/// novo do ano; rendimento por cota e DY pelos proventos com data ex no ano.
pub fn fund_history(
    reports: &[FundYearReport],
    closes: &[(Date, Decimal)],
    splits: &[(Date, Decimal)],
    dividends: &[(Date, Decimal)],
    last_year: i32,
) -> Vec<FundYear> {
    let first_report = reports.iter().map(|r| r.year).min();
    let first_close = closes.iter().map(|(day, _)| day.year()).min();
    let Some(first) = [first_report, first_close].into_iter().flatten().min() else {
        return Vec::new();
    };
    (first..=last_year)
        .map(|year| {
            let report = reports.iter().find(|r| r.year == year);
            let net_assets = report
                .and_then(|r| r.net_assets)
                .map_or(Figure::missing(Gap::NoFiling), Figure::known);
            let shares = report.map_or(Figure::missing(Gap::NoFiling), |r| {
                r.shares
                    .filter(|s| *s > Decimal::ZERO)
                    .map_or(Figure::missing(Gap::NoShares), Figure::known)
            });
            let nav_per_share = net_assets.ratio(shares);
            let close = close_on_or_before(closes, year_end(year));
            let price = close.map_or(Figure::missing(Gap::NoQuote), |(_, c)| Figure::known(c));
            let dividends_per_share =
                dividends_in(dividends, splits, year_start(year), year_end(year));
            FundYear {
                year,
                nav_reference_date: report.and_then(|r| r.nav_reference_date),
                nav_per_share,
                price_date: close.map(|(day, _)| day),
                price,
                price_to_book: price.ratio(nav_per_share),
                dividend_yield: dividends_per_share.ratio(price),
                dividends_per_share,
                vacancy_reference_date: report.and_then(|r| r.vacancy_reference_date),
                vacancy: report
                    .and_then(|r| r.vacancy)
                    .unwrap_or(Figure::missing(Gap::NoQuarterlyReport)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::company::{Column, Filing, FilingKind, Line, Scope, Statement};
    use super::*;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn flow(
        statement: Statement,
        column: Column,
        year: i32,
        code: &str,
        desc: &str,
        value: Decimal,
    ) -> Line {
        Line {
            statement,
            column,
            period_start: Date::from_calendar_date(year, time::Month::January, 1).ok(),
            period_end: year_end(year),
            code: code.to_owned(),
            description: desc.to_owned(),
            value,
        }
    }

    fn balance(
        statement: Statement,
        column: Column,
        year: i32,
        code: &str,
        desc: &str,
        value: Decimal,
    ) -> Line {
        Line {
            statement,
            column,
            period_start: None,
            period_end: year_end(year),
            code: code.to_owned(),
            description: desc.to_owned(),
            value,
        }
    }

    /// Uma DFP fictícia: receita 1000, resultado bruto 400, EBIT 200, antes do
    /// IR 180, IR −45 (25%), lucro 135, D&A 50, PL 1000, dívida 300, caixa 100,
    /// JCP 20 e dividendos 34.
    fn dfp(year: i32, scale: Decimal) -> Filing {
        let c = Column::Current;
        let lines = vec![
            flow(
                Statement::Income,
                c,
                year,
                "3.01",
                "Receita de Venda de Bens e/ou Serviços",
                dec!(1000) * scale,
            ),
            flow(
                Statement::Income,
                c,
                year,
                "3.03",
                "Resultado Bruto",
                dec!(400) * scale,
            ),
            flow(
                Statement::Income,
                c,
                year,
                "3.05",
                "Resultado Antes do Resultado Financeiro e dos Tributos",
                dec!(200) * scale,
            ),
            flow(
                Statement::Income,
                c,
                year,
                "3.07",
                "Resultado Antes dos Tributos sobre o Lucro",
                dec!(180) * scale,
            ),
            flow(
                Statement::Income,
                c,
                year,
                "3.08",
                "Imposto de Renda e Contribuição Social sobre o Lucro",
                dec!(-45) * scale,
            ),
            flow(
                Statement::Income,
                c,
                year,
                "3.11",
                "Lucro/Prejuízo Consolidado do Período",
                dec!(135) * scale,
            ),
            flow(
                Statement::ValueAdded,
                c,
                year,
                "7.04.01",
                "Depreciação, Amortização e Exaustão",
                dec!(-50) * scale,
            ),
            flow(
                Statement::ValueAdded,
                c,
                year,
                "7.08.04.01",
                "Juros sobre o Capital Próprio",
                dec!(20) * scale,
            ),
            flow(
                Statement::ValueAdded,
                c,
                year,
                "7.08.04.02",
                "Dividendos",
                dec!(34) * scale,
            ),
            balance(
                Statement::Liabilities,
                c,
                year,
                "2.03",
                "Patrimônio Líquido Consolidado",
                dec!(1000) * scale,
            ),
            balance(
                Statement::Liabilities,
                c,
                year,
                "2.01.04",
                "Empréstimos e Financiamentos",
                dec!(100) * scale,
            ),
            balance(
                Statement::Liabilities,
                c,
                year,
                "2.02.01",
                "Empréstimos e Financiamentos",
                dec!(200) * scale,
            ),
            balance(
                Statement::Assets,
                c,
                year,
                "1.01.01",
                "Caixa e Equivalentes de Caixa",
                dec!(100) * scale,
            ),
            balance(
                Statement::Assets,
                c,
                year,
                "1.01.02",
                "Aplicações Financeiras",
                dec!(0),
            ),
        ];
        Filing {
            cvm_code: 99901,
            kind: FilingKind::Annual,
            reference_date: year_end(year),
            version: 1,
            scope: Scope::Consolidated,
            company_name: "INDUSTRIA FICTICIA SA".into(),
            lines,
        }
    }

    #[test]
    fn every_ratio_of_a_year() {
        let rows = annual_history(&[dfp(2024, Decimal::ONE)], false);
        assert_eq!(rows.len(), 1);
        let f = rows[0].figures.as_ref().unwrap();
        assert_eq!(f.gross_margin.value(), Some(dec!(0.4)));
        assert_eq!(f.ebit_margin.value(), Some(dec!(0.2)));
        assert_eq!(f.net_margin.value(), Some(dec!(0.135)));
        assert_eq!(f.roe.value(), Some(dec!(0.135)));
        // 200 × (1 − 0,25) = 150 sobre 1000 + 300 − 100 = 1200.
        assert_eq!(f.roic.value(), Some(dec!(0.125)));
        // 200 de dívida líquida sobre EBITDA 250.
        assert_eq!(f.net_debt_to_ebitda.value(), Some(dec!(0.8)));
        // 54 de proventos sobre 135 de lucro.
        assert_eq!(f.payout.value(), Some(dec!(0.4)));
        assert_eq!(f.distributions.value(), Some(dec!(54)));
    }

    #[test]
    fn a_missing_year_between_two_filings_is_a_hole() {
        let rows = annual_history(&[dfp(2021, Decimal::ONE), dfp(2023, Decimal::ONE)], false);
        assert_eq!(
            rows.iter().map(|r| r.year).collect::<Vec<_>>(),
            vec![2021, 2022, 2023]
        );
        assert!(rows[1].figures.is_none());
        assert!(annual_history(&[], false).is_empty());
    }

    #[test]
    fn a_holding_has_no_margins_roic_or_ev() {
        let rows = annual_history(&[dfp(2024, Decimal::ONE)], true);
        let f = rows[0].figures.as_ref().unwrap();
        for figure in [
            f.gross_margin,
            f.ebit_margin,
            f.net_margin,
            f.roic,
            f.net_debt_to_ebitda,
        ] {
            assert_eq!(figure.gap(), Some(Gap::Holding));
        }
        // ROE e payout valem para holding.
        assert_eq!(f.roe.value(), Some(dec!(0.135)));
        assert_eq!(f.payout.value(), Some(dec!(0.4)));
        let m = market_year(
            f,
            true,
            &MarketInputs {
                close: Some((date!(2024 - 12 - 30), dec!(10))),
                shares: Some(dec!(100)),
                dividends_per_share: Figure::known(dec!(0.5)),
            },
        );
        assert_eq!(m.ev_to_ebit.gap(), Some(Gap::Holding));
        assert_eq!(m.price_to_earnings.value(), Some(dec!(7.407407)));
    }

    fn with_tax(pretax: Decimal, tax: Decimal) -> Figure {
        let mut filing = dfp(2024, Decimal::ONE);
        for line in &mut filing.lines {
            if line.code == "3.07" {
                line.value = pretax;
            }
            if line.code == "3.08" {
                line.value = tax;
            }
        }
        annual_history(&[filing], false)[0]
            .figures
            .as_ref()
            .unwrap()
            .roic
    }

    #[test]
    fn roic_needs_an_effective_tax_rate_between_zero_and_one() {
        // Crédito fiscal (IR positivo) e prejuízo antes do IR: sem taxa.
        assert_eq!(
            with_tax(dec!(180), dec!(10)).gap(),
            Some(Gap::TaxRateUndefined)
        );
        assert_eq!(
            with_tax(dec!(-5), dec!(-1)).gap(),
            Some(Gap::TaxRateUndefined)
        );
        assert_eq!(
            with_tax(dec!(180), dec!(-200)).gap(),
            Some(Gap::TaxRateUndefined)
        );
        // Sem imposto: o EBIT inteiro.
        assert_eq!(with_tax(dec!(180), dec!(0)).value(), Some(dec!(0.166667)));
    }

    #[test]
    fn a_split_filed_as_zeros_is_not_a_zero_payout() {
        let mut filing = dfp(2024, Decimal::ONE);
        for line in &mut filing.lines {
            if line.code.starts_with("7.08.04") {
                line.value = Decimal::ZERO;
            }
        }
        let f = annual_history(&[filing], false);
        let f = f[0].figures.as_ref().unwrap();
        assert_eq!(f.payout.gap(), Some(Gap::NotReported));
        // Com prejuízo, zero de proventos é zero: o payout fica sem base.
        let mut loss = dfp(2024, Decimal::ONE);
        for line in &mut loss.lines {
            if line.code.starts_with("7.08.04") {
                line.value = Decimal::ZERO;
            }
            if line.code == "3.11" {
                line.value = dec!(-10);
            }
        }
        let f = annual_history(&[loss], false);
        assert_eq!(
            f[0].figures.as_ref().unwrap().payout.gap(),
            Some(Gap::NonPositiveBase)
        );
        let mut no_dva = dfp(2024, Decimal::ONE);
        no_dva.lines.retain(|l| !l.code.starts_with("7.08.04"));
        let f = annual_history(&[no_dva], false);
        assert_eq!(
            f[0].figures.as_ref().unwrap().payout.gap(),
            Some(Gap::NotReported)
        );
    }

    #[test]
    fn market_multiples_at_the_year_end() {
        let rows = annual_history(&[dfp(2024, Decimal::ONE)], false);
        let f = rows[0].figures.as_ref().unwrap();
        let m = market_year(
            f,
            false,
            &MarketInputs {
                close: Some((date!(2024 - 12 - 30), dec!(27))),
                shares: Some(dec!(10)),
                dividends_per_share: Figure::known(dec!(1.35)),
            },
        );
        assert_eq!(m.market_cap.value(), Some(dec!(270)));
        assert_eq!(m.price_to_earnings.value(), Some(dec!(2)));
        assert_eq!(m.price_to_book.value(), Some(dec!(0.27)));
        assert_eq!(m.dividend_yield.value(), Some(dec!(0.05)));
        // (270 + 200) ÷ 200.
        assert_eq!(m.ev_to_ebit.value(), Some(dec!(2.35)));
        let none = market_year(
            f,
            false,
            &MarketInputs {
                close: None,
                shares: None,
                dividends_per_share: Figure::missing(Gap::InsufficientHistory),
            },
        );
        assert_eq!(none.price.gap(), Some(Gap::NoQuote));
        assert_eq!(none.price_to_earnings.gap(), Some(Gap::NoQuote));
        assert_eq!(none.dividend_yield.gap(), Some(Gap::InsufficientHistory));
    }

    #[test]
    fn the_close_is_the_last_session_up_to_ten_days_before() {
        let closes = vec![
            (date!(2024 - 12 - 18), dec!(9)),
            (date!(2024 - 12 - 27), dec!(10)),
            (date!(2025 - 01 - 02), dec!(11)),
        ];
        assert_eq!(
            close_on_or_before(&closes, date!(2024 - 12 - 31)),
            Some((date!(2024 - 12 - 27), dec!(10)))
        );
        assert_eq!(close_on_or_before(&closes, date!(2024 - 12 - 17)), None);
        assert_eq!(
            close_on_or_before(&closes[..1], date!(2024 - 12 - 31)),
            None
        );
    }

    #[test]
    fn dividends_come_back_to_the_share_basis_of_the_year_end() {
        // 1 por ação na base de hoje; um desdobramento de 2 por 1 em 2025.
        let splits = vec![(date!(2025 - 06 - 01), dec!(2))];
        let dividends = vec![
            (date!(2023 - 05 - 10), dec!(0.5)),
            (date!(2024 - 05 - 10), dec!(0.6)),
            (date!(2024 - 11 - 10), dec!(0.4)),
        ];
        let y2024 = dividends_in(
            &dividends,
            &splits,
            date!(2024 - 01 - 01),
            date!(2024 - 12 - 31),
        );
        assert_eq!(y2024.value(), Some(dec!(2)));
        // Sem provento de antes do começo do ano: a série pode começar no meio.
        let y2023 = dividends_in(
            &dividends,
            &splits,
            date!(2023 - 01 - 01),
            date!(2023 - 12 - 31),
        );
        assert_eq!(y2023.gap(), Some(Gap::InsufficientHistory));
        assert_eq!(
            split_factor_after(&splits, date!(2025 - 06 - 01)),
            Decimal::ONE
        );
        assert_eq!(split_factor_after(&splits, date!(2024 - 12 - 31)), dec!(2));
    }

    #[test]
    fn the_years_of_a_fund() {
        let reports = vec![
            FundYearReport {
                year: 2023,
                nav_reference_date: Some(date!(2023 - 12 - 01)),
                net_assets: Some(dec!(1000000)),
                shares: Some(dec!(10000)),
                vacancy_reference_date: Some(date!(2023 - 12 - 31)),
                vacancy: Some(Figure::known(dec!(0.05))),
            },
            FundYearReport {
                year: 2025,
                nav_reference_date: Some(date!(2025 - 12 - 01)),
                net_assets: Some(dec!(990000)),
                shares: Some(dec!(0)),
                vacancy_reference_date: None,
                vacancy: None,
            },
        ];
        let closes = vec![
            (date!(2023 - 12 - 28), dec!(90)),
            (date!(2024 - 12 - 30), dec!(85)),
        ];
        let dividends = vec![
            (date!(2022 - 12 - 15), dec!(0.8)),
            (date!(2023 - 03 - 15), dec!(0.8)),
            (date!(2023 - 09 - 15), dec!(0.7)),
            (date!(2024 - 06 - 15), dec!(0.85)),
        ];
        let years = fund_history(&reports, &closes, &[], &dividends, 2025);
        assert_eq!(
            years.iter().map(|y| y.year).collect::<Vec<_>>(),
            vec![2023, 2024, 2025]
        );
        let y = &years[0];
        assert_eq!(y.nav_per_share.value(), Some(dec!(100)));
        assert_eq!(y.price_to_book.value(), Some(dec!(0.9)));
        assert_eq!(y.dividends_per_share.value(), Some(dec!(1.5)));
        assert_eq!(y.dividend_yield.value(), Some(dec!(0.016667)));
        assert_eq!(y.vacancy.value(), Some(dec!(0.05)));
        // 2024: sem informe guardado, com fechamento e provento.
        assert_eq!(years[1].nav_per_share.gap(), Some(Gap::NoFiling));
        assert_eq!(years[1].price_to_book.gap(), Some(Gap::NoFiling));
        assert_eq!(years[1].dividend_yield.value(), Some(dec!(0.01)));
        assert_eq!(years[1].vacancy.gap(), Some(Gap::NoQuarterlyReport));
        // 2025: cotas zero, sem fechamento.
        assert_eq!(years[2].nav_per_share.gap(), Some(Gap::NoShares));
        assert_eq!(years[2].price.gap(), Some(Gap::NoQuote));
        assert!(fund_history(&[], &[], &[], &[], 2025).is_empty());
    }

    proptest! {
        #[test]
        fn the_ratios_do_not_depend_on_the_scale(scale in 1i64..1_000_000) {
            let a = annual_history(&[dfp(2024, Decimal::ONE)], false);
            let b = annual_history(&[dfp(2024, Decimal::from(scale))], false);
            let (a, b) = (a[0].figures.as_ref().unwrap(), b[0].figures.as_ref().unwrap());
            prop_assert_eq!(a.roic, b.roic);
            prop_assert_eq!(a.payout, b.payout);
            prop_assert_eq!(a.gross_margin, b.gross_margin);
        }

        #[test]
        fn a_split_keeps_the_market_cap(factor in 2i64..10, price in 1i64..1000, shares in 1i64..1_000_000) {
            // O valor de mercado com as ações de hoje desfeitas pelo fator é o
            // mesmo que com as ações daquele dia.
            let splits = vec![(date!(2025 - 01 - 10), Decimal::from(factor))];
            let today = Decimal::from(shares * factor);
            let then = today / split_factor_after(&splits, date!(2024 - 12 - 31));
            prop_assert_eq!(then, Decimal::from(shares));
            prop_assert_eq!(Decimal::from(price) * then, Decimal::from(price * shares));
        }
    }
}
