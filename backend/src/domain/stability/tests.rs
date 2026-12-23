//! A nota calculada, regra por regra de docs/selo.md, com as bordas. Companhias
//! e números inventados.

use std::ops::RangeInclusive;

use rust_decimal_macros::dec;
use time::macros::date;

use super::*;

// -------------------------------------------------------------- peças --

const ENERGY: [&str; 3] = ["Utilidade Pública", "Energia Elétrica", "Energia Elétrica"];
const MINING: [&str; 3] = ["Materiais Básicos", "Mineração", "Minerais Metálicos"];
const STEEL: [&str; 3] = ["Materiais Básicos", "Siderurgia e Metalurgia", "Siderurgia"];
const PIPES: [&str; 3] = [
    "Materiais Básicos",
    "Siderurgia e Metalurgia",
    "Artefatos de Aço",
];

/// O último ano fechado das contas daqui.
const LAST: i32 = 2025;

fn class(levels: &[&str]) -> Classification {
    let level = |n: usize| levels.get(n).map(|name| (*name).to_owned());
    Classification {
        sector: level(0),
        subsector: level(1),
        segment: level(2),
    }
}

/// Os exercícios de `years`, com prejuízo nos `losses` primeiros.
fn results(cvm_code: i32, years: RangeInclusive<i32>, losses: usize) -> Vec<OperatingYear> {
    years
        .enumerate()
        .map(|(n, year)| OperatingYear {
            cvm_code,
            year,
            result: if n < losses { dec!(-1) } else { dec!(1) },
        })
        .collect()
}

fn registered(cvm_code: i32, activity: &str) -> RegisteredCompany {
    RegisteredCompany {
        cvm_code,
        activity: Some(activity.to_owned()),
        category: Some("Categoria A".to_owned()),
        market: Some("BOLSA".to_owned()),
    }
}

/// A conta das listadas (código, prejuízos em dez anos, degraus), sem ninguém
/// fora da bolsa.
fn listed_only(companies: &[(i32, usize, &[&str])]) -> LossRates {
    let years: Vec<OperatingYear> = companies
        .iter()
        .flat_map(|(code, losses, _)| results(*code, 2010..=2019, *losses))
        .collect();
    let listed = companies
        .iter()
        .map(|(code, _, levels)| (*code, class(levels)))
        .collect();
    LossRates::of(&years, &[], &listed, LAST).unwrap()
}

/// Os números de uma companhia sem histórico, com o segmento e a bolsa dados.
fn numbers(segment: Decimal, market: Decimal, essential: bool) -> Stability {
    Stability {
        segment_loss_percent: segment,
        market_loss_percent: market,
        segment_companies: 3,
        essential,
        loss_years: Vec::new(),
        measured_years: 0,
        through_crises: false,
        last_year: LAST,
    }
}

// ---------------------------------------------------- quando ela existe --

#[test]
fn the_year_closes_with_the_deadline_of_the_filings() {
    // Até março, o arquivo do ano passado pode ainda não existir.
    assert_eq!(last_closed_year(date!(2026 - 01 - 01)), 2024);
    assert_eq!(last_closed_year(date!(2026 - 03 - 31)), 2024);
    assert_eq!(last_closed_year(date!(2026 - 04 - 01)), 2025);
    assert_eq!(last_closed_year(date!(2026 - 12 - 31)), 2025);
}

#[test]
fn the_count_waits_for_every_closed_year() {
    let registry = [registered(1, "Extração Mineral")];
    let read = |years: &BTreeSet<i32>| read_in_full(years, &registry, 2025);
    let all: BTreeSet<i32> = (2010..=2025).collect();
    assert!(read(&all));
    // O do ano corrente nunca é preciso, e um buraco no meio não passa.
    assert!(read(&(2010..=2026).collect()));
    for missing in [2010, 2017, 2025] {
        let mut years = all.clone();
        years.remove(&missing);
        assert!(!read(&years), "{missing}");
    }
    assert!(!read(&BTreeSet::new()));
}

/// O cadastro de antes do mercado: as que saíram ficariam de fora, e a conta
/// sairia errada sem aviso.
#[test]
fn the_count_waits_for_the_market_of_the_registry() {
    let years: BTreeSet<i32> = (2010..=2025).collect();
    let before = RegisteredCompany {
        category: None,
        market: None,
        ..registered(1, "Extração Mineral")
    };
    assert!(!read_in_full(&years, &[], 2025));
    assert!(!read_in_full(
        &years,
        &[before.clone(), before.clone()],
        2025
    ));
    // Nem toda companhia tem o mercado no arquivo: uma já diz que ele foi lido.
    let one = registered(2, "Extração Mineral");
    assert!(read_in_full(&years, &[before, one], 2025));
}

// ------------------------------------------------------------- a nota --

#[test]
fn the_segment_grade_has_its_two_borders() {
    use Grade::{Intermediate, Perennial, Unstable};
    for (segment, essential, expected) in [
        (dec!(0), false, Perennial),
        (dec!(10), false, Perennial),
        (dec!(10.0001), false, Intermediate),
        (dec!(20), false, Intermediate),
        (dec!(20.0001), false, Unstable),
        // O essencial é estável até a média da bolsa, inclusive; acima, não.
        (dec!(10.0001), true, Perennial),
        (dec!(20), true, Perennial),
        (dec!(20.0001), true, Unstable),
    ] {
        let found = numbers(segment, dec!(20), essential).segment_grade();
        assert_eq!(found, expected, "{segment} {essential}");
    }
    // Bolsa sem prejuízo nenhum: ninguém fica acima dela.
    assert_eq!(
        numbers(dec!(0), dec!(0), false).segment_grade(),
        Grade::Perennial
    );
}

/// A média de dízimas perde a última casa: o que é igual continua igual.
#[test]
fn a_rounding_of_the_division_is_not_a_difference() {
    let third = dec!(100) / dec!(3);
    let half_of_it = dec!(100) / dec!(6);
    assert!(half_of_it * dec!(2) > third, "a sobra existe");
    let found = numbers(half_of_it, third, false);
    assert_eq!(found.segment_grade(), Grade::Perennial);
    let rates = LossRates::of(
        &[
            results(1, 2010..=2018, 3),
            results(2, 2010..=2018, 3),
            results(3, 2010..=2024, 5),
        ]
        .concat(),
        &[],
        &BTreeMap::from([(1, class(&MINING)), (2, class(&STEEL)), (3, class(&PIPES))]),
        LAST,
    )
    .unwrap();
    for (code, levels) in [(1, MINING), (2, STEEL), (3, PIPES)] {
        let found = rates.stability(code, &class(&levels)).unwrap();
        assert_eq!(found.segment_grade(), Grade::Intermediate, "{found:?}");
        assert_ne!(found.history(), History::Worse, "{found:?}");
    }
}

#[test]
fn the_history_needs_ten_years_and_the_crises() {
    let of = |losses, measured_years, through_crises| {
        Stability {
            loss_years: (2010..2010 + losses).collect(),
            measured_years,
            through_crises,
            ..numbers(dec!(15), dec!(20), false)
        }
        .history()
    };
    assert_eq!(of(0, 10, true), History::Clean);
    assert_eq!(of(0, 9, true), History::Short);
    assert_eq!(of(0, 16, false), History::Short);
    assert_eq!(of(0, 0, false), History::Short);
    assert_eq!(of(1, 10, true), History::Mixed);
    // Dois em dez são os 20% da bolsa: não é mais que ela.
    assert_eq!(of(2, 10, true), History::Mixed);
    assert_eq!(of(3, 14, true), History::Worse);
    assert_eq!(of(9, 9, true), History::Short);
}

#[test]
fn the_history_moves_the_grade_one_step() {
    use Grade::{Intermediate, Perennial, Unstable};
    // O segmento em cada nota, com a bolsa em 20%.
    for (segment, clean, worse) in [
        (dec!(5), Perennial, Intermediate),
        (dec!(15), Perennial, Unstable),
        (dec!(25), Intermediate, Unstable),
    ] {
        let base = numbers(segment, dec!(20), false);
        let with = |losses, measured_years| {
            Stability {
                loss_years: (2010..2010 + losses).collect(),
                measured_years,
                through_crises: true,
                ..base
            }
            .grade()
        };
        assert_eq!(with(0, 16), clean, "{segment}");
        assert_eq!(with(8, 16), worse, "{segment}");
        assert_eq!(with(2, 16), base.segment_grade(), "{segment}");
        assert_eq!(with(5, 6), base.segment_grade(), "{segment}");
    }
}

// ------------------------------------------------------- a conta da bolsa --

/// Quatro companhias, dez anos cada: 10% de prejuízo na energia; 40% e 60% na
/// mineração; 50% na siderurgia. A bolsa fica em 40%.
fn four() -> LossRates {
    listed_only(&[
        (1, 1, &ENERGY),
        (2, 4, &MINING),
        (3, 6, &MINING),
        (4, 5, &STEEL),
    ])
}

#[test]
fn each_step_is_pulled_by_the_one_above() {
    let rates = four();
    assert_eq!(rates.companies(), 4);
    let mining = rates.stability(2, &class(&MINING)).unwrap();
    assert_eq!(mining.market_loss_percent, dec!(40));
    assert_eq!(mining.segment_companies, 2);
    // Setor: (40 + 60 + 50 + 5 × 40) ÷ 8 = 43,75. Subsetor: (100 + 5 × 43,75) ÷ 7
    // = 45,535714…; segmento, com as mesmas duas: (100 + 5 × 45,535714…) ÷ 7.
    assert_eq!(mining.segment_loss_percent.round_dp(6), dec!(46.811224));
    // Setor da energia: (10 + 5 × 40) ÷ 6 = 35; subsetor: 30,833…; segmento:
    // 27,361…
    let energy = rates.stability(1, &class(&ENERGY)).unwrap();
    assert_eq!(energy.segment_loss_percent.round_dp(6), dec!(27.361111));
    assert!(energy.essential && !mining.essential);
    assert_eq!(energy.segment_grade(), Grade::Perennial);
    assert_eq!(mining.segment_grade(), Grade::Unstable);
}

#[test]
fn a_segment_without_companies_has_the_number_of_the_step_above() {
    let rates = four();
    // O segmento não tem companhia medida; o subsetor tem uma: (50 + 5 × 43,75)
    // ÷ 6.
    let pipes = rates.stability(99, &class(&PIPES)).unwrap();
    assert_eq!(pipes.segment_companies, 0);
    assert_eq!(pipes.segment_loss_percent.round_dp(6), dec!(44.791667));
    assert_eq!((pipes.losses(), pipes.measured_years), (0, 0));
    assert_eq!(pipes.history(), History::Short);
    // Nem o setor tem: o número é o da bolsa.
    let alone = rates
        .stability(99, &class(&["Saúde", "Equipamentos", "Equipamentos"]))
        .unwrap();
    assert_eq!(alone.segment_loss_percent, dec!(40));
    assert_eq!(alone.grade(), Grade::Intermediate);
    // A companhia que a B3 classifica só até o setor.
    let sector = rates.stability(2, &class(&["Materiais Básicos"])).unwrap();
    assert_eq!(sector.segment_loss_percent, dec!(43.75));
    assert_eq!(sector.segment_companies, 0);
    // Sem classificação não há nota.
    assert_eq!(rates.stability(2, &Classification::default()), None);
}

#[test]
fn a_catch_all_sector_or_subsector_pulls_nothing() {
    let other = ["Outros", "DIVERSOS", "Outros"];
    let rates = listed_only(&[(1, 0, &MINING), (2, 10, &other), (3, 10, &other)]);
    let found = rates.stability(2, &class(&other)).unwrap();
    let market = dec!(200) / dec!(3);
    assert_eq!(found.market_loss_percent.round_dp(6), market.round_dp(6));
    // Só o segmento conta, puxado direto pela bolsa: (200 + 5 × 66,67) ÷ 7.
    let expected = (dec!(200) + dec!(5) * market) / dec!(7);
    assert_eq!(found.segment_loss_percent.round_dp(6), expected.round_dp(6));
    assert_eq!(found.segment_companies, 2);
}

#[test]
fn only_measured_years_from_2010_count() {
    let mut years = results(1, 2004..=2015, 6);
    // Zero não é resultado.
    years.push(OperatingYear {
        cvm_code: 1,
        year: 2016,
        result: dec!(0),
    });
    // Cinco exercícios: não entra na conta, mas o histórico dela aparece.
    years.extend(results(2, 2012..=2016, 5));
    let listed = BTreeMap::from([(1, class(&MINING)), (2, class(&MINING))]);
    let rates = LossRates::of(&years, &[], &listed, LAST).unwrap();
    assert_eq!(rates.companies(), 1);
    let first = rates.stability(1, &class(&MINING)).unwrap();
    assert_eq!((first.losses(), first.measured_years), (0, 6));
    assert_eq!(first.market_loss_percent, dec!(0));
    assert_eq!(
        first.period(),
        Some(Period {
            from: "2010".into(),
            to: "2025".into()
        })
    );
    let second = rates.stability(2, &class(&MINING)).unwrap();
    assert_eq!((second.losses(), second.measured_years), (5, 5));
    assert_eq!(second.loss_years, [2012, 2013, 2014, 2015, 2016]);
    // Sem companhia medida não há conta.
    assert!(LossRates::of(&years[..5], &[], &listed, LAST).is_none());
    assert!(LossRates::of(&[], &[], &listed, LAST).is_none());
}

#[test]
fn the_crises_are_three_years() {
    let crossed = |missing: Option<i32>| {
        let years: Vec<OperatingYear> = results(1, 2010..=2025, 0)
            .into_iter()
            .filter(|r| Some(r.year) != missing)
            .collect();
        let listed = BTreeMap::from([(1, class(&MINING))]);
        let rates = LossRates::of(&years, &[], &listed, LAST).unwrap();
        rates.stability(1, &class(&MINING)).unwrap().history()
    };
    assert_eq!(crossed(None), History::Clean);
    assert_eq!(crossed(Some(2017)), History::Clean);
    for crisis in [2015, 2016, 2020] {
        assert_eq!(crossed(Some(crisis)), History::Short, "{crisis}");
    }
}

/// Quem fecha o exercício no meio do ano já entregou o do ano corrente: ele conta,
/// e o período dela vai até ele. O das outras segue no último ano que a bolsa fechou.
#[test]
fn a_newer_year_counts_and_the_period_reaches_it() {
    let mut years = results(1, 2010..=2026, 0);
    years[16].result = dec!(-3);
    years.extend(results(2, 2010..=2024, 0));
    let listed = BTreeMap::from([(1, class(&MINING)), (2, class(&MINING))]);
    let rates = LossRates::of(&years, &[], &listed, LAST).unwrap();
    let found = rates.stability(1, &class(&MINING)).unwrap();
    assert_eq!(
        (found.loss_years.as_slice(), found.measured_years),
        (&[2026][..], 17)
    );
    assert_eq!(found.period(), Period::years(2010, 2026));
    let other = rates.stability(2, &class(&MINING)).unwrap();
    assert_eq!(other.period(), Period::years(2010, 2025));
}

/// Os anos no prejuízo são os do balanço, em ordem, venham como vierem.
#[test]
fn the_loss_years_come_in_order() {
    let mut years = results(1, 2010..=2025, 0);
    for found in &mut years {
        if [2020, 2013].contains(&found.year) {
            found.result = dec!(-7);
        }
    }
    years.reverse();
    let listed = BTreeMap::from([(1, class(&MINING))]);
    let rates = LossRates::of(&years, &[], &listed, LAST).unwrap();
    let found = rates.stability(1, &class(&MINING)).unwrap();
    assert_eq!(found.loss_years, [2013, 2020]);
    assert_eq!((found.losses(), found.measured_years), (2, 16));
}

// --------------------------------------------------- quem saiu da bolsa --

/// Duas mineradoras e uma siderúrgica listadas, sem prejuízo; a companhia 9, que
/// saiu, deu prejuízo nos dez anos.
fn with_one_that_left(peers: [&str; 3], left: RegisteredCompany) -> LossRates {
    let years = [1, 2, 3, 9]
        .map(|code| results(code, 2010..=2019, if code == 9 { 10 } else { 0 }))
        .concat();
    let mut registry: Vec<RegisteredCompany> = (1..=3)
        .zip(peers)
        .map(|(code, activity)| registered(code, activity))
        .collect();
    registry.push(left);
    let listed = BTreeMap::from([(1, class(&MINING)), (2, class(&MINING)), (3, class(&STEEL))]);
    LossRates::of(&years, &registry, &listed, LAST).unwrap()
}

/// Quantas companhias há em cada degrau da mineração, com a bolsa.
fn along_mining(rates: &LossRates) -> [u32; 4] {
    let levels: Vec<String> = MINING.map(str::to_owned).to_vec();
    [0, 1, 2, 3].map(|depth| {
        rates
            .groups
            .get(&levels[..depth])
            .map_or(0, |g| g.companies)
    })
}

#[test]
fn who_left_joins_where_most_of_its_peers_are() {
    let ore = "Extração Mineral";
    let steel = "Metalurgia e Siderurgia";
    // Duas de duas no segmento.
    let rates = with_one_that_left([ore, ore, steel], registered(9, ore));
    assert_eq!(along_mining(&rates), [4, 4, 3, 3]);
    // Duas de três (67%) no segmento; a holding do ramo conta como o ramo.
    let rates = with_one_that_left(
        [ore, "Emp. Adm. Part. - Extração Mineral", ore],
        registered(9, "Emp. Adm. Part. - Extração Mineral"),
    );
    assert_eq!(along_mining(&rates), [4, 4, 3, 3]);
    // Uma em cada segmento: só o setor é o mesmo.
    let rates = with_one_that_left([ore, steel, ore], registered(9, ore));
    assert_eq!(along_mining(&rates), [4, 4, 2, 2]);
    // Uma só do ramo, ou nenhuma: só a bolsa.
    for activity in [steel, "Pesca"] {
        let rates = with_one_that_left([ore, ore, steel], registered(9, activity));
        assert_eq!(along_mining(&rates), [4, 3, 2, 2], "{activity}");
    }
}

#[test]
fn the_subsector_is_the_second_try() {
    let peers = [STEEL, PIPES, STEEL, PIPES, MINING].map(|l| levels(&class(&l)));
    assert_eq!(home(&peers), STEEL[..2]);
    // Três em cinco são os 60%; três em seis, não.
    assert_eq!(home(&peers[..3]), STEEL);
    let five = [STEEL, STEEL, STEEL, PIPES, MINING].map(|l| levels(&class(&l)));
    assert_eq!(home(&five), STEEL);
    let six = [STEEL, STEEL, STEEL, ENERGY, MINING, ENERGY].map(|l| levels(&class(&l)));
    assert_eq!(home(&six), STEEL[..1]);
    let apart = [STEEL, ENERGY].map(|l| levels(&class(&l)));
    assert_eq!(home(&apart), Levels::new());
    assert_eq!(home(&peers[..1]), Levels::new());
}

#[test]
fn who_never_had_shares_listed_stays_out() {
    let ore = "Extração Mineral";
    let left = registered(9, ore);
    let out = |company: RegisteredCompany| {
        let rates = with_one_that_left([ore, ore, ore], company);
        assert_eq!(rates.companies(), 3);
    };
    out(RegisteredCompany {
        category: Some("Categoria B".into()),
        ..left.clone()
    });
    out(RegisteredCompany {
        category: None,
        ..left.clone()
    });
    out(RegisteredCompany {
        market: Some("BALCÃO ORGANIZADO".into()),
        ..left.clone()
    });
    out(RegisteredCompany {
        market: None,
        ..left.clone()
    });
    out(registered(9, "Securitização de Recebíveis"));
    // Sem a atividade ela entra, só na bolsa.
    let rates = with_one_that_left(
        [ore, ore, ore],
        RegisteredCompany {
            activity: None,
            ..left
        },
    );
    assert_eq!(along_mining(&rates), [4, 3, 2, 2]);
}

/// Uma listada que a B3 não classifica conta na bolsa, e não diz onde está o
/// ramo dela.
#[test]
fn a_listed_company_without_a_class_counts_only_in_the_market() {
    let ore = "Extração Mineral";
    let years = [1, 2, 9].map(|code| results(code, 2010..=2019, 0)).concat();
    let registry = [1, 2, 9].map(|code| registered(code, ore));
    let listed = BTreeMap::from([(1, class(&MINING)), (2, Classification::default())]);
    let rates = LossRates::of(&years, &registry, &listed, LAST).unwrap();
    // A 9 tem uma só listada classificada do ramo: não basta.
    assert_eq!(along_mining(&rates), [3, 1, 1, 1]);
}

/// Os fatos guardam os números; a nota sai deles.
#[test]
fn the_numbers_go_to_the_facts_and_back() {
    let found = four().stability(2, &class(&MINING)).unwrap();
    let text = serde_json::to_string(&found).unwrap();
    assert!(!text.contains("grade"), "{text}");
    assert_eq!(serde_json::from_str::<Stability>(&text).unwrap(), found);
}
