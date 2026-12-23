//! A nota de estabilidade calculada com os arquivos de verdade da CVM, contra as
//! notas da pesquisa que escreveu a regra. Nada deles fica no repositório: os
//! caminhos vêm do ambiente, e o teste só compara e soma.
//!
//! Fica fora do `cargo test` de sempre. Rodar com
//! `PRUMO_PANEL=<painel.csv> PRUMO_REGISTRY=<cad_cia_aberta.csv>
//! PRUMO_PAPERS=<papeis.csv> PRUMO_GRADES=<notas.csv>
//! cargo test --test stability_measure -- --ignored --nocapture`:
//!
//! - o painel: `cvm,ano,oper,...`, o resultado da operação por exercício;
//! - o cadastro da CVM, como ela o publica (`;`, ISO-8859-1);
//! - os papéis: `symbol,cvm,setor,subsetor,segmento,...`;
//! - as notas: `symbol,risco_segmento,essencial,nota_segmento,anos_prejuizo,
//!   anos,nota,...`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, HashMap};

use prumo::domain::seal::facts::Classification;
use prumo::domain::seal::grades::Grade;
use prumo::domain::stability::{History, LossRates, OperatingYear, RegisteredCompany, Stability};
use prumo::fundamentals::cvm::parse_registry;
use rust_decimal::Decimal;

type Row = HashMap<String, String>;

/// O último ano dos arquivos da pesquisa.
const LAST: i32 = 2025;

fn file(variable: &str) -> Vec<u8> {
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("defina {variable}"));
    std::fs::read(path).unwrap()
}

/// As linhas de um CSV do ambiente, pelo nome da coluna.
fn table(variable: &str) -> Vec<Row> {
    csv::Reader::from_reader(file(variable).as_slice())
        .deserialize()
        .map(Result::unwrap)
        .collect()
}

fn text(row: &Row, column: &str) -> Option<String> {
    Some(row[column].trim().to_owned()).filter(|t| !t.is_empty())
}

fn code(row: &Row, column: &str) -> i32 {
    row[column].parse().unwrap()
}

/// O resultado da operação; a célula vazia e o zero não são resultado.
fn operated(rows: &[Row]) -> Vec<OperatingYear> {
    rows.iter()
        .filter_map(|row| {
            Some(OperatingYear {
                cvm_code: code(row, "cvm"),
                year: code(row, "ano"),
                result: text(row, "oper")?.parse().unwrap(),
            })
        })
        .collect()
}

/// O cadastro da CVM, pelo leitor que o grava no banco.
fn registered() -> Vec<RegisteredCompany> {
    parse_registry(file("PRUMO_REGISTRY").as_slice())
        .unwrap()
        .into_iter()
        .map(|r| RegisteredCompany {
            cvm_code: r.cvm_code,
            activity: r.sector,
            category: r.category,
            market: r.market,
        })
        .collect()
}

fn class(row: &Row) -> Classification {
    Classification {
        sector: text(row, "setor"),
        subsector: text(row, "subsetor"),
        segment: text(row, "segmento"),
    }
}

/// A nota como a pesquisa a escreve.
fn named(grade: Grade) -> &'static str {
    match grade {
        Grade::Perennial => "Perene",
        Grade::Intermediate => "Intermediário",
        Grade::Unstable => "Instável",
    }
}

/// O que a pesquisa diz de um papel, nas mesmas palavras de [`ours`].
fn theirs(row: &Row) -> String {
    let share: Decimal = row["risco_segmento"].parse().unwrap();
    let years = match text(row, "anos") {
        Some(years) => format!("{} de {years}", row["anos_prejuizo"]),
        None => "curto".to_owned(),
    };
    format!(
        "{} (segmento {} com {:.4}%, essencial {}, {years})",
        row["nota"],
        row["nota_segmento"],
        share * Decimal::ONE_HUNDRED,
        row["essencial"] == "True",
    )
}

fn ours(found: &Stability) -> String {
    let years = if found.history() == History::Short {
        "curto".to_owned()
    } else {
        format!("{} de {}", found.losses(), found.measured_years)
    };
    format!(
        "{} (segmento {} com {:.4}%, essencial {}, {years})",
        named(found.grade()),
        named(found.segment_grade()),
        found.segment_loss_percent.round_dp(4),
        found.essential,
    )
}

#[test]
#[ignore = "le os arquivos da CVM e da pesquisa que nao ficam no repositorio"]
fn the_real_files_give_the_grades_of_the_research() {
    let papers = table("PRUMO_PAPERS");
    let registry = registered();
    let listed: BTreeMap<i32, Classification> =
        papers.iter().map(|p| (code(p, "cvm"), class(p))).collect();
    let results = operated(&table("PRUMO_PANEL"));
    let rates = LossRates::of(&results, &registry, &listed, LAST).unwrap();
    let today = LossRates::of(&results, &[], &listed, LAST)
        .unwrap()
        .companies();
    println!(
        "{} companhias na conta: {today} na bolsa hoje e {} que sairam",
        rates.companies(),
        rates.companies() - today
    );

    let expected: HashMap<String, Row> = table("PRUMO_GRADES")
        .into_iter()
        .map(|row| (row["symbol"].clone(), row))
        .collect();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut different = Vec::new();
    for paper in &papers {
        let symbol = &paper["symbol"];
        let found = rates.stability(code(paper, "cvm"), &class(paper)).unwrap();
        *counts.entry(named(found.grade())).or_default() += 1;
        let (ours, theirs) = (ours(&found), theirs(&expected[symbol]));
        if ours != theirs {
            different.push(format!("{symbol}: {ours}; na pesquisa, {theirs}"));
        }
    }
    println!(
        "{} papeis: {counts:?}, {} iguais",
        papers.len(),
        papers.len() - different.len()
    );
    assert!(different.is_empty(), "{}", different.join("\n"));
}
