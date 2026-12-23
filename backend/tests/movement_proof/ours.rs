//! O ajuste do Prumo com os eventos da pesquisa.

use std::collections::HashMap;

use prumo::domain::b3_history::{
    stock_event, type_stock_of, EventSource, PriceEvent, PriceEventKind, YahooSplit,
};
use prumo::domain::income_auto::StockAnnouncement;
use prumo::domain::movement::adjusted::traded_days;

use super::files::{day, table, Files};
use super::Days;

fn events(files: &Files) -> Vec<Vec<PriceEvent>> {
    let by_isin = files.by_isin();
    let mut out = vec![Vec::new(); files.papers.len()];
    let mut seen = std::collections::HashSet::new();
    for row in table("desdobramentos.csv") {
        let Some(&paper) = by_isin.get(row["isin"].as_str()) else {
            continue;
        };
        let event = StockAnnouncement {
            issuer: row["issuer"].clone(),
            isin: row["isin"].clone(),
            label: row["label"].clone(),
            record_date: day(&row["record_date"]),
            factor: row["factor"].parse().unwrap(),
            approved_on: None,
        };
        let key = (
            paper,
            event.record_date,
            event.label.clone(),
            event.factor.normalize(),
        );
        if seen.insert(key) {
            out[paper].push(stock_event(&event));
        }
    }
    let mut cash: HashMap<(String, String), Vec<PriceEvent>> = HashMap::new();
    for row in table("proventos.csv") {
        cash.entry((row["issuer"].clone(), row["type_stock"].clone()))
            .or_default()
            .push(PriceEvent {
                record_date: day(&row["record_date"]),
                label: row["label"].clone(),
                kind: PriceEventKind::Cash {
                    amount: row["rate"].parse().unwrap(),
                    source: EventSource::B3History,
                },
            });
    }
    for (paper, events) in files.papers.iter().zip(&mut out) {
        let class = type_stock_of(&paper.isin).unwrap_or_default();
        events.extend(
            cash.get(&(paper.issuer.clone(), class))
                .into_iter()
                .flatten()
                .cloned(),
        );
        events.retain(|e| e.record_date >= files.dates[0]);
    }
    out
}

/// Os dias pelo ajuste do Prumo; sem `restored`, com o número de negócios
/// como a B3 o publica.
pub fn adjust(files: &Files, restored: bool) -> Days {
    let mut yahoo: HashMap<String, Vec<YahooSplit>> = HashMap::new();
    for row in table("desdobramentos_yahoo.csv") {
        yahoo
            .entry(row["symbol"].trim_end_matches(".SA").to_owned())
            .or_default()
            .push(YahooSplit {
                ex_date: day(&row["ex_date"]),
                factor: row["factor"].parse().unwrap(),
            });
    }
    files
        .papers
        .iter()
        .zip(events(files))
        .map(|(paper, events)| {
            let splits = yahoo.get(&paper.symbol).map_or(&[][..], Vec::as_slice);
            let mut days = traded_days(&paper.days, &events, splits);
            if !restored {
                for (day, raw) in days.iter_mut().zip(&paper.days) {
                    day.trades = raw.trades;
                }
            }
            days
        })
        .collect()
}

/// Os passos em que os dois ajustes não concordam.
pub fn differences(files: &Files, theirs: &Days, ours: &Days) -> Vec<String> {
    let mut out = Vec::new();
    for ((paper, theirs), ours) in files.papers.iter().zip(theirs).zip(ours) {
        for (a, b) in theirs.iter().zip(ours) {
            if super::compare::same_step(a, b) {
                continue;
            }
            out.push(format!(
                "{} {}: pesquisa ×{:.4} +{:.4}{}; Prumo ×{:.4} +{:.4}{}",
                paper.symbol,
                files.dates[a.session],
                a.multiplier,
                a.cash,
                if a.broken { " quebra" } else { "" },
                b.multiplier,
                b.cash,
                if b.broken { " quebra" } else { "" },
            ));
        }
    }
    out
}
