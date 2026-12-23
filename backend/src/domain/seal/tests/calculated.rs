//! A nota de estabilidade calculada na leitura do selo: quando ela vale, quando a da
//! pessoa a vence e por que ela falta. A conta dela está em
//! `domain::stability`.

use super::*;

const BANKS: &str = "Financeiro|Intermediários|Bancos";

/// Um segmento com 12% de anos no prejuízo contra 20% da bolsa (Intermediário) e
/// uma empresa com prejuízo em `losses` de dezesseis anos.
fn numbers(losses: i32) -> Stability {
    Stability {
        segment_loss_percent: dec!(12),
        market_loss_percent: dec!(20),
        segment_companies: 9,
        essential: false,
        loss_years: (2010..2010 + losses).collect(),
        measured_years: 16,
        through_crises: true,
        first_year: 2010,
        last_year: 2025,
    }
}

fn banks() -> Classification {
    classified("Financeiro", "Intermediários", "Bancos")
}

/// Uma companhia que atende aos outros três critérios.
fn beta(class: Classification, stability: Option<Stability>) -> PaperFacts {
    let figures = CompanyFacts {
        stability,
        ..company(ten_years(10), since(20))
    };
    sealed(class, Figures::Company(figures))
}

fn read(facts: &PaperFacts, choices: &Choices) -> (Seal, CriterionReading) {
    let found = seal("BETA3", facts, choices, TODAY);
    let segment = found.criteria.last().unwrap().clone();
    assert_eq!(segment.criterion, Criterion::Segment);
    (found, segment)
}

#[test]
fn without_the_persons_grade_the_calculated_one_answers() {
    for (losses, grade, state, level) in [
        (0, Grade::Perennial, State::Met, Level::AllMet),
        (2, Grade::Intermediate, State::Caution, Level::Caveat),
        (8, Grade::Unstable, State::Unmet, Level::Attention),
    ] {
        let (seal, segment) = read(&beta(banks(), Some(numbers(losses))), &Choices::default());
        assert_eq!((segment.state, segment.reason), (state, None));
        assert_eq!(segment.source, SealSource::Calculated);
        assert_eq!(segment.period, Period::years(2010, 2025));
        let detail = segment.segment.unwrap();
        assert_eq!((detail.grade, detail.grade_scope), (Some(grade), None));
        assert_eq!(detail.calculated, Some(numbers(losses)));
        assert_eq!(detail.segment_key.as_deref(), Some(BANKS));
        assert_eq!(seal.level, level);
    }
}

/// A da pessoa vence em cada escopo, mesmo a do setor contra a da empresa; sem
/// ela, volta a calculada.
#[test]
fn the_persons_grade_wins_in_every_scope_and_leaves_the_calculated_in_sight() {
    let facts = beta(banks(), Some(numbers(0)));
    for (scope, key) in [
        (GradeScope::Sector, "Financeiro"),
        (GradeScope::Segment, BANKS),
        (GradeScope::Asset, "BETA3"),
    ] {
        let mut choices = graded(scope, key, Grade::Unstable);
        let (_, segment) = read(&facts, &choices);
        assert_eq!(segment.state, State::Unmet, "{scope:?}");
        assert_eq!((segment.source, segment.period), (SealSource::Person, None));
        let detail = segment.segment.unwrap();
        assert_eq!(detail.grade, Some(Grade::Unstable));
        assert_eq!(detail.grade_scope, Some(scope));
        assert_eq!(detail.calculated, Some(numbers(0)), "{scope:?}");

        choices.grades.set(scope, key, None);
        let (_, segment) = read(&facts, &choices);
        assert_eq!(segment.source, SealSource::Calculated, "{scope:?}");
        assert_eq!(segment.state, State::Met);
    }
}

#[test]
fn the_missing_grade_says_if_it_is_the_reading_or_the_class() {
    // Classificada, sem conta: a DFP ainda não foi toda lida.
    let (seal, segment) = read(&beta(banks(), None), &Choices::default());
    assert_eq!(segment.state, State::Missing);
    assert_eq!(segment.reason, Some(Reason::StabilityNotRead));
    assert_eq!(segment.source, SealSource::Calculated);
    assert_eq!(segment.segment.unwrap().calculated, None);
    assert_eq!(seal.level, Level::Incomplete);
    // A da pessoa vale mesmo assim.
    let choices = graded(GradeScope::Sector, "Financeiro", Grade::Perennial);
    let (seal, segment) = read(&beta(banks(), None), &choices);
    assert_eq!((segment.state, segment.reason), (State::Met, None));
    assert_eq!(segment.source, SealSource::Person);
    assert_eq!(seal.level, Level::AllMet);
    // Sem classificação não há o que calcular: só a nota do ativo serve.
    let (_, segment) = read(&beta(Classification::default(), None), &Choices::default());
    assert_eq!(segment.reason, Some(Reason::SegmentNotGraded));
    assert_eq!(segment.source, SealSource::Person);
}

/// O FII segue só com a nota da pessoa.
#[test]
fn a_fund_has_no_calculated_grade() {
    let class = Classification {
        sector: Some("Tijolo".to_owned()),
        subsector: None,
        segment: Some("Logística".to_owned()),
    };
    let facts = sealed(class, Figures::Fund(fund()));
    let (seal, segment) = read(&facts, &Choices::default());
    assert_eq!(segment.reason, Some(Reason::SegmentNotGraded));
    assert_eq!((segment.source, segment.period), (SealSource::Person, None));
    assert_eq!(segment.segment.unwrap().calculated, None);
    assert_eq!(seal.level, Level::Incomplete);
}

/// Os fatos de antes da nota calculada (sem o campo) se leem, e o critério diz
/// que ela ainda não existe até a rodada seguinte.
#[test]
fn facts_from_before_the_calculated_grade_still_read() {
    let mut stored = serde_json::to_value(CompanyFacts {
        stability: Some(numbers(2)),
        ..company(ten_years(10), since(20))
    })
    .unwrap();
    let back: CompanyFacts = serde_json::from_value(stored.clone()).unwrap();
    assert_eq!(back.stability, Some(numbers(2)));
    stored.as_object_mut().unwrap().remove("stability");
    let older: CompanyFacts = serde_json::from_value(stored).unwrap();
    assert_eq!(older.exercises, back.exercises);
    let facts = sealed(banks(), Figures::Company(older));
    let (_, segment) = read(&facts, &Choices::default());
    assert_eq!(segment.reason, Some(Reason::StabilityNotRead));
}

#[test]
fn the_catalog_brings_the_calculated_grade_of_each_segment() {
    let with = |symbol: &str, class: Classification, stability: Option<Stability>| CatalogPaper {
        stability,
        ..paper(symbol, SealKind::Company, class, 1)
    };
    let papers = [
        // Papel de uma rodada anterior no meio de outros já calculados.
        with("AAAA3", banks(), None),
        with("BBBB3", banks(), Some(numbers(8))),
        with("CCCC3", classified("Água", "Água", "Água"), None),
        paper(
            "HHHH11",
            SealKind::Fund,
            Classification {
                segment: Some("Logística".to_owned()),
                ..Classification::default()
            },
            1,
        ),
    ];
    let graded = graded(GradeScope::Asset, "BBBB3", Grade::Perennial);
    let catalog = Catalog::of(&papers, &graded.grades);
    let of = |sector: usize| catalog.sectors[sector].segments[0].stability.clone();
    assert_eq!(of(0), None, "Água");
    // A nota do segmento, não a da empresa (que o histórico desce).
    assert_eq!(of(1).unwrap().segment_grade(), Grade::Intermediate);
    assert_eq!(catalog.market_loss_percent, Some(dec!(20)));
    assert_eq!(catalog.fund_segments[0].stability, None);
    let coverage = catalog.coverage;
    assert_eq!(
        (
            coverage.companies,
            coverage.companies_graded,
            coverage.companies_calculated
        ),
        (3, 1, 1)
    );
    let empty = Catalog::of(&papers[2..3], &graded.grades);
    assert_eq!(empty.market_loss_percent, None);
}
