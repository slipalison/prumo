//! O que a prova do movimento lê, ajusta e compara (`movement_measure.rs`), e
//! os arquivos que a medida da carga também lê (`movement_load.rs`).
#![allow(dead_code)]

pub mod compare;
pub mod files;
pub mod ours;
pub mod theirs;

use files::Files;
use prumo::domain::movement::{Panel, PanelPaper, PaperDay, Series, TradedDay};

/// Os dias de cada papel, na ordem de `Files::papers`.
pub type Days = Vec<Vec<TradedDay>>;

/// A conta do Prumo sobre um jeito de ajustar.
pub struct Inputs {
    pub days: Days,
    pub market: Vec<Vec<PaperDay>>,
    pub panel: Panel,
}

impl Inputs {
    pub fn new(files: &Files, days: &Days, shares: Vec<Option<f64>>) -> Self {
        let papers: Vec<PanelPaper> = files
            .papers
            .iter()
            .zip(days)
            .zip(shares)
            .map(|((paper, days), shares)| PanelPaper {
                series: Series::new(paper.group, days.clone()),
                sector: None,
                shares,
                listed: 0,
            })
            .collect();
        let mut panel = Panel::new(files.dates.len(), 0, &papers);
        let market = papers.iter().map(|p| panel.read(p).0).collect();
        Self {
            days: days.clone(),
            market,
            panel,
        }
    }
}
