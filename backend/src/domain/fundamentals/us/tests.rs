//! Testes com fatos feitos à mão no formato da `companyfacts` da SEC (nada de
//! empresa real: números redondos, para a conta caber de cabeça).

use super::*;
use rust_decimal_macros::dec;
use time::macros::date;

fn fact(
    concept: &str,
    unit: &str,
    start: Option<Date>,
    end: Date,
    value: Decimal,
    form: &str,
    filed: Date,
) -> UsFact {
    UsFact {
        concept: concept.to_owned(),
        unit: unit.to_owned(),
        start,
        end,
        value,
        form: form.to_owned(),
        filed,
        accession: format!("0000000000-{}-{:06}", filed.year() % 100, filed.ordinal()),
    }
}

fn flow(concept: &str, start: Date, end: Date, value: Decimal, form: &str, filed: Date) -> UsFact {
    fact(
        &format!("us-gaap:{concept}"),
        "USD",
        Some(start),
        end,
        value,
        form,
        filed,
    )
}

fn balance(concept: &str, end: Date, value: Decimal, form: &str, filed: Date) -> UsFact {
    fact(
        &format!("us-gaap:{concept}"),
        "USD",
        None,
        end,
        value,
        form,
        filed,
    )
}

fn filer(sic: &str, form: &str) -> UsFiler {
    UsFiler {
        cik: 1,
        name: "Exemplo Corp".into(),
        sic: Some(sic.into()),
        sic_description: None,
        fiscal_year_end: Some("1231".into()),
        tickers: vec!["XMPL".into()],
        annual_form: Some(form.into()),
    }
}

/// Uma empresa de calendário com três exercícios (2023 a 2025), todas as contas.
fn calendar_company() -> Vec<UsFact> {
    let mut out = Vec::new();
    for (i, year) in (2021..=2025).enumerate() {
        let start = Date::from_calendar_date(year, time::Month::January, 1).unwrap();
        let end = Date::from_calendar_date(year, time::Month::December, 31).unwrap();
        let filed = Date::from_calendar_date(year + 1, time::Month::February, 20).unwrap();
        let k = Decimal::from(i as u32 + 1);
        out.push(flow("Revenues", start, end, dec!(1000) * k, "10-K", filed));
        out.push(flow(
            "GrossProfit",
            start,
            end,
            dec!(400) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "OperatingIncomeLoss",
            start,
            end,
            dec!(200) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "DepreciationDepletionAndAmortization",
            start,
            end,
            dec!(50) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
            start,
            end,
            dec!(180) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "IncomeTaxExpenseBenefit",
            start,
            end,
            dec!(30) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "NetIncomeLoss",
            start,
            end,
            dec!(150) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "NetCashProvidedByUsedInOperatingActivities",
            start,
            end,
            dec!(220) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "PaymentsToAcquirePropertyPlantAndEquipment",
            start,
            end,
            dec!(70) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "PaymentsOfDividends",
            start,
            end,
            dec!(60) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "PaymentsForRepurchaseOfCommonStock",
            start,
            end,
            dec!(40) * k,
            "10-K",
            filed,
        ));
        out.push(flow(
            "ProceedsFromIssuanceOfCommonStock",
            start,
            end,
            dec!(10) * k,
            "10-K",
            filed,
        ));
        out.push(balance(
            "StockholdersEquity",
            end,
            dec!(1000) * k,
            "10-K",
            filed,
        ));
        out.push(balance(
            "LongTermDebtNoncurrent",
            end,
            dec!(300),
            "10-K",
            filed,
        ));
        out.push(balance("LongTermDebtCurrent", end, dec!(50), "10-K", filed));
        out.push(balance(
            "CashAndCashEquivalentsAtCarryingValue",
            end,
            dec!(100),
            "10-K",
            filed,
        ));
        out.push(balance(
            "ShortTermInvestments",
            end,
            dec!(50),
            "10-K",
            filed,
        ));
        out.push(fact(
            "dei:EntityCommonStockSharesOutstanding",
            "shares",
            None,
            Date::from_calendar_date(year + 1, time::Month::February, 10).unwrap(),
            dec!(100),
            "10-K",
            filed,
        ));
    }
    out
}

#[test]
fn the_latest_filing_wins_for_the_same_period() {
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 12 - 31);
    let facts = latest_facts(vec![
        flow(
            "Revenues",
            start,
            end,
            dec!(100),
            "10-K",
            date!(2025 - 02 - 20),
        ),
        // O 10-K seguinte repete o ano, reapresentado.
        flow(
            "Revenues",
            start,
            end,
            dec!(90),
            "10-K",
            date!(2026 - 02 - 20),
        ),
        // Um arquivo velho que chega depois na lista não desfaz.
        flow(
            "Revenues",
            start,
            end,
            dec!(100),
            "10-K",
            date!(2025 - 02 - 20),
        ),
    ]);
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].value, dec!(90));
}

#[test]
fn a_calendar_company_gets_the_b3_figures() {
    let facts = Facts::new(calendar_company());
    let company = us_company(&filer("3571", "10-K"), &facts, "XMPL", &[], None).unwrap();
    let m = &company.metrics;
    assert_eq!(m.years.len(), 5);
    let last = m.years[4].figures.as_ref().unwrap();
    assert_eq!(last.revenue.value(), Some(dec!(5000)));
    assert_eq!(last.net_income.value(), Some(dec!(750)));
    // ROE = 750 / 5000.
    assert_eq!(last.roe.value(), Some(dec!(0.15)));
    // Dívida 350 − caixa 150 = 200; EBITDA = 1000 + 250.
    assert_eq!(last.net_debt.value(), Some(dec!(200)));
    assert_eq!(last.net_debt_to_ebitda.value(), Some(dec!(0.16)));
    // Sem trimestre, os 12 meses são o exercício.
    let trailing = m.trailing.as_ref().unwrap();
    assert_eq!(trailing.period_end, date!(2025 - 12 - 31));
    assert_eq!(m.earnings_per_share.value(), Some(dec!(7.5)));
    assert_eq!(m.book_value_per_share.value(), Some(dec!(50)));
    assert_eq!(m.profitable_years.positive, 5);
    // (5000/1000)^(1/4) − 1.
    assert_eq!(m.revenue_cagr.value(), Some(dec!(0.495349)));
    assert_eq!(company.currency, "USD");
    // A taxa efetiva vem da DRE: 30/180 com o sinal da CVM; ROIC sai.
    let row = company.history.last().unwrap().0.figures.as_ref().unwrap();
    assert!(row.roic.value().is_some());
    assert_eq!(row.payout.value(), Some(dec!(0.4)));
}

#[test]
fn free_cash_flow_buybacks_and_shareholder_yield() {
    let facts = Facts::new(calendar_company());
    let company = us_company(&filer("3571", "10-K"), &facts, "XMPL", &[], None).unwrap();
    let extra = company.trailing.as_ref().unwrap();
    // 1100 − 350.
    assert_eq!(extra.free_cash_flow.value(), Some(dec!(750)));
    // Recompra 200 − emissão 50.
    assert_eq!(extra.net_buyback.value(), Some(dec!(150)));
    assert!(extra.stock_issued_reported);
    let market = us_market(
        &company,
        &UsMarketInputs {
            price: Some(dec!(150)),
            price_currency: Some("USD"),
            usd_brl: Some(dec!(5)),
            dividends: Some(&[(date!(2026 - 03 - 01), dec!(3))]),
            today: date!(2026 - 06 - 30),
        },
    );
    // 150 × 100 ações.
    assert_eq!(market.market_cap.value(), Some(dec!(15000)));
    assert_eq!(market.market_cap_brl.value(), Some(dec!(75000)));
    // (300 dividendos + 150 recompra líquida) ÷ 15000.
    assert_eq!(market.shareholder_yield.value(), Some(dec!(0.03)));
    assert_eq!(market.buyback_yield.value(), Some(dec!(0.01)));
    assert_eq!(market.fcf_yield.value(), Some(dec!(0.05)));
    assert_eq!(market.price_to_earnings.value(), Some(dec!(20)));
    assert_eq!(market.dividend_yield.value(), Some(dec!(0.02)));
    // (15000 + 200) ÷ 1000.
    assert_eq!(market.ev_to_ebit.value(), Some(dec!(15.2)));
    assert_eq!(market.price_to_ffo.gap(), Some(Gap::NotReported));
}

#[test]
fn without_the_issuance_fact_the_net_buyback_is_the_gross_and_says_so() {
    let facts: Vec<UsFact> = calendar_company()
        .into_iter()
        .filter(|f| !f.concept.ends_with("ProceedsFromIssuanceOfCommonStock"))
        .collect();
    let company = us_company(
        &filer("3571", "10-K"),
        &Facts::new(facts),
        "XMPL",
        &[],
        None,
    )
    .unwrap();
    let extra = company.trailing.unwrap();
    assert_eq!(extra.net_buyback.value(), Some(dec!(200)));
    assert!(!extra.stock_issued_reported);
}

/// Um exercício de 52/53 semanas que fecha em setembro, com os trimestres
/// do 10-Q (3 meses e o acumulado) e o 4º só pelo exercício.
fn september_company() -> Vec<UsFact> {
    let fy_start = date!(2024 - 09 - 29);
    let fy_end = date!(2025 - 09 - 27);
    let prior_start = date!(2023 - 10 - 01);
    let prior_end = date!(2024 - 09 - 28);
    let q = [
        (date!(2024 - 09 - 29), date!(2024 - 12 - 28), dec!(30)),
        (date!(2024 - 12 - 29), date!(2025 - 03 - 29), dec!(20)),
        (date!(2025 - 03 - 30), date!(2025 - 06 - 28), dec!(25)),
    ];
    let next_q1 = (date!(2025 - 09 - 28), date!(2025 - 12 - 27), dec!(40));
    let mut out = vec![
        flow(
            "NetIncomeLoss",
            prior_start,
            prior_end,
            dec!(90),
            "10-K",
            date!(2024 - 11 - 01),
        ),
        flow(
            "NetIncomeLoss",
            fy_start,
            fy_end,
            dec!(100),
            "10-K",
            date!(2025 - 10 - 31),
        ),
        flow(
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            fy_start,
            fy_end,
            dec!(400),
            "10-K",
            date!(2025 - 10 - 31),
        ),
        // O acumulado de 9 meses do 3º 10-Q.
        flow(
            "NetIncomeLoss",
            fy_start,
            date!(2025 - 06 - 28),
            dec!(75),
            "10-Q",
            date!(2025 - 08 - 01),
        ),
        flow(
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            fy_start,
            date!(2025 - 06 - 28),
            dec!(300),
            "10-Q",
            date!(2025 - 08 - 01),
        ),
        // O caixa operacional só vem acumulado (o 10-Q não traz o trimestre).
        flow(
            "NetCashProvidedByUsedInOperatingActivities",
            fy_start,
            date!(2024 - 12 - 28),
            dec!(10),
            "10-Q",
            date!(2025 - 01 - 31),
        ),
        flow(
            "NetCashProvidedByUsedInOperatingActivities",
            fy_start,
            date!(2025 - 03 - 29),
            dec!(25),
            "10-Q",
            date!(2025 - 05 - 02),
        ),
        flow(
            "NetCashProvidedByUsedInOperatingActivities",
            fy_start,
            date!(2025 - 06 - 28),
            dec!(45),
            "10-Q",
            date!(2025 - 08 - 01),
        ),
        flow(
            "NetCashProvidedByUsedInOperatingActivities",
            fy_start,
            fy_end,
            dec!(70),
            "10-K",
            date!(2025 - 10 - 31),
        ),
        flow(
            "NetCashProvidedByUsedInOperatingActivities",
            next_q1.0,
            next_q1.1,
            dec!(12),
            "10-Q",
            date!(2026 - 01 - 30),
        ),
        balance(
            "StockholdersEquity",
            date!(2025 - 12 - 27),
            dec!(500),
            "10-Q",
            date!(2026 - 01 - 30),
        ),
        balance(
            "StockholdersEquity",
            fy_end,
            dec!(480),
            "10-K",
            date!(2025 - 10 - 31),
        ),
    ];
    for (start, end, value) in q {
        out.push(flow(
            "NetIncomeLoss",
            start,
            end,
            value,
            "10-Q",
            end + time::Duration::days(33),
        ));
        out.push(flow(
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            start,
            end,
            value * dec!(4),
            "10-Q",
            end + time::Duration::days(33),
        ));
    }
    out.push(flow(
        "NetIncomeLoss",
        next_q1.0,
        next_q1.1,
        next_q1.2,
        "10-Q",
        date!(2026 - 01 - 30),
    ));
    out.push(flow(
        "RevenueFromContractWithCustomerExcludingAssessedTax",
        next_q1.0,
        next_q1.1,
        dec!(160),
        "10-Q",
        date!(2026 - 01 - 30),
    ));
    // O 1º trimestre do ano anterior, repetido como comparação no 10-Q novo.
    out.push(flow(
        "NetIncomeLoss",
        date!(2024 - 09 - 29),
        date!(2024 - 12 - 28),
        dec!(30),
        "10-Q",
        date!(2026 - 01 - 30),
    ));
    out
}

#[test]
fn a_fiscal_year_that_ends_in_september_uses_the_periods_of_the_facts() {
    let facts = Facts::new(september_company());
    assert_eq!(
        facts.fiscal_years(),
        vec![
            (date!(2023 - 10 - 01), date!(2024 - 09 - 28)),
            (date!(2024 - 09 - 29), date!(2025 - 09 - 27))
        ]
    );
    let quarters = facts.quarters();
    // Q1 a Q3 do 10-Q, o Q4 pelo exercício, e o Q1 do ano novo.
    assert_eq!(quarters.len(), 5);
    assert_eq!(quarters[3], (date!(2025 - 06 - 29), date!(2025 - 09 - 27)));
    let company = us_company(&filer("3571", "10-K"), &facts, "XMPL", &[], None).unwrap();
    let results = &company.quarters;
    let q4 = &results.quarters[3];
    assert_eq!(q4.fiscal_quarter, 4);
    // 100 − 75.
    assert_eq!(q4.net_income.value(), Some(dec!(25)));
    assert_eq!(q4.method, QuarterMethod::AnnualLessNineMonths);
    let q1 = results.quarters.last().unwrap();
    assert_eq!(q1.fiscal_quarter, 1);
    assert_eq!(q1.method, QuarterMethod::Reported);
    // Contra o mesmo trimestre de um ano antes: 40 contra 30.
    let year_ago = results.year_ago.unwrap();
    assert_eq!(year_ago.net_income.percent(), Some(dec!(0.333333)));
    // Os 12 meses: 20 + 25 + 25 + 40 (os quatro trimestres certos).
    let trailing = company.metrics.trailing.as_ref().unwrap();
    assert_eq!(trailing.net_income.value(), Some(dec!(110)));
    assert_eq!(trailing.period_start, date!(2024 - 12 - 29));
    assert_eq!(trailing.period_end, date!(2025 - 12 - 27));
    // O caixa do trimestre sai da diferença dos acumulados: 15 + 20 + 25 + 12.
    assert_eq!(trailing.operating_cash_flow.value(), Some(dec!(72)));
    assert_eq!(trailing.equity_controlling.value(), Some(dec!(500)));
    // O exercício é o ano do fim.
    assert_eq!(company.metrics.years.last().unwrap().year, 2025);
}

#[test]
fn a_year_that_ends_in_the_first_week_of_january_belongs_to_the_year_before() {
    assert_eq!(fiscal_year_of(date!(2021 - 01 - 02)), 2020);
    assert_eq!(fiscal_year_of(date!(2025 - 01 - 31)), 2025);
    assert_eq!(fiscal_year_of(date!(2025 - 09 - 27)), 2025);
}

#[test]
fn an_ifrs_issuer_keeps_its_currency_and_has_no_per_share_figures() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2025 - 12 - 31);
    let filed = date!(2026 - 04 - 01);
    let ifrs = |concept: &str, start: Option<Date>, value: Decimal| {
        fact(
            &format!("ifrs-full:{concept}"),
            "EUR",
            start,
            end,
            value,
            "20-F",
            filed,
        )
    };
    let facts = Facts::new(vec![
        ifrs("Revenue", Some(start), dec!(800)),
        ifrs("ProfitLossFromOperatingActivities", Some(start), dec!(160)),
        ifrs(
            "ProfitLossAttributableToOwnersOfParent",
            Some(start),
            dec!(100),
        ),
        ifrs(
            "IncomeTaxExpenseContinuingOperations",
            Some(start),
            dec!(25),
        ),
        ifrs("ProfitLossBeforeTax", Some(start), dec!(125)),
        ifrs("EquityAttributableToOwnersOfParent", None, dec!(400)),
        ifrs("Equity", None, dec!(420)),
        ifrs("CashAndCashEquivalents", None, dec!(50)),
        ifrs("NoncurrentPortionOfNoncurrentBorrowings", None, dec!(150)),
        fact(
            "dei:EntityCommonStockSharesOutstanding",
            "shares",
            None,
            date!(2026 - 03 - 01),
            dec!(10),
            "20-F",
            filed,
        ),
    ]);
    assert_eq!(facts.currency, "EUR");
    let company = us_company(&filer("2834", "20-F"), &facts, "XMPL", &[], None).unwrap();
    let t = company.metrics.trailing.as_ref().unwrap();
    assert_eq!(t.revenue.value(), Some(dec!(800)));
    assert_eq!(t.roe.value(), Some(dec!(0.25)));
    assert_eq!(t.net_margin.value(), Some(dec!(0.125)));
    assert_eq!(t.gross_debt.value(), Some(dec!(150)));
    // ADR: a razão ADR/ação não está na SEC; nada por ação.
    assert_eq!(
        company.metrics.earnings_per_share.gap(),
        Some(Gap::ForeignIssuer)
    );
    assert_eq!(company.metrics.shares, None);
    let market = us_market(
        &company,
        &UsMarketInputs {
            price: Some(dec!(30)),
            price_currency: Some("USD"),
            usd_brl: Some(dec!(5)),
            dividends: None,
            today: date!(2026 - 06 - 30),
        },
    );
    assert_eq!(market.market_cap.gap(), Some(Gap::ForeignIssuer));
    assert_eq!(market.price_to_earnings.gap(), Some(Gap::ForeignIssuer));
}

#[test]
fn several_listed_classes_leave_the_market_figures_without_a_number() {
    let mut f = filer("6331", "10-K");
    f.tickers = vec!["XMPL-A".into(), "XMPL-B".into(), "XMPL-PC".into()];
    assert_eq!(f.other_classes("XMPL.B"), vec!["XMPL-A".to_owned()]);
    let company = us_company(&f, &Facts::new(calendar_company()), "XMPL-B", &[], None).unwrap();
    assert_eq!(company.shares.gap, Some(Gap::ShareClasses));
    assert_eq!(
        company.metrics.earnings_per_share.gap(),
        Some(Gap::ShareClasses)
    );
    // Seguradora: os mesmos "não se aplica" da CVM.
    let t = company.metrics.trailing.as_ref().unwrap();
    assert_eq!(t.revenue.gap(), Some(Gap::FinancialTemplate));
    assert_eq!(t.roe.value(), Some(dec!(0.15)));
    // Só a preferencial ao lado não é outra classe.
    let mut g = filer("3571", "10-K");
    g.tickers = vec!["XMPL".into(), "XMPL-PA".into(), "XMPL-WT".into()];
    assert!(g.other_classes("XMPL").is_empty());
}

#[test]
fn a_split_after_the_cover_date_is_applied_to_the_share_count() {
    let facts = Facts::new(calendar_company());
    // Desdobramento 4:1 em 2026-05-01, depois da capa de 2026-02-10.
    let splits = [(date!(2026 - 05 - 01), dec!(4))];
    let company = us_company(&filer("3571", "10-K"), &facts, "XMPL", &splits, None).unwrap();
    assert_eq!(
        company.shares.reported,
        Some((dec!(100), date!(2026 - 02 - 10)))
    );
    assert_eq!(company.shares.current, Some(dec!(400)));
    assert_eq!(
        company.metrics.earnings_per_share.value(),
        Some(dec!(1.875))
    );
    // No fim de 2024, a capa do 10-K de 2024 (fev/2025), sem desdobramento no meio.
    assert_eq!(
        shares_at_year_end(&facts, date!(2024 - 12 - 31), &splits),
        Some(dec!(100))
    );
    // Um desdobramento entre o fim do ano e a capa é desfeito.
    let between = [(date!(2025 - 01 - 15), dec!(2))];
    assert_eq!(
        shares_at_year_end(&facts, date!(2024 - 12 - 31), &between),
        Some(dec!(50))
    );
}

/// Um REIT com o lucro dos ordinários, D&A, impairment e ganho na venda.
fn reit_facts(with_reported: bool) -> Vec<UsFact> {
    let start = date!(2025 - 01 - 01);
    let end = date!(2025 - 12 - 31);
    let filed = date!(2026 - 02 - 25);
    let mut out = vec![
        flow("NetIncomeLoss", start, end, dec!(110), "10-K", filed),
        flow(
            "NetIncomeLossAvailableToCommonStockholdersBasic",
            start,
            end,
            dec!(100),
            "10-K",
            filed,
        ),
        flow(
            "DepreciationDepletionAndAmortization",
            start,
            end,
            dec!(250),
            "10-K",
            filed,
        ),
        flow(
            "ImpairmentOfRealEstate",
            start,
            end,
            dec!(30),
            "10-K",
            filed,
        ),
        flow(
            "GainLossOnSaleOfProperties",
            start,
            end,
            dec!(20),
            "10-K",
            filed,
        ),
        flow(
            "PaymentsOfDividendsCommonStock",
            start,
            end,
            dec!(270),
            "10-K",
            filed,
        ),
        flow("Revenues", start, end, dec!(600), "10-K", filed),
        fact(
            "us-gaap:WeightedAverageNumberOfDilutedSharesOutstanding",
            "shares",
            Some(start),
            end,
            dec!(90),
            "10-K",
            filed,
        ),
        balance("StockholdersEquity", end, dec!(2000), "10-K", filed),
        fact(
            "dei:EntityCommonStockSharesOutstanding",
            "shares",
            None,
            date!(2026 - 02 - 01),
            dec!(100),
            "10-K",
            filed,
        ),
        fact(
            "us-gaap:NumberOfRealEstateProperties",
            "property",
            None,
            end,
            dec!(1500),
            "10-K",
            filed,
        ),
    ];
    if with_reported {
        out.push(fact(
            "xmpl:FundsFromOperationsAvailableToCommonStockholders",
            "USD",
            Some(start),
            end,
            dec!(355),
            "10-K",
            filed,
        ));
    }
    out
}

#[test]
fn ffo_follows_the_nareit_definition() {
    let facts = Facts::new(reit_facts(false));
    let company = us_company(&filer(REIT_SIC, "10-K"), &facts, "XMPL", &[], None).unwrap();
    assert!(company.reit);
    let ffo = company.trailing.as_ref().unwrap().ffo.as_ref().unwrap();
    // 100 + 250 + 30 − 20.
    assert_eq!(ffo.value.value(), Some(dec!(360)));
    assert_eq!(ffo.per_share.value(), Some(dec!(4)));
    assert_eq!(ffo.dividends_to_ffo.value(), Some(dec!(0.75)));
    assert_eq!(ffo.affo.gap(), Some(Gap::NotComputable));
    assert_eq!(ffo.reported, None);
    assert_eq!(
        company.properties,
        Some((dec!(1500), date!(2025 - 12 - 31)))
    );
    let market = us_market(
        &company,
        &UsMarketInputs {
            price: Some(dec!(54)),
            price_currency: Some("USD"),
            usd_brl: None,
            dividends: Some(&[]),
            today: date!(2026 - 06 - 30),
        },
    );
    // 5400 ÷ 360.
    assert_eq!(market.price_to_ffo.value(), Some(dec!(15)));
    // O P/L engana no REIT (a depreciação derruba o lucro): 5400 ÷ 100... é
    // contexto, mas sai.
    assert_eq!(market.price_to_earnings.value(), Some(dec!(49.090909)));
    assert_eq!(market.dividend_yield.value(), Some(dec!(0)));
    assert_eq!(market.market_cap_brl.gap(), Some(Gap::NoQuote));
}

#[test]
fn without_impairment_or_gain_the_ffo_counts_zero_and_says_it() {
    let facts: Vec<UsFact> = reit_facts(false)
        .into_iter()
        .filter(|f| !f.concept.contains("Impairment") && !f.concept.contains("GainLoss"))
        .collect();
    let company = us_company(
        &filer(REIT_SIC, "10-K"),
        &Facts::new(facts),
        "XMPL",
        &[],
        None,
    )
    .unwrap();
    let ffo = company.trailing.unwrap().ffo.unwrap();
    assert_eq!(ffo.value.value(), Some(dec!(350)));
    assert!(!ffo.impairment_reported && !ffo.gains_reported);
}

#[test]
fn the_ffo_the_company_reports_in_its_own_extension_is_kept_for_comparison() {
    assert!(concepts::wanted(
        "xmpl",
        "FundsFromOperationsAvailableToCommonStockholders"
    ));
    assert!(!concepts::wanted("xmpl", "FundsFromOperationsPerShare"));
    assert!(!concepts::wanted("us-gaap", "SomethingElse"));
    assert!(concepts::wanted("us-gaap", "NetIncomeLoss"));
    let company = us_company(
        &filer(REIT_SIC, "10-K"),
        &Facts::new(reit_facts(true)),
        "XMPL",
        &[],
        None,
    )
    .unwrap();
    let ffo = company.trailing.unwrap().ffo.unwrap();
    assert_eq!(ffo.reported, Some(dec!(355)));
}

#[test]
fn the_sic_gives_the_template() {
    assert_eq!(filer("6022", "10-K").template(), Template::Bank);
    assert_eq!(filer("6311", "10-K").template(), Template::Insurer);
    assert_eq!(filer("6324", "10-K").template(), Template::Commercial);
    assert_eq!(filer("6798", "10-K").template(), Template::Commercial);
    assert!(filer("6798", "10-K").reit());
    assert!(filer("2834", "20-F").foreign());
    assert!(!filer("2834", "10-K").foreign());
    assert_eq!(sec_ticker("brk.b"), "BRK-B");
}

#[test]
fn a_company_without_any_period_has_no_figures() {
    let facts = Facts::new(vec![fact(
        "dei:EntityCommonStockSharesOutstanding",
        "shares",
        None,
        date!(2026 - 02 - 01),
        dec!(1),
        "10-K",
        date!(2026 - 02 - 25),
    )]);
    assert!(us_company(&filer("3571", "10-K"), &facts, "XMPL", &[], None).is_none());
    assert!(Facts::new(Vec::new()).is_empty());
}

#[test]
fn debt_without_any_concept_is_not_reported_never_zero() {
    let facts: Vec<UsFact> = calendar_company()
        .into_iter()
        .filter(|f| !f.concept.contains("Debt"))
        .collect();
    let company = us_company(
        &filer("3571", "10-K"),
        &Facts::new(facts),
        "XMPL",
        &[],
        None,
    )
    .unwrap();
    let t = company.metrics.trailing.unwrap();
    assert_eq!(t.gross_debt.gap(), Some(Gap::NotReported));
    assert_eq!(t.net_debt_to_ebitda.gap(), Some(Gap::NotReported));
}
