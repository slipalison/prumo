//! Selo Prumo (docs/selo.md): um sinal só, de quatro critérios, para uma ação
//! ou um FII da B3. Regra pura: sem banco, sem rede.
//!
//! - Os **fatos** ([`facts::PaperFacts`]) são dado de mercado (CVM e B3),
//!   iguais para todo mundo: a tarefa os grava uma vez.
//! - Os **limites** ([`limits::Limits`]) e as **notas de estabilidade**
//!   ([`grades::Grades`]) são da pessoa, e entram na leitura ([`seal`]): mudar
//!   um limite vale na hora. Na companhia sem nota da pessoa vale a calculada
//!   ([`super::stability`]).
//! - Cada critério fica num [`State`]; o nível ([`Level`]) conta só os que se
//!   aplicam. Dado que falta nunca vira "atende": o critério só responde se o
//!   que falta não muda a resposta.
//!
//! **Informa, não recomenda.** O selo não olha o preço, não entra na nota do
//! checklist, no aporte nem na cesta, e não ordena lista nenhuma.
//!
//! Percentual anda em unidade de percentual (5 = 5%) em todo o selo; por isso
//! os números da evidência têm tipo próprio ([`SealFact`]), e não o das
//! respostas automáticas (`auto_answers::Fact`, onde percentual é fração).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::Date;

use super::auto_answers::Period;
use super::stability::Stability;

pub mod catalog;
mod company;
pub mod facts;
mod fund;
pub mod grades;
pub mod limits;
pub mod tag_along;
#[cfg(test)]
mod tests;

use facts::{Figures, PaperFacts, Reading};
use grades::{Grade, GradeScope, Grades};
use limits::Limits;

/// A régua: a da companhia ou a do fundo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SealKind {
    Company,
    Fund,
}

impl SealKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SealKind::Company => "company",
            SealKind::Fund => "fund",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [SealKind::Company, SealKind::Fund]
            .into_iter()
            .find(|k| k.as_str() == value)
    }
}

/// Um critério do selo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Criterion {
    Profit,
    Debt,
    TagAlong,
    Vacancy,
    Properties,
    Leverage,
    Segment,
}

impl Criterion {
    pub fn as_str(self) -> &'static str {
        match self {
            Criterion::Profit => "profit",
            Criterion::Debt => "debt",
            Criterion::TagAlong => "tag_along",
            Criterion::Vacancy => "vacancy",
            Criterion::Properties => "properties",
            Criterion::Leverage => "leverage",
            Criterion::Segment => "segment",
        }
    }
}

/// O estado de um critério.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Met,
    Caution,
    Unmet,
    Missing,
    NotApplicable,
}

/// O nível do selo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Todos os critérios que se aplicam atendem.
    AllMet,
    /// Um em atenção e nenhum que não atende.
    Caveat,
    /// Dois ou mais em atenção, ou um que não atende.
    Attention,
    /// Dois ou mais que não atendem.
    NotMet,
    /// Falta um critério, e o que falta pode mudar o nível.
    Incomplete,
    /// Sem selo ([`NoSeal`] diz por quê).
    None,
}

impl Level {
    pub const ALL: [Level; 6] = [
        Level::AllMet,
        Level::Caveat,
        Level::Attention,
        Level::NotMet,
        Level::Incomplete,
        Level::None,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Level::AllMet => "all_met",
            Level::Caveat => "caveat",
            Level::Attention => "attention",
            Level::NotMet => "not_met",
            Level::Incomplete => "incomplete",
            Level::None => "none",
        }
    }
}

/// Por que um ativo não tem selo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoSeal {
    PaperFund,
    FundOfFunds,
    UnknownFundType,
    Etf,
    /// Fora da B3: EUA, cripto, renda fixa, Tesouro.
    NotB3,
    /// Sem companhia nem fundo na CVM.
    NoData,
    /// Ainda não calculado.
    Pending,
}

impl NoSeal {
    pub const ALL: [NoSeal; 7] = [
        NoSeal::PaperFund,
        NoSeal::FundOfFunds,
        NoSeal::UnknownFundType,
        NoSeal::Etf,
        NoSeal::NotB3,
        NoSeal::NoData,
        NoSeal::Pending,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            NoSeal::PaperFund => "paper_fund",
            NoSeal::FundOfFunds => "fund_of_funds",
            NoSeal::UnknownFundType => "unknown_fund_type",
            NoSeal::Etf => "etf",
            NoSeal::NotB3 => "not_b3",
            NoSeal::NoData => "no_data",
            NoSeal::Pending => "pending",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        NoSeal::ALL.into_iter().find(|r| r.as_str() == value)
    }
}

/// Por que um critério ficou sem dado, ou não se aplica (a lista fechada de
/// docs/selo.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    InsufficientHistory,
    StaleData,
    MissingFigure,
    NoListingDate,
    NoGovernanceData,
    NoTagAlongData,
    /// O declarado e o que se leu depois não combinam.
    TagAlongConflict,
    /// Há o declarado, mas nenhum informe de governança recente responde.
    NoGovernanceReport,
    /// O formulário ou os informes de governança nunca foram lidos: a falta é
    /// da leitura, não da fonte.
    TagAlongNotRead,
    /// Sem a nota da pessoa, onde não há calculada: no FII e na companhia que a
    /// B3 não classifica.
    SegmentNotGraded,
    /// Sem a nota da pessoa, e o resultado da operação das companhias ainda não
    /// foi todo lido: a calculada ainda não existe.
    StabilityNotRead,
    DebtMayBeElsewhere,
    NoQuarterlyReport,
    NoProperties,
    Implausible,
    NoMonthlyReport,
    NoNetAssets,
    /// Banco ou seguradora (`not_applicable`).
    FinancialTemplate,
    /// Holding (`not_applicable`).
    Holding,
}

/// Uma ressalva do critério que respondeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    /// Tag along pelo mínimo da lei (pelo menos 80%).
    LegalMinimum,
    /// O estado saiu pelo tempo em bolsa.
    RecentlyListed,
    /// O ano que decide tem EBITDA zero ou negativo.
    NegativeEbitda,
    /// Há valor em "outros a pagar", e o estado é o mesmo com ele.
    OtherPayables,
}

/// A unidade de um número do selo. Percentual é em percentual (5 = 5%).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SealUnit {
    Years,
    Multiple,
    Percent,
    Count,
    Brl,
    Text,
}

/// De onde veio o critério.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SealSource {
    /// Balanços anuais (DFP) da CVM.
    CvmAnnual,
    /// O nível de governança na especificação do papel, na série da B3.
    B3Governance,
    /// O tag along declarado no Formulário de Referência da CVM.
    CvmReferenceForm,
    /// Informe mensal do FII na CVM.
    CvmFundMonthly,
    /// Informe trimestral do FII na CVM.
    CvmFundQuarterly,
    /// A nota da pessoa.
    Person,
    /// A nota de estabilidade calculada.
    Calculated,
}

/// Um número da evidência: o rótulo é código (a tela escreve) ou o ano.
/// `value: None`: falta o número.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SealFact {
    pub label: String,
    pub value: Option<String>,
    pub unit: SealUnit,
    /// O que decidiu a resposta.
    pub key: bool,
    /// O dia da leitura (`AAAA-MM-DD`), só no fato que tem data própria.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

impl SealFact {
    fn number(label: impl Into<String>, value: Option<Decimal>, unit: SealUnit) -> Self {
        Self {
            label: label.into(),
            value: value.map(|v| v.normalize().to_string()),
            unit,
            key: false,
            date: None,
        }
    }

    fn code(label: &str, value: Option<&str>) -> Self {
        Self {
            label: label.to_owned(),
            value: value.map(str::to_owned),
            unit: SealUnit::Text,
            key: false,
            date: None,
        }
    }

    fn keyed(mut self, key: bool) -> Self {
        self.key = key;
        self
    }
}

/// Os limites com que o critério foi medido; `listed`, só no lucro (os anos em
/// bolsa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CriterionLimits {
    pub met: Decimal,
    pub caution: Decimal,
    pub listed: Option<(Decimal, Decimal)>,
}

/// O tempo em bolsa, no critério de lucro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Listing {
    pub years: Option<i32>,
    pub since: Option<Date>,
}

/// O segmento de um ativo e a nota que valeu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SegmentReading {
    /// A nota que vale: a da pessoa, senão a calculada.
    pub grade: Option<Grade>,
    /// O escopo da nota da pessoa; `None` na calculada.
    pub grade_scope: Option<GradeScope>,
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
    /// A chave da nota de um segmento ([`GradeScope::Segment`] ou
    /// [`GradeScope::FundSegment`]).
    pub segment_key: Option<String>,
    /// A conta da nota calculada, também com a da pessoa valendo.
    pub calculated: Option<Stability>,
}

/// A resposta de um critério, com a evidência.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CriterionReading {
    pub criterion: Criterion,
    pub state: State,
    pub reason: Option<Reason>,
    pub value: Option<Decimal>,
    pub unit: Option<SealUnit>,
    pub limits: Option<CriterionLimits>,
    pub facts: Vec<SealFact>,
    pub period: Option<Period>,
    pub source: SealSource,
    pub note: Option<Note>,
    /// Só no lucro.
    pub listing: Option<Listing>,
    /// Só no segmento.
    pub segment: Option<SegmentReading>,
}

impl CriterionReading {
    /// O critério ainda sem resposta: quem mede põe o estado depois.
    fn new(criterion: Criterion, unit: SealUnit, source: SealSource, limits: &Limits) -> Self {
        let pair = limits.pair(criterion);
        Self {
            criterion,
            state: State::Missing,
            reason: None,
            value: None,
            unit: Some(unit),
            limits: pair.map(|p| CriterionLimits {
                met: p.met,
                caution: p.caution,
                listed: None,
            }),
            facts: Vec::new(),
            period: None,
            source,
            note: None,
            listing: None,
            segment: None,
        }
    }

    fn missing(mut self, reason: Reason) -> Self {
        self.state = State::Missing;
        self.reason = Some(reason);
        self
    }

    fn answered(mut self, state: State, value: Option<Decimal>) -> Self {
        self.state = state;
        self.value = value;
        self
    }
}

/// Quantos critérios há em cada estado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Counts {
    pub met: u32,
    pub caution: u32,
    pub unmet: u32,
    pub missing: u32,
    pub not_applicable: u32,
}

impl Counts {
    pub fn of(states: impl IntoIterator<Item = State>) -> Self {
        let mut counts = Self::default();
        for state in states {
            let slot = match state {
                State::Met => &mut counts.met,
                State::Caution => &mut counts.caution,
                State::Unmet => &mut counts.unmet,
                State::Missing => &mut counts.missing,
                State::NotApplicable => &mut counts.not_applicable,
            };
            *slot += 1;
        }
        counts
    }

    /// O nível (docs/selo.md, "O nível"): dois que não atendem já decidem,
    /// mesmo faltando critério; em qualquer outro caso com falta, incompleto.
    pub fn level(&self) -> Level {
        match (self.unmet, self.missing, self.caution) {
            (2.., _, _) => Level::NotMet,
            (_, 1.., _) => Level::Incomplete,
            (1, _, _) | (0, _, 2..) => Level::Attention,
            (0, _, 1) => Level::Caveat,
            (0, _, 0) => Level::AllMet,
        }
    }
}

/// O selo de um ativo, para uma pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seal {
    /// `None`: não se sabe se é companhia ou fundo (fora da B3, sem dado).
    pub kind: Option<SealKind>,
    pub level: Level,
    /// Só no nível [`Level::None`].
    pub reason: Option<NoSeal>,
    pub counts: Counts,
    pub criteria: Vec<CriterionReading>,
}

impl Seal {
    /// Sem selo, com o motivo.
    pub fn none(kind: Option<SealKind>, reason: NoSeal) -> Self {
        Self {
            kind,
            level: Level::None,
            reason: Some(reason),
            counts: Counts::default(),
            criteria: Vec::new(),
        }
    }
}

/// O que é da pessoa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Choices {
    pub limits: Limits,
    pub grades: Grades,
}

/// O selo de `symbol` hoje, com os limites e as notas da pessoa.
pub fn seal(symbol: &str, facts: &PaperFacts, choices: &Choices, today: Date) -> Seal {
    let limits = &choices.limits;
    let (kind, mut criteria) = match &facts.reading {
        Reading::None { kind, reason } => return Seal::none(*kind, *reason),
        Reading::Sealed(Figures::Company(c)) => (
            SealKind::Company,
            vec![
                company::profit(c, limits, today),
                company::debt(c, limits, today),
                tag_along::tag_along(c, limits, today),
            ],
        ),
        Reading::Sealed(Figures::Fund(f)) => (
            SealKind::Fund,
            vec![
                fund::vacancy(f, limits, today),
                fund::properties(f, limits, today),
                fund::leverage(f, limits, today),
            ],
        ),
    };
    criteria.push(segment(symbol, kind, facts, choices));
    let counts = Counts::of(criteria.iter().map(|c| c.state));
    Seal {
        kind: Some(kind),
        level: counts.level(),
        reason: None,
        counts,
        criteria,
    }
}

/// O critério da estabilidade: a nota mais específica da pessoa, senão a calculada
/// (só da companhia).
fn segment(
    symbol: &str,
    kind: SealKind,
    facts: &PaperFacts,
    choices: &Choices,
) -> CriterionReading {
    let class = &facts.class;
    let person = choices.grades.of(symbol, kind, class);
    let calculated = match &facts.reading {
        Reading::Sealed(Figures::Company(company)) => company.stability.as_ref(),
        _ => None,
    };
    // A calculada existe para toda companhia que a B3 classifica.
    let computable = kind == SealKind::Company && class.sector.is_some();
    let source = if person.is_none() && computable {
        SealSource::Calculated
    } else {
        SealSource::Person
    };
    let mut reading =
        CriterionReading::new(Criterion::Segment, SealUnit::Text, source, &choices.limits);
    reading.unit = None;
    // Na companhia, os três níveis da B3; no fundo, só o segmento que o
    // administrador declara (o "setor" dele é o tipo pelo balanço).
    let company = kind == SealKind::Company;
    let grade = person
        .map(|(grade, _)| grade)
        .or_else(|| calculated.map(Stability::grade));
    reading.segment = Some(SegmentReading {
        grade,
        grade_scope: person.map(|(_, scope)| scope),
        sector: class.sector.clone().filter(|_| company),
        subsector: class.subsector.clone().filter(|_| company),
        segment: class.segment.clone(),
        segment_key: class.segment_key(kind),
        calculated: calculated.cloned(),
    });
    match grade {
        Some(grade) => {
            if person.is_none() {
                reading.period = calculated.and_then(Stability::period);
            }
            reading.answered(grade.state(), None)
        }
        None if computable => reading.missing(Reason::StabilityNotRead),
        None => reading.missing(Reason::SegmentNotGraded),
    }
}
