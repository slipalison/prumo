//! O critério do tag along (docs/selo.md): o nível de governança do papel na B3
//! responde pelo Novo Mercado, pelo Nível 2 e pela ação ON (o mínimo da lei).
//! PN e unit fora deles dependem do estatuto: vale o percentual que a companhia
//! declarou à CVM, só quando o que se leu depois não o contradiz.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use super::facts::{CompanyFacts, Governance, GovernanceLevel, ShareType};
use super::limits::{Limits, Pair};
use super::{Criterion, CriterionReading, Note, Reason, SealFact, SealSource, SealUnit};
use crate::domain::auto_answers::{iso, Period};

/// O tag along que o Novo Mercado e o Nível 2 garantem, em percentual, e o teto
/// do que o critério diz (há companhia que declara 300).
const FULL_TAG_ALONG: Decimal = Decimal::ONE_HUNDRED;
/// O mínimo da lei para a ação ON (Lei 6.404/1976, art. 254-A).
const LEGAL_TAG_ALONG: i64 = 80;
/// A lista da B3 mais velha que isto conta como não lida.
pub const INDEX_VALID_FOR: Duration = Duration::days(7);
/// O rótulo do fato que decide quando há o percentual declarado.
const DECLARED: &str = "declared";
/// O valor do fato que falta por falta da leitura.
const NOT_READ: &str = "not_read";

/// Uma linha dos direitos das ações no Formulário de Referência: o tag along de
/// uma espécie, ou de uma classe dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredLine {
    pub share: ShareType,
    /// A classe da preferencial (`A`, `B`); `None`: o formulário não separa.
    pub class: Option<String>,
    /// `None`: a célula não traz um percentual que se leia.
    pub percent: Option<Decimal>,
    /// Quando a companhia entregou esta versão do formulário.
    pub delivered_on: Option<Date>,
}

/// O tag along que a companhia declarou para um papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declared {
    /// Como veio, em percentual.
    pub percent: Decimal,
    #[serde(default)]
    pub delivered_on: Option<Date>,
}

/// A resposta à prática 1.5.1 do informe de governança: a venda do controle vem
/// com oferta a todos os acionistas, pelo mesmo preço.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PracticeAnswer {
    Yes,
    Partially,
    No,
}

impl PracticeAnswer {
    pub const ALL: [PracticeAnswer; 3] = [
        PracticeAnswer::Yes,
        PracticeAnswer::Partially,
        PracticeAnswer::No,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PracticeAnswer::Yes => "yes",
            PracticeAnswer::Partially => "partially",
            PracticeAnswer::No => "no",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        PracticeAnswer::ALL
            .into_iter()
            .find(|a| a.as_str() == value)
    }
}

/// O informe de governança mais novo da companhia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GovernanceReport {
    /// `None`: o informe veio sem a resposta.
    #[serde(default)]
    pub answer: Option<PracticeAnswer>,
    #[serde(default)]
    pub delivered_on: Option<Date>,
}

/// Se o papel está na carteira do dia do ITAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexPresence {
    pub listed: bool,
    /// A data da carteira.
    pub on: Date,
}

/// Quais arquivos da CVM já foram lidos com sucesso alguma vez. Sem isso, "a
/// companhia não está lá" e "o Prumo ainda não leu" sairiam iguais. O padrão é
/// não lido: é o que se sabe de um fato gravado antes destas leituras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesRead {
    /// O Formulário de Referência com o percentual.
    pub declared: bool,
    /// O informe de governança do ano anterior, o que traz quem ainda não
    /// entregou o do corrente.
    pub reports: bool,
}

/// As três leituras do papel que depende do estatuto. Vazias nos outros.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TagAlongReadings {
    pub read: FilesRead,
    pub declared: Option<Declared>,
    pub report: Option<GovernanceReport>,
    /// `None`: a lista da B3 nunca foi lida.
    pub index: Option<IndexPresence>,
}

/// A classe da preferencial na especificação do papel (`PNA     N1` → `A`).
/// `None`: PN sem classe, ON ou unit.
fn class_of(specification: &str) -> Option<&str> {
    specification
        .split_whitespace()
        .next()?
        .strip_prefix("PN")
        .filter(|class| !class.is_empty())
}

/// As linhas do formulário que falam do papel. A PNA lê a da classe A; sem ela,
/// só a que não separa classe (a de outra classe não diz nada da A). A PN sem
/// classe lê todas as preferenciais. A unit lê a do certificado; sem ela, as das
/// ações que a compõem.
fn lines_of<'a>(
    lines: &'a [DeclaredLine],
    share: ShareType,
    class: Option<&str>,
) -> Vec<&'a DeclaredLine> {
    let own: Vec<&DeclaredLine> = lines.iter().filter(|l| l.share == share).collect();
    match (share, class) {
        (ShareType::Preferred, Some(_)) => {
            let of = |wanted: Option<&str>| -> Vec<&'a DeclaredLine> {
                own.iter()
                    .copied()
                    .filter(|l| l.class.as_deref() == wanted)
                    .collect()
            };
            Some(of(class))
                .filter(|found| !found.is_empty())
                .unwrap_or_else(|| of(None))
        }
        (ShareType::Unit, _) if own.is_empty() => lines.iter().collect(),
        _ => own,
    }
}

/// O declarado para o papel: o menor percentual entre as linhas dele. `None`:
/// não há linha, ou uma delas não traz o número (ela poderia ser a menor).
fn declared(lines: &[DeclaredLine], share: ShareType, class: Option<&str>) -> Option<Declared> {
    let mine = lines_of(lines, share, class);
    let percents: Option<Vec<Decimal>> = mine.iter().map(|l| l.percent).collect();
    Some(Declared {
        percent: percents?.into_iter().min()?,
        delivered_on: mine.first()?.delivered_on,
    })
}

impl TagAlongReadings {
    /// As leituras de um papel: `lines` e `report` são os da companhia. Vazias
    /// quando o nível de governança já responde.
    pub fn of(
        governance: &Governance,
        specification: &str,
        read: FilesRead,
        lines: &[DeclaredLine],
        report: Option<GovernanceReport>,
        index: Option<IndexPresence>,
    ) -> Self {
        if guaranteed(governance).is_some() {
            return Self::default();
        }
        Self {
            read,
            declared: declared(lines, governance.share, class_of(specification)),
            report,
            index,
        }
    }
}

/// O tag along que o papel garante, em percentual, e se é o mínimo da lei.
/// `None`: depende do estatuto.
fn guaranteed(g: &Governance) -> Option<(Decimal, Option<Note>)> {
    match (g.level, g.share) {
        (GovernanceLevel::NovoMercado | GovernanceLevel::Level2, _) => Some((FULL_TAG_ALONG, None)),
        (_, ShareType::Common) => Some((Decimal::from(LEGAL_TAG_ALONG), Some(Note::LegalMinimum))),
        _ => None,
    }
}

/// O que o informe de governança diz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Report {
    Answered(PracticeAnswer),
    /// Sem informe, ou informe sem a resposta.
    Silent,
    /// Nenhum informe da companhia, e o arquivo que a traria não foi lido.
    NotRead,
}

impl Report {
    fn of(readings: &TagAlongReadings) -> Self {
        match (readings.report, readings.read.reports) {
            (Some(report), _) => report.answer.map_or(Report::Silent, Report::Answered),
            (None, true) => Report::Silent,
            (None, false) => Report::NotRead,
        }
    }

    fn code(self) -> Option<&'static str> {
        match self {
            Report::Answered(answer) => Some(answer.as_str()),
            Report::Silent => None,
            Report::NotRead => Some(NOT_READ),
        }
    }

    fn answer(self) -> Result<PracticeAnswer, Reason> {
        match self {
            Report::Answered(answer) => Ok(answer),
            Report::Silent => Err(Reason::NoGovernanceReport),
            Report::NotRead => Err(Reason::TagAlongNotRead),
        }
    }
}

/// O percentual que vale, quando a resposta do informe e a lista da B3 combinam
/// com o declarado (a tabela de docs/selo.md). `listed: None`: a lista não foi
/// lida. Não estar na lista nunca contradiz.
fn confirmed(declared: Decimal, report: Report, listed: Option<bool>) -> Result<Decimal, Reason> {
    let answer = report.answer()?;
    let agrees = if declared >= FULL_TAG_ALONG {
        answer != PracticeAnswer::No
    } else if declared > Decimal::ZERO {
        answer != PracticeAnswer::Yes
    } else {
        answer == PracticeAnswer::No && listed != Some(true)
    };
    if agrees {
        Ok(declared.min(FULL_TAG_ALONG))
    } else {
        Err(Reason::TagAlongConflict)
    }
}

/// O tag along do papel: pelo nível de governança ou, sem garantia, pelo
/// declarado.
pub(super) fn tag_along(c: &CompanyFacts, limits: &Limits, today: Date) -> CriterionReading {
    let mut reading = CriterionReading::new(
        Criterion::TagAlong,
        SealUnit::Percent,
        SealSource::B3Governance,
        limits,
    );
    let known = c.governance.as_ref();
    reading.facts = vec![
        SealFact::code("governance", known.map(|g| g.level.as_str())).keyed(known.is_some()),
        SealFact::code("share_type", known.map(|g| g.share.as_str())),
    ];
    reading.period = known.and_then(|g| Period::day(g.seen_on));
    let (Some(governance), Some(pair)) = (known, limits.pair(Criterion::TagAlong)) else {
        return reading.missing(Reason::NoGovernanceData);
    };
    match guaranteed(governance) {
        Some((percent, note)) => {
            reading.note = note;
            reading.answered(pair.state(percent), Some(percent))
        }
        None => by_statute(reading, &c.tag_along, &pair, today),
    }
}

/// O papel que depende do estatuto: as três leituras à vista e o que elas dizem.
fn by_statute(
    mut reading: CriterionReading,
    readings: &TagAlongReadings,
    pair: &Pair,
    today: Date,
) -> CriterionReading {
    let listed = readings
        .index
        .filter(|i| today - i.on <= INDEX_VALID_FOR)
        .map(|i| i.listed);
    let report = Report::of(readings);
    reading.facts.extend([
        SealFact::number(
            DECLARED,
            readings.declared.map(|d| d.percent),
            SealUnit::Percent,
        )
        .dated(readings.declared.and_then(|d| d.delivered_on)),
        SealFact::code("governance_report", report.code())
            .dated(readings.report.and_then(|r| r.delivered_on)),
        SealFact::code(
            "itag",
            Some(match listed {
                Some(true) => "listed",
                Some(false) => "not_listed",
                None => NOT_READ,
            }),
        )
        .dated(readings.index.map(|i| i.on)),
    ]);
    let Some(declared) = readings.declared else {
        return reading.missing(if readings.read.declared {
            Reason::NoTagAlongData
        } else {
            Reason::TagAlongNotRead
        });
    };
    for fact in &mut reading.facts {
        fact.key = fact.label == DECLARED;
    }
    reading.source = SealSource::CvmReferenceForm;
    reading.period = declared.delivered_on.and_then(Period::day);
    match confirmed(declared.percent, report, listed) {
        Ok(percent) => reading.answered(pair.state(percent), Some(percent)),
        Err(reason) => reading.missing(reason),
    }
}

impl SealFact {
    /// O dia da leitura, no fato que tem data própria.
    fn dated(mut self, on: Option<Date>) -> Self {
        self.date = on.map(iso);
        self
    }
}
