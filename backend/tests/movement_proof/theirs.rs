//! O ajuste da pesquisa, para a conta do Prumo receber os mesmos passos que a
//! dela recebeu: o evento cai no primeiro pregão da bolsa depois da data com,
//! o do Yahoo sai com um da B3 a até três pregões, o grande que o preço não
//! confirma procura o lugar a até três pregões, e o que não acha quebra.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use prumo::domain::movement::{Group, TradedDay};
use rust_decimal::prelude::ToPrimitive;

use super::files::{day, table, Files, Paper};
use super::Days;

/// A soma dos `ln` dos fatores que caem em cada pregão de cada papel, e os
/// que não têm fator.
#[derive(Default)]
struct Events {
    splits: BTreeMap<(usize, usize), f64>,
    others: BTreeSet<(usize, usize)>,
}

fn close(paper: &Paper, i: usize) -> f64 {
    paper.days[i].close.to_f64().unwrap()
}

fn events(files: &Files) -> Events {
    let by_isin = files.by_isin();
    let mut out = Events::default();
    let mut seen = BTreeSet::new();
    for row in table("desdobramentos.csv") {
        let Some(&paper) = by_isin.get(row["isin"].as_str()) else {
            continue;
        };
        let factor: f64 = row["factor"].parse().unwrap();
        let (date, label) = (day(&row["record_date"]), row["label"].as_str());
        let key = (paper, date, label.to_owned(), format!("{factor:.6}"));
        let session = files.dates.partition_point(|d| *d <= date);
        if !seen.insert(key) || date < files.dates[0] || session >= files.dates.len() {
            continue;
        }
        let log = match label {
            "DESDOBRAMENTO" | "BONIFICACAO" => (1.0 + factor / 100.0).ln(),
            "GRUPAMENTO" => factor.ln(),
            _ => {
                out.others.insert((paper, session));
                continue;
            }
        };
        *out.splits.entry((paper, session)).or_default() += log;
    }
    add_yahoo(files, &mut out);
    out
}

fn add_yahoo(files: &Files, events: &mut Events) {
    let by_symbol: HashMap<&str, usize> = files
        .papers
        .iter()
        .enumerate()
        .map(|(i, p)| (p.symbol.as_str(), i))
        .collect();
    for row in table("desdobramentos_yahoo.csv") {
        let date = day(&row["ex_date"]);
        let session = files.dates.partition_point(|d| *d < date);
        let Some(&paper) = by_symbol.get(row["symbol"].trim_end_matches(".SA")) else {
            continue;
        };
        let near = events
            .splits
            .range((paper, session.saturating_sub(3))..=(paper, session + 3))
            .next()
            .is_some();
        if date < files.dates[0] || session >= files.dates.len() || near {
            continue;
        }
        let factor: f64 = row["factor"].parse().unwrap();
        *events.splits.entry((paper, session)).or_default() += factor.ln();
    }
}

/// O passo cru, em `ln`, do último negócio antes de `session` ao primeiro
/// dali em diante, e o índice deste.
fn raw_step(paper: &Paper, session: usize) -> Option<(f64, usize)> {
    let next = paper.days.partition_point(|d| d.session < session);
    if next == 0 || next == paper.days.len() {
        return None;
    }
    Some(((close(paper, next) / close(paper, next - 1)).ln(), next))
}

/// Onde o evento entra: o índice do dia, ou `Err` com o dia que quebra.
fn settle(paper: &Paper, session: usize, log: f64) -> Option<Result<usize, usize>> {
    let (raw, at) = raw_step(paper, session)?;
    let rest = (raw + log).abs();
    if log.abs() <= 0.25 || rest < 0.5 * raw.abs() || rest < 0.2 {
        return Some(Ok(at));
    }
    let moved = [1_isize, -1, 2, -2, 3, -3].into_iter().find_map(|by| {
        let session = session.checked_add_signed(by).filter(|s| *s > 0)?;
        let (raw, at) = raw_step(paper, session)?;
        ((raw + log).abs() < 0.2 && raw.abs() > 0.25).then_some(at)
    });
    Some(moved.ok_or(at))
}

/// Os proventos por pregão de efeito de cada papel.
fn dividends(files: &Files) -> BTreeMap<(usize, usize), f64> {
    let mut by_class: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, paper) in files.papers.iter().enumerate() {
        if let Some(class) = prumo::domain::b3_history::type_stock_of(&paper.isin) {
            by_class
                .entry((paper.issuer.clone(), class))
                .or_default()
                .push(i);
        }
    }
    let mut out = BTreeMap::new();
    for row in table("proventos.csv") {
        let date = day(&row["record_date"]);
        if date < files.dates[0] || date >= *files.dates.last().unwrap() {
            continue;
        }
        let class = match row["type_stock"].as_str() {
            "CDA" => "UNT",
            class => class,
        };
        let session = files.dates.partition_point(|d| *d <= date);
        let papers = by_class.get(&(row["issuer"].clone(), class.to_owned()));
        for &paper in papers.into_iter().flatten() {
            *out.entry((paper, session)).or_default() += row["rate"].parse::<f64>().unwrap();
        }
    }
    out
}

pub fn adjust(files: &Files) -> Days {
    let events = events(files);
    let mut days: Days = files
        .papers
        .iter()
        .map(|paper| {
            paper
                .days
                .iter()
                .enumerate()
                .map(|(i, d)| TradedDay {
                    session: d.session,
                    close: close(paper, i),
                    average: d.average,
                    trades: d.trades,
                    quantity: d.quantity,
                    value: d.value,
                    multiplier: 1.0,
                    cash: 0.0,
                    event: None,
                    broken: false,
                })
                .collect()
        })
        .collect();
    for (&(paper, session), &log) in &events.splits {
        if log.abs() < 1e-9 {
            continue;
        }
        match settle(&files.papers[paper], session, log) {
            Some(Ok(at)) => days[paper][at].multiplier *= log.exp(),
            Some(Err(at)) => days[paper][at].broken = true,
            None => {}
        }
    }
    for &(paper, session) in &events.others {
        let at = days[paper].partition_point(|d| d.session < session);
        if let Some(day) = days[paper].get_mut(at) {
            day.broken = true;
        }
    }
    for ((paper, session), amount) in dividends(files) {
        let at = days[paper].partition_point(|d| d.session < session);
        if at == 0 || at == days[paper].len() {
            continue;
        }
        let previous = days[paper][at - 1].close;
        let day = &mut days[paper][at];
        if amount / previous > 0.5 {
            day.broken = true;
        } else {
            // Na pesquisa o provento é por ação de depois do evento.
            day.cash += amount * day.multiplier;
        }
    }
    days
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// As ações emitidas de cada papel como a pesquisa as achou: as da classe,
/// pelo capital da CVM; as cotas, pelo total da B3.
pub fn shares(files: &Files) -> Vec<Option<f64>> {
    let mut code_of: HashMap<String, String> = HashMap::new();
    for row in table("emissor_cvm.csv") {
        if !row["cvm_code"].trim().is_empty() {
            code_of.insert(row["issuer"].clone(), row["cvm_code"].clone());
        }
    }
    let capital = table("capital_por_classe.csv");
    let by_code: HashMap<&str, usize> = capital
        .iter()
        .enumerate()
        .map(|(i, r)| (r["cvm_code"].as_str(), i))
        .collect();
    let by_cnpj: HashMap<String, usize> = capital
        .iter()
        .enumerate()
        .map(|(i, r)| (digits(&r["cnpj"]), i))
        .collect();
    let mut by_ticker: HashMap<String, String> = HashMap::new();
    let mut by_root: HashMap<String, String> = HashMap::new();
    for row in table("cvm_tickers.csv") {
        let cnpj = digits(&row["cnpj"]);
        if let Some(root) = row["ticker"].get(..4) {
            by_root
                .entry(root.to_owned())
                .or_insert_with(|| cnpj.clone());
        }
        by_ticker.insert(row["ticker"].clone(), cnpj);
    }
    let totals: HashMap<String, f64> = table("acoes_emitidas_hoje.csv")
        .into_iter()
        .map(|r| (r["issuer"].clone(), r["total_shares"].parse().unwrap()))
        .collect();
    let of = |paper: &Paper| -> Option<f64> {
        if paper.group == Group::Funds {
            return totals.get(&paper.issuer).copied();
        }
        let column = match prumo::domain::b3_history::type_stock_of(&paper.isin)?.as_str() {
            "ON" => "common",
            "PN" => "preferred",
            _ => return None,
        };
        let row = match code_of.get(&paper.issuer) {
            Some(code) => by_code.get(code.as_str()),
            None => by_ticker
                .get(&paper.symbol)
                .or_else(|| by_root.get(&paper.issuer))
                .and_then(|cnpj| by_cnpj.get(cnpj)),
        };
        capital[*row?][column].parse().ok()
    };
    files
        .papers
        .iter()
        .map(|p| of(p).filter(|s| *s > 0.0))
        .collect()
}
