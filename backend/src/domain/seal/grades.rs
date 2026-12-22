//! As notas de segmento: a estabilidade que a pessoa vê num setor, num
//! segmento, num segmento de FII ou num ativo. É opinião dela: o Prumo não
//! traz nota pronta nem sugere uma.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::facts::Classification;
use super::{SealKind, State};

/// A chave da nota do FII cujo administrador não declara segmento.
pub const NO_SEGMENT: &str = "none";

/// A nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    /// Perene.
    Perennial,
    /// Intermediário.
    Intermediate,
    /// Instável.
    Unstable,
}

impl Grade {
    const ALL: [Grade; 3] = [Grade::Perennial, Grade::Intermediate, Grade::Unstable];

    pub fn as_str(self) -> &'static str {
        match self {
            Grade::Perennial => "perennial",
            Grade::Intermediate => "intermediate",
            Grade::Unstable => "unstable",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Grade::ALL.into_iter().find(|g| g.as_str() == value)
    }

    /// O estado do critério de segmento com esta nota.
    pub fn state(self) -> State {
        match self {
            Grade::Perennial => State::Met,
            Grade::Intermediate => State::Caution,
            Grade::Unstable => State::Unmet,
        }
    }
}

/// A que a nota se refere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradeScope {
    /// O setor da B3.
    Sector,
    /// `setor|subsetor|segmento` da B3.
    Segment,
    /// O segmento que o administrador do FII declara.
    FundSegment,
    /// O código do ativo.
    Asset,
}

impl GradeScope {
    const ALL: [GradeScope; 4] = [
        GradeScope::Sector,
        GradeScope::Segment,
        GradeScope::FundSegment,
        GradeScope::Asset,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            GradeScope::Sector => "sector",
            GradeScope::Segment => "segment",
            GradeScope::FundSegment => "fund_segment",
            GradeScope::Asset => "asset",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        GradeScope::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// As notas da pessoa, em ordem de escopo e chave.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Grades(BTreeMap<(GradeScope, String), Grade>);

impl Grades {
    pub fn stored(rows: impl IntoIterator<Item = (GradeScope, String, Grade)>) -> Self {
        Self(rows.into_iter().map(|(s, k, g)| ((s, k), g)).collect())
    }

    pub fn iter(&self) -> impl Iterator<Item = (GradeScope, &str, Grade)> {
        self.0.iter().map(|((s, k), g)| (*s, k.as_str(), *g))
    }

    pub fn get(&self, scope: GradeScope, key: &str) -> Option<Grade> {
        self.0.get(&(scope, key.to_owned())).copied()
    }

    /// Põe ou tira (`None`) uma nota.
    pub fn set(&mut self, scope: GradeScope, key: &str, grade: Option<Grade>) {
        let at = (scope, key.to_owned());
        match grade {
            Some(grade) => self.0.insert(at, grade),
            None => self.0.remove(&at),
        };
    }

    /// A nota que vale para um papel: a do ativo, senão a do segmento, senão a
    /// do setor (o fundo não tem setor da B3).
    pub fn of(
        &self,
        symbol: &str,
        kind: SealKind,
        class: &Classification,
    ) -> Option<(Grade, GradeScope)> {
        let segment_scope = match kind {
            SealKind::Company => GradeScope::Segment,
            SealKind::Fund => GradeScope::FundSegment,
        };
        let sector = class.sector.clone().filter(|_| kind == SealKind::Company);
        [
            (GradeScope::Asset, Some(symbol.to_owned())),
            (segment_scope, class.segment_key(kind)),
            (GradeScope::Sector, sector),
        ]
        .into_iter()
        .find_map(|(scope, key)| self.get(scope, &key?).map(|grade| (grade, scope)))
    }
}
