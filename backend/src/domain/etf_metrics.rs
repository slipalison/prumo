//! Medidas de ETF e as regras automáticas do questionário de ETF que saem
//! delas. Regra pura: sem banco, sem rede.
//!
//! - **Carteira** ([`aggregate_portfolio`]): a CDA da CVM (ETF da B3) somada
//!   por ativo — a ação emprestada vem em linha separada e se junta à da
//!   carteira — e dividida pelo patrimônio: número de ativos, maior peso, 10
//!   maiores, quanto está emprestado, quanto é título público.
//! - **Taxa do ETF da B3** ([`estimate_fee`]): não há campo aberto. A
//!   estimativa é a despesa de taxa de administração do balancete (plano COFI,
//!   conta 8.1.7.81.00-1) sobre o patrimônio médio do período, anualizada. A
//!   validação contra a taxa declarada está em `docs/dados-etf.md`.
//! - **Diferença para o índice pelo preço** ([`price_tracking`]): o retorno do
//!   fechamento do ETF menos o do índice de retorno total, em 12 meses.
//! - **Onde o ativo fica** ([`median`], [`distribution`]): a mediana dos ETFs
//!   da B3 de cada medida vai junto da evidência.
//!
//! Cada regra ([`RULES`]) devolve Sim, Não ou sem resposta com o motivo, e a
//! evidência no formato de `domain::auto_answers` ([`Outcome`]). Os limiares
//! são os das perguntas do Prumo (`docs/dados-etf.md`, calibrados pela
//! distribuição dos ETFs da B3).

use std::collections::{BTreeMap, HashMap};

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use time::{Date, Month};

use super::auto_answers::{
    AutoRule, Evidence, EvidenceSource, Fact, Outcome, Period, Reason, Unit,
};
use super::fundamentals::fold;
use super::questionnaire::limits;

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// Limites das contas. Os limiares das perguntas estão em
// `domain::questionnaire::limits` (calibração em `docs/dados-etf.md`).

/// A tolerância da estimativa pela despesa contábil, medida contra a taxa
/// declarada (`docs/dados-etf.md`): estimativa a até 0,05 p.p. do limiar fica
/// sem resposta (a diferença do método pode virar o lado da resposta).
pub const FEE_ESTIMATE_TOLERANCE: Decimal = Decimal::from_parts(5, 0, 0, false, 4);
/// Mais que isto da carteira em cotas de outro fundo: o ETF é alimentador
/// (o IVVB11 compra o fundo de S&P 500 no exterior) e a carteira aberta tem 1
/// ou 2 posições; a concentração de verdade é a do fundo de fora.
pub const FEEDER_SHARE: Decimal = Decimal::from_parts(5, 0, 0, false, 1);
/// C1: "só títulos públicos" admite até 0,5% do patrimônio em outra coisa que
/// não título público, compromissada ou caixa (arredondamento, ajuste do dia).
pub const PRIVATE_SHARE_MAX: Decimal = Decimal::from_parts(5, 0, 0, false, 3);

// ---------------------------------------------------------------------------
// Validade de cada fonte.

/// A CDA sai com ~2 meses de atraso; mais velha que isto, o fundo parou de
/// entregar.
pub const MAX_PORTFOLIO_AGE_DAYS: i64 = 150;
/// O patrimônio da classe no registro da CVM é mensal.
pub const MAX_NET_ASSETS_AGE_DAYS: i64 = 120;
/// O exercício completo do balancete: o mais novo pode ter até ~22 meses (o
/// exercício que acabou em março só é trocado pelo do ano seguinte).
pub const MAX_EXERCISE_AGE_DAYS: i64 = 700;
/// O N-CEN e o prospecto são anuais (mais 75 dias para entregar e o
/// trimestre do arquivo).
pub const MAX_ANNUAL_SEC_AGE_DAYS: i64 = 550;
/// O N-PORT é público só no fim do trimestre, 60 dias depois.
pub const MAX_NPORT_AGE_DAYS: i64 = 200;
/// A diferença pelo preço é refeita todo dia; o último fechamento pode ter
/// até isto.
pub const MAX_TRACKING_AGE_DAYS: i64 = 10;

// ---------------------------------------------------------------------------
// As regras.

/// As regras de ETF que saem destes dados (as outras duas, idade e volume,
/// ficam em `domain::auto_answers::etf`). Os ids são o contrato entre as
/// frentes.
pub const RULES: [AutoRule; 8] = [
    AutoRule::EtfFeeMax,
    AutoRule::EtfTracking12m,
    AutoRule::EtfNetAssetsMin,
    AutoRule::EtfHoldingsMin,
    AutoRule::EtfTopWeightMax,
    AutoRule::EtfTop10Max,
    AutoRule::EtfTurnoverMax,
    AutoRule::EtfGovernmentOnly,
];

// ---------------------------------------------------------------------------
// O que as regras leem.

/// Onde o ETF é negociado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Venue {
    B3,
    Us,
}

/// Uma medida com mediana dos ETFs da B3 (`etf_medians.measure`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Measure {
    FeeEstimate,
    Tracking12m,
    NetAssets,
    AgeYears,
    Holdings,
    TopWeight,
    Top10Weight,
}

impl Measure {
    pub const ALL: [Measure; 7] = [
        Measure::FeeEstimate,
        Measure::Tracking12m,
        Measure::NetAssets,
        Measure::AgeYears,
        Measure::Holdings,
        Measure::TopWeight,
        Measure::Top10Weight,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Measure::FeeEstimate => "fee_estimate",
            Measure::Tracking12m => "tracking_12m",
            Measure::NetAssets => "net_assets",
            Measure::AgeYears => "age_years",
            Measure::Holdings => "holdings",
            Measure::TopWeight => "top_weight",
            Measure::Top10Weight => "top10_weight",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        Measure::ALL.into_iter().find(|m| m.code() == code)
    }

    fn unit(self) -> Unit {
        match self {
            Measure::NetAssets => Unit::Brl,
            Measure::AgeYears => Unit::Years,
            Measure::Holdings => Unit::Count,
            _ => Unit::Percent,
        }
    }
}

/// A mediana dos ETFs da B3 de uma medida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Median {
    pub value: Decimal,
    pub sample: u32,
    pub reference: Option<Date>,
}

/// Quanto da carteira do ETF da B3 está emprestado a terceiros, na carteira
/// mensal da CVM (CDA): vai na faixa "O que a regra garante", fora da nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lending {
    /// Fração do patrimônio (0,05 = 5%).
    pub share: Decimal,
    /// O mês da carteira.
    pub reference: Date,
}

/// O emprestado de uma carteira, se ela serve: com posição confidencial a
/// conta fica incompleta, e carteira com mais de [`MAX_PORTFOLIO_AGE_DAYS`]
/// dias já não diz o de hoje.
pub fn lending(
    reference: Date,
    lent_share: Decimal,
    confidential: bool,
    today: Date,
) -> Option<Lending> {
    (!confidential && !too_old(reference, today, MAX_PORTFOLIO_AGE_DAYS)).then_some(Lending {
        share: lent_share,
        reference,
    })
}

/// O patrimônio, na moeda do lugar (reais na B3, dólares nos EUA).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetAssets {
    pub value: Decimal,
    pub on: Date,
}

/// A carteira já somada por ativo (CDA ou N-PORT). Pesos em fração do
/// patrimônio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortfolioStats {
    pub reference: Date,
    pub net_assets: Decimal,
    pub holdings: u32,
    pub top_weight: Option<Decimal>,
    pub top10_weight: Option<Decimal>,
    /// Ações e outros valores cedidos em empréstimo (só a CDA tem).
    pub lent_share: Decimal,
    /// Título público federal e compromissada.
    pub government_share: Decimal,
    /// O que não é título público, compromissada nem caixa.
    pub private_share: Decimal,
    /// Cotas de outros fundos (no Brasil ou no exterior).
    pub fund_share: Decimal,
    /// Há posição confidencial no mês: a carteira aberta está incompleta.
    pub confidential: bool,
}

impl PortfolioStats {
    /// A carteira está em cotas de outro fundo (mais que [`FEEDER_SHARE`]).
    pub fn is_feeder(&self) -> bool {
        self.fund_share > FEEDER_SHARE
    }
}

/// Como a taxa do ETF da B3 foi estimada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeeMethod {
    /// O último exercício completo: a despesa acumulada no mês de fim do
    /// exercício sobre o patrimônio médio dos 12 meses dele.
    CompleteExercise,
    /// Os últimos 12 meses pela diferença mês a mês do acumulado (o fundo
    /// sem data de exercício no registro).
    Trailing12,
}

/// A taxa estimada pela despesa contábil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeeEstimate {
    /// Fração ao ano (0,001 = 0,10%).
    pub rate: Decimal,
    /// Primeiro dia do primeiro mês e último dia do último mês do período.
    pub from: Date,
    pub to: Date,
    pub months: u32,
    pub expenses: Decimal,
    pub average_net_assets: Decimal,
    pub method: FeeMethod,
}

/// A taxa do ETF: estimada (B3) ou declarada no prospecto (EUA).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fee {
    Estimate(FeeEstimate),
    /// `NetExpensesOverAssets` (ou `ExpensesOverAssets`) do Risk/Return.
    Declared {
        rate: Decimal,
        /// `true`: a despesa líquida (depois de isenção da gestora).
        net: bool,
        period_end: Option<Date>,
        filed: Date,
    },
}

/// A diferença para o índice pelo preço de fechamento (ETF da B3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceTracking {
    pub index_label: String,
    pub from: Date,
    pub to: Date,
    pub etf_return: Decimal,
    pub index_return: Decimal,
}

impl PriceTracking {
    /// ETF menos índice (fração; −0,005 = 0,5 p.p. atrás).
    pub fn difference(&self) -> Decimal {
        self.etf_return - self.index_return
    }
}

/// A diferença para o índice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tracking {
    Price(PriceTracking),
    /// O que o próprio fundo informa no N-CEN (anualizado, depois das taxas).
    Reported {
        difference: Decimal,
        error: Option<Decimal>,
        report_date: Date,
        is_index: Option<bool>,
    },
    /// Sem conta, com o motivo e o índice quando se sabe qual é.
    Unavailable {
        reason: Reason,
        index_label: Option<String>,
    },
}

/// O giro da carteira (Risk/Return).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turnover {
    pub rate: Decimal,
    pub period_end: Option<Date>,
    pub filed: Date,
}

/// O que se sabe de um ETF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtfData {
    pub venue: Venue,
    /// EUA: a leitura da SEC está desligada (sem `SEC_USER_AGENT`).
    pub sec_disabled: bool,
    /// O papel está na lista de ETFs da B3 (com CNPJ) ou na de fundos da SEC.
    pub identified: bool,
    /// B3: a sigla está na lista de ETFs, mas o detalhe da B3 (o CNPJ que liga
    /// o ETF ao registro, à carteira e ao balancete da CVM) ainda não foi lido.
    pub cnpj_pending: bool,
    pub constituted_on: Option<Date>,
    pub net_assets: Option<NetAssets>,
    pub portfolio: Option<PortfolioStats>,
    pub fee: Option<Fee>,
    pub tracking: Option<Tracking>,
    pub turnover: Option<Turnover>,
    /// A mediana dos ETFs da B3 de cada medida (só na B3).
    pub medians: HashMap<Measure, Median>,
}

impl EtfData {
    /// Um ETF sem dado nenhum ainda.
    pub fn empty(venue: Venue) -> Self {
        Self {
            venue,
            sec_disabled: false,
            identified: false,
            cnpj_pending: false,
            constituted_on: None,
            net_assets: None,
            portfolio: None,
            fee: None,
            tracking: None,
            turnover: None,
            medians: HashMap::new(),
        }
    }

    fn no_data(&self) -> Reason {
        match self.venue {
            Venue::B3 => Reason::NoCvmData,
            Venue::Us => Reason::NoSecData,
        }
    }

    fn money(&self, label: impl Into<String>, value: Decimal) -> Fact {
        let unit = match self.venue {
            Venue::B3 => Unit::Brl,
            Venue::Us => Unit::Usd,
        };
        number(label, value.round_dp(2), unit)
    }

    /// "a mediana dos ETFs da B3 é X" (onde o ativo fica), quando há. A
    /// regra de idade (`domain::auto_answers::etf`) usa a de
    /// [`Measure::AgeYears`].
    pub fn median_fact(&self, measure: Measure) -> Option<Fact> {
        let m = self.medians.get(&measure)?;
        let value = match measure.unit() {
            Unit::Percent => m.value.round_dp(6),
            Unit::Brl => m.value.round_dp(0),
            _ => m.value.round_dp(1),
        };
        Some(number(
            format!("mediana dos ETFs da B3 ({} ETFs)", m.sample),
            value,
            measure.unit(),
        ))
    }
}

// ---------------------------------------------------------------------------
// Respostas.

/// A resposta de `rule` para o ETF hoje (regra que não é destes dados: sem
/// resposta, `wrong_kind`).
pub fn answer(rule: AutoRule, data: &EtfData, today: Date) -> Outcome {
    if !RULES.contains(&rule) {
        return Outcome::without_data(Reason::WrongKind);
    }
    if data.venue == Venue::Us && data.sec_disabled {
        return Outcome::without_data(Reason::SecDisabled);
    }
    if !data.identified {
        return Outcome::without_data(Reason::NotAnEtf);
    }
    if data.cnpj_pending && needs_cnpj(rule) {
        return Outcome::without_data(Reason::EtfDataPending);
    }
    match rule {
        AutoRule::EtfFeeMax => fee_rule(data, today),
        AutoRule::EtfTracking12m => tracking_rule(data, today),
        AutoRule::EtfNetAssetsMin => net_assets_rule(data, today),
        AutoRule::EtfHoldingsMin => holdings_rule(data, today),
        AutoRule::EtfTopWeightMax => top_weight_rule(data, today),
        AutoRule::EtfTop10Max => top10_rule(data, today),
        AutoRule::EtfTurnoverMax => turnover_rule(data, today),
        AutoRule::EtfGovernmentOnly => government_rule(data, today),
        _ => Outcome::without_data(Reason::WrongKind),
    }
}

/// As regras que leem o registro, a carteira ou o balancete da CVM (ligados
/// pelo CNPJ). A distância para o índice é pela sigla; o giro do ETF da B3
/// nunca tem dado aberto.
fn needs_cnpj(rule: AutoRule) -> bool {
    matches!(
        rule,
        AutoRule::EtfFeeMax
            | AutoRule::EtfNetAssetsMin
            | AutoRule::EtfHoldingsMin
            | AutoRule::EtfTopWeightMax
            | AutoRule::EtfTop10Max
            | AutoRule::EtfGovernmentOnly
    )
}

/// As respostas de todas as regras.
pub fn answers(data: &EtfData, today: Date) -> Vec<(AutoRule, Outcome)> {
    RULES
        .into_iter()
        .map(|rule| (rule, answer(rule, data, today)))
        .collect()
}

fn number(label: impl Into<String>, value: Decimal, unit: Unit) -> Fact {
    Fact {
        label: label.into(),
        value: value.normalize().to_string(),
        unit,
        key: false,
    }
}

fn text(label: impl Into<String>, value: impl Into<String>) -> Fact {
    Fact {
        label: label.into(),
        value: value.into(),
        unit: Unit::Text,
        key: false,
    }
}

fn key(mut fact: Fact) -> Fact {
    fact.key = true;
    fact
}

fn iso(day: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

fn day(on: Date) -> Option<Period> {
    Some(Period {
        from: iso(on),
        to: iso(on),
    })
}

fn span(from: Date, to: Date) -> Option<Period> {
    Some(Period {
        from: iso(from),
        to: iso(to),
    })
}

fn too_old(reference: Date, today: Date, max_days: i64) -> bool {
    (today - reference).whole_days() > max_days
}

fn outcome(
    answer: Option<bool>,
    reason: Option<Reason>,
    source: EvidenceSource,
    period: Option<Period>,
    facts: Vec<Fact>,
) -> Outcome {
    Outcome {
        answer,
        evidence: Evidence {
            source,
            period,
            facts,
            reason,
        },
    }
}

fn yes_no(
    answer: bool,
    source: EvidenceSource,
    period: Option<Period>,
    facts: Vec<Fact>,
) -> Outcome {
    outcome(Some(answer), None, source, period, facts)
}

fn blank(
    reason: Reason,
    source: EvidenceSource,
    period: Option<Period>,
    facts: Vec<Fact>,
) -> Outcome {
    outcome(None, Some(reason), source, period, facts)
}

fn push_median(facts: &mut Vec<Fact>, data: &EtfData, measure: Measure) {
    if let Some(fact) = data.median_fact(measure) {
        facts.push(key(fact));
    }
}

/// Onde confirmar a taxa do ETF da B3 (a resposta da pessoa vence).
pub const FEE_WHERE_TO_CONFIRM: &str =
    "regulamento ou site do fundo (o regulamento está no Fundos.NET da CVM e da B3)";

fn fee_rule(data: &EtfData, today: Date) -> Outcome {
    match (data.venue, data.fee) {
        (Venue::B3, Some(Fee::Estimate(e))) => {
            let source = EvidenceSource::CvmExpenseEstimate;
            let period = span(e.from, e.to);
            let max_age = match e.method {
                FeeMethod::CompleteExercise => MAX_EXERCISE_AGE_DAYS,
                FeeMethod::Trailing12 => MAX_PORTFOLIO_AGE_DAYS,
            };
            let mut facts = vec![
                key(number(
                    "taxa estimada ao ano",
                    e.rate.round_dp(6),
                    Unit::Percent,
                )),
                number(
                    "despesa de taxa de administração",
                    e.expenses.round_dp(2),
                    Unit::Brl,
                ),
                number(
                    "patrimônio médio",
                    e.average_net_assets.round_dp(0),
                    Unit::Brl,
                ),
                number("meses", Decimal::from(e.months), Unit::Count),
                text(
                    "conta",
                    match e.method {
                        FeeMethod::CompleteExercise => "COFI 8.1.7.81 no último exercício completo",
                        FeeMethod::Trailing12 => "COFI 8.1.7.81 nos últimos 12 meses",
                    },
                ),
                text("onde confirmar", FEE_WHERE_TO_CONFIRM),
            ];
            if data.portfolio.is_some_and(|p| p.is_feeder()) {
                facts.push(text(
                    "atenção",
                    "a carteira está em cotas de outro fundo: a taxa do fundo de fora não está somada aqui; o custo somado é a pergunta do custo em cascata (X1)",
                ));
            }
            push_median(&mut facts, data, Measure::FeeEstimate);
            if too_old(e.to, today, max_age) {
                return blank(Reason::StaleData, source, period, facts);
            }
            if (e.rate - limits::FEE_MAX).abs() <= FEE_ESTIMATE_TOLERANCE {
                return blank(Reason::EstimateNearThreshold, source, period, facts);
            }
            yes_no(e.rate <= limits::FEE_MAX, source, period, facts)
        }
        (
            Venue::Us,
            Some(Fee::Declared {
                rate,
                net,
                period_end,
                filed,
            }),
        ) => {
            let source = EvidenceSource::SecRiskReturn;
            let label = if net {
                "taxa total líquida ao ano (prospecto)"
            } else {
                "taxa total ao ano (prospecto)"
            };
            let facts = vec![
                key(number(label, rate.round_dp(6), Unit::Percent)),
                Fact {
                    label: "prospecto entregue em".to_owned(),
                    value: iso(filed),
                    unit: Unit::Date,
                    key: false,
                },
            ];
            let period = period_end.and_then(day);
            if too_old(filed, today, MAX_ANNUAL_SEC_AGE_DAYS) {
                return blank(Reason::StaleData, source, period, facts);
            }
            yes_no(rate <= limits::FEE_MAX, source, period, facts)
        }
        (Venue::B3, _) => {
            let mut facts = vec![text("onde confirmar", FEE_WHERE_TO_CONFIRM)];
            push_median(&mut facts, data, Measure::FeeEstimate);
            blank(
                Reason::NoLedgerData,
                EvidenceSource::CvmExpenseEstimate,
                None,
                facts,
            )
        }
        (Venue::Us, _) => blank(
            Reason::NoSecData,
            EvidenceSource::SecRiskReturn,
            None,
            Vec::new(),
        ),
    }
}

fn tracking_rule(data: &EtfData, today: Date) -> Outcome {
    match &data.tracking {
        Some(Tracking::Price(t)) => {
            let source = EvidenceSource::B3PriceTracking;
            let period = span(t.from, t.to);
            let difference = t.difference();
            let mut facts = vec![
                key(number(
                    "diferença para o índice (pelo preço de fechamento)",
                    difference.round_dp(6),
                    Unit::Percent,
                )),
                number(
                    "retorno do ETF pelo preço de fechamento",
                    t.etf_return.round_dp(6),
                    Unit::Percent,
                ),
                number(
                    format!("retorno do índice ({})", t.index_label),
                    t.index_return.round_dp(6),
                    Unit::Percent,
                ),
            ];
            push_median(&mut facts, data, Measure::Tracking12m);
            if too_old(t.to, today, MAX_TRACKING_AGE_DAYS) {
                return blank(Reason::StaleData, source, period, facts);
            }
            yes_no(
                difference >= -limits::TRACKING_GAP_MAX,
                source,
                period,
                facts,
            )
        }
        Some(Tracking::Reported {
            difference,
            error,
            report_date,
            is_index,
        }) => {
            let source = EvidenceSource::SecNcen;
            let period = day(*report_date);
            if *is_index == Some(false) {
                return blank(Reason::NotAnIndexFund, source, period, Vec::new());
            }
            let mut facts = vec![key(number(
                "diferença anual para o índice, depois das taxas (o fundo informa)",
                difference.round_dp(6),
                Unit::Percent,
            ))];
            if let Some(e) = error {
                facts.push(number(
                    "erro de aderência ao ano",
                    e.round_dp(6),
                    Unit::Percent,
                ));
            }
            if too_old(*report_date, today, MAX_ANNUAL_SEC_AGE_DAYS) {
                return blank(Reason::StaleData, source, period, facts);
            }
            yes_no(
                *difference >= -limits::TRACKING_GAP_MAX,
                source,
                period,
                facts,
            )
        }
        Some(Tracking::Unavailable {
            reason,
            index_label,
        }) => {
            let source = match data.venue {
                Venue::B3 => EvidenceSource::B3PriceTracking,
                Venue::Us => EvidenceSource::SecNcen,
            };
            let facts = index_label
                .iter()
                .map(|label| text("índice", label.clone()))
                .collect();
            blank(*reason, source, None, facts)
        }
        None => match data.venue {
            Venue::B3 => blank(
                Reason::Pending,
                EvidenceSource::B3PriceTracking,
                None,
                Vec::new(),
            ),
            Venue::Us => blank(Reason::NoSecData, EvidenceSource::SecNcen, None, Vec::new()),
        },
    }
}

fn net_assets_rule(data: &EtfData, today: Date) -> Outcome {
    let source = match data.venue {
        Venue::B3 => EvidenceSource::CvmFundRegistry,
        Venue::Us => EvidenceSource::SecNport,
    };
    let Some(n) = data.net_assets else {
        return blank(data.no_data(), source, None, Vec::new());
    };
    let max_age = match data.venue {
        Venue::B3 => MAX_NET_ASSETS_AGE_DAYS,
        Venue::Us => MAX_NPORT_AGE_DAYS,
    };
    let mut facts = vec![key(data.money("patrimônio", n.value))];
    if data.venue == Venue::B3 {
        push_median(&mut facts, data, Measure::NetAssets);
    }
    if too_old(n.on, today, max_age) {
        return blank(Reason::StaleData, source, day(n.on), facts);
    }
    yes_no(n.value > limits::NET_ASSETS_MIN, source, day(n.on), facts)
}

fn portfolio_source(data: &EtfData) -> EvidenceSource {
    match data.venue {
        Venue::B3 => EvidenceSource::CvmPortfolio,
        Venue::Us => EvidenceSource::SecNport,
    }
}

/// A carteira, se não é velha demais nem incompleta.
fn fresh_portfolio(data: &EtfData, today: Date) -> Result<PortfolioStats, Box<Outcome>> {
    let source = portfolio_source(data);
    let Some(p) = data.portfolio else {
        return Err(Box::new(blank(data.no_data(), source, None, Vec::new())));
    };
    let max_age = match data.venue {
        Venue::B3 => MAX_PORTFOLIO_AGE_DAYS,
        Venue::Us => MAX_NPORT_AGE_DAYS,
    };
    if too_old(p.reference, today, max_age) {
        return Err(Box::new(blank(
            Reason::StaleData,
            source,
            day(p.reference),
            Vec::new(),
        )));
    }
    if p.confidential {
        return Err(Box::new(blank(
            Reason::ConfidentialPortfolio,
            source,
            day(p.reference),
            Vec::new(),
        )));
    }
    if p.is_feeder() {
        return Err(Box::new(blank(
            Reason::FeederFund,
            source,
            day(p.reference),
            vec![key(number(
                "em cotas de outro fundo",
                p.fund_share.round_dp(6),
                Unit::Percent,
            ))],
        )));
    }
    Ok(p)
}

fn holdings_fact(p: &PortfolioStats) -> Fact {
    number("ativos na carteira", Decimal::from(p.holdings), Unit::Count)
}

fn holdings_rule(data: &EtfData, today: Date) -> Outcome {
    let p = match fresh_portfolio(data, today) {
        Ok(p) => p,
        Err(blank) => return *blank,
    };
    let mut facts = vec![key(holdings_fact(&p))];
    push_median(&mut facts, data, Measure::Holdings);
    yes_no(
        p.holdings >= limits::HOLDINGS_MIN,
        portfolio_source(data),
        day(p.reference),
        facts,
    )
}

fn top_weight_rule(data: &EtfData, today: Date) -> Outcome {
    let p = match fresh_portfolio(data, today) {
        Ok(p) => p,
        Err(blank) => return *blank,
    };
    let source = portfolio_source(data);
    let Some(top) = p.top_weight else {
        return blank(
            Reason::MissingFigure,
            source,
            day(p.reference),
            vec![holdings_fact(&p)],
        );
    };
    let mut facts = vec![
        key(number("maior peso", top.round_dp(6), Unit::Percent)),
        holdings_fact(&p),
    ];
    push_median(&mut facts, data, Measure::TopWeight);
    yes_no(
        top <= limits::TOP_WEIGHT_MAX,
        source,
        day(p.reference),
        facts,
    )
}

fn top10_rule(data: &EtfData, today: Date) -> Outcome {
    let p = match fresh_portfolio(data, today) {
        Ok(p) => p,
        Err(blank) => return *blank,
    };
    let source = portfolio_source(data);
    let Some(top10) = p.top10_weight else {
        return blank(
            Reason::MissingFigure,
            source,
            day(p.reference),
            vec![holdings_fact(&p)],
        );
    };
    let mut facts = vec![
        key(number("10 maiores", top10.round_dp(6), Unit::Percent)),
        holdings_fact(&p),
    ];
    push_median(&mut facts, data, Measure::Top10Weight);
    yes_no(top10 <= limits::TOP10_MAX, source, day(p.reference), facts)
}

fn turnover_rule(data: &EtfData, today: Date) -> Outcome {
    if data.venue == Venue::B3 {
        return blank(Reason::NoOpenData, EvidenceSource::None, None, Vec::new());
    }
    let source = EvidenceSource::SecRiskReturn;
    let Some(t) = data.turnover else {
        return blank(Reason::NoSecData, source, None, Vec::new());
    };
    let facts = vec![key(number(
        "giro da carteira no ano",
        t.rate.round_dp(6),
        Unit::Percent,
    ))];
    let period = t.period_end.and_then(day);
    if too_old(t.filed, today, MAX_ANNUAL_SEC_AGE_DAYS) {
        return blank(Reason::StaleData, source, period, facts);
    }
    yes_no(t.rate <= limits::TURNOVER_MAX, source, period, facts)
}

fn government_rule(data: &EtfData, today: Date) -> Outcome {
    if data.venue == Venue::Us {
        // O N-PORT tem a categoria de cada posição, mas o leitor só guarda a
        // concentração: a pergunta é do bloco de renda fixa da B3.
        return blank(Reason::NoOpenData, EvidenceSource::None, None, Vec::new());
    }
    let p = match fresh_portfolio(data, today) {
        Ok(p) => p,
        Err(blank) => return *blank,
    };
    let facts = vec![
        key(number(
            "título público e compromissada",
            p.government_share.round_dp(6),
            Unit::Percent,
        )),
        key(number(
            "crédito privado, ações e outros",
            p.private_share.round_dp(6),
            Unit::Percent,
        )),
    ];
    yes_no(
        p.private_share <= PRIVATE_SHARE_MAX,
        EvidenceSource::CvmPortfolio,
        day(p.reference),
        facts,
    )
}

// ---------------------------------------------------------------------------
// Carteira (CDA).

/// O que uma linha da CDA é para a conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionKind {
    /// Ação, BDR, recibo, debênture, cota, ativo no exterior: conta como
    /// ativo da cesta.
    Asset,
    /// Ação ou outro valor cedido em empréstimo: conta como ativo (junto da
    /// posição em carteira) e como emprestado.
    Lent,
    /// Título público federal.
    Government,
    /// Operação compromissada (lastreada em título público).
    Repo,
    /// Caixa, valores a pagar e a receber, futuros e termo: fora da cesta.
    Other,
}

/// A categoria de uma linha pela `TP_APLIC` da CDA.
pub fn position_kind(tp_aplic: &str) -> PositionKind {
    let f = fold(tp_aplic);
    if f.contains("emprestimo") {
        PositionKind::Lent
    } else if f.starts_with("titulos publicos") {
        PositionKind::Government
    } else if f.contains("compromissada") {
        PositionKind::Repo
    } else if f.starts_with("disponibilidades")
        || f.starts_with("valores a")
        || f.starts_with("mercado futuro")
        || f.starts_with("obrigacoes")
        || f.contains("a termo")
        || f.contains("passivas")
        || f.contains("swap")
        || f.contains("opcoes")
    {
        PositionKind::Other
    } else {
        PositionKind::Asset
    }
}

/// Uma linha da CDA de um fundo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdaRow {
    pub kind: PositionKind,
    /// Cota de outro fundo (aqui ou no exterior).
    pub fund_quota: bool,
    /// Identifica o ativo: o código de negociação, ou o código SELIC com o
    /// vencimento, ou o emissor com a descrição.
    pub asset: String,
    pub value: Decimal,
}

/// A carteira somada por ativo. `None` sem patrimônio positivo.
pub fn aggregate_portfolio(
    reference: Date,
    net_assets: Decimal,
    rows: &[CdaRow],
    confidential: bool,
) -> Option<PortfolioStats> {
    if net_assets <= Decimal::ZERO {
        return None;
    }
    let mut by_asset: BTreeMap<&str, Decimal> = BTreeMap::new();
    let (mut lent, mut government, mut private, mut funds) =
        (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
    for row in rows {
        match row.kind {
            PositionKind::Other => continue,
            PositionKind::Government | PositionKind::Repo => government += row.value,
            PositionKind::Lent => {
                lent += row.value;
                private += row.value;
            }
            PositionKind::Asset => private += row.value,
        }
        if row.fund_quota {
            funds += row.value;
        }
        if row.kind != PositionKind::Repo {
            *by_asset.entry(row.asset.as_str()).or_default() += row.value;
        }
    }
    let mut weights: Vec<Decimal> = by_asset
        .values()
        .filter(|v| **v > Decimal::ZERO)
        .map(|v| *v / net_assets)
        .collect();
    weights.sort_by(|a, b| b.cmp(a));
    let share = |v: Decimal| (v / net_assets).round_dp(8);
    Some(PortfolioStats {
        reference,
        net_assets,
        holdings: u32::try_from(weights.len()).unwrap_or(u32::MAX),
        top_weight: weights.first().map(|w| w.round_dp(8)),
        top10_weight: (!weights.is_empty()).then(|| {
            weights
                .iter()
                .take(10)
                .copied()
                .sum::<Decimal>()
                .round_dp(8)
        }),
        lent_share: share(lent),
        government_share: share(government),
        private_share: share(private),
        fund_share: share(funds),
        confidential,
    })
}

/// Uma posição do N-PORT (`pctVal` já em fração).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NportPosition {
    pub asset: String,
    pub weight: Decimal,
}

/// A carteira do N-PORT somada por ativo (só posições compradas).
pub fn aggregate_nport(
    reference: Date,
    net_assets: Decimal,
    positions: &[NportPosition],
) -> Option<PortfolioStats> {
    if net_assets <= Decimal::ZERO {
        return None;
    }
    let mut by_asset: BTreeMap<&str, Decimal> = BTreeMap::new();
    for p in positions {
        *by_asset.entry(p.asset.as_str()).or_default() += p.weight;
    }
    let mut weights: Vec<Decimal> = by_asset
        .into_values()
        .filter(|w| *w > Decimal::ZERO)
        .collect();
    weights.sort_by(|a, b| b.cmp(a));
    Some(PortfolioStats {
        reference,
        net_assets,
        holdings: u32::try_from(weights.len()).unwrap_or(u32::MAX),
        top_weight: weights.first().map(|w| w.round_dp(8)),
        top10_weight: (!weights.is_empty()).then(|| {
            weights
                .iter()
                .take(10)
                .copied()
                .sum::<Decimal>()
                .round_dp(8)
        }),
        lent_share: Decimal::ZERO,
        government_share: Decimal::ZERO,
        private_share: Decimal::ZERO,
        fund_share: Decimal::ZERO,
        confidential: false,
    })
}

// ---------------------------------------------------------------------------
// Taxa estimada pelo balancete.

/// Um mês do balancete de um ETF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerMonth {
    /// Primeiro dia do mês.
    pub month: Date,
    /// A despesa de taxa de administração acumulada no exercício até o fim
    /// do mês (positiva).
    pub fee_accumulated: Decimal,
    pub net_assets: Decimal,
}

fn month_index(day: Date) -> i32 {
    day.year() * 12 + i32::from(u8::from(day.month())) - 1
}

fn month_start(index: i32) -> Option<Date> {
    let month = Month::try_from(u8::try_from(index.rem_euclid(12) + 1).ok()?).ok()?;
    Date::from_calendar_date(index.div_euclid(12), month, 1).ok()
}

fn month_end(index: i32) -> Option<Date> {
    month_start(index + 1)?.previous_day()
}

fn average(values: impl Iterator<Item = Decimal>) -> Option<Decimal> {
    let (sum, n) = values.fold((Decimal::ZERO, 0u32), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / Decimal::from(n))
}

/// A taxa estimada pela despesa contábil. Com o mês de fim do exercício
/// (`fiscal_year_end_month`, do registro da CVM), o último exercício completo
/// (a despesa acumulada no mês de fim sobre o patrimônio médio dos 12 meses
/// dele: é o número que a auditoria fecha, já com os ajustes de fim de ano).
/// Sem exercício completo (o fundo que começou no meio do primeiro) ou sem o
/// mês de fim, os últimos 12 meses pela diferença do acumulado mês a mês (ver
/// [`trailing_12`]). Sem 13 meses seguidos, ou sem patrimônio positivo,
/// `None`.
pub fn estimate_fee(
    months: &[LedgerMonth],
    fiscal_year_end_month: Option<u8>,
) -> Option<FeeEstimate> {
    let by_index: BTreeMap<i32, LedgerMonth> =
        months.iter().map(|m| (month_index(m.month), *m)).collect();
    match fiscal_year_end_month {
        Some(end) if (1..=12).contains(&end) => {
            complete_exercise(&by_index, end).or_else(|| trailing_12(&by_index, Some(end)))
        }
        _ => trailing_12(&by_index, None),
    }
}

fn complete_exercise(by_index: &BTreeMap<i32, LedgerMonth>, end: u8) -> Option<FeeEstimate> {
    let last = by_index
        .keys()
        .rev()
        .find(|i| i.rem_euclid(12) + 1 == i32::from(end))
        .copied()?;
    let window: Vec<LedgerMonth> = (last - 11..=last)
        .map(|i| by_index.get(&i).copied())
        .collect::<Option<_>>()?;
    let average_net_assets = average(window.iter().map(|m| m.net_assets))?;
    let expenses = by_index.get(&last)?.fee_accumulated;
    rate_of(
        expenses,
        average_net_assets,
        12,
        last - 11,
        last,
        FeeMethod::CompleteExercise,
    )
}

/// Os últimos 12 meses: a despesa de cada mês é o acumulado menos o do mês
/// anterior, e no primeiro mês de um exercício é o próprio acumulado. Com o
/// mês de fim do exercício conhecido, o primeiro mês é o seguinte a ele, e
/// uma queda no meio do exercício é estorno ou ajuste (entra negativa, como a
/// auditoria fecha). Sem ele, o primeiro mês é o em que o acumulado cai.
fn trailing_12(by_index: &BTreeMap<i32, LedgerMonth>, end: Option<u8>) -> Option<FeeEstimate> {
    let last = *by_index.keys().next_back()?;
    // Os 12 meses e o anterior a eles (para a diferença do primeiro).
    let window: Vec<(i32, LedgerMonth)> = (last - 12..=last)
        .map(|i| by_index.get(&i).map(|m| (i, *m)))
        .collect::<Option<_>>()?;
    let mut expenses = Decimal::ZERO;
    for pair in window.windows(2) {
        let (index, cur) = (pair[1].0, pair[1].1.fee_accumulated);
        let prev = pair[0].1.fee_accumulated;
        let opens_exercise = match end {
            Some(end) => index.rem_euclid(12) == i32::from(end % 12),
            None => cur < prev,
        };
        expenses += if opens_exercise { cur } else { cur - prev };
    }
    let average_net_assets = average(window.iter().skip(1).map(|(_, m)| m.net_assets))?;
    rate_of(
        expenses,
        average_net_assets,
        12,
        last - 11,
        last,
        FeeMethod::Trailing12,
    )
}

fn rate_of(
    expenses: Decimal,
    average_net_assets: Decimal,
    months: u32,
    first: i32,
    last: i32,
    method: FeeMethod,
) -> Option<FeeEstimate> {
    if average_net_assets <= Decimal::ZERO || expenses < Decimal::ZERO {
        return None;
    }
    let rate =
        (expenses / average_net_assets * Decimal::from(12) / Decimal::from(months)).round_dp(8);
    Some(FeeEstimate {
        rate,
        from: month_start(first)?,
        to: month_end(last)?,
        months,
        expenses,
        average_net_assets: average_net_assets.round_dp(2),
        method,
    })
}

// ---------------------------------------------------------------------------
// Diferença para o índice pelo preço.

/// O retorno de uma série entre a data `from` (ou o fechamento anterior mais
/// próximo) e `to` (idem).
fn level_at(series: &[(Date, Decimal)], at: Date) -> Option<(Date, Decimal)> {
    series
        .iter()
        .rev()
        .find(|(d, v)| *d <= at && *v > Decimal::ZERO)
        .copied()
}

/// A diferença em 12 meses até o último dia em que os dois têm fechamento
/// (no máximo `today`). O começo é o fechamento de um ano antes (ou o
/// anterior mais próximo, no máximo 7 dias antes). `None` sem um ano de
/// série dos dois.
pub fn price_tracking(
    index_label: &str,
    etf: &[(Date, Decimal)],
    index: &[(Date, Decimal)],
    today: Date,
) -> Option<PriceTracking> {
    let mut etf: Vec<(Date, Decimal)> = etf.to_vec();
    let mut index: Vec<(Date, Decimal)> = index.to_vec();
    etf.sort_by_key(|(d, _)| *d);
    index.sort_by_key(|(d, _)| *d);
    let index_days: std::collections::BTreeSet<Date> = index.iter().map(|(d, _)| *d).collect();
    let to = etf
        .iter()
        .rev()
        .map(|(d, _)| *d)
        .find(|d| *d <= today && index_days.contains(d))?;
    let start_target = to.replace_year(to.year() - 1).ok().or_else(|| {
        // 29/02: um ano antes é 28/02.
        to.previous_day()?.replace_year(to.year() - 1).ok()
    })?;
    let (etf_from, etf_start) = level_at(&etf, start_target)?;
    let (index_from, index_start) = level_at(&index, start_target)?;
    let limit = time::Duration::days(7);
    if start_target - etf_from > limit || start_target - index_from > limit {
        return None;
    }
    let (_, etf_end) = level_at(&etf, to)?;
    let (_, index_end) = level_at(&index, to)?;
    Some(PriceTracking {
        index_label: index_label.to_owned(),
        from: etf_from.max(index_from),
        to,
        etf_return: (etf_end / etf_start - Decimal::ONE).round_dp(8),
        index_return: (index_end / index_start - Decimal::ONE).round_dp(8),
    })
}

/// Variação de um pregão para o outro acima da qual o fechamento ajustado do
/// ETF não é crível: desdobramento ou grupamento que a fonte não ajustou (o
/// SPXI11 aparecia com −85% num ano em que o S&P 500 subiu 15%). Fundo de
/// índice de ações não se move 25% num dia.
pub const MAX_DAILY_MOVE: Decimal = Decimal::from_parts(25, 0, 0, false, 2);

/// A série tem um salto maior que [`MAX_DAILY_MOVE`] entre dois fechamentos
/// seguidos dentro do período.
pub fn price_jump(series: &[(Date, Decimal)], from: Date, to: Date) -> bool {
    let mut closes: Vec<(Date, Decimal)> = series
        .iter()
        .filter(|(d, v)| *d >= from && *d <= to && *v > Decimal::ZERO)
        .copied()
        .collect();
    closes.sort_by_key(|(d, _)| *d);
    closes
        .windows(2)
        .any(|w| (w[1].1 / w[0].1 - Decimal::ONE).abs() > MAX_DAILY_MOVE)
}

/// O índice que um ETF da B3 segue, pelo nome do fundo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexGuess {
    /// Índice da B3 com série aberta (estatísticas históricas da B3): o
    /// código da B3 e o nome.
    B3(&'static str, &'static str),
    /// S&P 500 com dividendos reinvestidos (`^SP500TR`), em reais pela PTAX.
    Sp500TotalReturn,
    /// Índice da ANBIMA ou de provedor sem série aberta (IMA-B, IRF-M, TEVA).
    NotOpen(&'static str),
    /// O nome não diz um índice com série aberta (ou diz uma variação dele:
    /// BR+, alavancado, com hedge, futuros, renda...).
    Unknown,
}

/// Os índices da B3 com série aberta que [`index_for_name`] reconhece: o
/// código e o nome.
pub const B3_OPEN_INDEXES: [(&str, &str); 13] = [
    ("IBOV", "Ibovespa"),
    ("IBXX", "IBrX 100"),
    ("IBXL", "IBrX 50"),
    ("SMLL", "Small Cap (SMLL)"),
    ("IDIV", "Dividendos (IDIV)"),
    ("ICO2", "Carbono Eficiente (ICO2)"),
    ("ISEE", "Sustentabilidade Empresarial (ISE)"),
    ("IFNC", "Financeiro (IFNC)"),
    ("IMAT", "Materiais Básicos (IMAT)"),
    ("IGCT", "Governança Corporativa Trade (IGCT)"),
    ("UTIL", "Utilidade Pública (UTIL)"),
    ("IEEX", "Energia Elétrica (IEE)"),
    ("IFIX", "IFIX"),
];

/// O índice pelo nome: só os casos sem ambiguidade. Variação de índice (BR+,
/// pesos iguais, hedge, futuros, "smart", renda, alavancado) fica
/// [`IndexGuess::Unknown`]: a conta contra o índice amplo seria de outro
/// índice.
pub fn index_for_name(name: &str) -> IndexGuess {
    let f = fold(name).replace(['-', '_', '/', '.', ','], " ");
    let has = |s: &str| f.contains(s);
    const NOT_OPEN: [(&str, &str); 6] = [
        ("ima b", "IMA-B (ANBIMA)"),
        ("imab", "IMA-B (ANBIMA)"),
        ("irf m", "IRF-M (ANBIMA)"),
        ("irfm", "IRF-M (ANBIMA)"),
        ("anbima", "índice da ANBIMA"),
        ("teva", "índice TEVA"),
    ];
    if let Some((_, label)) = NOT_OPEN.iter().find(|(k, _)| has(k)) {
        return IndexGuess::NotOpen(label);
    }
    const VARIANTS: [&str; 22] = [
        "br+",
        "value",
        "micro",
        "smart",
        "hedge",
        "quanto",
        "futur",
        "high income",
        "boosted",
        "estatais",
        "privadas",
        "renda",
        "acumula",
        "cap 5",
        "equal weight",
        "pesos iguais",
        "neutral",
        "alavanc",
        "invers",
        "high beta",
        "momento",
        "tesouro",
    ];
    if VARIANTS.iter().any(|v| has(v)) {
        return IndexGuess::Unknown;
    }
    if has("s&p 500") || has("s&p500") {
        return IndexGuess::Sp500TotalReturn;
    }
    // Índice de fora com nome parecido com um da B3 ("MSCI US Small Cap"
    // não é o SMLL).
    if crate::domain::questionnaire::tracks_foreign_index(name) {
        return IndexGuess::Unknown;
    }
    const B3: [(&str, &str, &str); 13] = [
        ("small cap", "SMLL", "Small Cap (SMLL)"),
        ("smll", "SMLL", "Small Cap (SMLL)"),
        ("ibrx 50", "IBXL", "IBrX 50"),
        ("pibb", "IBXL", "IBrX 50"),
        ("ibrx 100", "IBXX", "IBrX 100"),
        ("idiv", "IDIV", "Dividendos (IDIV)"),
        ("ico2", "ICO2", "Carbono Eficiente (ICO2)"),
        (" ise ", "ISEE", "Sustentabilidade Empresarial (ISE)"),
        ("ifnc", "IFNC", "Financeiro (IFNC)"),
        ("imat", "IMAT", "Materiais Básicos (IMAT)"),
        ("igct", "IGCT", "Governança Corporativa Trade (IGCT)"),
        ("utilidade publica", "UTIL", "Utilidade Pública (UTIL)"),
        ("ifix", "IFIX", "IFIX"),
    ];
    if let Some((_, code, label)) = B3.iter().find(|(k, _, _)| has(k)) {
        return IndexGuess::B3(code, label);
    }
    if has("energia eletrica") {
        return IndexGuess::B3("IEEX", "Energia Elétrica (IEE)");
    }
    if has("ibovespa") && !has("bm&fbovespa") {
        return IndexGuess::B3("IBOV", "Ibovespa");
    }
    IndexGuess::Unknown
}

/// O índice de um ETF da B3 para a diversificação da cesta ("um por índice",
/// proposta de Metas § 4.3.6): o código e o nome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IndexKey {
    pub code: &'static str,
    pub label: &'static str,
}

/// O índice que [`index_for_name`] reconhece sem ambiguidade (os da B3 e o
/// S&P 500). Índice sem série aberta (IMA-B, IRF-M, TEVA) ou nome sem índice
/// conhecido: `None`, e a cesta cai para "um por gestora". O IMA-B fica de
/// fora de propósito: o nome não separa IMA-B, IMA-B 5 e IMA-B 5+, que são
/// índices diferentes.
pub fn index_key(fund_name: &str) -> Option<IndexKey> {
    match index_for_name(fund_name) {
        IndexGuess::B3(code, label) => Some(IndexKey { code, label }),
        IndexGuess::Sp500TotalReturn => Some(IndexKey {
            code: "SP500",
            label: "S&P 500",
        }),
        IndexGuess::NotOpen(_) | IndexGuess::Unknown => None,
    }
}

// ---------------------------------------------------------------------------
// Distribuição.

/// A mediana (a média dos dois do meio, com quantidade par).
pub fn median(values: &[Decimal]) -> Option<Decimal> {
    super::auto_answers::median(values)
}

/// Mínimo, quartis, mediana e máximo (quartil pela interpolação linear entre
/// as posições, o "tipo 7" das planilhas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Distribution {
    pub n: usize,
    pub min: Decimal,
    pub q1: Decimal,
    pub median: Decimal,
    pub q3: Decimal,
    pub max: Decimal,
}

fn quantile(sorted: &[Decimal], q: Decimal) -> Option<Decimal> {
    let n = sorted.len();
    let first = *sorted.first()?;
    if n == 1 {
        return Some(first);
    }
    let pos = q * Decimal::from(n - 1);
    let low = pos.floor();
    let frac = pos - low;
    let i = low.to_usize()?;
    let a = *sorted.get(i)?;
    let b = sorted.get(i + 1).copied().unwrap_or(a);
    Some(a + (b - a) * frac)
}

pub fn distribution(values: &[Decimal]) -> Option<Distribution> {
    let mut sorted = values.to_vec();
    sorted.sort();
    Some(Distribution {
        n: sorted.len(),
        min: *sorted.first()?,
        q1: quantile(&sorted, Decimal::new(25, 2))?,
        median: median(&sorted)?,
        q3: quantile(&sorted, Decimal::new(75, 2))?,
        max: *sorted.last()?,
    })
}

// ---------------------------------------------------------------------------
// O universo dos ETFs da B3 (a mediana de cada medida).

/// Um ETF da B3 com o que se sabe dele, para a mediana.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UniverseEtf {
    pub constituted_on: Option<Date>,
    pub net_assets: Option<NetAssets>,
    pub portfolio: Option<PortfolioStats>,
    pub fee: Option<FeeEstimate>,
    pub tracking: Option<PriceTracking>,
}

/// O valor de cada medida de cada ETF, com a data de referência. Dado velho
/// demais para a regra (o mesmo limite das respostas) fica de fora; carteira
/// com posição confidencial não entra nas contas de concentração.
pub fn universe_values(
    etfs: &[UniverseEtf],
    today: Date,
) -> BTreeMap<Measure, Vec<(Decimal, Date)>> {
    let mut out: BTreeMap<Measure, Vec<(Decimal, Date)>> = BTreeMap::new();
    let mut push = |m: Measure, v: Decimal, on: Date| out.entry(m).or_default().push((v, on));
    for etf in etfs {
        if let Some(since) = etf.constituted_on.filter(|d| *d <= today) {
            let years = Decimal::from((today - since).whole_days()) / Decimal::new(36525, 2);
            push(Measure::AgeYears, years.round_dp(2), today);
        }
        if let Some(n) = etf
            .net_assets
            .filter(|n| n.value > Decimal::ZERO && !too_old(n.on, today, MAX_NET_ASSETS_AGE_DAYS))
        {
            push(Measure::NetAssets, n.value, n.on);
        }
        if let Some(p) = etf.portfolio.as_ref().filter(|p| {
            !p.confidential
                && !p.is_feeder()
                && !too_old(p.reference, today, MAX_PORTFOLIO_AGE_DAYS)
        }) {
            push(Measure::Holdings, Decimal::from(p.holdings), p.reference);
            if let Some(w) = p.top_weight {
                push(Measure::TopWeight, w, p.reference);
            }
            if let Some(w) = p.top10_weight {
                push(Measure::Top10Weight, w, p.reference);
            }
        }
        if let Some(f) = etf.fee.filter(|f| {
            let max = match f.method {
                FeeMethod::CompleteExercise => MAX_EXERCISE_AGE_DAYS,
                FeeMethod::Trailing12 => MAX_PORTFOLIO_AGE_DAYS,
            };
            !too_old(f.to, today, max)
        }) {
            push(Measure::FeeEstimate, f.rate, f.to);
        }
        if let Some(t) = etf
            .tracking
            .as_ref()
            .filter(|t| !too_old(t.to, today, MAX_TRACKING_AGE_DAYS))
        {
            push(Measure::Tracking12m, t.difference(), t.to);
        }
    }
    out
}

/// A mediana de cada medida (a referência é a data mais nova da amostra).
pub fn universe_medians(etfs: &[UniverseEtf], today: Date) -> Vec<(Measure, Median)> {
    universe_values(etfs, today)
        .into_iter()
        .filter_map(|(measure, values)| {
            let numbers: Vec<Decimal> = values.iter().map(|(v, _)| *v).collect();
            Some((
                measure,
                Median {
                    value: median(&numbers)?,
                    sample: u32::try_from(numbers.len()).ok()?,
                    reference: values.iter().map(|(_, d)| *d).max(),
                },
            ))
        })
        .collect()
}
