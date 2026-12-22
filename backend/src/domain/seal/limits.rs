//! Os limites de cada critério: os padrões, a faixa que cada um aceita e os que
//! a pessoa mudou (docs/selo.md, "As escolhas da pessoa").

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::Serialize;

use super::{Criterion, SealKind, SealUnit, State};

/// Casas decimais que um limite aceita (a coluna guarda quatro).
const LIMIT_DP: u32 = 4;

/// Um limite. O nome ([`LimitKey::as_str`]) é o que fica no banco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LimitKey {
    ProfitMetYears,
    ProfitCautionYears,
    ListedMetYears,
    ListedCautionYears,
    DebtMetMax,
    DebtCautionMax,
    TagAlongMetMin,
    TagAlongCautionMin,
    VacancyMetMax,
    VacancyCautionMax,
    PropertiesMetMin,
    PropertiesCautionMin,
    LeverageMetMax,
    LeverageCautionMax,
}

/// De que estado o limite é a borda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitRole {
    Met,
    Caution,
}

/// O lado que atende: pelo menos (`min`) ou no máximo (`max`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Bound {
    Min,
    Max,
}

/// O que se sabe de um limite sem a pessoa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitDef {
    pub key: LimitKey,
    pub name: &'static str,
    pub criterion: Criterion,
    pub role: LimitRole,
    pub bound: Bound,
    pub unit: SealUnit,
    pub default: i64,
    pub min: i64,
    pub max: i64,
    /// Só número inteiro (anos, imóveis).
    pub integer: bool,
}

impl LimitDef {
    pub fn kind(&self) -> SealKind {
        match self.criterion {
            Criterion::Vacancy | Criterion::Properties | Criterion::Leverage => SealKind::Fund,
            _ => SealKind::Company,
        }
    }
}

/// Os dois limites de um critério (ou do tempo em bolsa), na ordem da tela.
struct PairDef {
    criterion: Criterion,
    bound: Bound,
    unit: SealUnit,
    integer: bool,
    met: (LimitKey, &'static str, i64, (i64, i64)),
    caution: (LimitKey, &'static str, i64, (i64, i64)),
}

impl PairDef {
    const fn def(&self, role: LimitRole) -> LimitDef {
        let (key, name, default, (min, max)) = match role {
            LimitRole::Met => self.met,
            LimitRole::Caution => self.caution,
        };
        LimitDef {
            key,
            name,
            criterion: self.criterion,
            role,
            bound: self.bound,
            unit: self.unit,
            default,
            min,
            max,
            integer: self.integer,
        }
    }
}

// Os pares, com os padrões e as faixas de docs/selo.md.

/// Os exercícios com lucro nos últimos 10.
const PROFIT: PairDef = PairDef {
    criterion: Criterion::Profit,
    bound: Bound::Min,
    unit: SealUnit::Years,
    integer: true,
    met: (LimitKey::ProfitMetYears, "profit_met_years", 10, (1, 10)),
    caution: (
        LimitKey::ProfitCautionYears,
        "profit_caution_years",
        8,
        (0, 10),
    ),
};

/// Os anos em bolsa.
const LISTED: PairDef = PairDef {
    criterion: Criterion::Profit,
    bound: Bound::Min,
    unit: SealUnit::Years,
    integer: true,
    met: (LimitKey::ListedMetYears, "listed_met_years", 10, (0, 30)),
    caution: (
        LimitKey::ListedCautionYears,
        "listed_caution_years",
        5,
        (0, 30),
    ),
};

/// Dívida líquida ÷ EBITDA.
const DEBT: PairDef = PairDef {
    criterion: Criterion::Debt,
    bound: Bound::Max,
    unit: SealUnit::Multiple,
    integer: false,
    met: (LimitKey::DebtMetMax, "debt_met_max", 2, (0, 20)),
    caution: (LimitKey::DebtCautionMax, "debt_caution_max", 3, (0, 20)),
};

/// O tag along.
const TAG_ALONG: PairDef = PairDef {
    criterion: Criterion::TagAlong,
    bound: Bound::Min,
    unit: SealUnit::Percent,
    integer: false,
    met: (LimitKey::TagAlongMetMin, "tag_along_met_min", 100, (0, 100)),
    caution: (
        LimitKey::TagAlongCautionMin,
        "tag_along_caution_min",
        80,
        (0, 100),
    ),
};

/// A vacância física.
const VACANCY: PairDef = PairDef {
    criterion: Criterion::Vacancy,
    bound: Bound::Max,
    unit: SealUnit::Percent,
    integer: false,
    met: (LimitKey::VacancyMetMax, "vacancy_met_max", 5, (0, 100)),
    caution: (
        LimitKey::VacancyCautionMax,
        "vacancy_caution_max",
        10,
        (0, 100),
    ),
};

/// Os imóveis.
const PROPERTIES: PairDef = PairDef {
    criterion: Criterion::Properties,
    bound: Bound::Min,
    unit: SealUnit::Count,
    integer: true,
    met: (
        LimitKey::PropertiesMetMin,
        "properties_met_min",
        10,
        (1, 200),
    ),
    caution: (
        LimitKey::PropertiesCautionMin,
        "properties_caution_min",
        5,
        (0, 200),
    ),
};

/// A alavancagem.
const LEVERAGE: PairDef = PairDef {
    criterion: Criterion::Leverage,
    bound: Bound::Max,
    unit: SealUnit::Percent,
    integer: false,
    met: (LimitKey::LeverageMetMax, "leverage_met_max", 15, (0, 200)),
    caution: (
        LimitKey::LeverageCautionMax,
        "leverage_caution_max",
        25,
        (0, 200),
    ),
};

/// Todos os pares, na ordem da tela.
const PAIRS: [&PairDef; 7] = [
    &PROFIT,
    &LISTED,
    &DEBT,
    &TAG_ALONG,
    &VACANCY,
    &PROPERTIES,
    &LEVERAGE,
];

/// Todos os limites, na ordem da tela.
pub fn definitions() -> impl Iterator<Item = LimitDef> {
    PAIRS
        .iter()
        .flat_map(|p| [p.def(LimitRole::Met), p.def(LimitRole::Caution)])
}

impl LimitKey {
    pub fn parse(name: &str) -> Option<Self> {
        definitions().find(|d| d.name == name).map(|d| d.key)
    }

    /// O nome, o padrão e a faixa.
    pub fn def(self) -> LimitDef {
        use LimitRole::{Caution, Met};
        match self {
            LimitKey::ProfitMetYears => PROFIT.def(Met),
            LimitKey::ProfitCautionYears => PROFIT.def(Caution),
            LimitKey::ListedMetYears => LISTED.def(Met),
            LimitKey::ListedCautionYears => LISTED.def(Caution),
            LimitKey::DebtMetMax => DEBT.def(Met),
            LimitKey::DebtCautionMax => DEBT.def(Caution),
            LimitKey::TagAlongMetMin => TAG_ALONG.def(Met),
            LimitKey::TagAlongCautionMin => TAG_ALONG.def(Caution),
            LimitKey::VacancyMetMax => VACANCY.def(Met),
            LimitKey::VacancyCautionMax => VACANCY.def(Caution),
            LimitKey::PropertiesMetMin => PROPERTIES.def(Met),
            LimitKey::PropertiesCautionMin => PROPERTIES.def(Caution),
            LimitKey::LeverageMetMax => LEVERAGE.def(Met),
            LimitKey::LeverageCautionMax => LEVERAGE.def(Caution),
        }
    }

    pub fn as_str(self) -> &'static str {
        self.def().name
    }
}

/// Os dois limites de um critério, com os valores da pessoa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub met: Decimal,
    pub caution: Decimal,
    pub bound: Bound,
}

impl Pair {
    /// O estado de um valor. O limite exato fica do lado que atende.
    pub fn state(&self, value: Decimal) -> State {
        let within = |limit: Decimal| match self.bound {
            Bound::Min => value >= limit,
            Bound::Max => value <= limit,
        };
        if within(self.met) {
            State::Met
        } else if within(self.caution) {
            State::Caution
        } else {
            State::Unmet
        }
    }

    /// Os dois limites na ordem certa: o de "atende" é o mais exigente (iguais
    /// valem; não sobra faixa de atenção).
    fn ordered(&self) -> bool {
        match self.bound {
            Bound::Min => self.met >= self.caution,
            Bound::Max => self.met <= self.caution,
        }
    }
}

/// Por que um limite não vale.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LimitError {
    #[error("O limite '{name}' vai de {min} a {max}{whole}.")]
    OutOfRange {
        name: &'static str,
        min: i64,
        max: i64,
        /// ", em número inteiro", quando é o caso.
        whole: &'static str,
    },
    #[error("O limite '{0}' aceita até {LIMIT_DP} casas decimais.")]
    TooPrecise(&'static str),
    #[error(
        "O limite de atender ('{met}') não pode ser mais folgado que o de atenção ('{caution}')."
    )]
    Inverted {
        met: &'static str,
        caution: &'static str,
    },
}

/// Os limites da pessoa: só os que ela mudou; o resto, no padrão.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Limits(BTreeMap<LimitKey, Decimal>);

impl Limits {
    /// Os limites guardados. O que está fora da faixa de hoje (gravado por uma
    /// versão com outra faixa) ou na ordem errada volta ao padrão.
    pub fn stored(rows: impl IntoIterator<Item = (LimitKey, Decimal)>) -> Self {
        let mut limits = Self::default();
        for (key, value) in rows {
            if check(key, value).is_ok() {
                limits.set(key, Some(value));
            }
        }
        for pair in PAIRS {
            if !limits.pair_of(pair).ordered() {
                limits.0.remove(&pair.met.0);
                limits.0.remove(&pair.caution.0);
            }
        }
        limits
    }

    /// O valor do limite para a pessoa.
    pub fn value(&self, key: LimitKey) -> Decimal {
        self.0
            .get(&key)
            .copied()
            .unwrap_or_else(|| Decimal::from(key.def().default))
    }

    /// O valor que a pessoa pôs; `None`: o padrão.
    pub fn custom(&self, key: LimitKey) -> Option<Decimal> {
        self.0.get(&key).copied()
    }

    fn set(&mut self, key: LimitKey, value: Option<Decimal>) {
        match value.filter(|v| *v != Decimal::from(key.def().default)) {
            Some(value) => self.0.insert(key, value.normalize()),
            None => self.0.remove(&key),
        };
    }

    /// Os limites com as mudanças por cima (`None` volta ao padrão), se todos
    /// valem. O padrão gravado de novo é "sem linha".
    pub fn changed(&self, changes: &[(LimitKey, Option<Decimal>)]) -> Result<Self, LimitError> {
        let mut next = self.clone();
        for (key, value) in changes {
            if let Some(value) = value {
                check(*key, *value)?;
            }
            next.set(*key, *value);
        }
        for pair in PAIRS {
            if !next.pair_of(pair).ordered() {
                return Err(LimitError::Inverted {
                    met: pair.met.1,
                    caution: pair.caution.1,
                });
            }
        }
        Ok(next)
    }

    fn pair_of(&self, pair: &PairDef) -> Pair {
        Pair {
            met: self.value(pair.met.0),
            caution: self.value(pair.caution.0),
            bound: pair.bound,
        }
    }

    /// Os dois limites de um critério (`None` no segmento, que é nota). No
    /// lucro, os dos anos com lucro; os do tempo em bolsa vêm em
    /// [`Limits::listed`].
    pub fn pair(&self, criterion: Criterion) -> Option<Pair> {
        let pair = match criterion {
            Criterion::Profit => &PROFIT,
            Criterion::Debt => &DEBT,
            Criterion::TagAlong => &TAG_ALONG,
            Criterion::Vacancy => &VACANCY,
            Criterion::Properties => &PROPERTIES,
            Criterion::Leverage => &LEVERAGE,
            Criterion::Segment => return None,
        };
        Some(self.pair_of(pair))
    }

    /// Os dois limites do tempo em bolsa.
    pub fn listed(&self) -> Pair {
        self.pair_of(&LISTED)
    }
}

/// Se o valor cabe na faixa do limite.
fn check(key: LimitKey, value: Decimal) -> Result<(), LimitError> {
    let def = key.def();
    let range = Decimal::from(def.min)..=Decimal::from(def.max);
    if !range.contains(&value) || (def.integer && !value.is_integer()) {
        return Err(LimitError::OutOfRange {
            name: def.name,
            min: def.min,
            max: def.max,
            whole: if def.integer {
                ", em número inteiro"
            } else {
                ""
            },
        });
    }
    if value.normalize().scale() > LIMIT_DP {
        return Err(LimitError::TooPrecise(def.name));
    }
    Ok(())
}
