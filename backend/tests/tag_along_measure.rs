//! A regra do tag along declarado com os arquivos de verdade da CVM: quantos
//! papéis ficam com número e quantos sem dado. Nada deles fica no repositório: o
//! teste só soma, e os caminhos vêm do ambiente.
//!
//! Fica fora do `cargo test` de sempre. Rodar com
//! `TAG_ALONG_FORM=<fre_cia_aberta_2022.zip> TAG_ALONG_REPORT=<cgvn_cia_aberta_AAAA.zip>
//! TAG_ALONG_YEAR=AAAA TAG_ALONG_PAPERS=<papeis> TAG_ALONG_LISTED=<códigos na lista da
//! B3, separados por vírgula> TAG_ALONG_EXPECTED=<a 100>,<entre 0 e 100>,<a 0>,<sem dado>
//! cargo test --test tag_along_measure -- --ignored --nocapture`. O arquivo de papéis
//! tem uma linha por papel: `código|nível|espécie|especificação|CNPJ|...`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::BufReader;

use prumo::domain::seal::facts::{
    governance, Classification, CompanyFacts, Figures, PaperFacts, Reading,
};
use prumo::domain::seal::tag_along::{
    DeclaredLine, FilesRead, GovernanceReport, IndexPresence, TagAlongReadings,
};
use prumo::domain::seal::{seal, Choices, Criterion, SealSource};
use prumo::fundamentals::tag_along::{parse_declared, parse_reports, DECLARED_YEAR};
use rust_decimal::Decimal;
use time::macros::date;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("defina {name}"))
}

fn open(name: &str) -> BufReader<File> {
    BufReader::new(File::open(env(name)).unwrap())
}

/// A especificação como a série da B3 a escreve, com o nível.
fn specification(level: &str, kind: &str) -> String {
    let level = match level {
        "novo_mercado" => "NM",
        "level_2" => "N2",
        "level_1" => "N1",
        _ => "",
    };
    format!("{kind:<8}{level}")
}

#[test]
#[ignore = "le os arquivos da CVM que nao ficam no repositorio"]
fn the_real_files_give_the_expected_count() {
    let mut lines: HashMap<String, Vec<DeclaredLine>> = HashMap::new();
    for row in parse_declared(open("TAG_ALONG_FORM"), DECLARED_YEAR).unwrap() {
        lines.entry(row.cnpj).or_default().push(row.line);
    }
    let year = env("TAG_ALONG_YEAR").parse().unwrap();
    let reports: HashMap<String, GovernanceReport> = parse_reports(open("TAG_ALONG_REPORT"), year)
        .unwrap()
        .into_iter()
        .map(|r| (r.cnpj, r.report))
        .collect();
    let listed = env("TAG_ALONG_LISTED");
    let listed: BTreeSet<&str> = listed.split(',').collect();
    println!(
        "{} companhias no formulario, {} no informe",
        lines.len(),
        reports.len()
    );

    let today = date!(2026 - 12 - 22);
    let read = FilesRead {
        declared: true,
        reports: true,
    };
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let (mut full, mut partial, mut zero, mut missing) = (0, 0, 0, 0);
    let papers = std::fs::read_to_string(env("TAG_ALONG_PAPERS")).unwrap();
    for paper in papers.lines().filter(|l| !l.is_empty()) {
        let fields: Vec<&str> = paper.split('|').collect();
        let cnpj: String = fields[4].chars().filter(char::is_ascii_digit).collect();
        let specification = specification(fields[1], fields[3]);
        // Um recibo ou direito não tem espécie: fica sem o nível, como no app.
        let Some(governance) = governance(&specification, today) else {
            println!("especificacao sem especie: {specification}");
            continue;
        };
        let facts = CompanyFacts {
            tag_along: TagAlongReadings::of(
                &governance,
                &specification,
                read,
                lines.get(&cnpj).map_or(&[], Vec::as_slice),
                reports.get(&cnpj).copied(),
                Some(IndexPresence {
                    listed: listed.contains(fields[0]),
                    on: today,
                }),
            ),
            governance: Some(governance),
            ..CompanyFacts::default()
        };
        let facts = PaperFacts {
            class: Classification::default(),
            reading: Reading::Sealed(Figures::Company(facts)),
        };
        let reading = seal(fields[0], &facts, &Choices::default(), today)
            .criteria
            .into_iter()
            .find(|r| r.criterion == Criterion::TagAlong)
            .unwrap();
        // Só os que dependem do estatuto têm os três fatos a mais.
        if reading.facts.len() == 2 {
            assert_eq!(reading.source, SealSource::B3Governance);
            continue;
        }
        match reading.value {
            Some(v) if v == Decimal::ONE_HUNDRED => full += 1,
            Some(v) if v.is_zero() => zero += 1,
            Some(_) => partial += 1,
            None => missing += 1,
        }
        let label = match (reading.value, reading.reason) {
            (Some(value), _) => format!("{} {:?}", value.normalize(), reading.state),
            (None, reason) => format!("sem dado {reason:?}"),
        };
        *counts.entry(label).or_default() += 1;
    }
    println!("{counts:#?}");
    let expected: Vec<usize> = env("TAG_ALONG_EXPECTED")
        .split(',')
        .map(|n| n.parse().unwrap())
        .collect();
    assert_eq!(vec![full, partial, zero, missing], expected);
}
