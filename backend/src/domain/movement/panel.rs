//! Todos os papéis juntos, na ordem em que a conta anda: primeiro a série de
//! cada um entra no grupo e no setor; com todos dentro, o mercado de cada
//! pregão fecha; só então cada papel se lê contra ele.

use std::collections::{BTreeMap, HashMap};

use super::{median, Crowd, CrowdDay, Group, Outlook, PaperDay, Series};

/// Um papel na janela.
#[derive(Debug, Clone)]
pub struct PanelPaper {
    pub series: Series,
    /// O setor dele no grupo, quando a fonte classifica.
    pub sector: Option<String>,
    /// Os títulos emitidos da classe, na base do último pregão.
    pub shares: Option<f64>,
    /// O pregão da estreia (0: antes da janela).
    pub listed: usize,
}

/// O mercado de cada grupo e de cada setor na janela.
#[derive(Debug, Clone)]
pub struct Panel {
    sessions: usize,
    /// Os pregões que a leitura escreve começam aqui.
    from: usize,
    crowds: BTreeMap<(Group, Option<String>), Crowd>,
    moves: HashMap<Group, Vec<f64>>,
    /// Os dias fora do comum de cada papel com leitura no último pregão.
    unusual_days: HashMap<Group, Vec<f64>>,
}

/// O grupo (`sector` vazio) ou o setor, pregão a pregão.
#[derive(Debug, Clone, PartialEq)]
pub struct CrowdHistory {
    pub group: Group,
    pub sector: Option<String>,
    pub days: Vec<CrowdDay>,
}

impl Panel {
    /// `papers`: todos os papéis da janela de `sessions` pregões; a leitura
    /// sai de `from` em diante.
    pub fn new<'a>(
        sessions: usize,
        from: usize,
        papers: impl IntoIterator<Item = &'a PanelPaper>,
    ) -> Self {
        let mut crowds: BTreeMap<(Group, Option<String>), Crowd> = Group::ALL
            .into_iter()
            .map(|group| ((group, None), Crowd::new(sessions)))
            .collect();
        for paper in papers {
            let group = paper.series.group();
            for sector in [None, paper.sector.clone()]
                .into_iter()
                .take(1 + usize::from(paper.sector.is_some()))
            {
                crowds
                    .entry((group, sector))
                    .or_insert_with(|| Crowd::new(sessions))
                    .add(&paper.series);
            }
        }
        // Sem papéis bastantes, o mercado do dia conta como parado.
        let moves = Group::ALL
            .into_iter()
            .filter_map(|group| {
                let crowd = crowds.get(&(group, None))?;
                let moves = crowd.moves().into_iter().map(Option::unwrap_or_default);
                Some((group, moves.collect()))
            })
            .collect();
        Self {
            sessions,
            from,
            crowds,
            moves,
            unusual_days: HashMap::new(),
        }
    }

    fn market(&self, group: Group) -> &[f64] {
        self.moves.get(&group).map_or(&[], Vec::as_slice)
    }

    /// Lê os dias do papel e os conta no grupo e no setor.
    pub fn read(&mut self, paper: &PanelPaper) -> (Vec<PaperDay>, Outlook) {
        let group = paper.series.group();
        let market = self.market(group);
        let mut days = paper
            .series
            .read(market, paper.shares, paper.listed, self.from);
        let outlook = paper.series.outlook(market, paper.shares);
        if let Some(crowd) = self.crowds.get_mut(&(group, None)) {
            crowd.count(&days);
        }
        if paper.sector.is_some() {
            if let Some(crowd) = self.crowds.get_mut(&(group, paper.sector.clone())) {
                crowd.place(&paper.series, &mut days);
                crowd.count(&days);
            }
        }
        if days.last().is_some_and(|d| d.reading.has_base()) {
            let unusual = days.iter().filter(|d| d.reading.is_unusual()).count();
            // Contagem de pregões: cabe exata em `f64`.
            self.unusual_days
                .entry(group)
                .or_default()
                .push(unusual as f64);
        }
        (days, outlook)
    }

    /// Quantos dias fora do comum o papel do meio da fila teve nos pregões
    /// lidos (dos que têm leitura no último).
    pub fn typical_unusual_days(&mut self, group: Group) -> Option<f64> {
        median(self.unusual_days.get_mut(&group)?)
    }

    /// Cada grupo e cada setor nos pregões lidos, depois de todos os papéis.
    pub fn crowds(&self) -> Vec<CrowdHistory> {
        self.crowds
            .iter()
            .map(|((group, sector), crowd)| {
                let moves = match sector {
                    Some(_) => crowd.moves(),
                    None => self.market(*group).iter().copied().map(Some).collect(),
                };
                CrowdHistory {
                    group: *group,
                    sector: sector.clone(),
                    days: crowd.days(&moves, self.from),
                }
            })
            .collect()
    }

    pub fn sessions(&self) -> usize {
        self.sessions
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading::testing::{flat_series, swinging};
    use super::super::Reading;
    use super::*;

    /// Um papel que oscila `swing` % por pregão (cada um a sua: quem anda
    /// igual ao mercado não tem oscilação própria) e acaba em `close`.
    fn paper(swing: f64, close: f64, sector: Option<&str>) -> PanelPaper {
        let mut days = swinging(62);
        for day in days.iter_mut().filter(|d| d.session % 2 == 1) {
            day.close = 100.0 + swing;
        }
        days[61].close = close;
        days[61].average = close;
        PanelPaper {
            series: Series::new(Group::Stocks, days),
            sector: sector.map(str::to_owned),
            shares: Some(1_000.0),
            listed: 0,
        }
    }

    #[test]
    fn each_paper_reads_against_its_group_and_counts_in_its_sector() {
        // Cinco ações caem 10% e uma sobe 10%; os FIIs estão parados.
        let mut papers: Vec<PanelPaper> = [1.0, 2.0, 3.0, 4.0, 5.0]
            .map(|swing| paper(swing, 90.0, Some("Energia")))
            .into();
        papers.push(paper(1.0, 110.0, Some("Energia")));
        papers.push(paper(1.0, 90.0, None));
        papers.push(PanelPaper {
            series: flat_series(Group::Funds, 62, 200.0, 1_000.0),
            sector: Some("Tijolo".into()),
            shares: None,
            listed: 0,
        });
        let mut panel = Panel::new(62, 60, &papers);
        assert_eq!(panel.sessions(), 62);
        let read: Vec<Vec<PaperDay>> = papers.iter().map(|p| panel.read(p).0).collect();
        // A mediana das ações é −10%: quem caiu isso foi com o mercado.
        assert!((read[0][1].market + 0.1).abs() < 1e-12);
        assert_eq!(read[0][1].reading, Reading::WithMarket);
        assert_eq!(read[5][1].reading, Reading::Backed);
        // O setor de quem subiu são as outras cinco; o do papel sem setor não
        // existe.
        assert_eq!(read[5][1].sector_papers, 5);
        assert!((read[5][1].sector_change.unwrap() + 0.1).abs() < 1e-12);
        assert_eq!(
            (read[6][1].sector_change, read[6][1].sector_papers),
            (None, 0)
        );
        let crowds = panel.crowds();
        let names: Vec<(Group, Option<&str>)> = crowds
            .iter()
            .map(|c| (c.group, c.sector.as_deref()))
            .collect();
        assert_eq!(
            names,
            [
                (Group::Stocks, None),
                (Group::Stocks, Some("Energia")),
                (Group::Funds, None),
                (Group::Funds, Some("Tijolo")),
            ]
        );
        let at = |i: usize| crowds[i].days[1];
        assert_eq!((at(0).counts.papers, at(1).counts.papers), (7, 6));
        assert_eq!((at(0).counts.unusual_up, at(1).counts.unusual_up), (1, 1));
        // O grupo sem cinco papéis conta como parado; o setor fica em branco.
        assert_eq!((at(2).change, at(3).change), (Some(0.0), None));
        assert_eq!(panel.typical_unusual_days(Group::Stocks), Some(0.0));
        assert_eq!(panel.typical_unusual_days(Group::Funds), None);
    }
}
