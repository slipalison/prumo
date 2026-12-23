//! A nota de estabilidade calculada do Selo Prumo (docs/selo.md, "A nota
//! calculada"): quantas vezes a operação das companhias de um segmento dá
//! prejuízo, se o segmento é essencial, e o histórico da própria empresa.
//! Regra pura: sem banco, sem rede.
//!
//! - [`LossRates`] é a conta da bolsa inteira, feita uma vez por rodada do selo;
//! - [`Stability`] são os números dela para uma companhia, os que ficam nos fatos
//!   do papel; a nota ([`Stability::grade`]) sai deles na leitura.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, Month};

use super::auto_answers::Period;
use super::fundamentals::fold;
use super::seal::facts::Classification;
use super::seal::grades::Grade;

pub mod essential;
#[cfg(test)]
mod tests;

/// O primeiro exercício da conta: o começo das DFP no padrão contábil de hoje.
pub const FIRST_YEAR: i32 = 2010;
/// Quantos exercícios uma companhia precisa para entrar na conta do segmento.
const MEASURED_MIN: u32 = 6;
/// Quantos exercícios o histórico da empresa precisa para mudar a nota.
const HISTORY_MIN: u32 = 10;
/// Os exercícios das crises, que o histórico precisa ter.
const CRISES: [i32; 3] = [2015, 2016, 2020];
/// Quantas companhias o degrau de cima vale na conta do de baixo.
const PARENT_WEIGHT: Decimal = Decimal::from_parts(5, 0, 0, false, 0);
/// Os degraus: setor, subsetor e segmento.
const SEGMENT_DEPTH: usize = 3;
/// Setor e subsetor que são só "o resto" na B3: não puxam nada.
const CATCH_ALL: [&str; 7] = [
    "Diversos",
    "Outros",
    "Serviços Diversos",
    "Materiais Diversos",
    "Holdings Diversificadas",
    "Serviços Financeiros Diversos",
    "Produtos Diversos",
];
/// O registro na CVM de quem teve ação em bolsa.
const SHARES_CATEGORY: &str = "Categoria A";
const EXCHANGE_MARKET: &str = "BOLSA";
/// A atividade que é um veículo, não um negócio.
const SECURITIZATION: &str = "Securitização de Recebíveis";
/// A holding de um ramo leva o prefixo, e conta como o ramo.
const HOLDING_PREFIX: &str = "Emp. Adm. Part. - ";
/// Quantas listadas da mesma atividade dizem onde ela está na B3.
const PEERS_MIN: usize = 2;
/// Casas em que dois percentuais se comparam: o que só existe no arredondamento
/// da divisão não decide nota.
const COMPARED_PLACES: u32 = 10;

/// O resultado da operação de uma companhia num exercício (a linha da DRE que
/// docs/selo.md define; negativo é prejuízo). Zero não é resultado: não entra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperatingYear {
    pub cvm_code: i32,
    /// O ano em que o exercício termina.
    pub year: i32,
    pub result: Decimal,
}

/// Uma companhia do cadastro da CVM, esteja ou não na bolsa hoje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredCompany {
    pub cvm_code: i32,
    /// `SETOR_ATIV`.
    pub activity: Option<String>,
    /// `CATEG_REG` (`Categoria A`).
    pub category: Option<String>,
    /// `TP_MERC` (`BOLSA`).
    pub market: Option<String>,
}

/// O último ano que a bolsa já fechou em `today`: o passado, depois de março,
/// quando vence o prazo de entrega da DFP; até lá, o anterior. O arquivo do ano
/// corrente já traz quem fecha o exercício no meio do ano, mas não a bolsa.
pub fn last_closed_year(today: Date) -> i32 {
    today.year() - if today.month() > Month::March { 1 } else { 2 }
}

/// Se o que se leu da CVM basta para a conta até `last_year`: a DFP de todos os
/// anos desde [`FIRST_YEAR`] (`file_years`), e o cadastro já com o mercado de cada
/// companhia. Sem ele, quem saiu da bolsa ficaria de fora sem ninguém saber.
pub fn read_in_full(
    file_years: &BTreeSet<i32>,
    registered: &[RegisteredCompany],
    last_year: i32,
) -> bool {
    registered.iter().any(|c| c.market.is_some())
        && (FIRST_YEAR..=last_year).all(|year| file_years.contains(&year))
}

fn counted(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn percent(part: u32, whole: u32) -> Decimal {
    Decimal::from(part) * Decimal::ONE_HUNDRED / Decimal::from(whole.max(1))
}

fn exceeds(a: Decimal, b: Decimal) -> bool {
    (a - b).round_dp(COMPARED_PLACES) > Decimal::ZERO
}

// ------------------------------------------------------- uma companhia --

/// O histórico da própria empresa, que muda a nota do segmento em um degrau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum History {
    /// Nenhum ano com prejuízo da operação: sobe um degrau.
    Clean,
    /// Prejuízo em mais anos que a média da bolsa: desce um degrau.
    Worse,
    /// Entre os dois: nada muda.
    Mixed,
    /// Menos exercícios que o preciso, ou falta uma das crises: nada muda.
    Short,
}

/// Os números da nota calculada de uma companhia, para os fatos do papel.
/// Percentual em percentual (5 = 5%), sem arredondar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stability {
    /// A parte dos anos com prejuízo da operação no segmento.
    pub segment_loss_percent: Decimal,
    /// A da bolsa.
    pub market_loss_percent: Decimal,
    /// Quantas companhias do próprio segmento entraram na conta.
    pub segment_companies: u32,
    pub essential: bool,
    /// Os anos da empresa com prejuízo da operação, em ordem crescente.
    pub loss_years: Vec<i32>,
    /// Quantos anos dela foram medidos.
    pub measured_years: u32,
    /// Os exercícios das crises estão entre os medidos.
    pub through_crises: bool,
    /// O último exercício da conta: o que a bolsa já fechou ([`last_closed_year`]),
    /// ou o da própria companhia, quando ela fecha no meio do ano e já entregou um
    /// mais novo.
    pub last_year: i32,
}

impl Stability {
    /// A nota do segmento.
    pub fn segment_grade(&self) -> Grade {
        let (segment, market) = (self.segment_loss_percent, self.market_loss_percent);
        if exceeds(segment, market) {
            Grade::Unstable
        } else if self.essential || !exceeds(segment * Decimal::TWO, market) {
            Grade::Perennial
        } else {
            Grade::Intermediate
        }
    }

    /// Quantos anos a operação da empresa deu prejuízo.
    pub fn losses(&self) -> u32 {
        counted(self.loss_years.len())
    }

    pub fn history(&self) -> History {
        if self.measured_years < HISTORY_MIN || !self.through_crises {
            return History::Short;
        }
        let losses = self.losses();
        if losses == 0 {
            History::Clean
        } else if exceeds(
            percent(losses, self.measured_years),
            self.market_loss_percent,
        ) {
            History::Worse
        } else {
            History::Mixed
        }
    }

    /// A nota da empresa: a do segmento, com o histórico.
    pub fn grade(&self) -> Grade {
        match (self.history(), self.segment_grade()) {
            (History::Clean, Grade::Unstable) => Grade::Intermediate,
            (History::Clean, _) => Grade::Perennial,
            (History::Worse, Grade::Perennial) => Grade::Intermediate,
            (History::Worse, _) => Grade::Unstable,
            (History::Mixed | History::Short, grade) => grade,
        }
    }

    /// Os exercícios que a conta cobre.
    pub fn period(&self) -> Option<Period> {
        Period::years(FIRST_YEAR, self.last_year)
    }
}

// --------------------------------------------------------- a bolsa toda --

/// Os exercícios medidos de uma companhia: o ano, e se a operação deu prejuízo.
#[derive(Debug, Clone, Default)]
struct Record(BTreeMap<i32, bool>);

impl Record {
    fn measured(&self) -> u32 {
        counted(self.0.len())
    }

    /// O exercício medido mais novo.
    fn last(&self) -> Option<i32> {
        self.0.keys().next_back().copied()
    }

    /// Os anos com prejuízo, do mais velho ao mais novo.
    fn losses(&self) -> Vec<i32> {
        self.0
            .iter()
            .filter(|(_, loss)| **loss)
            .map(|(year, _)| *year)
            .collect()
    }
}

/// As companhias medidas de um degrau (a bolsa, um setor, um subsetor ou um
/// segmento) e a soma do percentual de anos no prejuízo de cada uma.
#[derive(Debug, Clone, Copy, Default)]
struct Group {
    companies: u32,
    percents: Decimal,
}

impl Group {
    fn add(&mut self, percent: Decimal) {
        self.companies += 1;
        self.percents += percent;
    }

    /// A média das companhias, com o degrau de cima no lugar de mais
    /// [`PARENT_WEIGHT`].
    fn pulled_to(&self, parent: Decimal) -> Decimal {
        (self.percents + PARENT_WEIGHT * parent) / (Decimal::from(self.companies) + PARENT_WEIGHT)
    }
}

/// Os degraus que a companhia tem na B3, do setor ao segmento.
type Levels = Vec<String>;

fn levels(class: &Classification) -> Levels {
    [&class.sector, &class.subsector, &class.segment]
        .into_iter()
        .map_while(Clone::clone)
        .collect()
}

/// Se o degrau é só "o resto" da B3. O segmento conta sempre, com qualquer nome.
fn catch_all(levels: &[String]) -> bool {
    levels.len() < SEGMENT_DEPTH
        && levels
            .last()
            .is_some_and(|name| CATCH_ALL.iter().any(|c| fold(c) == fold(name)))
}

/// O ramo de uma atividade da CVM, sem o prefixo da holding.
fn branch(company: &RegisteredCompany) -> Option<&str> {
    let activity = company.activity.as_deref()?;
    Some(
        activity
            .strip_prefix(HOLDING_PREFIX)
            .unwrap_or(activity)
            .trim(),
    )
}

/// Se a companhia fora da bolsa entra na conta: ela teve ação em bolsa, e é um
/// negócio.
fn was_listed(company: &RegisteredCompany) -> bool {
    company.category.as_deref() == Some(SHARES_CATEGORY)
        && company.market.as_deref() == Some(EXCHANGE_MARKET)
        && company.activity.as_deref() != Some(SECURITIZATION)
}

/// O grupo de `depth` degraus em que estão 60% ou mais de `peers`.
fn majority(peers: &[Levels], depth: usize) -> Option<Levels> {
    let mut counts: BTreeMap<&[String], usize> = BTreeMap::new();
    for group in peers.iter().filter_map(|p| p.get(..depth)) {
        *counts.entry(group).or_default() += 1;
    }
    let (group, count) = counts.into_iter().max_by_key(|(_, count)| *count)?;
    (count * 10 >= peers.len() * 6).then(|| group.to_vec())
}

/// Onde pôr quem saiu da bolsa: o segmento em que está a maioria das listadas do
/// mesmo ramo, senão o subsetor, senão o setor, senão só a bolsa.
fn home(peers: &[Levels]) -> Levels {
    if peers.len() < PEERS_MIN {
        return Levels::new();
    }
    (1..=SEGMENT_DEPTH)
        .rev()
        .find_map(|depth| majority(peers, depth))
        .unwrap_or_default()
}

/// Os degraus de cada companhia da conta: as listadas, pela B3; as que saíram,
/// pelo ramo.
fn placed(
    registered: &[RegisteredCompany],
    listed: &BTreeMap<i32, Classification>,
) -> BTreeMap<i32, Levels> {
    let mut placed: BTreeMap<i32, Levels> =
        listed.iter().map(|(code, c)| (*code, levels(c))).collect();
    let mut peers: HashMap<&str, Vec<Levels>> = HashMap::new();
    for company in registered {
        let found = placed.get(&company.cvm_code).filter(|l| !l.is_empty());
        if let Some((branch, levels)) = branch(company).zip(found) {
            peers.entry(branch).or_default().push(levels.clone());
        }
    }
    let homes: HashMap<&str, Levels> = peers.iter().map(|(b, p)| (*b, home(p))).collect();
    for company in registered.iter().filter(|c| was_listed(c)) {
        placed.entry(company.cvm_code).or_insert_with(|| {
            branch(company)
                .and_then(|b| homes.get(b))
                .cloned()
                .unwrap_or_default()
        });
    }
    placed
}

/// A parte dos anos com prejuízo da operação em cada degrau da B3, com as
/// companhias que saíram da bolsa.
#[derive(Debug, Clone)]
pub struct LossRates {
    records: HashMap<i32, Record>,
    groups: HashMap<Levels, Group>,
    /// A média da bolsa.
    market: Decimal,
    last_year: i32,
}

impl LossRates {
    /// A conta, com o segmento de cada companhia que está na bolsa hoje
    /// (`listed`, pelo código da CVM) e o último ano fechado (`last_year`).
    /// `None`: nenhuma companhia medida.
    pub fn of(
        results: &[OperatingYear],
        registered: &[RegisteredCompany],
        listed: &BTreeMap<i32, Classification>,
        last_year: i32,
    ) -> Option<Self> {
        let mut records: HashMap<i32, Record> = HashMap::new();
        for found in results
            .iter()
            .filter(|r| r.year >= FIRST_YEAR && !r.result.is_zero())
        {
            let record = records.entry(found.cvm_code).or_default();
            record.0.insert(found.year, found.result < Decimal::ZERO);
        }
        let mut groups: HashMap<Levels, Group> = HashMap::new();
        for (code, levels) in placed(registered, listed) {
            let Some(record) = records.get(&code).filter(|r| r.measured() >= MEASURED_MIN) else {
                continue;
            };
            let losses = percent(counted(record.losses().len()), record.measured());
            for depth in 0..=levels.len() {
                let group = groups.entry(levels[..depth].to_vec()).or_default();
                group.add(losses);
            }
        }
        let all = groups.get(&Levels::new())?;
        Some(Self {
            market: all.percents / Decimal::from(all.companies),
            last_year,
            records,
            groups,
        })
    }

    /// Quantas companhias entraram na conta.
    pub fn companies(&self) -> u32 {
        self.groups
            .get(&Levels::new())
            .map_or(0, |all| all.companies)
    }

    /// O percentual de um grupo, puxado degrau a degrau desde a bolsa.
    fn pulled(&self, levels: &[String]) -> Decimal {
        (1..=levels.len())
            .map(|depth| &levels[..depth])
            .filter(|levels| !catch_all(levels))
            .filter_map(|levels| self.groups.get(levels))
            .fold(self.market, |parent, group| group.pulled_to(parent))
    }

    /// Os números de uma companhia que a B3 põe em `class`; `None` sem
    /// classificação.
    pub fn stability(&self, cvm_code: i32, class: &Classification) -> Option<Stability> {
        let levels = levels(class);
        if levels.is_empty() {
            return None;
        }
        let segment = levels.get(SEGMENT_DEPTH - 1);
        let record = self.records.get(&cvm_code);
        Some(Stability {
            segment_loss_percent: self.pulled(&levels).normalize(),
            market_loss_percent: self.market.normalize(),
            segment_companies: segment
                .and_then(|_| self.groups.get(&levels))
                .map_or(0, |group| group.companies),
            essential: segment
                .is_some_and(|name| essential::is_essential(class.subsector.as_deref(), name)),
            loss_years: record.map(Record::losses).unwrap_or_default(),
            measured_years: record.map_or(0, Record::measured),
            through_crises: record
                .is_some_and(|r| CRISES.iter().all(|year| r.0.contains_key(year))),
            last_year: record
                .and_then(Record::last)
                .map_or(self.last_year, |year| year.max(self.last_year)),
        })
    }
}
