//! Os fundamentos das empresas e dos REITs dos EUA, a partir do que elas
//! entregam à SEC em XBRL (a API `companyfacts` do EDGAR). Regra pura: sem
//! banco, sem rede.
//!
//! **Os mesmos números da B3, pela mesma conta.** Cada exercício (e os 12
//! meses móveis) vira o [`Raw`] da CVM — receita, EBIT, D&A, lucro, caixa
//! operacional, patrimônio, dívida, caixa — e passa pelas mesmas funções que
//! dão o ROE, as margens, a dívida líquida ÷ EBITDA, o ROIC, o payout, o CAGR e
//! os anos com lucro (`company.rs` e `history.rs`). O que muda é de onde sai
//! cada conta: um conceito XBRL (`us-gaap` ou `ifrs-full`) em vez de um código
//! do plano da CVM. A lista está em [`concepts`] e em `docs/fundamentos.md`
//! (seção EUA).
//!
//! **O período é o do próprio fato.** O exercício que não fecha em dezembro
//! (a Apple fecha no último sábado de setembro, em anos de 52 ou 53 semanas)
//! é o período que o fato declara; o trimestre é um fato de ~3 meses, e o 4º
//! sai do exercício menos o acumulado de 9 meses. Os 12 meses móveis somam os
//! quatro trimestres mais novos que se encaixam (cada um começa no dia seguinte
//! ao fim do anterior).
//!
//! **Reapresentação:** o mesmo conceito, na mesma unidade e no mesmo período,
//! vem de vários documentos (o 10-K repete o ano anterior); vale o entregue por
//! último ([`latest_facts`]).
//!
//! **Fórmulas próprias dos EUA:** FFO dos REITs pela definição da Nareit,
//! recompra líquida, shareholder yield, fluxo de caixa livre e FCF yield
//! ([`UsPeriod`], [`us_market`]). E as armadilhas de papel americano que a
//! conta da B3 erraria: classes de ação com direitos diferentes, ADR de
//! emissor estrangeiro (20-F) e desdobramento (ver [`ShareBasis`]).

pub mod concepts;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use self::concepts::{Measure, UnitKind};
use super::company::{cagr, count, derive, Raw};
use super::history::annual_figures;
use super::quarters::{Comparison, TopLine};
use super::{
    AnnualRow, Column, CompanyMetrics, Figure, FilingKind, FilingRef, FiscalYear, Gap,
    PeriodFigures, Quarter, QuarterMethod, QuarterlyResults, Scope, Template, SERIES_QUARTERS,
    WINDOW_YEARS,
};

/// O SIC dos REITs ("Real Estate Investment Trusts").
pub const REIT_SIC: &str = "6798";
/// Um trimestre tem de 80 a 100 dias (13 semanas são 91; o calendário, 90 a 92).
const QUARTER_DAYS: std::ops::RangeInclusive<i64> = 80..=100;
/// Um exercício tem de 350 a 380 dias (52 semanas são 364; 53, 371).
const YEAR_DAYS: std::ops::RangeInclusive<i64> = 350..=380;
/// Nove meses (o acumulado do 3º trimestre): de 250 a 290 dias.
const NINE_MONTHS_DAYS: std::ops::RangeInclusive<i64> = 250..=290;
/// Quantas vezes a conta de um período pode recorrer a "o mais longo menos o
/// pedaço de antes" (4º trimestre = ano − 9 meses, 9 meses = ... ).
const MAX_DEPTH: u8 = 4;

/// Um fato XBRL de uma empresa, como a SEC publica (já sem o que o Prumo não
/// usa). `concept` leva a taxonomia: `us-gaap:Revenues`, `dei:...`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsFact {
    pub concept: String,
    /// `USD`, `EUR`, `shares`, `USD/shares`...
    pub unit: String,
    /// `None` num saldo (balanço, contagem de ações): uma posição numa data.
    pub start: Option<Date>,
    pub end: Date,
    pub value: Decimal,
    /// `10-K`, `10-Q`, `20-F`, `40-F` (e as emendas `/A`).
    pub form: String,
    pub filed: Date,
    pub accession: String,
}

/// O que o `submissions` da SEC diz da empresa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsFiler {
    pub cik: i32,
    pub name: String,
    pub sic: Option<String>,
    pub sic_description: Option<String>,
    /// `MMDD` do fim do exercício (`0928`).
    pub fiscal_year_end: Option<String>,
    /// Todos os tickers do CIK (classes de ação, preferenciais...).
    pub tickers: Vec<String>,
    /// O formulário anual mais novo: `10-K`, `20-F` ou `40-F`.
    pub annual_form: Option<String>,
}

impl UsFiler {
    /// Emissor estrangeiro (20-F, 40-F): o papel nos EUA costuma ser ADR.
    pub fn foreign(&self) -> bool {
        self.annual_form
            .as_deref()
            .is_some_and(|f| f.starts_with("20-F") || f.starts_with("40-F"))
    }

    pub fn reit(&self) -> bool {
        self.sic.as_deref() == Some(REIT_SIC)
    }

    /// O plano de contas pelo SIC: banco e corretora (6000–6299) e seguradora
    /// (6311, 6321, 6331, 6351, 6361, 6399) não têm receita, EBIT nem dívida
    /// no sentido da indústria — os mesmos "não se aplica" da CVM. Plano de
    /// saúde (6324) e corretor de seguros (6411) têm receita de verdade.
    pub fn template(&self) -> Template {
        let code: Option<u16> = self.sic.as_deref().and_then(|s| s.parse().ok());
        match code {
            Some(6000..=6299) => Template::Bank,
            Some(6311 | 6321 | 6331 | 6351 | 6361 | 6399) => Template::Insurer,
            _ => Template::Commercial,
        }
    }

    /// As outras classes de ação ordinária listadas do mesmo emissor (fora
    /// preferencial, warrant, unit e direito, que a SEC também lista).
    pub fn other_classes(&self, symbol: &str) -> Vec<String> {
        let own = sec_ticker(symbol);
        self.tickers
            .iter()
            .map(|t| sec_ticker(t))
            .filter(|t| *t != own && !is_derivative_ticker(t))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

/// O ticker como a SEC escreve: maiúsculas, classe com hífen (`BRK.B` → `BRK-B`).
pub fn sec_ticker(symbol: &str) -> String {
    symbol.trim().to_ascii_uppercase().replace('.', "-")
}

/// Preferencial (`BAC-PB`), warrant (`-WT`), unit (`-U`, `-UN`) ou direito
/// (`-R`, `-RT`): não é outra classe de ação ordinária.
fn is_derivative_ticker(ticker: &str) -> bool {
    let Some((_, suffix)) = ticker.rsplit_once('-') else {
        return false;
    };
    suffix.starts_with('P') || matches!(suffix, "WT" | "WS" | "U" | "UN" | "R" | "RT")
}

/// O exercício pelo fim do período (como na CVM); o exercício de 52/53
/// semanas que fecha na primeira semana de janeiro é do ano anterior.
pub fn fiscal_year_of(end: Date) -> i32 {
    if end.month() == time::Month::January && end.day() <= 7 {
        end.year() - 1
    } else {
        end.year()
    }
}

/// Um fato por conceito, unidade e período: o entregue por último (a
/// reapresentação vence; empate, o número do documento maior).
pub fn latest_facts(facts: Vec<UsFact>) -> Vec<UsFact> {
    type Key = (String, String, Option<Date>, Date);
    let mut best: HashMap<Key, UsFact> = HashMap::new();
    for fact in facts {
        let key = (
            fact.concept.clone(),
            fact.unit.clone(),
            fact.start,
            fact.end,
        );
        let newer = best.get(&key).is_none_or(|kept| {
            (fact.filed, fact.accession.as_str()) > (kept.filed, kept.accession.as_str())
        });
        if newer {
            best.insert(key, fact);
        }
    }
    let mut out: Vec<UsFact> = best.into_values().collect();
    out.sort_by(|a, b| {
        (&a.concept, &a.unit, a.end, a.start).cmp(&(&b.concept, &b.unit, b.end, b.start))
    });
    out
}

fn days(start: Date, end: Date) -> i64 {
    (end - start).whole_days() + 1
}

/// O valor de um período e de onde veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PeriodValue {
    value: Decimal,
    /// Saiu de "o período mais longo menos o pedaço de antes".
    derived: bool,
    /// A entrega do fato (o mais longo, quando derivado).
    filed: Date,
    annual: bool,
}

/// Os fatos de uma empresa, já sem reapresentação, por conceito.
#[derive(Debug, Clone)]
pub struct Facts {
    by_concept: HashMap<String, Vec<UsFact>>,
    /// A moeda do balanço (a do lucro mais novo): `USD` na maioria; `EUR`,
    /// `TWD`... em emissor estrangeiro.
    pub currency: String,
}

impl Facts {
    pub fn new(facts: Vec<UsFact>) -> Self {
        let facts = latest_facts(facts);
        let currency = facts
            .iter()
            .filter(|f| concepts::NET_INCOME.concepts.contains(&f.concept.as_str()))
            .filter(|f| is_currency(&f.unit))
            .max_by_key(|f| (f.filed, f.end))
            .map_or_else(|| "USD".to_owned(), |f| f.unit.clone());
        let mut by_concept: HashMap<String, Vec<UsFact>> = HashMap::new();
        for fact in facts {
            by_concept
                .entry(fact.concept.clone())
                .or_default()
                .push(fact);
        }
        Self {
            by_concept,
            currency,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.by_concept.is_empty()
    }

    fn unit(&self, kind: UnitKind) -> String {
        match kind {
            UnitKind::Money => self.currency.clone(),
            UnitKind::Shares => "shares".to_owned(),
            UnitKind::PerShare => format!("{}/shares", self.currency),
            UnitKind::Count => String::new(),
        }
    }

    fn of(&self, concept: &str, unit: &str) -> impl Iterator<Item = &UsFact> + '_ {
        let unit = unit.to_owned();
        self.by_concept
            .get(concept)
            .into_iter()
            .flatten()
            .filter(move |f| unit.is_empty() || f.unit == unit)
    }

    fn direct(&self, concept: &str, unit: &str, start: Date, end: Date) -> Option<&UsFact> {
        self.of(concept, unit)
            .find(|f| f.start == Some(start) && f.end == end)
    }

    /// Soma de fatos encadeados (cada um começa no dia seguinte ao anterior)
    /// de `start` a `end`.
    fn chain(
        &self,
        concept: &str,
        unit: &str,
        start: Date,
        end: Date,
        depth: u8,
    ) -> Option<Decimal> {
        if let Some(f) = self.direct(concept, unit, start, end) {
            return Some(f.value);
        }
        if depth == 0 {
            return None;
        }
        let pieces: Vec<&UsFact> = self
            .of(concept, unit)
            .filter(|f| f.start == Some(start) && f.end < end)
            .collect();
        pieces.into_iter().find_map(|piece| {
            let next = piece.end.next_day()?;
            self.chain(concept, unit, next, end, depth - 1)
                .map(|rest| piece.value + rest)
        })
    }

    /// O valor de `concept` de `start` a `end`: o fato do período, ou um mais
    /// longo que termina no mesmo dia menos o pedaço de antes (o acumulado do
    /// 10-Q menos o do trimestre anterior; o exercício menos 9 meses).
    fn period(
        &self,
        concept: &str,
        unit: &str,
        start: Date,
        end: Date,
        depth: u8,
    ) -> Option<PeriodValue> {
        if let Some(f) = self.direct(concept, unit, start, end) {
            return Some(PeriodValue {
                value: f.value,
                derived: false,
                filed: f.filed,
                annual: is_annual_form(&f.form),
            });
        }
        if depth == 0 {
            return None;
        }
        let before = start.previous_day()?;
        let mut longer: Vec<&UsFact> = self
            .of(concept, unit)
            .filter(|f| {
                f.end == end
                    && f.start
                        .is_some_and(|s| s < start && days(s, end) <= *YEAR_DAYS.end())
            })
            .collect();
        // O mais curto primeiro: o acumulado de 6 meses antes do de 12.
        longer.sort_by_key(|f| std::cmp::Reverse(f.start));
        longer.into_iter().find_map(|outer| {
            let from = outer.start?;
            let rest = self
                .period(concept, unit, from, before, depth - 1)
                .map(|p| p.value)
                .or_else(|| self.chain(concept, unit, from, before, depth - 1))?;
            Some(PeriodValue {
                value: outer.value - rest,
                derived: true,
                filed: outer.filed,
                annual: is_annual_form(&outer.form),
            })
        })
    }

    /// A medida num período (o primeiro conceito da lista que tem).
    fn flow_value(&self, measure: &Measure, start: Date, end: Date) -> Option<PeriodValue> {
        let unit = self.unit(measure.unit);
        measure
            .concepts
            .iter()
            .find_map(|c| self.period(c, &unit, start, end, MAX_DEPTH))
            .map(|mut p| {
                p.value *= measure.sign;
                p
            })
    }

    /// A medida somada nos períodos (o exercício, ou os quatro trimestres).
    fn flow(&self, measure: &Measure, periods: &[(Date, Date)]) -> Figure {
        let mut total = Decimal::ZERO;
        for (start, end) in periods {
            match self.flow_value(measure, *start, *end) {
                Some(p) => total += p.value,
                None => return Figure::missing(Gap::NotReported),
            }
        }
        if periods.is_empty() {
            return Figure::missing(Gap::NotReported);
        }
        Figure::known(total.normalize())
    }

    /// Uma conta que a empresa só declara quando houve (impairment, ganho na
    /// venda de imóvel, emissão de ações): sem o fato no período, zero, e
    /// `false` no segundo valor (a tela diz "não declarado").
    fn flow_or_zero(&self, measure: &Measure, periods: &[(Date, Date)]) -> (Decimal, bool) {
        match self.flow(measure, periods).value() {
            Some(v) => (v, true),
            None => {
                // Parte dos períodos com o fato: soma o que há.
                let partial: Vec<Decimal> = periods
                    .iter()
                    .filter_map(|(s, e)| self.flow_value(measure, *s, *e).map(|p| p.value))
                    .collect();
                let reported = !partial.is_empty();
                (partial.into_iter().sum::<Decimal>().normalize(), reported)
            }
        }
    }

    /// O saldo de uma medida numa data.
    fn instant(&self, measure: &Measure, at: Date) -> Option<Decimal> {
        let unit = self.unit(measure.unit);
        measure.concepts.iter().find_map(|c| {
            self.of(c, &unit)
                .find(|f| f.start.is_none() && f.end == at)
                .map(|f| f.value * measure.sign)
        })
    }

    fn instant_figure(&self, measure: &Measure, at: Date) -> Figure {
        self.instant(measure, at)
            .map_or(Figure::missing(Gap::NotReported), |v| {
                Figure::known(v.normalize())
            })
    }

    /// Os períodos de `measure` com a duração em `range`.
    fn periods_of(
        &self,
        measure: &Measure,
        range: &std::ops::RangeInclusive<i64>,
    ) -> BTreeSet<(Date, Date)> {
        let unit = self.unit(measure.unit);
        measure
            .concepts
            .iter()
            .flat_map(|c| self.of(c, &unit))
            .filter_map(|f| f.start.map(|s| (s, f.end)))
            .filter(|(s, e)| range.contains(&days(*s, *e)))
            .collect()
    }

    /// Os exercícios: os períodos de ~12 meses do lucro (ou da receita), sem
    /// sobreposição (o período de transição de um 10-KT fica de fora).
    pub fn fiscal_years(&self) -> Vec<(Date, Date)> {
        let mut periods = self.periods_of(&concepts::NET_INCOME, &YEAR_DAYS);
        periods.extend(self.periods_of(&concepts::REVENUE, &YEAR_DAYS));
        without_overlap(periods)
    }

    /// Os trimestres: os de ~3 meses que o 10-Q traz e o 4º, que sai do
    /// exercício menos os 9 meses (o 10-K não traz o trimestre).
    pub fn quarters(&self) -> Vec<(Date, Date)> {
        let mut periods = self.periods_of(&concepts::NET_INCOME, &QUARTER_DAYS);
        periods.extend(self.periods_of(&concepts::REVENUE, &QUARTER_DAYS));
        let nine: BTreeSet<(Date, Date)> = self
            .periods_of(&concepts::NET_INCOME, &NINE_MONTHS_DAYS)
            .into_iter()
            .chain(self.periods_of(&concepts::REVENUE, &NINE_MONTHS_DAYS))
            .collect();
        for (start, end) in self.fiscal_years() {
            let third_end = nine
                .iter()
                .filter(|(s, e)| *s == start && *e < end)
                .map(|(_, e)| *e)
                .max()
                .or_else(|| {
                    periods
                        .iter()
                        .filter(|(s, e)| *s > start && *e < end && days(start, *e) >= 250)
                        .map(|(_, e)| *e)
                        .max()
                });
            if let Some(q4_start) = third_end.and_then(Date::next_day) {
                if QUARTER_DAYS.contains(&days(q4_start, end)) {
                    periods.insert((q4_start, end));
                }
            }
        }
        without_overlap(periods)
    }
}

fn is_currency(unit: &str) -> bool {
    unit.len() == 3 && unit.chars().all(|c| c.is_ascii_uppercase())
}

fn is_annual_form(form: &str) -> bool {
    ["10-K", "20-F", "40-F"].iter().any(|f| form.starts_with(f))
}

/// Tira os períodos que se sobrepõem ao anterior (fica o que termina antes).
fn without_overlap(periods: BTreeSet<(Date, Date)>) -> Vec<(Date, Date)> {
    let mut sorted: Vec<(Date, Date)> = periods.into_iter().collect();
    sorted.sort_by_key(|(s, e)| (*e, std::cmp::Reverse(*s)));
    let mut out: Vec<(Date, Date)> = Vec::new();
    for (start, end) in sorted {
        if out.last().is_some_and(|(_, last_end)| start <= *last_end) {
            continue;
        }
        out.push((start, end));
    }
    out
}

/// Os quatro trimestres mais novos que se encaixam (cada um começa no dia
/// seguinte ao fim do anterior), do mais velho ao mais novo.
fn last_four(quarters: &[(Date, Date)]) -> Option<[(Date, Date); 4]> {
    let n = quarters.len();
    if n < 4 {
        return None;
    }
    let tail = &quarters[n - 4..];
    let fits = tail.windows(2).all(|w| w[0].1.next_day() == Some(w[1].0));
    fits.then(|| [tail[0], tail[1], tail[2], tail[3]])
}

/// De onde sai a contagem de ações, e o que a deixa sem uso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareBasis {
    /// A contagem da capa do 10-K/10-Q (`dei:EntityCommonStockSharesOutstanding`)
    /// ou, sem ela, a do balanço (`us-gaap:CommonStockSharesOutstanding`).
    pub reported: Option<(Decimal, Date)>,
    pub source: Option<&'static str>,
    /// A contagem levada a hoje pelos desdobramentos depois da data dela.
    pub current: Option<Decimal>,
    /// Outras classes ordinárias listadas (BRK-A ao lado de BRK-B).
    pub other_classes: Vec<String>,
    /// Por que as contas por ação e o valor de mercado não saem.
    pub gap: Option<Gap>,
}

/// O que só os EUA têm, de um período (o exercício ou os 12 meses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsPeriod {
    pub period_start: Date,
    pub period_end: Date,
    pub operating_cash_flow: Figure,
    /// Compra de imobilizado (`PaymentsToAcquirePropertyPlantAndEquipment`).
    pub capex: Figure,
    /// Caixa operacional − capex.
    pub free_cash_flow: Figure,
    /// Dividendos pagos às ações ordinárias (fluxo de caixa).
    pub dividends_paid: Figure,
    /// Pagamentos de recompra de ações.
    pub buybacks: Figure,
    /// Emissão de ações; sem o fato, zero e `stock_issued_reported = false`.
    pub stock_issued: Decimal,
    pub stock_issued_reported: bool,
    /// Recompra − emissão (negativa: emitiu mais do que recomprou).
    pub net_buyback: Figure,
    /// LPA diluído como a empresa reporta (só no exercício: o do 4º
    /// trimestre não é reportado e a soma dos trimestres não é o do ano).
    pub diluted_eps: Figure,
    /// Ações diluídas médias do período (a base do FFO por ação).
    pub diluted_shares: Figure,
    /// Só REIT: o FFO pela definição da Nareit e as partes.
    pub ffo: Option<Ffo>,
}

/// O FFO de um REIT pela definição da Nareit (FFO White Paper, 2018): lucro
/// líquido + depreciação e amortização de imóveis + impairment de imóveis −
/// ganho na venda de imóveis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ffo {
    /// Lucro dos acionistas ordinários (`NetIncomeLossAvailableToCommonStockholdersBasic`,
    /// ou o lucro líquido).
    pub net_income: Figure,
    pub depreciation: Figure,
    pub impairment: Decimal,
    pub impairment_reported: bool,
    pub gains: Decimal,
    pub gains_reported: bool,
    pub value: Figure,
    pub per_share: Figure,
    /// Dividendos pagos ÷ FFO.
    pub dividends_to_ffo: Figure,
    /// O AFFO pede o ajuste de aluguel linear e o capex de manutenção que cada
    /// REIT define: sem chute, sempre [`Gap::NotComputable`].
    pub affo: Figure,
    /// O FFO que a empresa declara em XBRL (extensão própria), quando há.
    pub reported: Option<Decimal>,
}

/// A referência do documento mais novo (para a fonte na tela).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsFilingRef {
    pub form: String,
    pub period_end: Date,
    pub filed: Date,
}

/// Tudo de uma empresa dos EUA que o Prumo calcula do balanço.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsCompany {
    /// Os mesmos indicadores da B3 (em `currency`): a folha, o comparador e
    /// as respostas automáticas leem como leem os da CVM. `cvm_code` é 0.
    pub metrics: CompanyMetrics,
    pub filer: UsFiler,
    pub currency: String,
    pub reit: bool,
    pub latest: Option<UsFilingRef>,
    pub shares: ShareBasis,
    /// O extra dos EUA dos 12 meses (`metrics.trailing`).
    pub trailing: Option<UsPeriod>,
    /// O histórico ano a ano, do mais velho ao mais novo, com o extra de cada ano.
    pub history: Vec<(AnnualRow, Option<UsPeriod>)>,
    pub quarters: QuarterlyResults,
    /// Imóveis declarados (`NumberOfRealEstateProperties`), com a data.
    pub properties: Option<(Decimal, Date)>,
}

fn reference(kind: FilingKind, end: Date) -> FilingRef {
    FilingRef {
        kind,
        reference_date: end,
        version: 0,
        scope: Scope::Consolidated,
        column: Column::Current,
    }
}

/// O [`Raw`] da CVM de um período, com as contas da SEC.
fn raw(facts: &Facts, template: Template, periods: &[(Date, Date)]) -> Option<Raw> {
    let (start, _) = *periods.first()?;
    let (_, end) = *periods.last()?;
    let commercial = |f: &dyn Fn() -> Figure| match template.absent() {
        None => f(),
        Some(gap) => Figure::missing(gap),
    };
    let net_income = facts.flow(&concepts::NET_INCOME, periods);
    let equity_controlling = facts.instant_figure(&concepts::EQUITY, end);
    let equity = match facts.instant(&concepts::EQUITY_TOTAL, end) {
        Some(total) => Figure::known(total.normalize()),
        None => equity_controlling,
    };
    Some(Raw {
        template,
        start,
        end,
        revenue: commercial(&|| facts.flow(&concepts::REVENUE, periods)),
        ebit: commercial(&|| facts.flow(&concepts::OPERATING_INCOME, periods)),
        depreciation: commercial(&|| {
            let d = facts.flow(&concepts::DEPRECIATION, periods);
            d.value().map_or(d, |v| Figure::known(v.abs()))
        }),
        net_income,
        equity_income: None,
        operating_cash: commercial(&|| facts.flow(&concepts::OPERATING_CASH, periods)),
        equity,
        equity_controlling,
        gross_debt: commercial(&|| gross_debt(facts, end)),
        cash: commercial(&|| cash(facts, end)),
        gross_profit: commercial(&|| facts.flow(&concepts::GROSS_PROFIT, periods)),
        pretax_income: commercial(&|| facts.flow(&concepts::PRETAX_INCOME, periods)),
        income_tax: commercial(&|| facts.flow(&concepts::INCOME_TAX, periods)),
        distributions: facts.flow(&concepts::DIVIDENDS_PAID, periods),
    })
}

/// A dívida bruta numa data: a de longo prazo (sem a parcela corrente) mais a
/// corrente (a dívida corrente total, ou a parcela corrente do longo prazo +
/// commercial paper + empréstimos de curto prazo). Sem nenhuma das contas,
/// "não declarado" (a empresa pode usar um conceito próprio, que a SEC não
/// publica na `companyfacts`): nunca zero.
fn gross_debt(facts: &Facts, at: Date) -> Figure {
    let long = facts.instant(&concepts::LONG_TERM_DEBT_NONCURRENT, at);
    let current = facts.instant(&concepts::DEBT_CURRENT, at).or_else(|| {
        let parts: Vec<Decimal> = [
            &concepts::LONG_TERM_DEBT_CURRENT,
            &concepts::COMMERCIAL_PAPER,
            &concepts::SHORT_TERM_BORROWINGS,
        ]
        .iter()
        .filter_map(|m| facts.instant(m, at))
        .collect();
        (!parts.is_empty()).then(|| parts.into_iter().sum())
    });
    match (long, current) {
        (None, None) => facts
            .instant(&concepts::LONG_TERM_DEBT_TOTAL, at)
            .map_or(Figure::missing(Gap::NotReported), |v| {
                Figure::known(v.normalize())
            }),
        (l, c) => Figure::known((l.unwrap_or_default() + c.unwrap_or_default()).normalize()),
    }
}

/// Caixa e aplicações de curto prazo numa data (a mesma ideia da conta 1.01.01
/// + 1.01.02 da CVM).
fn cash(facts: &Facts, at: Date) -> Figure {
    let Some(cash) = facts.instant(&concepts::CASH, at) else {
        return Figure::missing(Gap::NotReported);
    };
    let investments = facts
        .instant(&concepts::SHORT_TERM_INVESTMENTS, at)
        .unwrap_or_default();
    Figure::known((cash + investments).normalize())
}

fn us_period(
    facts: &Facts,
    periods: &[(Date, Date)],
    reit: bool,
    annual: bool,
) -> Option<UsPeriod> {
    let (start, _) = *periods.first()?;
    let (_, end) = *periods.last()?;
    let operating = facts.flow(&concepts::OPERATING_CASH, periods);
    let capex = facts.flow(&concepts::CAPEX, periods);
    let free = operating.sub(capex);
    let dividends = facts.flow(&concepts::DIVIDENDS_PAID, periods);
    let buybacks = facts.flow(&concepts::BUYBACKS, periods);
    let (issued, issued_reported) = facts.flow_or_zero(&concepts::STOCK_ISSUED, periods);
    let net_buyback = buybacks.sub(Figure::known(issued));
    let diluted_shares = match (annual, periods.last()) {
        (true, _) => facts.flow(&concepts::DILUTED_SHARES, periods),
        // Nos 12 meses, a média diluída do trimestre mais novo.
        (false, Some(last)) => facts.flow(&concepts::DILUTED_SHARES, std::slice::from_ref(last)),
        (false, None) => Figure::missing(Gap::NotReported),
    };
    let diluted_eps = if annual {
        facts.flow(&concepts::DILUTED_EPS, periods)
    } else {
        Figure::missing(Gap::NotReported)
    };
    let ffo = reit.then(|| {
        let net_income = facts.flow(&concepts::NET_INCOME_COMMON, periods);
        let net_income = if net_income.value().is_some() {
            net_income
        } else {
            facts.flow(&concepts::NET_INCOME, periods)
        };
        let d = facts.flow(&concepts::DEPRECIATION, periods);
        let depreciation = d.value().map_or(d, |v| Figure::known(v.abs()));
        let (impairment, impairment_reported) =
            facts.flow_or_zero(&concepts::REAL_ESTATE_IMPAIRMENT, periods);
        let (gains, gains_reported) = facts.flow_or_zero(&concepts::REAL_ESTATE_GAINS, periods);
        let value = net_income
            .add(depreciation)
            .add(Figure::known(impairment))
            .sub(Figure::known(gains));
        let reported = concepts::reported_ffo(&facts.by_concept)
            .into_iter()
            .find_map(|concept| facts.chain(concept, &facts.currency, start, end, MAX_DEPTH));
        Ffo {
            net_income,
            depreciation,
            impairment,
            impairment_reported,
            gains,
            gains_reported,
            per_share: value.ratio_any(diluted_shares),
            dividends_to_ffo: dividends.ratio(value),
            affo: Figure::missing(Gap::NotComputable),
            value,
            reported,
        }
    });
    Some(UsPeriod {
        period_start: start,
        period_end: end,
        operating_cash_flow: operating,
        capex,
        free_cash_flow: free,
        dividends_paid: dividends,
        buybacks,
        stock_issued: issued,
        stock_issued_reported: issued_reported,
        net_buyback,
        diluted_eps,
        diluted_shares,
        ffo,
    })
}

impl Figure {
    /// `self / base` com o denominador positivo e sem arredondar a 6 casas
    /// (valor por ação em dólar).
    fn ratio_any(self, base: Figure) -> Figure {
        self.zip(base, |a, b| {
            if b <= Decimal::ZERO {
                return Figure::missing(Gap::NonPositiveBase);
            }
            a.checked_div(b)
                .map_or(Figure::missing(Gap::NonPositiveBase), |r| {
                    Figure::known(r.round_dp(4).normalize())
                })
        })
    }
}

/// A contagem de ações e se ela serve.
fn share_basis(
    facts: &Facts,
    filer: &UsFiler,
    symbol: &str,
    splits: &[(Date, Decimal)],
) -> ShareBasis {
    let latest = |measure: &Measure| {
        let unit = facts.unit(measure.unit);
        measure
            .concepts
            .iter()
            .filter_map(|c| {
                facts
                    .of(c, &unit)
                    .filter(|f| f.start.is_none() && f.value > Decimal::ZERO)
                    .max_by_key(|f| (f.end, f.filed))
            })
            .max_by_key(|f| (f.end, f.filed))
            .map(|f| (f.value, f.end))
    };
    let (reported, source) = match latest(&concepts::COVER_SHARES) {
        Some(found) => (Some(found), Some("dei:EntityCommonStockSharesOutstanding")),
        None => match latest(&concepts::BALANCE_SHARES) {
            Some(found) => (Some(found), Some("us-gaap:CommonStockSharesOutstanding")),
            None => (None, None),
        },
    };
    let current = reported.map(|(value, at)| {
        let factor: Decimal = splits
            .iter()
            .filter(|(day, factor)| *day > at && *factor > Decimal::ZERO)
            .map(|(_, factor)| *factor)
            .product();
        (value * factor).normalize()
    });
    let other_classes = filer.other_classes(symbol);
    let gap = if filer.foreign() || facts.currency != "USD" {
        Some(Gap::ForeignIssuer)
    } else if !other_classes.is_empty() {
        Some(Gap::ShareClasses)
    } else if current.is_none() {
        Some(Gap::NoShares)
    } else {
        None
    };
    ShareBasis {
        reported,
        source,
        current,
        other_classes,
        gap,
    }
}

/// As ações no fim de um exercício: a contagem da capa do 10-K daquele ano
/// (a primeira depois do fim, até 150 dias), desfeitos os desdobramentos entre
/// o fim e a data da capa. Essa contagem nunca é reapresentada (cada capa tem a
/// sua data), então casa com o fechamento real daquele dia.
pub fn shares_at_year_end(
    facts: &Facts,
    year_end: Date,
    splits: &[(Date, Decimal)],
) -> Option<Decimal> {
    let unit = facts.unit(UnitKind::Shares);
    let (value, at) = concepts::COVER_SHARES
        .concepts
        .iter()
        .flat_map(|c| facts.of(c, &unit))
        .filter(|f| {
            f.start.is_none()
                && f.end > year_end
                && (f.end - year_end).whole_days() <= 150
                && f.value > Decimal::ZERO
        })
        .min_by_key(|f| f.end)
        .map(|f| (f.value, f.end))?;
    let factor: Decimal = splits
        .iter()
        .filter(|(day, factor)| *day > year_end && *day <= at && *factor > Decimal::ZERO)
        .map(|(_, factor)| *factor)
        .product();
    (factor > Decimal::ZERO).then(|| (value / factor).round_dp(0).normalize())
}

/// O trimestre fiscal (1 a 4) de um trimestre que termina em `end`: pelo
/// começo do exercício que o contém (ou do que começa depois do último fechado).
fn fiscal_quarter(years: &[(Date, Date)], start: Date, end: Date) -> u8 {
    let year_start = years
        .iter()
        .find(|(s, e)| *s <= start && end <= *e)
        .map(|(s, _)| *s)
        .or_else(|| {
            years
                .iter()
                .filter(|(_, e)| *e < start)
                .max_by_key(|(_, e)| *e)
                .and_then(|(_, e)| e.next_day())
        });
    let Some(year_start) = year_start else {
        return 0;
    };
    let elapsed = days(year_start, end);
    u8::try_from(((elapsed + 45) / 91).clamp(1, 4)).unwrap_or(0)
}

/// Os trimestres da empresa no formato da tela de resultados da B3.
fn quarterly(facts: &Facts, template: Template) -> QuarterlyResults {
    let years = facts.fiscal_years();
    let periods = facts.quarters();
    let top_measure = match template {
        Template::Commercial => Some(&concepts::REVENUE),
        Template::Bank => Some(&concepts::NET_INTEREST_INCOME),
        Template::Insurer | Template::Unknown => None,
    };
    let mut quarters: Vec<Quarter> = periods
        .iter()
        .map(|(start, end)| {
            let income = facts.flow_value(&concepts::NET_INCOME, *start, *end);
            let top = top_measure.and_then(|m| facts.flow_value(m, *start, *end));
            let net_income = income.map_or(Figure::missing(Gap::NotReported), |p| {
                Figure::known(p.value.normalize())
            });
            let top_line = match top_measure {
                None => Figure::missing(template.absent().unwrap_or(Gap::NotReported)),
                Some(_) => top.map_or(Figure::missing(Gap::NotReported), |p| {
                    Figure::known(p.value.normalize())
                }),
            };
            let net_margin = match template {
                Template::Commercial => net_income.ratio(top_line),
                other => Figure::missing(other.absent().unwrap_or(Gap::NotReported)),
            };
            let base = income.or(top);
            let annual = base.is_some_and(|p| p.annual);
            let method = match base {
                Some(p) if p.derived && annual => QuarterMethod::AnnualLessNineMonths,
                Some(p) if p.derived => QuarterMethod::YearToDateDifference,
                _ => QuarterMethod::Reported,
            };
            Quarter {
                fiscal_quarter: fiscal_quarter(&years, *start, *end),
                period_start: *start,
                period_end: *end,
                method,
                top_line,
                net_income,
                net_margin,
                source: reference(
                    if annual {
                        FilingKind::Annual
                    } else {
                        FilingKind::Quarterly
                    },
                    *end,
                ),
                received_on: base.map(|p| p.filed),
            }
        })
        .filter(|q| q.net_income.value().is_some() || q.top_line.value().is_some())
        .collect();
    quarters.sort_by_key(|q| q.period_end);
    let latest = quarters.last();
    let year_ago = latest.and_then(|now| {
        quarters
            .iter()
            .rev()
            .skip(1)
            .find(|q| {
                let gap = (now.period_end - q.period_end).whole_days();
                (350..=380).contains(&gap)
            })
            .map(|before| Comparison::of(before, now))
    });
    let previous_quarter = latest.and_then(|now| {
        quarters
            .iter()
            .find(|q| q.period_end.next_day() == Some(now.period_start))
            .map(|before| Comparison::of(before, now))
    });
    let skip = quarters.len().saturating_sub(SERIES_QUARTERS);
    QuarterlyResults {
        top_line: TopLine::of(template),
        quarters: quarters.into_iter().skip(skip).collect(),
        year_ago,
        previous_quarter,
    }
}

/// Tudo o que o Prumo calcula de uma empresa dos EUA. `symbol` é o ticker do
/// ativo (para achar as outras classes); `splits`, os desdobramentos do papel
/// (do Yahoo). `None` sem nenhum exercício nem trimestre com lucro.
pub fn us_company(
    filer: &UsFiler,
    facts: &Facts,
    symbol: &str,
    splits: &[(Date, Decimal)],
    synced_at: Option<OffsetDateTime>,
) -> Option<UsCompany> {
    let template = filer.template();
    let reit = filer.reit();
    let years = facts.fiscal_years();
    let quarters = facts.quarters();
    if years.is_empty() && quarters.is_empty() {
        return None;
    }
    // Um exercício por ano (o do fim do período).
    let by_year: BTreeMap<i32, (Date, Date)> = years
        .iter()
        .map(|(s, e)| (fiscal_year_of(*e), (*s, *e)))
        .collect();
    let annual_raw: BTreeMap<i32, (Raw, (Date, Date))> = by_year
        .iter()
        .filter_map(|(year, period)| {
            raw(facts, template, std::slice::from_ref(period)).map(|r| (*year, (r, *period)))
        })
        .collect();
    let last_year = annual_raw.keys().next_back().copied();
    let last_annual_end = annual_raw.values().map(|(_, (_, e))| *e).max();
    // Os 12 meses: os quatro trimestres mais novos, se terminam depois do
    // último exercício; senão o próprio exercício.
    let four = last_four(&quarters).filter(|q| last_annual_end.is_none_or(|e| q[3].1 > e));
    let (trailing_raw, trailing_periods, trailing_sources): (
        Option<Raw>,
        Vec<(Date, Date)>,
        Vec<FilingRef>,
    ) = match four {
        Some(q) => (
            raw(facts, template, &q),
            q.to_vec(),
            q.iter()
                .map(|(_, e)| reference(FilingKind::Quarterly, *e))
                .collect(),
        ),
        None => match last_year.and_then(|y| annual_raw.get(&y)) {
            Some((r, period)) => (
                Some(r.clone()),
                vec![*period],
                vec![reference(FilingKind::Annual, period.1)],
            ),
            None => (None, Vec::new(), Vec::new()),
        },
    };
    let trailing = trailing_raw.map(|r| derive(&r, trailing_sources, false));
    let trailing_extra = (!trailing_periods.is_empty())
        .then(|| us_period(facts, &trailing_periods, reit, four.is_none()))
        .flatten();
    let window: Vec<FiscalYear> = last_year
        .map(|last| {
            (last - WINDOW_YEARS + 1..=last)
                .map(|year| FiscalYear {
                    year,
                    figures: annual_raw.get(&year).map(|(r, (_, end))| {
                        derive(r, vec![reference(FilingKind::Annual, *end)], false)
                    }),
                })
                .collect()
        })
        .unwrap_or_default();
    let history: Vec<(AnnualRow, Option<UsPeriod>)> =
        match (annual_raw.keys().next().copied(), last_year) {
            (Some(first), Some(last)) => (first..=last)
                .map(|year| {
                    let found = annual_raw.get(&year);
                    let row = AnnualRow {
                        year,
                        figures: found.map(|(r, (_, end))| {
                            annual_figures(r, reference(FilingKind::Annual, *end), false)
                        }),
                    };
                    let extra = found.and_then(|(_, period)| {
                        us_period(facts, std::slice::from_ref(period), reit, true)
                    });
                    (row, extra)
                })
                .collect(),
            _ => Vec::new(),
        };
    let shares = share_basis(facts, filer, symbol, splits);
    let divisor = match (shares.gap, shares.current) {
        (Some(gap), _) => Figure::missing(gap),
        (None, Some(n)) => Figure::known(n),
        (None, None) => Figure::missing(Gap::NoShares),
    };
    let per_share = |pick: fn(&PeriodFigures) -> Figure| match &trailing {
        Some(period) => pick(period).ratio_any(divisor),
        None => Figure::missing(Gap::NoFiling),
    };
    let latest = latest_filing(facts);
    let properties = {
        let unit = facts.unit(UnitKind::Count);
        concepts::PROPERTIES
            .concepts
            .iter()
            .filter_map(|c| {
                facts
                    .of(c, &unit)
                    .filter(|f| f.start.is_none())
                    .max_by_key(|f| (f.end, f.filed))
            })
            .max_by_key(|f| (f.end, f.filed))
            .map(|f| (f.value.normalize(), f.end))
    };
    let metrics = CompanyMetrics {
        cvm_code: 0,
        name: filer.name.clone(),
        template,
        holding: false,
        judicial_recovery: None,
        issuer_status: None,
        registration_status: None,
        profitable_years: count(&window, |p| p.net_income),
        positive_operating_cash_years: count(&window, |p| p.operating_cash_flow),
        revenue_cagr: cagr(&window, |p| p.revenue),
        earnings_cagr: cagr(&window, |p| p.net_income),
        years: window,
        earnings_per_share: per_share(|p| p.net_income),
        book_value_per_share: per_share(|p| p.equity_controlling),
        trailing,
        latest_filing: latest.as_ref().map(|l| {
            reference(
                if is_annual_form(&l.form) {
                    FilingKind::Annual
                } else {
                    FilingKind::Quarterly
                },
                l.period_end,
            )
        }),
        shares: shares.current.filter(|_| shares.gap.is_none()),
        synced_at,
    };
    Some(UsCompany {
        metrics,
        filer: filer.clone(),
        currency: facts.currency.clone(),
        reit,
        latest,
        shares,
        trailing: trailing_extra,
        history,
        quarters: quarterly(facts, template),
        properties,
    })
}

/// O documento mais novo: o do lucro com o fim de período mais novo.
fn latest_filing(facts: &Facts) -> Option<UsFilingRef> {
    let unit = facts.unit(UnitKind::Money);
    concepts::NET_INCOME
        .concepts
        .iter()
        .flat_map(|c| facts.of(c, &unit))
        .filter(|f| f.start.is_some())
        .max_by_key(|f| (f.end, f.filed))
        .map(|f| UsFilingRef {
            form: f.form.clone(),
            period_end: f.end,
            filed: f.filed,
        })
}

/// O que a conta de mercado recebe: o preço (na moeda da cotação), os
/// proventos por ação do Yahoo e o câmbio do dia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsMarketInputs<'a> {
    pub price: Option<Decimal>,
    /// A moeda da cotação (`USD`).
    pub price_currency: Option<&'a str>,
    /// Reais por dólar (`USDBRL=X`), para mostrar em reais.
    pub usd_brl: Option<Decimal>,
    /// Os proventos por ação (data ex, valor) do Yahoo; `None`: nunca lido.
    pub dividends: Option<&'a [(Date, Decimal)]>,
    pub today: Date,
}

/// Os indicadores de mercado de uma empresa dos EUA. Razões em fração.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsMarket {
    pub price: Figure,
    pub market_cap: Figure,
    /// O valor de mercado em reais (câmbio do dia).
    pub market_cap_brl: Figure,
    pub price_to_earnings: Figure,
    pub price_to_book: Figure,
    pub ev_to_ebit: Figure,
    /// Proventos por ação com data ex nos 365 dias até hoje ÷ preço.
    pub dividend_yield: Figure,
    /// (Dividendos pagos + recompra líquida dos 12 meses) ÷ valor de mercado.
    pub shareholder_yield: Figure,
    pub buyback_yield: Figure,
    /// Fluxo de caixa livre dos 12 meses ÷ valor de mercado.
    pub fcf_yield: Figure,
    /// REIT: valor de mercado ÷ FFO dos 12 meses.
    pub price_to_ffo: Figure,
}

/// O provento por ação de 12 meses sobre o preço; precisa de provento
/// conhecido de antes da janela (senão a soma pode estar incompleta).
fn yield_of(dividends: Option<&[(Date, Decimal)]>, price: Figure, today: Date) -> Figure {
    let Some(events) = dividends else {
        return Figure::missing(Gap::NotReported);
    };
    let from = today - time::Duration::days(365);
    let sum: Decimal = events
        .iter()
        .filter(|(day, _)| *day > from && *day <= today)
        .map(|(_, amount)| *amount)
        .sum();
    Figure::known(sum).ratio(price)
}

/// Os indicadores de mercado: o preço do Yahoo × a contagem da SEC.
pub fn us_market(company: &UsCompany, inputs: &UsMarketInputs<'_>) -> UsMarket {
    let usd = inputs.price_currency == Some("USD");
    let price = match (inputs.price, usd) {
        (None, _) => Figure::missing(Gap::NoQuote),
        (Some(_), false) => Figure::missing(Gap::ForeignIssuer),
        (Some(p), true) => Figure::known(p),
    };
    let shares = match (company.shares.gap, company.shares.current) {
        (Some(gap), _) => Figure::missing(gap),
        (None, Some(n)) => Figure::known(n),
        (None, None) => Figure::missing(Gap::NoShares),
    };
    let market_cap = price.zip(shares, |p, s| {
        Figure::known((p * s).round_dp(2).normalize())
    });
    let market_cap_brl = market_cap.zip(
        inputs
            .usd_brl
            .map_or(Figure::missing(Gap::NoQuote), Figure::known),
        |m, fx| Figure::known((m * fx).round_dp(2).normalize()),
    );
    let trailing = company.metrics.trailing.as_ref();
    let pick = |f: fn(&PeriodFigures) -> Figure| trailing.map_or(Figure::missing(Gap::NoFiling), f);
    let extra = company.trailing.as_ref();
    let pick_extra = |f: fn(&UsPeriod) -> Figure| extra.map_or(Figure::missing(Gap::NoFiling), f);
    let net_debt = pick(|p| p.net_debt);
    let ev = market_cap.add(net_debt);
    let ebit = pick(|p| p.ebit);
    let dividends = pick_extra(|p| p.dividends_paid);
    let net_buyback = pick_extra(|p| p.net_buyback);
    let ffo = extra
        .and_then(|e| e.ffo.as_ref())
        .map_or(Figure::missing(Gap::NotReported), |f| f.value);
    UsMarket {
        dividend_yield: yield_of(inputs.dividends, price, inputs.today),
        price_to_earnings: market_cap.ratio(pick(|p| p.net_income)),
        price_to_book: market_cap.ratio(pick(|p| p.equity_controlling)),
        ev_to_ebit: ev.ratio(ebit),
        shareholder_yield: dividends.add(net_buyback).ratio(market_cap),
        buyback_yield: net_buyback.ratio(market_cap),
        fcf_yield: pick_extra(|p| p.free_cash_flow).ratio(market_cap),
        price_to_ffo: if company.reit {
            market_cap.ratio(ffo)
        } else {
            Figure::missing(Gap::NotReported)
        },
        price,
        market_cap,
        market_cap_brl,
    }
}

#[cfg(test)]
mod tests;
