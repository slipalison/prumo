//! O que o selo sabe de um papel: os números de cada critério, sem nada da
//! pessoa. É o que a tabela `seal_facts` guarda (em JSON, campo que falta fica
//! no padrão e campo de uma versão mais nova é ignorado), e o que a regra lê.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::Date;

use super::grades::NO_SEGMENT;
use super::tag_along::TagAlongReadings;
use super::{NoSeal, SealKind};
use crate::domain::fundamentals::{AnnualRow, Gap};
use crate::domain::stability::Stability;

/// Quantos exercícios o lucro olha.
pub const PROFIT_WINDOW: usize = 10;
/// Quantos exercícios a dívida olha.
pub const DEBT_WINDOW: usize = 5;
/// O ano mais velho que uma data de listagem declarada pode ter: antes disso é
/// erro de preenchimento (1950 é antes de qualquer registro na CVM).
const FIRST_LISTING_YEAR: i32 = 1950;

/// Um exercício da companhia na janela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Exercise {
    pub year: i32,
    /// A CVM tem a DFP do ano.
    pub filed: bool,
    /// Lucro dos controladores.
    pub net_income: Option<Decimal>,
    pub net_debt: Option<Decimal>,
    /// Dívida líquida ÷ EBITDA, com EBITDA positivo.
    pub leverage: Option<Decimal>,
    /// EBITDA zero ou negativo: a razão não existe, e a dívida líquida diz de
    /// que lado o ano conta.
    pub non_positive_ebitda: bool,
}

/// Os exercícios que o selo guarda: os [`PROFIT_WINDOW`] que terminam no mais
/// novo que a CVM tem, do mais velho ao mais novo, sem pular ano.
pub fn exercises(history: &[AnnualRow]) -> Vec<Exercise> {
    let Some(last) = history
        .iter()
        .filter(|r| r.figures.is_some())
        .map(|r| r.year)
        .max()
    else {
        return Vec::new();
    };
    let first = last - i32::try_from(PROFIT_WINDOW).unwrap_or(0) + 1;
    (first..=last)
        .map(|year| {
            let Some(figures) = history
                .iter()
                .find(|r| r.year == year)
                .and_then(|r| r.figures.as_ref())
            else {
                return Exercise {
                    year,
                    ..Exercise::default()
                };
            };
            let ratio = figures.net_debt_to_ebitda;
            Exercise {
                year,
                filed: true,
                net_income: figures.net_income.value(),
                net_debt: figures.net_debt.value(),
                leverage: ratio.value(),
                non_positive_ebitda: ratio.gap() == Some(Gap::NonPositiveBase),
            }
        })
        .collect()
}

/// Por que a dívida não se aplica à companhia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebtExemption {
    /// Banco ou seguradora: dívida é a matéria-prima do negócio.
    Financial,
    /// Holding: o resultado vem das participações, sem EBITDA próprio.
    Holding,
}

/// Desde quando a companhia está em bolsa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub since: Date,
    /// A série da B3 não está carregada até o começo: o papel está em bolsa
    /// pelo menos desde `since`, e pode estar há mais tempo.
    #[serde(default)]
    pub at_least: bool,
}

/// O começo em bolsa: a data mais velha entre as que a companhia declara no
/// Formulário Cadastral (fora de 1950 a hoje não contam) e o primeiro pregão do
/// emissor na série da B3 (`whole_series`: carregada desde 1995 até ele).
pub fn listed_since(
    declared: &[Date],
    first_session: Option<Date>,
    whole_series: bool,
    today: Date,
) -> Option<Listed> {
    let declared = declared
        .iter()
        .copied()
        .filter(|d| d.year() >= FIRST_LISTING_YEAR && *d <= today)
        .min();
    match (declared, first_session) {
        (Some(d), session) => Some(Listed {
            since: session.map_or(d, |s| s.min(d)),
            at_least: false,
        }),
        (None, Some(session)) => Some(Listed {
            since: session,
            at_least: !whole_series,
        }),
        (None, None) => None,
    }
}

/// O segmento de listagem do papel na B3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceLevel {
    NovoMercado,
    #[serde(rename = "level_2")]
    Level2,
    #[serde(rename = "level_1")]
    Level1,
    /// Fora dos três.
    Basic,
}

impl GovernanceLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            GovernanceLevel::NovoMercado => "novo_mercado",
            GovernanceLevel::Level2 => "level_2",
            GovernanceLevel::Level1 => "level_1",
            GovernanceLevel::Basic => "basic",
        }
    }
}

/// A espécie do papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareType {
    Common,
    Preferred,
    Unit,
}

impl ShareType {
    pub fn as_str(self) -> &'static str {
        match self {
            ShareType::Common => "common",
            ShareType::Preferred => "preferred",
            ShareType::Unit => "unit",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [ShareType::Common, ShareType::Preferred, ShareType::Unit]
            .into_iter()
            .find(|s| s.as_str() == value)
    }
}

/// A governança de um papel, da especificação dele na série da B3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Governance {
    pub level: GovernanceLevel,
    pub share: ShareType,
    /// O pregão da especificação.
    pub seen_on: Date,
}

/// Lê a especificação do papel (`ON      NM`, `ON  EJ  NM`, `PN      N1`,
/// `UNT     N2`, `ON  EDJ`) pelas palavras, não pela posição: a do meio (ex
/// dividendo, ex juros) aparece e some. `None`: a espécie não se reconhece
/// (recibo, direito), e o papel fica sem dado.
pub fn governance(specification: &str, seen_on: Date) -> Option<Governance> {
    let mut words = specification.split_whitespace();
    let share = match words.next()? {
        "ON" => ShareType::Common,
        "UNT" | "UNIT" => ShareType::Unit,
        word if word.starts_with("PN") => ShareType::Preferred,
        _ => return None,
    };
    let level = words
        .find_map(|word| match word {
            "NM" => Some(GovernanceLevel::NovoMercado),
            "N2" => Some(GovernanceLevel::Level2),
            "N1" => Some(GovernanceLevel::Level1),
            _ => None,
        })
        .unwrap_or(GovernanceLevel::Basic);
    Some(Governance {
        level,
        share,
        seen_on,
    })
}

/// Os números de uma companhia.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanyFacts {
    /// Os [`PROFIT_WINDOW`] exercícios que terminam no mais novo, do mais velho
    /// ao mais novo, sem pular ano.
    pub exercises: Vec<Exercise>,
    pub debt_exemption: Option<DebtExemption>,
    pub listed: Option<Listed>,
    pub governance: Option<Governance>,
    /// O que se leu do tag along da PN e da unit que dependem do estatuto.
    pub tag_along: TagAlongReadings,
    /// Os números da nota calculada; `None` na companhia sem classificação da B3
    /// e enquanto a conta não existe.
    pub stability: Option<Stability>,
}

/// Por que o informe trimestral não dá a vacância.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VacancyGap {
    /// Nenhum imóvel para renda acabado no informe.
    NoProperties,
    /// Preenchimento fora do possível.
    Implausible,
}

/// Os números de um fundo de tijolo ou híbrido.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FundFacts {
    /// A vacância física, em percentual (5 = 5%).
    pub vacancy_percent: Option<Decimal>,
    pub vacancy_gap: Option<VacancyGap>,
    /// O informe trimestral da vacância.
    pub vacancy_on: Option<Date>,
    /// Um informe mais novo ficou de fora por preenchimento errado.
    pub vacancy_skipped: bool,
    /// Os imóveis declarados, sem terreno.
    pub properties: Option<u32>,
    pub properties_on: Option<Date>,
    /// O informe mensal do patrimônio e das dívidas.
    pub balance_on: Option<Date>,
    pub net_assets: Option<Decimal>,
    pub property_acquisition_debt: Option<Decimal>,
    pub securitized_receivables_debt: Option<Decimal>,
    pub other_payables: Option<Decimal>,
}

/// Onde o papel está: na companhia, os três níveis da B3; no fundo, o tipo pelo
/// balanço (`sector`) e o segmento que o administrador declara.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Classification {
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
}

impl Classification {
    /// A chave da nota de um segmento: `setor|subsetor|segmento` na companhia (há
    /// segmento com o mesmo nome em dois subsetores; sem um dos três, não há
    /// chave) e o segmento declarado no fundo ([`NO_SEGMENT`] sem ele).
    pub fn segment_key(&self, kind: SealKind) -> Option<String> {
        match kind {
            SealKind::Company => match (&self.sector, &self.subsector, &self.segment) {
                (Some(sector), Some(subsector), Some(segment)) => {
                    Some(format!("{sector}|{subsector}|{segment}"))
                }
                _ => None,
            },
            SealKind::Fund => Some(
                self.segment
                    .clone()
                    .unwrap_or_else(|| NO_SEGMENT.to_owned()),
            ),
        }
    }
}

/// Os números de um papel que tem selo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Figures {
    Company(CompanyFacts),
    Fund(FundFacts),
}

/// O papel tem selo, ou por que não.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    Sealed(Figures),
    None {
        kind: Option<SealKind>,
        reason: NoSeal,
    },
}

/// O que se sabe de um papel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperFacts {
    pub class: Classification,
    pub reading: Reading,
}

impl PaperFacts {
    /// Sem selo, com o motivo.
    pub fn none(kind: Option<SealKind>, reason: NoSeal) -> Self {
        Self {
            class: Classification::default(),
            reading: Reading::None { kind, reason },
        }
    }

    pub fn kind(&self) -> Option<SealKind> {
        match &self.reading {
            Reading::Sealed(Figures::Company(_)) => Some(SealKind::Company),
            Reading::Sealed(Figures::Fund(_)) => Some(SealKind::Fund),
            Reading::None { kind, .. } => *kind,
        }
    }
}
