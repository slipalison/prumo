//! Os arquivos da pesquisa.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::path::PathBuf;

use prumo::domain::b3_history::HistoryKind;
use prumo::domain::movement::adjusted::RawDay;
use prumo::domain::movement::Group;
use rust_decimal::Decimal;
use time::macros::format_description;
use time::Date;

pub type Row = HashMap<String, String>;

pub struct Paper {
    pub isin: String,
    pub symbol: String,
    pub issuer: String,
    pub group: Group,
    pub days: Vec<RawDay>,
}

/// Uma linha das classes da pesquisa: as colunas na ordem do arquivo.
pub struct Expected {
    pub paper: usize,
    pub session: usize,
    pub cells: Vec<String>,
}

pub struct Files {
    pub dates: Vec<Date>,
    /// O primeiro pregão que a comparação cobra.
    pub from: usize,
    pub papers: Vec<Paper>,
    pub columns: HashMap<String, usize>,
    pub expected: Vec<Expected>,
}

pub fn day(text: &str) -> Date {
    Date::parse(text, format_description!("[year]-[month]-[day]")).unwrap()
}

fn path(variable: &str) -> PathBuf {
    PathBuf::from(std::env::var(variable).unwrap_or_else(|_| panic!("defina {variable}")))
}

fn reader(variable: &str) -> csv::Reader<File> {
    csv::Reader::from_path(path(variable)).unwrap()
}

/// Os pregões e as classes, linha a linha.
pub fn quotes() -> csv::Reader<File> {
    reader("PRUMO_MOVEMENT_QUOTES")
}

pub fn classes() -> csv::Reader<File> {
    reader("PRUMO_MOVEMENT_CLASSES")
}

/// As linhas de um arquivo da pasta dos eventos, pelo nome da coluna.
pub fn table(name: &str) -> Vec<Row> {
    csv::Reader::from_path(path("PRUMO_MOVEMENT_DATA").join(name))
        .unwrap()
        .deserialize()
        .map(Result::unwrap)
        .collect()
}

impl Files {
    pub fn read(from: &str) -> Self {
        let mut classes = classes();
        let columns: HashMap<String, usize> = classes
            .headers()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, name)| (name.to_owned(), i))
            .collect();
        let rows: Vec<Vec<String>> = classes
            .records()
            .map(|r| r.unwrap().iter().map(str::to_owned).collect())
            .collect();
        let dates: BTreeSet<Date> = rows.iter().map(|r| day(&r[1])).collect();
        let dates: Vec<Date> = dates.into_iter().collect();
        let papers = papers(&dates);
        let by_isin: HashMap<&str, usize> = papers
            .iter()
            .enumerate()
            .map(|(i, p)| (p.isin.as_str(), i))
            .collect();
        let expected = rows
            .into_iter()
            .map(|cells| Expected {
                paper: by_isin[cells[0].as_str()],
                session: dates.binary_search(&day(&cells[1])).unwrap(),
                cells,
            })
            .collect();
        Self {
            from: dates.partition_point(|d| *d < day(from)),
            dates,
            papers,
            columns,
            expected,
        }
    }

    /// Onde cada ISIN está em `papers`.
    pub fn by_isin(&self) -> HashMap<&str, usize> {
        self.papers
            .iter()
            .enumerate()
            .map(|(i, p)| (p.isin.as_str(), i))
            .collect()
    }
}

/// Os papéis, em ordem de ISIN, com os pregões de `dates`.
fn papers(dates: &[Date]) -> Vec<Paper> {
    let mut papers: HashMap<String, Paper> = HashMap::new();
    for row in quotes().records() {
        let row = row.unwrap();
        let date = day(&row[4]);
        if date < dates[0] {
            continue;
        }
        let kind = HistoryKind::parse(&row[3]).unwrap();
        let paper = papers.entry(row[0].to_owned()).or_insert_with(|| Paper {
            isin: row[0].to_owned(),
            symbol: String::new(),
            issuer: row[2].to_owned(),
            group: Group::of(kind).unwrap(),
            days: Vec::new(),
        });
        // O último ticker do papel.
        row[1].clone_into(&mut paper.symbol);
        paper.days.push(RawDay {
            session: dates.binary_search(&date).unwrap(),
            date,
            close: row[11].parse::<Decimal>().unwrap(),
            average: row[10].parse().unwrap(),
            trades: row[12].parse().unwrap(),
            quantity: row[13].parse().unwrap(),
            value: row[14].parse::<f64>().unwrap() * 0.01,
        });
    }
    let mut papers: Vec<Paper> = papers.into_values().collect();
    papers.sort_by(|a, b| a.isin.cmp(&b.isin));
    for paper in &mut papers {
        paper.days.sort_by_key(|d| d.session);
    }
    papers
}
