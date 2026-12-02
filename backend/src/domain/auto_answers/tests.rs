use super::*;
use rust_decimal_macros::dec;
use time::macros::date;

const TODAY: Date = date!(2026 - 12 - 01);

fn known(v: Decimal) -> Figure {
    Figure::known(v)
}

fn year(y: i32, roe: Decimal) -> CompanyYear {
    CompanyYear {
        year: y,
        revenue: known(dec!(1000)),
        net_income: known(dec!(100)),
        roe: known(roe),
        net_debt_to_ebitda: known(dec!(1)),
        distributions: known(dec!(30)),
    }
}

/// Uma companhia comercial fictícia com os exercícios de 2021 a 2025.
fn company(roes: [Decimal; 5]) -> CompanyData {
    CompanyData {
        years: (2021..=2025)
            .zip(roes)
            .map(|(y, roe)| year(y, roe))
            .collect(),
        template: Some(Template::Commercial),
        ..CompanyData::default()
    }
}

fn run(rule: AutoRule, c: CompanyData) -> Outcome {
    answer(rule, &Subject::Company(Box::new(c)), TODAY)
}

fn key_values(o: &Outcome) -> Vec<(String, String)> {
    o.evidence
        .facts
        .iter()
        .filter(|f| f.key)
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect()
}

#[test]
fn rule_codes_round_trip_and_belong_to_one_checklist() {
    for rule in AutoRule::ALL {
        assert_eq!(AutoRule::parse(rule.code()), Some(rule));
        assert!(rule.label().chars().count() <= 120, "{}", rule.code());
    }
    assert_eq!(AutoRule::parse("nada"), None);
    assert_eq!(AutoRule::of(Checklist::Stocks).count(), 9);
    assert_eq!(AutoRule::of(Checklist::RealEstate).count(), 7);
}

#[test]
fn the_person_answer_always_wins_and_the_data_fills_only_blanks() {
    let (a, b, c, d) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let manual = HashMap::from([(a, true), (b, false)]);
    let auto = HashMap::from([(a, Some(false)), (b, None), (c, Some(true)), (d, None)]);
    let out = effective_answers(&manual, &auto);
    assert_eq!(out.get(&a), Some(&(true, AnswerOrigin::Person)));
    assert_eq!(out.get(&b), Some(&(false, AnswerOrigin::Person)));
    assert_eq!(out.get(&c), Some(&(true, AnswerOrigin::Data)));
    assert_eq!(out.get(&d), None);
}

#[test]
fn roe_history_needs_the_average_above_5_and_no_negative_year() {
    let yes = run(
        AutoRule::RoeAbove5History,
        company([
            dec!(0.124),
            dec!(0.098),
            dec!(0.11),
            dec!(0.12),
            dec!(0.108),
        ]),
    );
    assert_eq!(yes.answer, Some(true));
    assert_eq!(
        yes.evidence.period,
        Some(Period {
            from: "2021".into(),
            to: "2025".into()
        })
    );
    assert_eq!(yes.evidence.source, EvidenceSource::CvmAnnual);
    assert_eq!(
        key_values(&yes),
        vec![("ROE médio".to_owned(), "0.112".to_owned())]
    );
    assert_eq!(yes.evidence.facts.len(), 6);

    // Exatamente 5% não é "maior que 5%".
    let at = run(AutoRule::RoeAbove5History, company([dec!(0.05); 5]));
    assert_eq!(at.answer, Some(false));

    // Média alta com um ano negativo: não é "historicamente".
    let dip = run(
        AutoRule::RoeAbove5History,
        company([dec!(0.20), dec!(0.20), dec!(-0.01), dec!(0.20), dec!(0.20)]),
    );
    assert_eq!(dip.answer, Some(false));
    assert!(key_values(&dip).contains(&("anos com ROE negativo".to_owned(), "1".to_owned())));

    // O ROE médio dos padrões do Prumo não olha o ano negativo.
    let avg = run(
        AutoRule::RoeAverage5yAbove10,
        company([dec!(0.20), dec!(0.20), dec!(-0.01), dec!(0.20), dec!(0.20)]),
    );
    assert_eq!(avg.answer, Some(true));
    let low = run(AutoRule::RoeAverage5yAbove10, company([dec!(0.10); 5]));
    assert_eq!(low.answer, Some(false));
}

#[test]
fn fewer_years_than_asked_stays_blank_with_the_count() {
    let mut c = company([dec!(0.2); 5]);
    c.years.retain(|y| y.year >= 2023);
    for rule in [
        AutoRule::RoeAbove5History,
        AutoRule::Growth5yAbove5,
        AutoRule::ProfitIn4Of5Years,
        AutoRule::NetDebtEbitdaBelow2For5y,
    ] {
        let o = run(rule, c.clone());
        assert_eq!(o.answer, None, "{}", rule.code());
        assert_eq!(o.evidence.reason, Some(Reason::InsufficientHistory));
        assert!(key_values(&o).contains(&("exercícios na CVM (de 5)".to_owned(), "3".to_owned())));
    }
    // Um buraco no meio também.
    let mut hole = company([dec!(0.2); 5]);
    hole.years.retain(|y| y.year != 2023);
    assert_eq!(
        run(AutoRule::RoeAbove5History, hole).evidence.reason,
        Some(Reason::InsufficientHistory)
    );
}

#[test]
fn a_company_that_stopped_filing_or_has_no_filing_stays_blank() {
    let mut old = company([dec!(0.2); 5]);
    for y in &mut old.years {
        y.year -= 3;
    }
    let o = run(AutoRule::RoeAbove5History, old);
    assert_eq!(o.answer, None);
    assert_eq!(o.evidence.reason, Some(Reason::StaleData));
    let none = run(AutoRule::RoeAbove5History, CompanyData::default());
    assert_eq!(none.evidence.reason, Some(Reason::NoCvmData));
}

#[test]
fn negative_equity_makes_roe_not_applicable() {
    let mut c = company([dec!(0.2); 5]);
    c.years[2].roe = Figure::missing(Gap::NonPositiveBase);
    let o = run(AutoRule::RoeAbove5History, c);
    assert_eq!(o.answer, None);
    assert_eq!(o.evidence.reason, Some(Reason::NotApplicable));
}

fn growth(rev: (Decimal, Decimal), profit: (Decimal, Decimal)) -> CompanyData {
    let mut c = company([dec!(0.1); 5]);
    c.years[0].revenue = known(rev.0);
    c.years[4].revenue = known(rev.1);
    c.years[0].net_income = known(profit.0);
    c.years[4].net_income = known(profit.1);
    c
}

#[test]
fn growth_is_yes_when_revenue_or_profit_compounds_above_5() {
    // Receita +10% ao ano em 4 períodos (1000 → 1464,1); lucro parado.
    let o = run(
        AutoRule::Growth5yAbove5,
        growth((dec!(1000), dec!(1464.1)), (dec!(100), dec!(100))),
    );
    assert_eq!(o.answer, Some(true));
    assert!(key_values(&o).contains(&("crescimento anual da receita".to_owned(), "0.1".to_owned())));
    // Só o lucro.
    let p = run(
        AutoRule::Growth5yAbove5,
        growth((dec!(1000), dec!(1000)), (dec!(100), dec!(150))),
    );
    assert_eq!(p.answer, Some(true));
    // Os dois em 5% ou menos: Não. 1000 × 1,05⁴ = 1215,50625 (exatamente 5%).
    let n = run(
        AutoRule::Growth5yAbove5,
        growth((dec!(1000), dec!(1215.50625)), (dec!(100), dec!(110))),
    );
    assert_eq!(n.answer, Some(false));
}

#[test]
fn growth_without_one_side_does_not_say_no() {
    // Prejuízo na ponta do lucro e receita abaixo de 5%: sem resposta.
    let o = run(
        AutoRule::Growth5yAbove5,
        growth((dec!(1000), dec!(1010)), (dec!(-10), dec!(100))),
    );
    assert_eq!(o.answer, None);
    assert_eq!(o.evidence.reason, Some(Reason::NotApplicable));
    // Banco: a receita não conta, o lucro decide sozinho só quando passa de 5%.
    let mut bank = growth((dec!(1000), dec!(5000)), (dec!(100), dec!(101)));
    bank.template = Some(Template::Bank);
    assert_eq!(run(AutoRule::Growth5yAbove5, bank.clone()).answer, None);
    bank.years[4].net_income = known(dec!(200));
    assert_eq!(run(AutoRule::Growth5yAbove5, bank).answer, Some(true));
}

#[test]
fn leverage_must_stay_below_2_in_every_year() {
    let c = company([dec!(0.1); 5]);
    assert_eq!(
        run(AutoRule::NetDebtEbitdaBelow2For5y, c.clone()).answer,
        Some(true)
    );
    let mut one = c.clone();
    one.years[1].net_debt_to_ebitda = known(dec!(2));
    let o = run(AutoRule::NetDebtEbitdaBelow2For5y, one);
    assert_eq!(o.answer, Some(false));
    assert!(key_values(&o).contains(&("maior Dív. líquida/EBITDA".to_owned(), "2".to_owned())));
    // Caixa líquido (negativo) está abaixo de 2.
    let mut cash = c.clone();
    cash.years[0].net_debt_to_ebitda = known(dec!(-0.5));
    assert_eq!(
        run(AutoRule::NetDebtEbitdaBelow2For5y, cash).answer,
        Some(true)
    );
    // EBITDA ≤ 0 num ano: não se aplica.
    let mut neg = c.clone();
    neg.years[3].net_debt_to_ebitda = Figure::missing(Gap::NonPositiveBase);
    let o = run(AutoRule::NetDebtEbitdaBelow2For5y, neg.clone());
    assert_eq!(
        (o.answer, o.evidence.reason),
        (None, Some(Reason::NotApplicable))
    );
    // Mas um ano ≥ 2 já basta para o Não.
    neg.years[0].net_debt_to_ebitda = known(dec!(3.2));
    assert_eq!(
        run(AutoRule::NetDebtEbitdaBelow2For5y, neg).answer,
        Some(false)
    );
}

#[test]
fn leverage_does_not_apply_to_banks_insurers_and_holdings() {
    for (template, holding) in [
        (Template::Bank, false),
        (Template::Insurer, false),
        (Template::Commercial, true),
    ] {
        let mut c = company([dec!(0.1); 5]);
        c.template = Some(template);
        c.holding = holding;
        for rule in [
            AutoRule::NetDebtEbitdaBelow2For5y,
            AutoRule::NetDebtEbitdaBelow2,
        ] {
            let o = run(rule, c.clone());
            assert_eq!(o.answer, None);
            assert_eq!(o.evidence.reason, Some(Reason::NotApplicable));
        }
    }
}

#[test]
fn latest_leverage_looks_at_the_newest_year_only() {
    let mut c = company([dec!(0.1); 5]);
    c.years[0].net_debt_to_ebitda = known(dec!(5));
    assert_eq!(
        run(AutoRule::NetDebtEbitdaBelow2, c.clone()).answer,
        Some(true)
    );
    c.years[4].net_debt_to_ebitda = known(dec!(2));
    assert_eq!(run(AutoRule::NetDebtEbitdaBelow2, c).answer, Some(false));
}

#[test]
fn profit_in_4_of_5_years() {
    let mut c = company([dec!(0.1); 5]);
    c.years[0].net_income = known(dec!(-1));
    assert_eq!(
        run(AutoRule::ProfitIn4Of5Years, c.clone()).answer,
        Some(true)
    );
    c.years[1].net_income = known(Decimal::ZERO);
    let o = run(AutoRule::ProfitIn4Of5Years, c);
    assert_eq!(o.answer, Some(false));
    assert!(key_values(&o).contains(&("anos com lucro (de 5)".to_owned(), "3".to_owned())));
}

#[test]
fn thirty_years_from_the_registry_says_yes_and_less_stays_blank() {
    let mut c = CompanyData {
        constituted_on: Some(date!(1996 - 12 - 01)),
        ..CompanyData::default()
    };
    let o = run(AutoRule::Founded30Years, c.clone());
    assert_eq!(o.answer, Some(true));
    assert_eq!(o.evidence.source, EvidenceSource::CvmRegistry);
    // Um dia a menos que 30 anos: a data da CVM pode ser mais nova que a
    // fundação real, então fica sem resposta, nunca Não.
    c.constituted_on = Some(date!(1996 - 12 - 02));
    let young = run(AutoRule::Founded30Years, c.clone());
    assert_eq!(young.answer, None);
    assert_eq!(young.evidence.reason, Some(Reason::YoungRegistration));
    assert!(key_values(&young).contains(&("anos desde a constituição".to_owned(), "29".to_owned())));
    c.constituted_on = None;
    assert_eq!(
        run(AutoRule::Founded30Years, c).evidence.reason,
        Some(Reason::NoRegistrationDate)
    );
}

fn with_dividends(years: &[i32]) -> CompanyData {
    CompanyData {
        dividend_dates: Some(
            years
                .iter()
                .map(|y| Date::from_calendar_date(*y, time::Month::June, 15).unwrap())
                .collect(),
        ),
        ..company([dec!(0.1); 5])
    }
}

#[test]
fn dividends_in_every_one_of_the_last_5_years() {
    // 2026 ainda não fechou: a janela é 2021–2025.
    let yes = run(
        AutoRule::DividendHistory5y,
        with_dividends(&[2021, 2022, 2023, 2024, 2025]),
    );
    assert_eq!(yes.answer, Some(true));
    assert_eq!(
        yes.evidence.period,
        Some(Period {
            from: "2021".into(),
            to: "2025".into()
        })
    );
    let mixed = run(
        AutoRule::DividendHistory5y,
        with_dividends(&[2022, 2023, 2024, 2025, 2026]),
    );
    assert_eq!(mixed.answer, None);
    assert_eq!(mixed.evidence.reason, Some(Reason::MixedDividends));
    // Nada no provedor e DVA com proventos: buraco de dado, não Não.
    let hole = run(AutoRule::DividendHistory5y, with_dividends(&[]));
    assert_eq!(hole.answer, None);
    assert_eq!(hole.evidence.reason, Some(Reason::NoDividendData));
    // Nada no provedor e nada distribuído na DVA nos 5 exercícios: Não.
    let mut none = with_dividends(&[]);
    for y in &mut none.years {
        y.distributions = known(Decimal::ZERO);
    }
    assert_eq!(run(AutoRule::DividendHistory5y, none).answer, Some(false));
    // Provedor nunca lido.
    let mut unread = with_dividends(&[]);
    unread.dividend_dates = None;
    assert_eq!(
        run(AutoRule::DividendHistory5y, unread).evidence.reason,
        Some(Reason::NoDividendData)
    );
}

#[test]
fn state_control_says_no_and_private_control_stays_blank() {
    let of = |control: Option<&str>| {
        run(
            AutoRule::StateControl,
            CompanyData {
                share_control: control.map(str::to_owned),
                ..CompanyData::default()
            },
        )
    };
    assert_eq!(of(Some("ESTATAL")).answer, Some(false));
    assert_eq!(of(Some("ESTATAL HOLDING")).answer, Some(false));
    let private = of(Some("PRIVADO"));
    assert_eq!(private.answer, None);
    assert_eq!(private.evidence.reason, Some(Reason::PrivateControl));
    assert_eq!(
        of(Some("ESTRANGEIRO")).evidence.reason,
        Some(Reason::PrivateControl)
    );
    assert_eq!(of(None).evidence.reason, Some(Reason::NoControlData));
    assert_eq!(
        of(Some("OUTRO")).evidence.reason,
        Some(Reason::NoControlData)
    );
}

fn fund() -> FundData {
    FundData {
        vacancy: known(dec!(0.05)),
        vacancy_reference: Some(date!(2026 - 09 - 30)),
        nav_per_share: known(dec!(100)),
        nav_reference: Some(date!(2026 - 10 - 31)),
        close: Some((date!(2026 - 11 - 28), dec!(95))),
        liquidity_30: known(dec!(2500000)),
        properties: Some(PropertyReport {
            count: 12,
            top_revenue_share: Some(dec!(0.2)),
            reference: date!(2026 - 09 - 30),
        }),
        dividend_dates: Some(monthly(date!(2022 - 11 - 01), 49, &[])),
        type_yield: Some(TypeYield {
            fund_type: "Tijolo".into(),
            dividend_yield: Some(dec!(0.10)),
            group: (1..=11).map(|i| Decimal::new(80 + i, 3)).collect(),
        }),
        us: false,
    }
}

/// Um provento por mês a partir de `first`, `months` meses, pulando os índices de `skip`.
fn monthly(first: Date, months: i32, skip: &[i32]) -> Vec<Date> {
    (0..months)
        .filter(|i| !skip.contains(i))
        .map(|i| super::month_start_before(first, -i) + time::Duration::days(9))
        .collect()
}

/// As quatro regras de FII que respondem Sim e Não pelo limiar.
const THRESHOLD_FUND_RULES: [AutoRule; 4] = [
    AutoRule::VacancyBelow10,
    AutoRule::PriceToBookBelow1,
    AutoRule::LiquidityAbove1m,
    AutoRule::MoreThan5Properties,
];

fn run_fund(rule: AutoRule, f: FundData) -> Outcome {
    answer(rule, &Subject::Fund(Box::new(f)), TODAY)
}

#[test]
fn fund_rules_use_the_exact_threshold_of_the_question() {
    let f = fund();
    for rule in THRESHOLD_FUND_RULES {
        assert_eq!(
            run_fund(rule, f.clone()).answer,
            Some(true),
            "{}",
            rule.code()
        );
    }
    let mut at = fund();
    at.vacancy = known(dec!(0.10));
    at.close = Some((date!(2026 - 11 - 28), dec!(100)));
    at.liquidity_30 = known(dec!(1000000));
    at.properties = Some(PropertyReport {
        count: 5,
        top_revenue_share: None,
        reference: date!(2026 - 09 - 30),
    });
    for rule in THRESHOLD_FUND_RULES {
        assert_eq!(
            run_fund(rule, at.clone()).answer,
            Some(false),
            "{}",
            rule.code()
        );
    }
    let pvp = run_fund(AutoRule::PriceToBookBelow1, fund());
    assert!(key_values(&pvp).contains(&("P/VP".to_owned(), "0.95".to_owned())));
}

#[test]
fn fund_rules_stay_blank_without_fresh_data() {
    let mut paper = fund();
    paper.vacancy = Figure::missing(Gap::NoRentalProperty);
    assert_eq!(
        run_fund(AutoRule::VacancyBelow10, paper).evidence.reason,
        Some(Reason::NotApplicable)
    );
    let mut old = fund();
    old.vacancy_reference = Some(date!(2025 - 12 - 31));
    old.properties = Some(PropertyReport {
        count: 12,
        top_revenue_share: None,
        reference: date!(2025 - 12 - 31),
    });
    old.nav_reference = Some(date!(2026 - 05 - 31));
    for rule in [
        AutoRule::VacancyBelow10,
        AutoRule::MoreThan5Properties,
        AutoRule::PriceToBookBelow1,
    ] {
        assert_eq!(
            run_fund(rule, old.clone()).evidence.reason,
            Some(Reason::StaleData),
            "{}",
            rule.code()
        );
    }
    let mut no_close = fund();
    no_close.close = Some((date!(2026 - 11 - 01), dec!(95)));
    assert_eq!(
        run_fund(AutoRule::PriceToBookBelow1, no_close)
            .evidence
            .reason,
        Some(Reason::NoQuote)
    );
    let mut no_volume = fund();
    no_volume.liquidity_30 = Figure::missing(Gap::InsufficientHistory);
    assert_eq!(
        run_fund(AutoRule::LiquidityAbove1m, no_volume)
            .evidence
            .reason,
        Some(Reason::NoTradedValue)
    );
}

#[test]
fn outside_the_b3_or_the_wrong_kind_is_always_blank() {
    for rule in AutoRule::ALL {
        let o = answer(rule, &Subject::Unsupported(Reason::NotListedOnB3), TODAY);
        assert_eq!(o.answer, None);
        assert_eq!(o.evidence.reason, Some(Reason::NotListedOnB3));
        assert_eq!(o.evidence.source, EvidenceSource::None);
    }
    let stock_rule_on_fund = run_fund(AutoRule::RoeAbove5History, fund());
    assert_eq!(stock_rule_on_fund.evidence.reason, Some(Reason::WrongKind));
    let fund_rule_on_stock = run(AutoRule::VacancyBelow10, company([dec!(0.1); 5]));
    assert_eq!(fund_rule_on_stock.evidence.reason, Some(Reason::WrongKind));
    assert_eq!(
        answers(
            Checklist::Stocks,
            &Subject::Unsupported(Reason::Pending),
            TODAY
        )
        .len(),
        9
    );
}

#[test]
fn evidence_serializes_for_the_api() {
    let o = run(AutoRule::RoeAbove5History, company([dec!(0.1); 5]));
    let json = serde_json::to_value(&o.evidence).unwrap();
    assert_eq!(json["source"], "cvm_annual");
    assert_eq!(json["period"]["from"], "2021");
    assert_eq!(json["facts"][5]["label"], "ROE médio");
    assert_eq!(json["facts"][5]["unit"], "percent");
    assert_eq!(json["facts"][5]["key"], true);
    assert!(json["reason"].is_null());
}

#[test]
fn full_years_counts_birthdays() {
    assert_eq!(full_years(date!(1996 - 12 - 01), TODAY), 30);
    assert_eq!(full_years(date!(1996 - 12 - 02), TODAY), 29);
    assert_eq!(cagr(dec!(0), dec!(10), 4), None);
    assert_eq!(cagr(dec!(10), dec!(10), 0), None);
}

#[test]
fn consistent_income_counts_the_months_of_the_last_4_years() {
    // Hoje é 01/12/2026: a janela é 12/2022 a 11/2026 (48 meses).
    let yes = run_fund(AutoRule::ConsistentIncome4y, fund());
    assert_eq!(yes.answer, Some(true));
    assert_eq!(
        yes.evidence.period,
        Some(Period {
            from: "2022-12-01".into(),
            to: "2026-11-30".into()
        })
    );
    assert!(key_values(&yes).contains(&("meses com provento (de 48)".to_owned(), "48".to_owned())));
    let with = |skip: &[i32]| {
        let mut f = fund();
        f.dividend_dates = Some(monthly(date!(2022 - 11 - 01), 49, skip));
        run_fund(AutoRule::ConsistentIncome4y, f)
    };
    // 44 de 48: Sim (a folga escrita); 43: sem resposta; 36: Não.
    assert_eq!(with(&[5, 6, 7, 8]).answer, Some(true));
    let middle = with(&[5, 6, 7, 8, 9]);
    assert_eq!(
        (middle.answer, middle.evidence.reason),
        (None, Some(Reason::MixedDividends))
    );
    assert_eq!(with(&(10..22).collect::<Vec<_>>()).answer, Some(false));
    // Menos de 4 anos de histórico: Não.
    let mut young = fund();
    young.dividend_dates = Some(monthly(date!(2023 - 06 - 01), 42, &[]));
    assert_eq!(
        run_fund(AutoRule::ConsistentIncome4y, young).answer,
        Some(false)
    );
    // Provedor nunca lido: sem resposta.
    let mut unread = fund();
    unread.dividend_dates = None;
    assert_eq!(
        run_fund(AutoRule::ConsistentIncome4y, unread)
            .evidence
            .reason,
        Some(Reason::NoDividendData)
    );
}

#[test]
fn a_fund_that_pays_twice_a_year_needs_a_payout_every_year() {
    let semester = |years: &[i32]| {
        let mut f = fund();
        let mut dates = vec![date!(2020 - 06 - 10)];
        for y in years {
            dates.push(Date::from_calendar_date(*y, time::Month::February, 10).unwrap());
            dates.push(Date::from_calendar_date(*y, time::Month::August, 10).unwrap());
        }
        f.dividend_dates = Some(dates);
        run_fund(AutoRule::ConsistentIncome4y, f)
    };
    // Blocos 12/2022–11/2023, …, 12/2025–11/2026.
    assert_eq!(semester(&[2023, 2024, 2025, 2026]).answer, Some(true));
    assert_eq!(
        semester(&[2023, 2024, 2026]).evidence.reason,
        Some(Reason::MixedDividends)
    );
    assert_eq!(semester(&[2023, 2026]).answer, Some(false));
}

#[test]
fn the_yield_is_compared_with_the_median_of_the_same_type() {
    // Grupo: 8,1% a 9,1%, mediana 8,6%.
    let yes = run_fund(AutoRule::YieldVsTypeMedian, fund());
    assert_eq!(yes.answer, Some(true));
    assert!(
        key_values(&yes).contains(&("mediana dos FIIs de tijolo".to_owned(), "0.086".to_owned()))
    );
    let mut at = fund();
    if let Some(t) = at.type_yield.as_mut() {
        t.dividend_yield = Some(dec!(0.086));
    }
    assert_eq!(
        run_fund(AutoRule::YieldVsTypeMedian, at.clone()).answer,
        Some(true)
    );
    if let Some(t) = at.type_yield.as_mut() {
        t.dividend_yield = Some(dec!(0.0859));
    }
    assert_eq!(
        run_fund(AutoRule::YieldVsTypeMedian, at.clone()).answer,
        Some(false)
    );
    if let Some(t) = at.type_yield.as_mut() {
        t.group.truncate(9);
    }
    assert_eq!(
        run_fund(AutoRule::YieldVsTypeMedian, at).evidence.reason,
        Some(Reason::SmallGroup)
    );
    let mut none = fund();
    none.type_yield = None;
    assert_eq!(
        run_fund(AutoRule::YieldVsTypeMedian, none).evidence.reason,
        Some(Reason::NoFundType)
    );
    assert_eq!(
        median(&[dec!(3), dec!(1), dec!(2), dec!(4)]),
        Some(dec!(2.5))
    );
    assert_eq!(median(&[]), None);
}

#[test]
fn single_property_dependence_only_says_no() {
    let report = |count: u32, share: Option<Decimal>| {
        let mut f = fund();
        f.properties = Some(PropertyReport {
            count,
            top_revenue_share: share,
            reference: date!(2026 - 09 - 30),
        });
        run_fund(AutoRule::SinglePropertyDependence, f)
    };
    assert_eq!(report(1, None).answer, Some(false));
    assert_eq!(report(4, Some(dec!(0.9))).answer, Some(false));
    let spread = report(4, Some(dec!(0.89)));
    assert_eq!(
        (spread.answer, spread.evidence.reason),
        (None, Some(Reason::NoTenantData))
    );
    assert_eq!(report(0, None).evidence.reason, Some(Reason::NotApplicable));
    assert_eq!(
        run_fund(AutoRule::SinglePropertyDependence, fund()).answer,
        None
    );
}

// ---------------------------------------------------------------------------
// EUA (balanço da SEC).

fn us_company(roes: [Decimal; 5]) -> CompanyData {
    CompanyData {
        filer: Filer::Sec,
        currency: Some("USD".into()),
        ..company(roes)
    }
}

#[test]
fn a_us_company_answers_with_the_same_rules_and_says_the_sec() {
    let c = us_company([dec!(0.12), dec!(0.11), dec!(0.10), dec!(0.12), dec!(0.13)]);
    let o = run(AutoRule::RoeAverage5yAbove10, c.clone());
    assert_eq!(o.answer, Some(true));
    assert_eq!(o.evidence.source, EvidenceSource::SecAnnual);
    let o = run(AutoRule::ProfitIn4Of5Years, c);
    assert_eq!(o.answer, Some(true));
    assert!(o
        .evidence
        .facts
        .iter()
        .all(|f| f.key || f.unit == Unit::Usd));
}

#[test]
fn a_us_company_missing_years_says_the_sec_not_the_cvm() {
    let mut c = us_company([dec!(0.12); 5]);
    c.years.drain(..2);
    let o = run(AutoRule::RoeAbove5History, c);
    assert_eq!(o.evidence.reason, Some(Reason::InsufficientHistory));
    assert!(o.evidence.facts[0].label.contains("SEC"));
    let empty = CompanyData {
        filer: Filer::Sec,
        ..CompanyData::default()
    };
    assert_eq!(
        run(AutoRule::RoeAbove5History, empty).evidence.reason,
        Some(Reason::NoSecData)
    );
}

#[test]
fn thirty_years_and_state_control_stay_with_the_person_for_the_us() {
    let c = us_company([dec!(0.12); 5]);
    let founded = run(AutoRule::Founded30Years, c.clone());
    assert_eq!(founded.answer, None);
    assert_eq!(founded.evidence.reason, Some(Reason::NoFoundingDataUs));
    let control = run(AutoRule::StateControl, c);
    assert_eq!(control.answer, None);
    assert_eq!(control.evidence.reason, Some(Reason::NoControlDataUs));
}

#[test]
fn a_foreign_currency_goes_in_the_label() {
    let mut c = us_company([dec!(0.12); 5]);
    c.currency = Some("EUR".into());
    let o = run(AutoRule::ProfitIn4Of5Years, c);
    assert!(o.evidence.facts.iter().any(|f| f.label.contains("(EUR)")));
}

#[test]
fn a_us_reit_answers_what_the_sec_has_and_says_why_not_the_rest() {
    let reit = FundData {
        us: true,
        vacancy: Figure::missing(Gap::NotReported),
        vacancy_reference: None,
        nav_reference: None,
        type_yield: None,
        properties: Some(PropertyReport {
            count: 1500,
            top_revenue_share: None,
            reference: date!(2025 - 12 - 31),
        }),
        ..fund()
    };
    let subject = Subject::Fund(Box::new(reit));
    let on = |rule| answer(rule, &subject, TODAY);
    assert_eq!(
        on(AutoRule::VacancyBelow10).evidence.reason,
        Some(Reason::NoOccupancyData)
    );
    assert_eq!(
        on(AutoRule::PriceToBookBelow1).evidence.reason,
        Some(Reason::GaapBookValue)
    );
    assert_eq!(
        on(AutoRule::YieldVsTypeMedian).evidence.reason,
        Some(Reason::NoUsUniverse)
    );
    let properties = on(AutoRule::MoreThan5Properties);
    assert_eq!(properties.answer, Some(true));
    assert_eq!(properties.evidence.source, EvidenceSource::SecFiling);
    assert_eq!(
        on(AutoRule::LiquidityAbove1m).evidence.source,
        EvidenceSource::UsTrading
    );
    assert_eq!(
        on(AutoRule::SinglePropertyDependence).evidence.reason,
        Some(Reason::NoTenantData)
    );
}
