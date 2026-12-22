//! O catálogo das notas de segmento: os setores e segmentos da B3 e os
//! segmentos de FII que existem entre os papéis com selo, com quantos papéis
//! há em cada um, e quantos a pessoa já cobriu com as notas dela.

use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::Decimal;

use super::facts::Classification;
use super::grades::{GradeScope, Grades, NO_SEGMENT};
use super::SealKind;
use crate::domain::fundamentals::fold;

/// Quantos códigos de exemplo cada segmento mostra.
const EXAMPLES: usize = 3;

/// Um papel que tem selo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPaper {
    pub symbol: String,
    pub kind: SealKind,
    pub class: Classification,
    /// O volume médio diário no Rastreador; `None` fora dele.
    pub liquidity: Option<Decimal>,
}

/// Um segmento que se pode avaliar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSegment {
    /// A chave da nota.
    pub key: String,
    /// `None` no FII.
    pub subsector: Option<String>,
    /// `None`: o administrador do FII não declara segmento.
    pub name: Option<String>,
    pub count: u32,
    /// Até [`EXAMPLES`] códigos, do mais negociado ao menos.
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSector {
    pub name: String,
    pub count: u32,
    pub segments: Vec<CatalogSegment>,
}

/// Quantos papéis com selo há, e quantos têm nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Coverage {
    pub companies: u32,
    pub companies_graded: u32,
    pub funds: u32,
    pub funds_graded: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Catalog {
    pub sectors: Vec<CatalogSector>,
    pub fund_segments: Vec<CatalogSegment>,
    pub coverage: Coverage,
    symbols: BTreeSet<String>,
}

/// Os papéis de um grupo, na ordem em que a tela lê: sem caixa nem acento.
type Groups<'a> = BTreeMap<(String, String), Vec<&'a CatalogPaper>>;

fn count(papers: &[&CatalogPaper]) -> u32 {
    u32::try_from(papers.len()).unwrap_or(u32::MAX)
}

/// Os papéis agrupados pelo que `key` diz; quem não tem fica de fora.
fn grouped<'a>(
    papers: impl IntoIterator<Item = &'a CatalogPaper>,
    key: impl Fn(&CatalogPaper) -> Option<String>,
) -> Groups<'a> {
    let mut groups: Groups<'a> = BTreeMap::new();
    for paper in papers {
        if let Some(key) = key(paper) {
            groups.entry((fold(&key), key)).or_default().push(paper);
        }
    }
    groups
}

/// Os mais negociados do segmento.
fn examples(papers: &[&CatalogPaper]) -> Vec<String> {
    let mut sorted = papers.to_vec();
    sorted.sort_by(|a, b| {
        b.liquidity
            .cmp(&a.liquidity)
            .then_with(|| a.symbol.cmp(&b.symbol))
    });
    sorted
        .into_iter()
        .take(EXAMPLES)
        .map(|p| p.symbol.clone())
        .collect()
}

fn sector(name: String, papers: &[&CatalogPaper]) -> CatalogSector {
    let segments = grouped(papers.iter().copied(), |p| {
        p.class.segment_key(SealKind::Company)
    })
    .into_iter()
    .map(|((_, key), papers)| {
        let class = papers.first().map(|p| p.class.clone()).unwrap_or_default();
        CatalogSegment {
            key,
            subsector: class.subsector,
            name: class.segment,
            count: count(&papers),
            examples: examples(&papers),
        }
    })
    .collect();
    CatalogSector {
        name,
        count: count(papers),
        segments,
    }
}

/// Os segmentos de FII; o que não declara vem por último, sem nome nem
/// exemplo (não é um segmento).
fn fund_segments<'a>(funds: impl IntoIterator<Item = &'a CatalogPaper>) -> Vec<CatalogSegment> {
    let mut segments: Vec<CatalogSegment> = grouped(funds, |p| p.class.segment_key(SealKind::Fund))
        .into_iter()
        .map(|((_, key), papers)| {
            let declared = key != NO_SEGMENT;
            CatalogSegment {
                subsector: None,
                name: declared.then(|| key.clone()),
                count: count(&papers),
                examples: if declared {
                    examples(&papers)
                } else {
                    Vec::new()
                },
                key,
            }
        })
        .collect();
    segments.sort_by_key(|s| s.name.is_none());
    segments
}

impl Catalog {
    /// O catálogo dos papéis com selo, e a cobertura das notas da pessoa.
    pub fn of(papers: &[CatalogPaper], grades: &Grades) -> Self {
        let of_kind = |kind: SealKind| papers.iter().filter(move |p| p.kind == kind);
        let graded = |kind: SealKind| {
            of_kind(kind)
                .filter(|p| grades.of(&p.symbol, kind, &p.class).is_some())
                .count()
        };
        let number = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Self {
            sectors: grouped(of_kind(SealKind::Company), |p| p.class.sector.clone())
                .into_iter()
                .map(|((_, name), papers)| sector(name, &papers))
                .collect(),
            fund_segments: fund_segments(of_kind(SealKind::Fund)),
            coverage: Coverage {
                companies: number(of_kind(SealKind::Company).count()),
                companies_graded: number(graded(SealKind::Company)),
                funds: number(of_kind(SealKind::Fund).count()),
                funds_graded: number(graded(SealKind::Fund)),
            },
            symbols: papers.iter().map(|p| p.symbol.clone()).collect(),
        }
    }

    /// Se a chave existe hoje no escopo: só ela recebe nota nova.
    pub fn has(&self, scope: GradeScope, key: &str) -> bool {
        match scope {
            GradeScope::Sector => self.sectors.iter().any(|s| s.name == key),
            GradeScope::Segment => self
                .sectors
                .iter()
                .flat_map(|s| &s.segments)
                .any(|s| s.key == key),
            GradeScope::FundSegment => {
                key == NO_SEGMENT || self.fund_segments.iter().any(|s| s.key == key)
            }
            GradeScope::Asset => self.symbols.contains(key),
        }
    }
}
