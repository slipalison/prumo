//! A régua do selo, linha a linha das tabelas de docs/selo.md, com as bordas.
//! Números inventados.

use rust_decimal_macros::dec;
use time::macros::date;

use super::catalog::{Catalog, CatalogPaper};
use super::facts::{
    exercises, governance, listed_since, Classification, CompanyFacts, DebtExemption, Exercise,
    FundFacts, Governance, GovernanceLevel, Listed, ShareType, VacancyGap,
};
use super::grades::GRADE_QUESTIONS;
use super::limits::{definitions, LimitError, LimitKey};
use super::tag_along::{
    Declared, DeclaredLine, FilesRead, GovernanceReport, IndexPresence, PracticeAnswer,
    TagAlongReadings, INDEX_VALID_FOR,
};
use super::*;

mod calculated;

const TODAY: Date = date!(2026 - 12 - 22);

// -------------------------------------------------------------- peças --

fn year(year: i32, profit: Decimal) -> Exercise {
    Exercise {
        year,
        filed: true,
        net_income: Some(profit),
        net_debt: Some(dec!(100)),
        leverage: Some(dec!(1)),
        non_positive_ebitda: false,
    }
}

/// Dez exercícios até 2025: `profits` anos com lucro (os mais novos) e
/// prejuízo nos outros.
fn ten_years(profits: i32) -> Vec<Exercise> {
    (2016..=2025)
        .map(|y| {
            let profit = y > 2025 - profits;
            year(y, if profit { dec!(10) } else { dec!(-10) })
        })
        .collect()
}

fn since(years: i32) -> Option<Listed> {
    Some(Listed {
        since: date!(2026 - 12 - 22).replace_year(2026 - years).unwrap(),
        at_least: false,
    })
}

fn novo_mercado() -> Option<Governance> {
    governance("ON      NM", date!(2026 - 12 - 21))
}

fn company(exercises: Vec<Exercise>, listed: Option<Listed>) -> CompanyFacts {
    CompanyFacts {
        exercises,
        debt_exemption: None,
        listed,
        governance: novo_mercado(),
        ..CompanyFacts::default()
    }
}

fn profit_of(c: &CompanyFacts) -> CriterionReading {
    super::company::profit(c, &Limits::default(), TODAY)
}

fn debt_of(c: &CompanyFacts) -> CriterionReading {
    super::company::debt(c, &Limits::default(), TODAY)
}

/// Uma companhia com a dívida dos cinco últimos anos dada.
fn with_debt(years: [Exercise; 5]) -> CompanyFacts {
    let mut all = ten_years(10);
    all.splice(5.., years);
    company(all, since(20))
}

fn ratio(y: i32, value: Decimal) -> Exercise {
    Exercise {
        leverage: Some(value),
        ..year(y, dec!(10))
    }
}

fn no_ebitda(y: i32, net_debt: Decimal) -> Exercise {
    Exercise {
        leverage: None,
        net_debt: Some(net_debt),
        non_positive_ebitda: true,
        ..year(y, dec!(10))
    }
}

fn blank(y: i32) -> Exercise {
    Exercise {
        year: y,
        filed: true,
        ..Exercise::default()
    }
}

fn absent(y: i32) -> Exercise {
    Exercise {
        year: y,
        ..Exercise::default()
    }
}

fn fund() -> FundFacts {
    FundFacts {
        vacancy_percent: Some(dec!(3)),
        vacancy_gap: None,
        vacancy_on: Some(date!(2026 - 09 - 30)),
        vacancy_skipped: false,
        properties: Some(12),
        properties_on: Some(date!(2026 - 09 - 30)),
        balance_on: Some(date!(2026 - 11 - 01)),
        net_assets: Some(dec!(1000)),
        property_acquisition_debt: Some(dec!(100)),
        securitized_receivables_debt: Some(dec!(20)),
        other_payables: Some(dec!(0)),
    }
}

fn classified(sector: &str, subsector: &str, segment: &str) -> Classification {
    Classification {
        sector: Some(sector.to_owned()),
        subsector: Some(subsector.to_owned()),
        segment: Some(segment.to_owned()),
    }
}

fn sealed(class: Classification, figures: Figures) -> PaperFacts {
    PaperFacts {
        class,
        reading: Reading::Sealed(figures),
    }
}

fn graded(scope: GradeScope, key: &str, grade: Grade) -> Choices {
    Choices {
        limits: Limits::default(),
        grades: Grades::stored([(scope, key.to_owned(), grade)]),
    }
}

fn fact<'a>(reading: &'a CriterionReading, label: &str) -> &'a SealFact {
    reading.facts.iter().find(|f| f.label == label).unwrap()
}

// -------------------------------------------------------------- lucro --

#[test]
fn ten_profitable_years_and_ten_listed_are_met() {
    let reading = profit_of(&company(ten_years(10), since(10)));
    assert_eq!(reading.state, State::Met);
    assert_eq!(reading.value, Some(dec!(10)));
    assert_eq!(reading.unit, Some(SealUnit::Years));
    assert_eq!(reading.note, None);
    assert_eq!(
        reading.limits,
        Some(CriterionLimits {
            met: dec!(10),
            caution: dec!(8),
            listed: Some((dec!(10), dec!(5))),
        })
    );
    assert_eq!(reading.listing.unwrap().years, Some(10));
    assert_eq!(reading.facts.len(), 10);
    assert_eq!(reading.facts[0].label, "2016");
    assert_eq!(reading.facts[0].value.as_deref(), Some("10"));
    assert_eq!(reading.facts[0].unit, SealUnit::Brl);
    let period = reading.period.unwrap();
    assert_eq!((period.from.as_str(), period.to.as_str()), ("2016", "2025"));
}

#[test]
fn the_profit_steps_are_eight_and_ten_years() {
    for (profits, state) in [
        (10, State::Met),
        (9, State::Caution),
        (8, State::Caution),
        (7, State::Unmet),
        (0, State::Unmet),
    ] {
        let reading = profit_of(&company(ten_years(profits), since(20)));
        assert_eq!(reading.state, state, "{profits} anos com lucro");
        assert_eq!(reading.value, Some(Decimal::from(profits)));
        assert_eq!(reading.note, None, "{profits}");
    }
}

#[test]
fn zero_profit_is_not_a_profit() {
    let mut years = ten_years(10);
    years[9].net_income = Some(dec!(0));
    let reading = profit_of(&company(years, since(20)));
    assert_eq!(reading.state, State::Caution);
    assert_eq!(reading.value, Some(dec!(9)));
}

/// A empresa que abriu o capital há 4, 5, 9 e 10 anos, com lucro em todos os
/// exercícios.
#[test]
fn the_time_listed_holds_the_state_back() {
    for (years, state, note) in [
        (4, State::Unmet, Some(Note::RecentlyListed)),
        (5, State::Caution, Some(Note::RecentlyListed)),
        (9, State::Caution, Some(Note::RecentlyListed)),
        (10, State::Met, None),
    ] {
        let reading = profit_of(&company(ten_years(10), since(years)));
        assert_eq!(reading.state, state, "{years} anos em bolsa");
        assert_eq!(reading.note, note, "{years} anos em bolsa");
    }
    // Um dia antes do aniversário ainda não fez 5 anos.
    let listed = Listed {
        since: date!(2021 - 12 - 23),
        at_least: false,
    };
    let reading = profit_of(&company(ten_years(10), Some(listed)));
    assert_eq!(reading.state, State::Unmet);
    assert_eq!(reading.listing.unwrap().years, Some(4));
}

/// O IPO de 6 anos só tem exercícios desde então: lucro em todos os que a CVM
/// tem basta para "atenção"; um prejuízo, não.
#[test]
fn a_young_company_is_judged_by_the_years_it_has() {
    let young = |loss: bool| {
        let mut years = ten_years(10);
        for (i, y) in years.iter_mut().enumerate().take(4) {
            *y = absent(2016 + i32::try_from(i).unwrap());
        }
        if loss {
            years[6].net_income = Some(dec!(-1));
        }
        company(years, since(6))
    };
    let all = profit_of(&young(false));
    assert_eq!(all.state, State::Caution);
    assert_eq!(all.value, Some(dec!(6)));
    assert_eq!(all.note, Some(Note::RecentlyListed));
    assert_eq!(fact(&all, "2016").value, None);
    // Seis exercícios com um prejuízo: os quatro sem documento podem chegar a
    // 9 de 10 (atenção) ou ficar em 5 (não atende).
    let one_loss = profit_of(&young(true));
    assert_eq!(one_loss.state, State::Missing);
    assert_eq!(one_loss.reason, Some(Reason::InsufficientHistory));
    assert_eq!(one_loss.value, None);
}

#[test]
fn a_missing_year_only_matters_when_it_can_change_the_answer() {
    // Três prejuízos e um exercício que falta: não chega a 8 de 10 de jeito
    // nenhum.
    let mut decided = ten_years(7);
    decided[9] = blank(2025);
    let reading = profit_of(&company(decided, since(20)));
    assert_eq!(reading.state, State::Unmet);
    // Nove com lucro e um sem número: 9 (atenção) ou 10 (atende).
    let mut open = ten_years(10);
    open[3] = blank(2019);
    let reading = profit_of(&company(open.clone(), since(20)));
    assert_eq!(reading.state, State::Missing);
    assert_eq!(reading.reason, Some(Reason::MissingFigure));
    // O mesmo buraco sem documento é história de menos.
    open[3] = absent(2019);
    let reading = profit_of(&company(open.clone(), since(20)));
    assert_eq!(reading.reason, Some(Reason::InsufficientHistory));
    // Com 9 anos em bolsa, o buraco não muda nada: atenção nos dois casos.
    let reading = profit_of(&company(open, since(9)));
    assert_eq!(reading.state, State::Caution);
}

#[test]
fn without_the_listing_date_only_the_losses_answer() {
    let reading = profit_of(&company(ten_years(10), None));
    assert_eq!(reading.state, State::Missing);
    assert_eq!(reading.reason, Some(Reason::NoListingDate));
    assert_eq!(reading.listing, Some(Listing::default()));
    let reading = profit_of(&company(ten_years(6), None));
    assert_eq!(reading.state, State::Unmet);
    assert_eq!(reading.reason, None);
    // Falta a data e o exercício: o motivo é o exercício, que a data não
    // resolve.
    let mut years = ten_years(10);
    years[2] = blank(2018);
    let reading = profit_of(&company(years, None));
    assert_eq!(reading.reason, Some(Reason::MissingFigure));
}

/// A série da B3 carregada pela metade diz só o mínimo.
#[test]
fn a_partial_series_only_proves_the_minimum() {
    let at_least = |years: i32| {
        since(years).map(|l| Listed {
            at_least: true,
            ..l
        })
    };
    let reading = profit_of(&company(ten_years(10), at_least(3)));
    assert_eq!(reading.reason, Some(Reason::NoListingDate));
    assert_eq!(reading.listing, Some(Listing::default()));
    let reading = profit_of(&company(ten_years(10), at_least(12)));
    assert_eq!(reading.state, State::Met);
    assert_eq!(reading.listing.unwrap().years, Some(12));
}

#[test]
fn a_company_that_stopped_filing_has_no_answer() {
    let old: Vec<Exercise> = (2014..=2023).map(|y| year(y, dec!(10))).collect();
    let c = company(old.clone(), since(20));
    assert_eq!(profit_of(&c).reason, Some(Reason::StaleData));
    assert_eq!(debt_of(&c).reason, Some(Reason::StaleData));
    // Dois anos de idade ainda valem.
    let recent: Vec<Exercise> = (2015..=2024).map(|y| year(y, dec!(10))).collect();
    assert_eq!(profit_of(&company(recent, since(20))).state, State::Met);
    let none = company(Vec::new(), since(20));
    assert_eq!(profit_of(&none).reason, Some(Reason::InsufficientHistory));
    assert_eq!(debt_of(&none).reason, Some(Reason::InsufficientHistory));
}

#[test]
fn the_window_ends_at_the_newest_filing() {
    let row = |year: i32| crate::domain::fundamentals::AnnualRow {
        year,
        figures: None,
    };
    // Sem nenhum exercício com número, não há janela.
    assert!(exercises(&[row(2020), row(2021)]).is_empty());
    assert!(exercises(&[]).is_empty());
}

// ------------------------------------------------------------- dívida --

#[test]
fn the_highest_of_five_years_answers_the_debt() {
    for (value, state) in [
        (dec!(-1), State::Met),
        (dec!(2), State::Met),
        (dec!(2.000001), State::Caution),
        (dec!(3), State::Caution),
        (dec!(3.01), State::Unmet),
    ] {
        let c = with_debt([
            ratio(2021, dec!(-2)),
            ratio(2022, value),
            ratio(2023, dec!(-3)),
            ratio(2024, dec!(-2)),
            ratio(2025, dec!(-2)),
        ]);
        let reading = debt_of(&c);
        assert_eq!(reading.state, state, "{value}");
        assert_eq!(reading.value, Some(value));
        assert!(fact(&reading, "2022").key);
        assert_eq!(reading.facts.iter().filter(|f| f.key).count(), 1);
        assert_eq!(reading.facts.len(), 5);
        assert_eq!(reading.period.as_ref().unwrap().from, "2021");
    }
}

#[test]
fn a_tie_points_to_the_newest_year() {
    let c = with_debt([2021, 2022, 2023, 2024, 2025].map(|y| ratio(y, dec!(2.5))));
    assert!(fact(&debt_of(&c), "2025").key);
}

#[test]
fn a_year_without_ebitda_counts_by_the_net_debt() {
    let base = |odd: Exercise| {
        with_debt([
            ratio(2021, dec!(1)),
            ratio(2022, dec!(1)),
            odd,
            ratio(2024, dec!(2.5)),
            ratio(2025, dec!(1)),
        ])
    };
    let indebted = debt_of(&base(no_ebitda(2023, dec!(50))));
    assert_eq!(indebted.state, State::Unmet);
    assert_eq!(indebted.value, None);
    assert_eq!(indebted.note, Some(Note::NegativeEbitda));
    assert!(fact(&indebted, "2023").key);
    assert_eq!(fact(&indebted, "2023").value, None);
    // Com caixa líquido (ou dívida zero), o ano atende: decide o maior dos
    // outros.
    for cash in [dec!(-50), dec!(0)] {
        let covered = debt_of(&base(no_ebitda(2023, cash)));
        assert_eq!(covered.state, State::Caution);
        assert_eq!(covered.value, Some(dec!(2.5)));
        assert_eq!(covered.note, None);
    }
    let all_cash = debt_of(&with_debt(
        [2021, 2022, 2023, 2024, 2025].map(|y| no_ebitda(y, dec!(-1))),
    ));
    assert_eq!(all_cash.state, State::Met);
    assert_eq!(all_cash.value, None);
    assert_eq!(all_cash.note, Some(Note::NegativeEbitda));
}

#[test]
fn a_missing_debt_year_matters_unless_another_already_fails() {
    let years = |odd: Exercise, last: Decimal| {
        with_debt([
            odd,
            ratio(2022, dec!(1)),
            ratio(2023, dec!(1)),
            ratio(2024, dec!(1)),
            ratio(2025, last),
        ])
    };
    let open = debt_of(&years(blank(2021), dec!(1)));
    assert_eq!(open.state, State::Missing);
    assert_eq!(open.reason, Some(Reason::MissingFigure));
    assert_eq!(open.value, None);
    assert!(open.facts.iter().all(|f| !f.key));
    let short = debt_of(&years(absent(2021), dec!(1)));
    assert_eq!(short.reason, Some(Reason::InsufficientHistory));
    let decided = debt_of(&years(absent(2021), dec!(3.5)));
    assert_eq!(decided.state, State::Unmet);
    assert_eq!(decided.value, Some(dec!(3.5)));
    let uncovered = with_debt([
        absent(2021),
        no_ebitda(2022, dec!(5)),
        ratio(2023, dec!(1)),
        blank(2024),
        ratio(2025, dec!(1)),
    ]);
    assert_eq!(debt_of(&uncovered).state, State::Unmet);
}

#[test]
fn banks_and_holdings_have_no_debt_criterion() {
    for (exemption, reason) in [
        (DebtExemption::Financial, Reason::FinancialTemplate),
        (DebtExemption::Holding, Reason::Holding),
    ] {
        let mut c = company(ten_years(10), since(20));
        c.debt_exemption = Some(exemption);
        let reading = debt_of(&c);
        assert_eq!(reading.state, State::NotApplicable);
        assert_eq!(reading.reason, Some(reason));
        assert!(reading.facts.is_empty());
    }
}

// ---------------------------------------------------------- tag along --

#[test]
fn the_governance_is_read_by_word_not_by_place() {
    let on = date!(2026 - 12 - 21);
    let read = |text: &str| governance(text, on).map(|g| (g.level, g.share));
    use GovernanceLevel::{Basic, Level1, Level2, NovoMercado};
    use ShareType::{Common, Preferred, Unit};
    assert_eq!(read("ON      NM"), Some((NovoMercado, Common)));
    assert_eq!(read("ON  EJ  NM"), Some((NovoMercado, Common)));
    assert_eq!(read("PN      N1"), Some((Level1, Preferred)));
    assert_eq!(read("PNA     N2"), Some((Level2, Preferred)));
    assert_eq!(read("UNT     N2"), Some((Level2, Unit)));
    assert_eq!(read("ON  EDJ"), Some((Basic, Common)));
    assert_eq!(read("ON      MA"), Some((Basic, Common)));
    assert_eq!(read("REC ON  NM"), None);
    assert_eq!(read("   "), None);
}

#[test]
fn the_tag_along_comes_from_the_listing_level() {
    let read = |text: &str| {
        let mut c = company(ten_years(10), since(20));
        c.governance = governance(text, date!(2026 - 12 - 21));
        c.tag_along.read = BOTH;
        super::tag_along::tag_along(&c, &Limits::default(), TODAY)
    };
    for full in ["ON NM", "UNT N2", "PN N2", "ON N2"] {
        let reading = read(full);
        assert_eq!(reading.state, State::Met, "{full}");
        assert_eq!(reading.value, Some(dec!(100)));
        assert_eq!(reading.note, None);
    }
    for legal in ["ON N1", "ON", "ON MA"] {
        let reading = read(legal);
        assert_eq!(reading.state, State::Caution, "{legal}");
        assert_eq!(reading.value, Some(dec!(80)));
        assert_eq!(reading.note, Some(Note::LegalMinimum));
    }
    for unknown in ["PN N1", "PN", "UNT", "UNT N1"] {
        let reading = read(unknown);
        assert_eq!(reading.state, State::Missing, "{unknown}");
        assert_eq!(reading.reason, Some(Reason::NoTagAlongData));
        assert_eq!(reading.value, None);
    }
    let reading = read("PN N1");
    assert_eq!(
        fact(&reading, "governance").value.as_deref(),
        Some("level_1")
    );
    assert_eq!(
        fact(&reading, "share_type").value.as_deref(),
        Some("preferred")
    );
    // Sem a linha na série da B3 não é "tradicional": é sem dado.
    let nowhere = read("");
    assert_eq!(nowhere.reason, Some(Reason::NoGovernanceData));
    assert_eq!(fact(&nowhere, "governance").value, None);
    assert_eq!(nowhere.facts.len(), 2);
}

/// Os dois arquivos da CVM lidos.
const BOTH: FilesRead = FilesRead {
    declared: true,
    reports: true,
};
/// A entrega do formulário e a do informe.
const FORM_DAY: Date = date!(2022 - 11 - 10);
const REPORT_DAY: Date = date!(2026 - 07 - 29);

/// O critério de um papel do Nível 1 com as leituras dadas.
fn by_statute(specification: &str, tag_along: TagAlongReadings) -> CriterionReading {
    let mut c = company(ten_years(10), since(20));
    c.governance = governance(specification, date!(2026 - 12 - 21));
    c.tag_along = tag_along;
    super::tag_along::tag_along(&c, &Limits::default(), TODAY)
}

/// As leituras completas: o declarado, a resposta e a lista de ontem.
fn readings(percent: Decimal, answer: PracticeAnswer, listed: bool) -> TagAlongReadings {
    TagAlongReadings {
        read: BOTH,
        declared: Some(Declared {
            percent,
            delivered_on: Some(FORM_DAY),
        }),
        report: Some(GovernanceReport {
            answer: Some(answer),
            delivered_on: Some(REPORT_DAY),
        }),
        index: Some(IndexPresence {
            listed,
            on: date!(2026 - 12 - 21),
        }),
    }
}

/// A tabela de docs/selo.md, linha a linha.
#[test]
fn the_declared_tag_along_needs_an_answer_that_agrees() {
    use PracticeAnswer::{No, Partially, Yes};
    use State::{Caution, Met, Missing, Unmet};
    let conflict = Some(Reason::TagAlongConflict);
    let read = |percent, answer, listed| {
        let reading = by_statute("PN      N1", readings(percent, answer, listed));
        (reading.state, reading.value, reading.reason)
    };
    for listed in [false, true] {
        // Cem ou mais, com Sim ou Parcialmente: 100, que é o teto.
        for percent in [dec!(100), dec!(300)] {
            assert_eq!(read(percent, Yes, listed), (Met, Some(dec!(100)), None));
            assert_eq!(
                read(percent, Partially, listed),
                (Met, Some(dec!(100)), None)
            );
            assert_eq!(read(percent, No, listed), (Missing, None, conflict));
        }
        // Entre 0 e 100, com Não ou Parcialmente: o declarado.
        assert_eq!(read(dec!(80), No, listed), (Caution, Some(dec!(80)), None));
        assert_eq!(
            read(dec!(80), Partially, listed),
            (Caution, Some(dec!(80)), None)
        );
        assert_eq!(read(dec!(25), No, listed), (Unmet, Some(dec!(25)), None));
        assert_eq!(read(dec!(80), Yes, listed), (Missing, None, conflict));
        // Zero só combina com Não.
        assert_eq!(read(dec!(0), Yes, listed), (Missing, None, conflict));
        assert_eq!(read(dec!(0), Partially, listed), (Missing, None, conflict));
    }
    // Zero com Não: a lista da B3 desempata.
    assert_eq!(read(dec!(0), No, false), (Unmet, Some(dec!(0)), None));
    assert_eq!(read(dec!(0), No, true), (Missing, None, conflict));
}

#[test]
fn the_three_readings_are_in_sight_with_their_days() {
    let reading = by_statute("PN      N1", readings(dec!(300), PracticeAnswer::Yes, true));
    assert_eq!(reading.source, SealSource::CvmReferenceForm);
    assert_eq!(reading.period, Period::day(FORM_DAY));
    assert_eq!(reading.note, None);
    assert_eq!(
        serde_json::to_value(&reading.facts).unwrap(),
        serde_json::json!([
            { "label": "governance", "value": "level_1", "unit": "text", "key": false },
            { "label": "share_type", "value": "preferred", "unit": "text", "key": false },
            { "label": "declared", "value": "300", "unit": "percent", "key": true,
              "date": "2022-11-10" },
            { "label": "governance_report", "value": "yes", "unit": "text", "key": false,
              "date": "2026-07-29" },
            { "label": "itag", "value": "listed", "unit": "text", "key": false,
              "date": "2026-12-21" },
        ])
    );
    // A contradição mostra os mesmos números, sem escolher um.
    let conflict = by_statute("UNT", readings(dec!(100), PracticeAnswer::No, false));
    assert_eq!(conflict.value, None);
    assert_eq!(conflict.source, SealSource::CvmReferenceForm);
    assert_eq!(fact(&conflict, "declared").value.as_deref(), Some("100"));
    assert_eq!(
        fact(&conflict, "governance_report").value.as_deref(),
        Some("no")
    );
    assert_eq!(fact(&conflict, "itag").value.as_deref(), Some("not_listed"));
}

#[test]
fn a_list_older_than_a_week_is_not_read() {
    let zero = |on: Option<Date>| {
        by_statute(
            "PN",
            TagAlongReadings {
                index: on.map(|on| IndexPresence { listed: true, on }),
                ..readings(dec!(0), PracticeAnswer::No, true)
            },
        )
    };
    let last = TODAY - INDEX_VALID_FOR;
    let itag = |reading: &CriterionReading| {
        let fact = fact(reading, "itag");
        (fact.value.clone().unwrap(), fact.date.clone())
    };
    // Com uma semana ainda vale, e estar nela contradiz o zero.
    let valid = zero(Some(last));
    assert_eq!(valid.reason, Some(Reason::TagAlongConflict));
    assert_eq!(itag(&valid), ("listed".into(), Some("2026-12-15".into())));
    // Um dia depois, não se sabe: vale o resto, com a data da lista à vista.
    let old = zero(Some(last - time::Duration::days(1)));
    assert_eq!((old.state, old.value), (State::Unmet, Some(dec!(0))));
    assert_eq!(itag(&old), ("not_read".into(), Some("2026-12-14".into())));
    let never = zero(None);
    assert_eq!(never.value, Some(dec!(0)));
    assert_eq!(itag(&never), ("not_read".into(), None));
}

#[test]
fn a_missing_report_and_an_unread_one_are_not_the_same() {
    let whole = readings(dec!(100), PracticeAnswer::Yes, false);
    let report = |read: FilesRead, report: Option<GovernanceReport>| {
        let reading = by_statute(
            "PN",
            TagAlongReadings {
                read,
                report,
                ..whole
            },
        );
        let shown = fact(&reading, "governance_report");
        (reading.reason, shown.value.clone(), shown.date.clone())
    };
    let silent = GovernanceReport {
        answer: None,
        delivered_on: Some(REPORT_DAY),
    };
    let missing = Some(Reason::NoGovernanceReport);
    // Sem informe, e com o informe entregue sem a resposta.
    assert_eq!(report(BOTH, None), (missing, None, None));
    assert_eq!(
        report(BOTH, Some(silent)),
        (missing, None, Some("2026-07-29".into()))
    );
    // Só o formulário lido: a falta é da leitura.
    let form_only = FilesRead {
        declared: true,
        reports: false,
    };
    assert_eq!(
        report(form_only, None),
        (Some(Reason::TagAlongNotRead), Some("not_read".into()), None)
    );
    // O do ano corrente já traz a companhia: o do anterior não faz falta.
    assert_eq!(
        report(form_only, whole.report),
        (None, Some("yes".into()), Some("2026-07-29".into()))
    );
}

#[test]
fn without_the_declared_percent_the_reason_says_if_the_form_was_read() {
    let read = |read: FilesRead, report: Option<GovernanceReport>| {
        let reading = by_statute(
            "PN      N1",
            TagAlongReadings {
                read,
                declared: None,
                report,
                index: None,
            },
        );
        // O nível de governança continua sendo a fonte.
        assert_eq!(reading.source, SealSource::B3Governance);
        assert!(fact(&reading, "governance").key && !fact(&reading, "declared").key);
        assert_eq!(fact(&reading, "declared").value, None);
        (
            reading.reason.unwrap(),
            fact(&reading, "governance_report").value.clone(),
        )
    };
    let report = readings(dec!(0), PracticeAnswer::No, false).report;
    assert_eq!(
        read(BOTH, report),
        (Reason::NoTagAlongData, Some("no".into()))
    );
    // Nada lido, e só o informe lido.
    assert_eq!(
        read(FilesRead::default(), None),
        (Reason::TagAlongNotRead, Some("not_read".into()))
    );
    let report_only = FilesRead {
        declared: false,
        reports: true,
    };
    assert_eq!(
        read(report_only, report),
        (Reason::TagAlongNotRead, Some("no".into()))
    );
}

fn declared_line(
    share: ShareType,
    class: &str,
    percent: impl Into<Option<Decimal>>,
) -> DeclaredLine {
    DeclaredLine {
        share,
        class: Some(class.to_owned()).filter(|c| !c.is_empty()),
        percent: percent.into(),
        delivered_on: Some(FORM_DAY),
    }
}

/// O declarado de um papel com esta especificação, entre as linhas da companhia.
fn declared_for(specification: &str, lines: &[DeclaredLine]) -> Option<Decimal> {
    let governance = governance(specification, TODAY).unwrap();
    TagAlongReadings::of(&governance, specification, BOTH, lines, None, None)
        .declared
        .map(|d| d.percent)
}

#[test]
fn each_paper_reads_the_line_of_its_class() {
    use ShareType::{Common, Preferred, Unit};
    let classes = [
        declared_line(Common, "", dec!(80)),
        declared_line(Preferred, "A", dec!(100)),
        declared_line(Preferred, "B", dec!(0)),
    ];
    assert_eq!(declared_for("PNA     N1", &classes), Some(dec!(100)));
    assert_eq!(declared_for("PNB     N1", &classes), Some(dec!(0)));
    // A linha de outra classe não serve; a que não separa classe, sim.
    assert_eq!(declared_for("PNC", &classes), None);
    let plain = [
        declared_line(Preferred, "", dec!(80)),
        declared_line(Preferred, "B", dec!(0)),
    ];
    assert_eq!(declared_for("PNA", &plain), Some(dec!(80)));
    // PN sem classe com mais de uma linha: a menor, e nenhuma se falta uma.
    assert_eq!(declared_for("PN", &classes), Some(dec!(0)));
    let blank = [
        declared_line(Preferred, "A", dec!(100)),
        declared_line(Preferred, "B", None),
    ];
    assert_eq!(declared_for("PN", &blank), None);
    assert_eq!(declared_for("PNA", &blank), Some(dec!(100)));
    // A unit: a linha do certificado; sem ela, a menor das ações que a compõem.
    assert_eq!(declared_for("UNT", &classes), Some(dec!(0)));
    assert_eq!(
        declared_for(
            "UNT     N1",
            &[
                declared_line(Common, "", dec!(100)),
                declared_line(Preferred, "", dec!(300)),
            ]
        ),
        Some(dec!(100))
    );
    let own = [
        declared_line(Unit, "", dec!(100)),
        declared_line(Common, "", dec!(80)),
    ];
    assert_eq!(declared_for("UNT", &own), Some(dec!(100)));
    assert_eq!(declared_for("PN", &[]), None);
}

/// ON, Novo Mercado e Nível 2 não guardam nem mostram nada do declarado.
#[test]
fn the_guaranteed_papers_ignore_the_declared_tag_along() {
    let whole = readings(dec!(0), PracticeAnswer::No, false);
    let lines = [declared_line(ShareType::Preferred, "", dec!(0))];
    for (specification, value) in [
        ("ON", dec!(80)),
        ("ON      N1", dec!(80)),
        ("ON      NM", dec!(100)),
        ("PN      N2", dec!(100)),
        ("UNT     N2", dec!(100)),
    ] {
        let governance = governance(specification, TODAY).unwrap();
        assert_eq!(
            TagAlongReadings::of(
                &governance,
                specification,
                BOTH,
                &lines,
                whole.report,
                whole.index
            ),
            TagAlongReadings::default(),
            "{specification}"
        );
        let reading = by_statute(specification, whole);
        assert_eq!(reading.value, Some(value), "{specification}");
        assert_eq!(reading.source, SealSource::B3Governance);
        assert_eq!(reading.facts.len(), 2);
        assert!(reading.facts.iter().all(|f| f.date.is_none()));
    }
}

// ------------------------------------------------------------- bolsa --

#[test]
fn the_oldest_valid_date_says_when_it_was_listed() {
    let session = Some(date!(2018 - 05 - 02));
    // A troca de código: o formulário traz a listagem de antes dela.
    let changed = listed_since(
        &[date!(2018 - 05 - 02), date!(1998 - 04 - 20)],
        session,
        true,
        TODAY,
    );
    assert_eq!(
        changed,
        Some(Listed {
            since: date!(1998 - 04 - 20),
            at_least: false
        })
    );
    // Datas impossíveis não contam.
    let wrong = listed_since(
        &[date!(1900 - 01 - 01), date!(2027 - 01 - 01)],
        session,
        true,
        TODAY,
    );
    assert_eq!(wrong.map(|l| l.since), session);
    assert_eq!(wrong.map(|l| l.at_least), Some(false));
    // A série mais velha que o formulário vence.
    let older = listed_since(&[date!(2020 - 01 - 01)], session, false, TODAY);
    assert_eq!(
        older.map(|l| (l.since, l.at_least)),
        session.map(|s| (s, false))
    );
    // Só a série, carregada pela metade.
    let partial = listed_since(&[], session, false, TODAY);
    assert_eq!(partial.map(|l| l.at_least), Some(true));
    assert_eq!(listed_since(&[], None, true, TODAY), None);
}

// --------------------------------------------------------------- FII --

fn vacancy_of(f: &FundFacts) -> CriterionReading {
    super::fund::vacancy(f, &Limits::default(), TODAY)
}

fn properties_of(f: &FundFacts) -> CriterionReading {
    super::fund::properties(f, &Limits::default(), TODAY)
}

fn leverage_of(f: &FundFacts) -> CriterionReading {
    super::fund::leverage(f, &Limits::default(), TODAY)
}

#[test]
fn the_vacancy_steps_are_five_and_ten_percent() {
    for (percent, state) in [
        (dec!(0), State::Met),
        (dec!(5), State::Met),
        (dec!(5.01), State::Caution),
        (dec!(10), State::Caution),
        (dec!(10.0001), State::Unmet),
    ] {
        let reading = vacancy_of(&FundFacts {
            vacancy_percent: Some(percent),
            ..fund()
        });
        assert_eq!(reading.state, state, "{percent}");
        assert_eq!(reading.value, Some(percent));
        assert_eq!(reading.unit, Some(SealUnit::Percent));
    }
}

#[test]
fn the_vacancy_needs_a_recent_and_plausible_report() {
    let edge = TODAY - time::Duration::days(270);
    let at = |on| FundFacts {
        vacancy_on: on,
        ..fund()
    };
    assert_eq!(vacancy_of(&at(Some(edge))).state, State::Met);
    let old = vacancy_of(&at(edge.previous_day()));
    assert_eq!(old.reason, Some(Reason::NoQuarterlyReport));
    assert_eq!(old.value, None);
    assert_eq!(
        vacancy_of(&at(None)).reason,
        Some(Reason::NoQuarterlyReport)
    );
    let gap = |gap| FundFacts {
        vacancy_percent: None,
        vacancy_gap: gap,
        ..fund()
    };
    assert_eq!(
        vacancy_of(&gap(Some(VacancyGap::Implausible))).reason,
        Some(Reason::Implausible)
    );
    assert_eq!(
        vacancy_of(&gap(Some(VacancyGap::NoProperties))).reason,
        Some(Reason::NoProperties)
    );
    assert_eq!(
        vacancy_of(&gap(None)).reason,
        Some(Reason::NoQuarterlyReport)
    );
    // O informe novo ficou de fora e o que sobrou venceu.
    let skipped = FundFacts {
        vacancy_skipped: true,
        ..at(edge.previous_day())
    };
    assert_eq!(vacancy_of(&skipped).reason, Some(Reason::Implausible));
}

#[test]
fn the_properties_steps_are_five_and_ten() {
    for (count, state) in [
        (1, State::Unmet),
        (4, State::Unmet),
        (5, State::Caution),
        (9, State::Caution),
        (10, State::Met),
    ] {
        let reading = properties_of(&FundFacts {
            properties: Some(count),
            ..fund()
        });
        assert_eq!(reading.state, state, "{count}");
    }
    let none = properties_of(&FundFacts {
        properties: Some(0),
        ..fund()
    });
    assert_eq!(none.reason, Some(Reason::NoProperties));
    let unread = properties_of(&FundFacts {
        properties: None,
        ..fund()
    });
    assert_eq!(unread.reason, Some(Reason::NoQuarterlyReport));
    let old = properties_of(&FundFacts {
        properties_on: Some(date!(2025 - 12 - 31)),
        ..fund()
    });
    assert_eq!(old.reason, Some(Reason::NoQuarterlyReport));
}

fn owing(property: Decimal, receivables: Decimal, other: Decimal) -> FundFacts {
    FundFacts {
        property_acquisition_debt: Some(property),
        securitized_receivables_debt: Some(receivables),
        other_payables: Some(other),
        ..fund()
    }
}

#[test]
fn the_leverage_steps_are_fifteen_and_twenty_five_percent() {
    for (debt, state) in [
        (dec!(0), State::Met),
        (dec!(150), State::Met),
        (dec!(150.1), State::Caution),
        (dec!(250), State::Caution),
        (dec!(250.1), State::Unmet),
        (dec!(1500), State::Unmet),
    ] {
        let reading = leverage_of(&owing(debt, dec!(0), dec!(0)));
        assert_eq!(reading.state, state, "{debt}");
        assert_eq!(reading.value, Some((debt / dec!(10)).normalize()));
        assert_eq!(reading.note, None);
    }
    // As duas dívidas somam.
    let both = leverage_of(&owing(dec!(100), dec!(60), dec!(0)));
    assert_eq!(both.value, Some(dec!(16)));
    assert_eq!(both.state, State::Caution);
}

#[test]
fn other_payables_answer_only_when_they_change_nothing() {
    let same = leverage_of(&owing(dec!(100), dec!(0), dec!(50)));
    assert_eq!(same.state, State::Met);
    assert_eq!(same.value, Some(dec!(10)));
    assert_eq!(same.note, Some(Note::OtherPayables));
    assert_eq!(
        fact(&same, "with_other_payables").value.as_deref(),
        Some("15")
    );
    assert_eq!(fact(&same, "other_payables").value.as_deref(), Some("50"));
    let moved = leverage_of(&owing(dec!(100), dec!(0), dec!(50.1)));
    assert_eq!(moved.state, State::Missing);
    assert_eq!(moved.reason, Some(Reason::DebtMayBeElsewhere));
    assert_eq!(moved.value, None);
    assert_eq!(
        fact(&moved, "without_other_payables").value.as_deref(),
        Some("10")
    );
    assert_eq!(
        fact(&moved, "with_other_payables").value.as_deref(),
        Some("15.01")
    );
    // Já acima do segundo limite: nada muda isso, nem a linha que falta.
    let mut above = owing(dec!(300), dec!(0), dec!(0));
    above.other_payables = None;
    assert_eq!(leverage_of(&above).state, State::Unmet);
    let mut below = owing(dec!(10), dec!(0), dec!(0));
    below.other_payables = None;
    assert_eq!(leverage_of(&below).reason, Some(Reason::DebtMayBeElsewhere));
}

#[test]
fn the_leverage_needs_the_balance_of_the_month() {
    let edge = TODAY - time::Duration::days(120);
    let at = |on| FundFacts {
        balance_on: on,
        ..fund()
    };
    assert_eq!(leverage_of(&at(Some(edge))).state, State::Met);
    for old in [edge.previous_day(), None] {
        assert_eq!(leverage_of(&at(old)).reason, Some(Reason::NoMonthlyReport));
    }
    for net_assets in [None, Some(dec!(0)), Some(dec!(-5))] {
        let reading = leverage_of(&FundFacts {
            net_assets,
            ..fund()
        });
        assert_eq!(reading.reason, Some(Reason::NoNetAssets));
    }
    // Uma das dívidas sem número, ou negativa: não é zero.
    for debt in [None, Some(dec!(-1))] {
        let reading = leverage_of(&FundFacts {
            securitized_receivables_debt: debt,
            ..fund()
        });
        assert_eq!(reading.reason, Some(Reason::NoMonthlyReport));
        assert_eq!(fact(&reading, "without_other_payables").value, None);
    }
}

// ----------------------------------------------------------- segmento --

#[test]
fn the_most_specific_grade_wins() {
    let class = classified("Financeiro", "Intermediários", "Bancos");
    let mut grades = Grades::default();
    let of = |g: &Grades| g.of("BETA3", SealKind::Company, &class);
    assert_eq!(of(&grades), None);
    grades.set(GradeScope::Sector, "Financeiro", Some(Grade::Perennial));
    assert_eq!(of(&grades), Some((Grade::Perennial, GradeScope::Sector)));
    let key = "Financeiro|Intermediários|Bancos";
    assert_eq!(class.segment_key(SealKind::Company).as_deref(), Some(key));
    grades.set(GradeScope::Segment, key, Some(Grade::Intermediate));
    assert_eq!(
        of(&grades),
        Some((Grade::Intermediate, GradeScope::Segment))
    );
    grades.set(GradeScope::Asset, "BETA3", Some(Grade::Unstable));
    assert_eq!(of(&grades), Some((Grade::Unstable, GradeScope::Asset)));
    grades.set(GradeScope::Asset, "BETA3", None);
    assert_eq!(
        of(&grades),
        Some((Grade::Intermediate, GradeScope::Segment))
    );
}

#[test]
fn a_fund_is_graded_by_the_declared_segment() {
    let logistics = Classification {
        sector: Some("Tijolo".to_owned()),
        subsector: None,
        segment: Some("Logística".to_owned()),
    };
    let undeclared = Classification {
        segment: None,
        ..logistics.clone()
    };
    let mut grades = Grades::default();
    grades.set(GradeScope::Sector, "Tijolo", Some(Grade::Unstable));
    grades.set(GradeScope::FundSegment, "Logística", Some(Grade::Perennial));
    grades.set(GradeScope::FundSegment, "none", Some(Grade::Intermediate));
    let of = |class| grades.of("AAAA11", SealKind::Fund, class);
    assert_eq!(
        of(&logistics),
        Some((Grade::Perennial, GradeScope::FundSegment))
    );
    assert_eq!(
        of(&undeclared),
        Some((Grade::Intermediate, GradeScope::FundSegment))
    );
}

#[test]
fn the_segment_criterion_carries_where_the_paper_is() {
    let class = classified("Financeiro", "Intermediários", "Bancos");
    let facts = sealed(class, Figures::Company(company(ten_years(10), since(20))));
    let graded = graded(GradeScope::Sector, "Financeiro", Grade::Perennial);
    let found = seal("BETA3", &facts, &graded, TODAY);
    let segment = found.criteria.last().unwrap();
    assert_eq!(segment.criterion, Criterion::Segment);
    assert_eq!(segment.state, State::Met);
    assert_eq!((segment.unit, segment.limits), (None, None));
    let detail = segment.segment.as_ref().unwrap();
    assert_eq!(detail.grade_scope, Some(GradeScope::Sector));
    assert_eq!(detail.sector.as_deref(), Some("Financeiro"));
    assert_eq!(found.level, Level::AllMet);

    // A empresa que a B3 não classifica: os quatro nulos, e só a nota do ativo
    // vale.
    let bare = sealed(
        Classification::default(),
        Figures::Company(company(ten_years(10), since(20))),
    );
    let ungraded = seal("BETA3", &bare, &graded, TODAY);
    let segment = ungraded.criteria.last().unwrap();
    assert_eq!(segment.reason, Some(Reason::SegmentNotGraded));
    let detail = segment.segment.as_ref().unwrap();
    assert_eq!(*detail, SegmentReading::default());

    let fund_facts = sealed(
        Classification {
            sector: Some("Tijolo".to_owned()),
            subsector: None,
            segment: None,
        },
        Figures::Fund(fund()),
    );
    let of_fund = seal("AAAA11", &fund_facts, &Choices::default(), TODAY);
    let detail = of_fund.criteria.last().unwrap().segment.clone().unwrap();
    assert_eq!(detail.sector, None);
    assert_eq!(detail.segment_key.as_deref(), Some("none"));
}

fn paper(symbol: &str, kind: SealKind, class: Classification, liquidity: i64) -> CatalogPaper {
    CatalogPaper {
        symbol: symbol.to_owned(),
        kind,
        class,
        liquidity: Some(Decimal::from(liquidity)).filter(|v| !v.is_zero()),
        stability: None,
    }
}

#[test]
fn the_catalog_groups_the_papers_and_counts_the_graded() {
    let banks = || classified("Financeiro", "Intermediários", "Bancos");
    let fund = |segment: Option<&str>| Classification {
        sector: Some("Tijolo".to_owned()),
        subsector: None,
        segment: segment.map(str::to_owned),
    };
    let papers = [
        paper("AAAA3", SealKind::Company, banks(), 10),
        paper("BBBB3", SealKind::Company, banks(), 40),
        paper("CCCC3", SealKind::Company, banks(), 0),
        paper("DDDD4", SealKind::Company, banks(), 20),
        paper(
            "EEEE3",
            SealKind::Company,
            classified("Água", "Água", "Água"),
            1,
        ),
        // Sem segmento conta no setor; sem setor, só na cobertura.
        paper(
            "FFFF3",
            SealKind::Company,
            Classification {
                sector: Some("Financeiro".to_owned()),
                ..Classification::default()
            },
            1,
        ),
        paper("GGGG3", SealKind::Company, Classification::default(), 1),
        paper("HHHH11", SealKind::Fund, fund(Some("Logística")), 5),
        paper("IIII11", SealKind::Fund, fund(None), 9),
    ];
    let grades = Grades::stored([
        (
            GradeScope::Sector,
            "Financeiro".to_owned(),
            Grade::Perennial,
        ),
        (GradeScope::Asset, "GGGG3".to_owned(), Grade::Unstable),
        (GradeScope::FundSegment, "none".to_owned(), Grade::Unstable),
    ]);
    let catalog = Catalog::of(&papers, &grades);
    let sectors: Vec<(&str, u32)> = catalog
        .sectors
        .iter()
        .map(|s| (s.name.as_str(), s.count))
        .collect();
    assert_eq!(sectors, [("Água", 1), ("Financeiro", 5)]);
    let segment = &catalog.sectors[1].segments[0];
    assert_eq!(segment.key, "Financeiro|Intermediários|Bancos");
    assert_eq!(segment.name.as_deref(), Some("Bancos"));
    assert_eq!(segment.subsector.as_deref(), Some("Intermediários"));
    assert_eq!(segment.count, 4);
    assert_eq!(segment.examples, ["BBBB3", "DDDD4", "AAAA3"]);
    let funds: Vec<(&str, u32, usize)> = catalog
        .fund_segments
        .iter()
        .map(|s| (s.key.as_str(), s.count, s.examples.len()))
        .collect();
    assert_eq!(funds, [("Logística", 1, 1), ("none", 1, 0)]);
    assert_eq!(catalog.fund_segments[1].name, None);
    let coverage = catalog.coverage;
    assert_eq!((coverage.companies, coverage.companies_graded), (7, 6));
    assert_eq!((coverage.funds, coverage.funds_graded), (2, 1));
    for (scope, key, known) in [
        (GradeScope::Sector, "Financeiro", true),
        (GradeScope::Sector, "Tijolo", false),
        (
            GradeScope::Segment,
            "Financeiro|Intermediários|Bancos",
            true,
        ),
        (GradeScope::Segment, "Bancos", false),
        (GradeScope::FundSegment, "Logística", true),
        (GradeScope::FundSegment, "none", true),
        (GradeScope::FundSegment, "Shoppings", false),
        (GradeScope::Asset, "CCCC3", true),
        (GradeScope::Asset, "ZZZZ3", false),
    ] {
        assert_eq!(catalog.has(scope, key), known, "{scope:?} {key}");
    }
}

// -------------------------------------------------------------- nível --

#[test]
fn the_level_counts_only_what_applies() {
    use State::{Caution, Met, Missing, NotApplicable, Unmet};
    for (states, level) in [
        ([Met, Met, Met, Met], Level::AllMet),
        ([Met, NotApplicable, Met, Met], Level::AllMet),
        ([Met, Met, Met, Caution], Level::Caveat),
        ([NotApplicable, Caution, Met, Met], Level::Caveat),
        ([Met, Met, Caution, Caution], Level::Attention),
        ([Met, Met, Met, Unmet], Level::Attention),
        ([Met, Caution, Caution, Unmet], Level::Attention),
        ([Caution, Caution, Caution, Caution], Level::Attention),
        ([Met, Met, Unmet, Unmet], Level::NotMet),
        ([Missing, Missing, Unmet, Unmet], Level::NotMet),
        ([Missing, Met, Met, Met], Level::Incomplete),
        ([Missing, Met, Unmet, Met], Level::Incomplete),
        ([Missing, Caution, Caution, Met], Level::Incomplete),
        ([Missing, Missing, Missing, Missing], Level::Incomplete),
    ] {
        assert_eq!(Counts::of(states).level(), level, "{states:?}");
    }
}

#[test]
fn a_paper_without_a_seal_says_why() {
    for reason in NoSeal::ALL {
        assert_eq!(NoSeal::parse(reason.as_str()), Some(reason));
        let facts = PaperFacts::none(Some(SealKind::Fund), reason);
        assert_eq!(facts.kind(), Some(SealKind::Fund));
        let found = seal("AAAA11", &facts, &Choices::default(), TODAY);
        assert_eq!(found.level, Level::None);
        assert_eq!(found.reason, Some(reason));
        assert_eq!(found.counts, Counts::default());
        assert!(found.criteria.is_empty());
    }
    assert_eq!(NoSeal::parse("talvez"), None);
}

#[test]
fn the_seal_of_a_fund_has_its_four_criteria() {
    let facts = sealed(Classification::default(), Figures::Fund(fund()));
    assert_eq!(facts.kind(), Some(SealKind::Fund));
    let choices = graded(GradeScope::FundSegment, "none", Grade::Intermediate);
    let found = seal("AAAA11", &facts, &choices, TODAY);
    let order: Vec<&str> = found
        .criteria
        .iter()
        .map(|c| c.criterion.as_str())
        .collect();
    assert_eq!(order, ["vacancy", "properties", "leverage", "segment"]);
    assert_eq!(found.level, Level::Caveat);
    assert_eq!(found.counts.met, 3);
}

// ------------------------------------------------------------ limites --

fn limits(changes: &[(LimitKey, Option<Decimal>)]) -> Result<Limits, LimitError> {
    Limits::default().changed(changes)
}

#[test]
fn every_limit_has_a_name_and_a_default_inside_its_range() {
    let all: Vec<_> = definitions().collect();
    assert_eq!(all.len(), 14);
    for def in all {
        assert_eq!(LimitKey::parse(def.name), Some(def.key));
        assert_eq!(def.key.def(), def);
        assert!((def.min..=def.max).contains(&def.default), "{}", def.name);
        assert_eq!(Limits::default().value(def.key), Decimal::from(def.default));
        assert_eq!(Limits::default().custom(def.key), None);
    }
    assert_eq!(LimitKey::parse("altura"), None);
}

#[test]
fn a_persons_limit_changes_the_answer() {
    let own = limits(&[
        (LimitKey::DebtMetMax, Some(dec!(2.5))),
        (LimitKey::DebtCautionMax, Some(dec!(4))),
        (LimitKey::ProfitMetYears, Some(dec!(9))),
        (LimitKey::ListedMetYears, Some(dec!(3))),
        (LimitKey::ListedCautionYears, Some(dec!(1))),
        (LimitKey::TagAlongMetMin, Some(dec!(80))),
        (LimitKey::PropertiesMetMin, Some(dec!(13))),
        (LimitKey::VacancyMetMax, Some(dec!(2))),
        (LimitKey::LeverageMetMax, Some(dec!(11.5))),
    ])
    .unwrap();
    let c = with_debt([2021, 2022, 2023, 2024, 2025].map(|y| ratio(y, dec!(2.5))));
    assert_eq!(super::company::debt(&c, &own, TODAY).state, State::Met);
    let young = company(ten_years(9), since(4));
    assert_eq!(profit_of(&young).state, State::Unmet);
    assert_eq!(
        super::company::profit(&young, &own, TODAY).state,
        State::Met
    );
    let mut legal = company(ten_years(10), since(20));
    legal.governance = governance("ON", TODAY);
    let reading = super::tag_along::tag_along(&legal, &own, TODAY);
    assert_eq!(reading.state, State::Met);
    assert_eq!(reading.note, Some(Note::LegalMinimum));
    let f = fund();
    assert_eq!(
        super::fund::properties(&f, &own, TODAY).state,
        State::Caution
    );
    assert_eq!(super::fund::vacancy(&f, &own, TODAY).state, State::Caution);
    assert_eq!(super::fund::leverage(&f, &own, TODAY).state, State::Caution);
}

#[test]
fn a_limit_stays_in_range_and_in_order() {
    let key = LimitKey::DebtMetMax;
    assert!(limits(&[(key, Some(dec!(0)))]).is_ok());
    assert!(matches!(
        limits(&[(key, Some(dec!(-0.1)))]),
        Err(LimitError::OutOfRange {
            name: "debt_met_max",
            min: 0,
            max: 20,
            whole: ""
        })
    ));
    assert!(matches!(
        limits(&[(LimitKey::ProfitMetYears, Some(dec!(9.5)))]),
        Err(LimitError::OutOfRange { .. })
    ));
    assert!(matches!(
        limits(&[(key, Some(dec!(1.00001)))]),
        Err(LimitError::TooPrecise("debt_met_max"))
    ));
    // Iguais valem; invertidos, não.
    assert!(limits(&[(key, Some(dec!(3)))]).is_ok());
    assert_eq!(
        limits(&[(key, Some(dec!(3.1)))]),
        Err(LimitError::Inverted {
            met: "debt_met_max",
            caution: "debt_caution_max"
        })
    );
    assert!(matches!(
        limits(&[(LimitKey::PropertiesMetMin, Some(dec!(4)))]),
        Err(LimitError::Inverted { .. })
    ));
    assert!(matches!(
        limits(&[(LimitKey::ListedCautionYears, Some(dec!(11)))]),
        Err(LimitError::Inverted { .. })
    ));
    // Os dois juntos valem na ordem em que ficam.
    assert!(limits(&[
        (key, Some(dec!(4))),
        (LimitKey::DebtCautionMax, Some(dec!(5)))
    ])
    .is_ok());
}

#[test]
fn the_default_is_no_row_and_null_goes_back_to_it() {
    let key = LimitKey::VacancyMetMax;
    let own = limits(&[(key, Some(dec!(7)))]).unwrap();
    assert_eq!(own.custom(key), Some(dec!(7)));
    assert_eq!(own.changed(&[(key, None)]).unwrap(), Limits::default());
    assert_eq!(
        own.changed(&[(key, Some(dec!(5.0)))]).unwrap(),
        Limits::default()
    );
    // Guardado fora da faixa de hoje, ou na ordem errada, volta ao padrão.
    let stored = Limits::stored([
        (key, dec!(500)),
        (LimitKey::DebtMetMax, dec!(9)),
        (LimitKey::LeverageMetMax, dec!(20)),
    ]);
    assert_eq!(stored.custom(key), None);
    assert_eq!(stored.custom(LimitKey::DebtMetMax), None);
    assert_eq!(stored.custom(LimitKey::LeverageMetMax), Some(dec!(20)));
}

// -------------------------------------------------------- guardar --

#[test]
fn the_stored_facts_tolerate_a_newer_field_and_a_missing_one() {
    let facts = company(ten_years(10), since(20));
    let mut json = serde_json::to_value(&facts).unwrap();
    let back: CompanyFacts = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, facts);
    json["a_newer_number"] = serde_json::json!(1);
    json.as_object_mut().unwrap().remove("governance");
    json.as_object_mut().unwrap().remove("tag_along");
    let older: CompanyFacts = serde_json::from_value(json).unwrap();
    assert_eq!(older.governance, None);
    assert_eq!(older.tag_along, TagAlongReadings::default());
    assert_eq!(older.exercises, facts.exercises);
    // As leituras do tag along vão e voltam iguais.
    let tag_along = readings(dec!(80), PracticeAnswer::Partially, true);
    let stored = serde_json::to_string(&tag_along).unwrap();
    assert_eq!(
        serde_json::from_str::<TagAlongReadings>(&stored).unwrap(),
        tag_along
    );
    let fund_json = serde_json::to_value(fund()).unwrap();
    let back: FundFacts = serde_json::from_value(fund_json).unwrap();
    assert_eq!(back, fund());
}

#[test]
fn the_codes_go_both_ways() {
    for level in Level::ALL {
        let text = serde_json::to_value(level).unwrap();
        assert_eq!(text, level.as_str());
        assert_eq!(serde_json::from_value::<Level>(text).unwrap(), level);
    }
    for kind in [SealKind::Company, SealKind::Fund] {
        assert_eq!(SealKind::parse(kind.as_str()), Some(kind));
    }
    for code in ["perennial", "intermediate", "unstable"] {
        assert_eq!(Grade::parse(code).unwrap().as_str(), code);
    }
    for code in ["sector", "segment", "fund_segment", "asset"] {
        assert_eq!(GradeScope::parse(code).unwrap().as_str(), code);
    }
    for share in [ShareType::Common, ShareType::Preferred, ShareType::Unit] {
        assert_eq!(ShareType::parse(share.as_str()), Some(share));
    }
    for answer in PracticeAnswer::ALL {
        assert_eq!(PracticeAnswer::parse(answer.as_str()), Some(answer));
        assert_eq!(serde_json::to_value(answer).unwrap(), answer.as_str());
    }
    assert_eq!(Grade::parse("ruim"), None);
    assert_eq!(GradeScope::parse("pais"), None);
}

/// O nome, as respostas, o significado e as perguntas são os mesmos no
/// assistente, na tela e no documento.
#[test]
fn the_grade_texts_are_the_ones_of_the_screen_and_of_the_docs() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let screen = root.join("frontend/src/features/seal/sealText.ts");
    let screen = std::fs::read_to_string(screen).unwrap();
    let docs = std::fs::read_to_string(root.join("docs/selo.md")).unwrap();
    for grade in Grade::ALL {
        let (name, answers, meaning) = (grade.name(), grade.answers(), grade.meaning());
        let row = format!("| `{}` | {name} | {answers} | {meaning} |", grade.as_str());
        assert!(docs.contains(&row), "docs/selo.md: {row}");
        for text in [name, answers, meaning] {
            assert!(
                screen.contains(&format!("\"{text}\"")),
                "sealText.ts: {text}"
            );
        }
    }
    for (i, question) in GRADE_QUESTIONS.into_iter().enumerate() {
        let line = format!("{}. {question}\n", i + 1);
        assert!(
            docs.replace('\r', "").contains(&line),
            "docs/selo.md: {line}"
        );
        assert!(
            screen.contains(&format!("\"{question}\"")),
            "sealText.ts: {question}"
        );
    }
}
