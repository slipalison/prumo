//! Respostas automáticas do checklist: o dado público que o Prumo já tem,
//! aplicado à pergunta da pessoa. Regra pura: sem banco, sem rede.
//!
//! - Cada pergunta pode estar ligada a uma regra ([`AutoRule`], coluna
//!   `checklist_questions.auto_rule`). A ligação é explícita e a pessoa troca
//!   ou tira em Ajustes › Critérios.
//! - A regra responde Sim, Não ou **sem resposta** — nunca chuta: dado
//!   insuficiente, menos anos de histórico que a pergunta pede, indicador que
//!   não se aplica (dívida/EBITDA de banco) ou ativo fora da B3 ficam sem
//!   resposta, com o motivo ([`Reason`]).
//! - Toda resposta leva de onde veio ([`Evidence`]): os números, o período e a
//!   fonte. É dado, não opinião.
//! - A resposta da pessoa sempre vence: a automática só vale na pergunta que
//!   ela deixou em branco ([`effective_answers`]).
//!
//! Os limiares são os da pergunta, escritos em cada regra. As regras exatas,
//! as fontes, os limites e a precedência estão em
//! `docs/respostas-automaticas.md`.

use std::collections::HashMap;

use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::Decimal;
use serde::Serialize;
use time::Date;
use uuid::Uuid;

use super::asset_class::Checklist;
use super::fundamentals::{fold, Figure, Gap, Template};

mod etf;
mod matching;
#[cfg(test)]
mod tests;

pub use etf::{is_etf, Inception, IndexFundData, RULES as ETF_RULES};
pub use matching::{normalize, rule_for_prompt};

/// Quantos exercícios as regras de "últimos 5 anos" pedem.
pub const WINDOW: i32 = 5;
/// O exercício mais novo pode ter até isto de idade (a DFP do ano `Y` sai até
/// março de `Y + 1`): mais velho que isso, a companhia parou de entregar e a
/// regra fica sem resposta.
pub const MAX_FILING_AGE_YEARS: i32 = 2;
/// O informe trimestral (vacância, imóveis) pode ter até isto de idade.
pub const MAX_QUARTERLY_AGE_DAYS: i64 = 270;
/// O informe mensal (valor patrimonial) pode ter até isto de idade.
pub const MAX_MONTHLY_AGE_DAYS: i64 = 120;
/// O último fechamento pode ter até isto de idade (feriado, papel sem negócio).
pub const MAX_CLOSE_AGE_DAYS: i64 = 10;

/// Uma regra de resposta automática. O código ([`AutoRule::code`]) é o que
/// fica no banco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AutoRule {
    // Ações — os temas dos checklists de mercado (ROE, crescimento, dívida...).
    /// ROE médio dos últimos 5 exercícios > 5% e nenhum ano negativo.
    RoeAbove5History,
    /// CAGR de 5 exercícios da receita ou do lucro > 5%.
    Growth5yAbove5,
    /// Dívida líquida/EBITDA < 2 em cada um dos últimos 5 exercícios.
    NetDebtEbitdaBelow2For5y,
    /// Constituída há 30 anos ou mais (cadastro da CVM); menos fica sem resposta.
    Founded30Years,
    /// Proventos com data ex em cada um dos últimos 5 anos fechados.
    DividendHistory5y,
    /// Controle estatal (cadastro da CVM) responde Não; privado, sem resposta.
    StateControl,
    // Ações — as perguntas padrão do Prumo.
    /// Lucro positivo em pelo menos 4 dos últimos 5 exercícios.
    ProfitIn4Of5Years,
    /// ROE médio dos últimos 5 exercícios > 10%.
    RoeAverage5yAbove10,
    /// Dívida líquida/EBITDA < 2 no exercício mais novo.
    NetDebtEbitdaBelow2,
    // FIIs.
    /// Vacância física < 10% no informe trimestral mais novo.
    VacancyBelow10,
    /// P/VP < 1 com o último fechamento e o valor patrimonial mais novo.
    PriceToBookBelow1,
    /// Volume médio negociado > R$ 1 milhão por dia nos últimos 30 pregões.
    LiquidityAbove1m,
    /// Mais de 5 imóveis no informe trimestral mais novo (terreno não conta).
    MoreThan5Properties,
    /// Proventos de forma consistente nos últimos 4 anos (48 meses).
    ConsistentIncome4y,
    /// DY de 12 meses ≥ a mediana do DY dos FIIs do mesmo tipo.
    YieldVsTypeMedian,
    /// Depende de um imóvel só: responde só Não (um imóvel, ou um com ≥ 90% da
    /// receita); o resto, sem resposta (inquilino não tem dado).
    SinglePropertyDependence,
    // ETF (`docs/questionario-etf.md`): os ids são o contrato entre as frentes.
    /// N1: taxa total até o limiar.
    EtfFeeMax,
    /// N2: diferença para o índice em 12 meses até o limiar.
    EtfTracking12m,
    /// N3: patrimônio acima do limiar.
    EtfNetAssetsMin,
    /// N4: negocia há pelo menos o limiar de anos.
    EtfAgeMin,
    /// N5: volume médio dos últimos 30 pregões acima do limiar.
    EtfVolume30dMin,
    /// A1: número de ativos da carteira acima do limiar.
    EtfHoldingsMin,
    /// A2/B3: o maior ativo pesa até o limiar.
    EtfTopWeightMax,
    /// A3: os 10 maiores somam até o limiar.
    EtfTop10Max,
    /// B4: giro da carteira até o limiar.
    EtfTurnoverMax,
    /// C1: só títulos públicos federais.
    EtfGovernmentOnly,
}

impl AutoRule {
    pub const ALL: [AutoRule; 26] = [
        AutoRule::RoeAbove5History,
        AutoRule::Growth5yAbove5,
        AutoRule::NetDebtEbitdaBelow2For5y,
        AutoRule::Founded30Years,
        AutoRule::DividendHistory5y,
        AutoRule::StateControl,
        AutoRule::ProfitIn4Of5Years,
        AutoRule::RoeAverage5yAbove10,
        AutoRule::NetDebtEbitdaBelow2,
        AutoRule::VacancyBelow10,
        AutoRule::PriceToBookBelow1,
        AutoRule::LiquidityAbove1m,
        AutoRule::MoreThan5Properties,
        AutoRule::ConsistentIncome4y,
        AutoRule::YieldVsTypeMedian,
        AutoRule::SinglePropertyDependence,
        AutoRule::EtfFeeMax,
        AutoRule::EtfTracking12m,
        AutoRule::EtfNetAssetsMin,
        AutoRule::EtfAgeMin,
        AutoRule::EtfVolume30dMin,
        AutoRule::EtfHoldingsMin,
        AutoRule::EtfTopWeightMax,
        AutoRule::EtfTop10Max,
        AutoRule::EtfTurnoverMax,
        AutoRule::EtfGovernmentOnly,
    ];

    pub fn code(self) -> &'static str {
        match self {
            AutoRule::RoeAbove5History => "roe_above_5_history",
            AutoRule::Growth5yAbove5 => "growth_5y_above_5",
            AutoRule::NetDebtEbitdaBelow2For5y => "net_debt_ebitda_below_2_5y",
            AutoRule::Founded30Years => "founded_30_years",
            AutoRule::DividendHistory5y => "dividend_history_5y",
            AutoRule::StateControl => "state_control",
            AutoRule::ProfitIn4Of5Years => "profit_4_of_5_years",
            AutoRule::RoeAverage5yAbove10 => "roe_average_5y_above_10",
            AutoRule::NetDebtEbitdaBelow2 => "net_debt_ebitda_below_2",
            AutoRule::VacancyBelow10 => "vacancy_below_10",
            AutoRule::PriceToBookBelow1 => "price_to_book_below_1",
            AutoRule::LiquidityAbove1m => "liquidity_above_1m",
            AutoRule::MoreThan5Properties => "more_than_5_properties",
            AutoRule::ConsistentIncome4y => "consistent_income_4y",
            AutoRule::YieldVsTypeMedian => "yield_vs_type_median",
            AutoRule::SinglePropertyDependence => "single_property_dependence",
            AutoRule::EtfFeeMax => "etf_fee_max",
            AutoRule::EtfTracking12m => "etf_tracking_12m",
            AutoRule::EtfNetAssetsMin => "etf_net_assets_min",
            AutoRule::EtfAgeMin => "etf_age_min",
            AutoRule::EtfVolume30dMin => "etf_volume_30d_min",
            AutoRule::EtfHoldingsMin => "etf_holdings_min",
            AutoRule::EtfTopWeightMax => "etf_top_weight_max",
            AutoRule::EtfTop10Max => "etf_top10_max",
            AutoRule::EtfTurnoverMax => "etf_turnover_max",
            AutoRule::EtfGovernmentOnly => "etf_government_only",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        AutoRule::ALL.into_iter().find(|r| r.code() == code)
    }

    /// Os checklists em que a regra responde: uma regra de ação não responde
    /// pergunta de FII. O maior peso de ETF vale no bloco amplo e no setorial.
    pub fn checklists(self) -> &'static [Checklist] {
        match self {
            AutoRule::VacancyBelow10
            | AutoRule::PriceToBookBelow1
            | AutoRule::LiquidityAbove1m
            | AutoRule::MoreThan5Properties
            | AutoRule::ConsistentIncome4y
            | AutoRule::YieldVsTypeMedian
            | AutoRule::SinglePropertyDependence => &[Checklist::RealEstate],
            AutoRule::EtfFeeMax
            | AutoRule::EtfTracking12m
            | AutoRule::EtfNetAssetsMin
            | AutoRule::EtfAgeMin
            | AutoRule::EtfVolume30dMin => &[Checklist::EtfCore],
            AutoRule::EtfHoldingsMin | AutoRule::EtfTop10Max => &[Checklist::EtfBroad],
            AutoRule::EtfTopWeightMax => &[Checklist::EtfBroad, Checklist::EtfSector],
            AutoRule::EtfTurnoverMax => &[Checklist::EtfSector],
            AutoRule::EtfGovernmentOnly => &[Checklist::EtfFixedIncome],
            _ => &[Checklist::Stocks],
        }
    }

    /// Se a regra responde pergunta do checklist.
    pub fn applies_to(self, checklist: Checklist) -> bool {
        self.checklists().contains(&checklist)
    }

    /// A regra em linguagem comum (Ajustes › Critérios: "Responde sozinha: …").
    pub fn label(self) -> &'static str {
        match self {
            AutoRule::RoeAbove5History => {
                "ROE médio dos últimos 5 exercícios acima de 5%, sem nenhum ano negativo"
            }
            AutoRule::Growth5yAbove5 => {
                "Receita ou lucro crescendo mais de 5% ao ano (composto) nos últimos 5 exercícios"
            }
            AutoRule::NetDebtEbitdaBelow2For5y => {
                "Dívida líquida/EBITDA abaixo de 2 em cada um dos últimos 5 exercícios"
            }
            AutoRule::Founded30Years => {
                "Constituída há 30 anos ou mais pelo cadastro da CVM (menos que isso fica sem resposta)"
            }
            AutoRule::DividendHistory5y => {
                "Proventos (dividendos ou JCP) em cada um dos últimos 5 anos"
            }
            AutoRule::StateControl => {
                "Controle estatal pelo cadastro da CVM responde Não (controle privado fica sem resposta)"
            }
            AutoRule::ProfitIn4Of5Years => "Lucro em pelo menos 4 dos últimos 5 exercícios",
            AutoRule::RoeAverage5yAbove10 => "ROE médio dos últimos 5 exercícios acima de 10%",
            AutoRule::NetDebtEbitdaBelow2 => {
                "Dívida líquida/EBITDA abaixo de 2 no exercício mais novo"
            }
            AutoRule::VacancyBelow10 => {
                "Vacância física abaixo de 10% no informe trimestral mais novo da CVM"
            }
            AutoRule::PriceToBookBelow1 => {
                "P/VP abaixo de 1 com o último fechamento e o valor patrimonial do informe mensal"
            }
            AutoRule::LiquidityAbove1m => {
                "Volume médio negociado acima de R$ 1 milhão por dia nos últimos 30 pregões"
            }
            AutoRule::MoreThan5Properties => {
                "Mais de 5 imóveis no informe trimestral mais novo da CVM (terreno não conta)"
            }
            AutoRule::ConsistentIncome4y => {
                "Proventos em pelo menos 44 dos últimos 48 meses (ou em cada um dos 4 anos, no fundo que não paga todo mês)"
            }
            AutoRule::YieldVsTypeMedian => {
                "DY de 12 meses igual ou acima da mediana dos FIIs do mesmo tipo (tijolo, papel, híbrido, fundo de fundos)"
            }
            AutoRule::SinglePropertyDependence => {
                "Um imóvel só, ou um com 90% ou mais da receita, responde Não (inquilino não tem dado: o resto fica sem resposta)"
            }
            AutoRule::EtfFeeMax => {
                "Taxa total do ETF até 0,30% ao ano (EUA: prospecto na SEC; B3: estimativa pela despesa contábil do balancete da CVM)"
            }
            AutoRule::EtfTracking12m => {
                "Até 1 p.p. atrás do índice em 12 meses (EUA: N-CEN da SEC; B3: pelo preço de fechamento contra o índice)"
            }
            AutoRule::EtfNetAssetsMin => {
                "Patrimônio acima de 100 milhões (B3: registro da CVM, em reais; EUA: N-PORT da SEC, em dólares)"
            }
            AutoRule::EtfAgeMin => {
                "Começou há 3 anos ou mais (B3: constituição do fundo na CVM; EUA: primeiro pregão no Yahoo; BDR: sem dado aberto)"
            }
            AutoRule::EtfVolume30dMin => {
                "Volume médio acima de R$ 1 milhão nos últimos 30 pregões (B3; nos EUA, em reais pelo câmbio do dia)"
            }
            AutoRule::EtfHoldingsMin => {
                "Pelo menos 50 ativos na carteira (CDA da CVM ou N-PORT da SEC)"
            }
            AutoRule::EtfTopWeightMax => {
                "O maior ativo pesa até 20% (CDA da CVM ou N-PORT da SEC)"
            }
            AutoRule::EtfTop10Max => {
                "Os 10 maiores somam até 50% (CDA da CVM ou N-PORT da SEC)"
            }
            AutoRule::EtfTurnoverMax => {
                "Giro da carteira até 50% no último ano (prospecto na SEC; na B3 não há dado aberto: fica sem resposta)"
            }
            AutoRule::EtfGovernmentOnly => {
                "Só títulos públicos federais na carteira (CDA da CVM; nos EUA fica sem resposta)"
            }
        }
    }

    /// As regras de um checklist, na ordem da lista de Critérios.
    pub fn of(checklist: Checklist) -> impl Iterator<Item = AutoRule> {
        AutoRule::ALL
            .into_iter()
            .filter(move |r| r.applies_to(checklist))
    }
}

// ---------------------------------------------------------------------------
// Precedência.

/// As respostas que entram na nota: as da pessoa, e a automática (Sim ou Não)
/// só na pergunta que ela deixou em branco. `auto` traz a resposta da regra
/// de cada pergunta ligada; sem resposta (`None`) não pesa.
pub fn effective_answers(
    manual: &HashMap<Uuid, bool>,
    auto: &HashMap<Uuid, Option<bool>>,
) -> HashMap<Uuid, (bool, AnswerOrigin)> {
    let mut out: HashMap<Uuid, (bool, AnswerOrigin)> = manual
        .iter()
        .map(|(question, answer)| (*question, (*answer, AnswerOrigin::Person)))
        .collect();
    for (question, answer) in auto {
        if let (Some(value), false) = (answer, manual.contains_key(question)) {
            out.insert(*question, (*value, AnswerOrigin::Data));
        }
    }
    out
}

/// De quem é a resposta que conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerOrigin {
    /// Dada à mão: vence sempre.
    Person,
    /// A automática, na pergunta que a pessoa deixou em branco.
    Data,
}

// ---------------------------------------------------------------------------
// De onde veio a resposta.

/// A fonte do dado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceSource {
    /// Balanços anuais (DFP) da CVM.
    CvmAnnual,
    /// Cadastro de companhias abertas da CVM.
    CvmRegistry,
    /// Proventos com data ex (Yahoo Finance) e a DVA dos balanços da CVM.
    Dividends,
    /// Informe trimestral do FII na CVM.
    CvmFundQuarterly,
    /// Informe mensal do FII na CVM e o fechamento da B3.
    CvmFundMonthly,
    /// Volume negociado na B3.
    B3Trading,
    /// Proventos de 12 meses da B3 e o tipo do fundo pelo balanço da CVM.
    FundTypes,
    /// Balanços anuais (10-K, 20-F) da SEC, em XBRL.
    SecAnnual,
    /// O cadastro da empresa na SEC (`submissions`) e o texto do relatório.
    SecRegistry,
    /// O 10-K do REIT na SEC (imóveis declarados, valor contábil).
    SecFiling,
    /// Volume negociado nos EUA (Yahoo Finance), em reais pelo câmbio do dia.
    UsTrading,
    /// O primeiro pregão do papel no Yahoo Finance (`firstTradeDate`).
    YahooChart,
    /// Registro de fundos da CVM (patrimônio e constituição do ETF da B3).
    CvmFundRegistry,
    /// Carteira mensal (CDA) do ETF da B3 na CVM.
    CvmPortfolio,
    /// Estimativa pela despesa contábil: a despesa de taxa de administração
    /// do balancete da CVM sobre o patrimônio médio (nunca a taxa declarada).
    CvmExpenseEstimate,
    /// Fechamento do ETF da B3 e série do índice (B3; S&P 500 pelo Yahoo e a
    /// PTAX).
    B3PriceTracking,
    /// Relatório anual do fundo na SEC (N-CEN).
    SecNcen,
    /// Prospecto do fundo na SEC (Risk/Return Summary, XBRL).
    SecRiskReturn,
    /// Carteira trimestral do fundo na SEC (N-PORT).
    SecNport,
    /// Nenhuma: o ativo não tem dado público no Prumo.
    None,
}

/// A unidade de um número da evidência (a tela formata).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Fração (0,124 = 12,4%).
    Percent,
    /// Vezes (2,1×).
    Multiple,
    /// Reais.
    Brl,
    /// Dólares.
    Usd,
    Count,
    Years,
    /// Data ISO (`AAAA-MM-DD`).
    Date,
    /// Texto como a fonte escreve (a espécie de controle da CVM).
    Text,
}

/// Um número da evidência. `key`: entra na linha curta ("pelo dado: Não —
/// ROE médio de 3,2% em 2021–2025").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fact {
    pub label: String,
    pub value: String,
    pub unit: Unit,
    pub key: bool,
}

impl Fact {
    fn number(label: impl Into<String>, value: Decimal, unit: Unit) -> Self {
        Self {
            label: label.into(),
            value: value.normalize().to_string(),
            unit,
            key: false,
        }
    }

    fn count(label: impl Into<String>, value: usize) -> Self {
        Self::number(label, Decimal::from(value), Unit::Count)
    }

    fn year(label: impl Into<String>, year: i32) -> Self {
        Self {
            label: label.into(),
            value: year.to_string(),
            unit: Unit::Text,
            key: false,
        }
    }

    fn date(label: impl Into<String>, value: Date) -> Self {
        Self {
            label: label.into(),
            value: iso(value),
            unit: Unit::Date,
            key: false,
        }
    }

    fn key(mut self) -> Self {
        self.key = true;
        self
    }
}

/// O período do dado: anos (`"2021"`) ou datas ISO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Period {
    pub from: String,
    pub to: String,
}

impl Period {
    pub(super) fn years(from: i32, to: i32) -> Option<Self> {
        Some(Self {
            from: from.to_string(),
            to: to.to_string(),
        })
    }

    pub(super) fn day(day: Date) -> Option<Self> {
        Some(Self {
            from: iso(day),
            to: iso(day),
        })
    }
}

/// Por que a regra ficou sem resposta. O código (`snake_case`) é o que a
/// evidência guardada no cache traz; a cesta o lê de volta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Fora da B3 (exterior, cripto, renda fixa) ou ETF/BDR: sem dado público.
    NotListedOnB3,
    /// A B3 não liga o ticker a uma companhia ou fundo da CVM, ou a CVM não tem
    /// documento dele.
    NoCvmData,
    /// A primeira busca ainda não terminou.
    Pending,
    /// Menos exercícios na CVM que a pergunta pede.
    InsufficientHistory,
    /// O documento mais novo é velho demais (a companhia parou de entregar).
    StaleData,
    /// O indicador não se aplica (banco, seguradora, holding, EBITDA ≤ 0,
    /// prejuízo numa ponta do crescimento, fundo sem imóvel para renda).
    NotApplicable,
    /// A CVM não traz o número de algum ano.
    MissingFigure,
    /// A constituição na CVM tem menos de 30 anos: pode ser mais nova que a
    /// fundação real (reorganização), então não responde Não.
    YoungRegistration,
    /// O cadastro da CVM não traz a data de constituição.
    NoRegistrationDate,
    /// Controle privado: a parte do cliente único não tem dado.
    PrivateControl,
    /// O cadastro da CVM não traz a espécie de controle.
    NoControlData,
    /// Pagou em alguns dos últimos 5 anos e não em outros.
    MixedDividends,
    /// Sem histórico de proventos suficiente para dizer.
    NoDividendData,
    /// Sem fechamento recente na B3.
    NoQuote,
    /// Sem volume negociado guardado.
    NoTradedValue,
    /// A regra é de outro checklist (ação × FII).
    WrongKind,
    /// O fundo não tem tipo pelo balanço (tijolo, papel, híbrido, fundo de
    /// fundos) ou não está no universo do mercado.
    NoFundType,
    /// Poucos fundos do mesmo tipo com DY para comparar.
    SmallGroup,
    /// Mais de um imóvel e nenhum com quase toda a receita: a dependência de
    /// inquilino não tem dado.
    NoTenantData,
    /// Papel dos EUA com a leitura da SEC desligada (sem `SEC_USER_AGENT`).
    SecDisabled,
    /// Papel dos EUA que a SEC não tem (fora da lista de tickers, sem 10-K).
    NoSecData,
    /// A SEC não publica a data de fundação, e o EDGAR só vai até os anos
    /// 1990: "30 anos de mercado" fica com a pessoa.
    NoFoundingDataUs,
    /// Controle estatal e cliente único só estão no texto do relatório (10-K),
    /// não no dado estruturado.
    NoControlDataUs,
    /// REIT: a SEC não traz a vacância em dado estruturado (a ocupação está no
    /// texto do 10-K).
    NoOccupancyData,
    /// REIT: o valor contábil em US GAAP é custo histórico menos depreciação,
    /// não o valor de mercado dos imóveis do FII; P/VP abaixo de 1 não quer
    /// dizer o mesmo.
    GaapBookValue,
    /// REIT: não há universo de REITs com DY e tipo para comparar.
    NoUsUniverse,
    /// ETF: o dado da regra (registro e carteira da CVM, relatórios da SEC)
    /// ainda não está no Prumo.
    EtfDataPending,
    /// O papel não está na lista de ETFs da B3 nem na de fundos da SEC.
    NotAnEtf,
    /// O índice do ETF não tem série aberta (IMA-B e IRF-M da ANBIMA, TEVA)
    /// ou o nome do fundo não diz um índice que o Prumo tenha.
    IndexNotOpen,
    /// A CVM tem posição confidencial do fundo no mês: a carteira aberta está
    /// incompleta.
    ConfidentialPortfolio,
    /// O balancete da CVM não tem 12 meses seguidos do fundo.
    NoLedgerData,
    /// A estimativa da taxa fica a até 0,05 p.p. do limiar: a diferença do
    /// método pode virar o lado da resposta.
    EstimateNearThreshold,
    /// O fundo diz à SEC que não segue índice (N-CEN).
    NotAnIndexFund,
    /// Não há dado aberto para a pergunta neste lugar (giro do ETF da B3).
    NoOpenData,
    /// A carteira do ETF está em cotas de outro fundo (alimentador): a
    /// concentração e a composição seriam as do fundo de fora.
    FeederFund,
    /// O fechamento ajustado do ETF salta mais de 25% num pregão
    /// (desdobramento ou grupamento sem ajuste na fonte): a distância para o
    /// índice sairia errada.
    UnadjustedPrice,
}

/// De onde veio a resposta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Evidence {
    pub source: EvidenceSource,
    pub period: Option<Period>,
    pub facts: Vec<Fact>,
    /// Só na resposta em branco.
    pub reason: Option<Reason>,
}

/// O resultado de uma regra para um ativo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub answer: Option<bool>,
    pub evidence: Evidence,
}

impl Outcome {
    fn yes_no(
        answer: bool,
        source: EvidenceSource,
        period: Option<Period>,
        facts: Vec<Fact>,
    ) -> Self {
        Self {
            answer: Some(answer),
            evidence: Evidence {
                source,
                period,
                facts,
                reason: None,
            },
        }
    }

    fn blank(
        reason: Reason,
        source: EvidenceSource,
        period: Option<Period>,
        facts: Vec<Fact>,
    ) -> Self {
        Self {
            answer: None,
            evidence: Evidence {
                source,
                period,
                facts,
                reason: Some(reason),
            },
        }
    }

    /// Sem dado nenhum do ativo.
    pub fn without_data(reason: Reason) -> Self {
        Self::blank(reason, EvidenceSource::None, None, Vec::new())
    }
}

pub(super) fn iso(day: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

// ---------------------------------------------------------------------------
// O que as regras leem.

/// Um exercício da companhia (o histórico ano a ano,
/// `domain::fundamentals::history`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompanyYear {
    pub year: i32,
    pub revenue: Figure,
    /// Lucro dos controladores.
    pub net_income: Figure,
    pub roe: Figure,
    pub net_debt_to_ebitda: Figure,
    /// Juros sobre capital próprio + dividendos do exercício (DVA).
    pub distributions: Figure,
}

/// O que se sabe de uma companhia da B3.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompanyData {
    /// Só os exercícios que a CVM tem, em qualquer ordem.
    pub years: Vec<CompanyYear>,
    pub template: Option<Template>,
    pub holding: bool,
    /// `DT_CONST` do cadastro da CVM.
    pub constituted_on: Option<Date>,
    /// `CONTROLE_ACIONARIO` do cadastro da CVM (ESTATAL, PRIVADO, ESTRANGEIRO…).
    pub share_control: Option<String>,
    /// As datas ex dos proventos com valor; `None`: o provedor nunca foi lido
    /// para o símbolo.
    pub dividend_dates: Option<Vec<Date>>,
    /// De quem é o balanço: CVM (padrão) ou SEC.
    pub filer: Filer,
    /// A moeda do balanço da SEC (`USD`; `EUR` em emissor estrangeiro).
    pub currency: Option<String>,
}

/// De quem é o balanço da companhia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filer {
    #[default]
    Cvm,
    Sec,
}

impl CompanyData {
    fn source(&self) -> EvidenceSource {
        match self.filer {
            Filer::Cvm => EvidenceSource::CvmAnnual,
            Filer::Sec => EvidenceSource::SecAnnual,
        }
    }

    fn agency(&self) -> &'static str {
        match self.filer {
            Filer::Cvm => "CVM",
            Filer::Sec => "SEC",
        }
    }

    /// Um valor em dinheiro na moeda do balanço (reais na CVM, dólares na
    /// SEC; outra moeda vai com o código no rótulo).
    fn money(&self, label: String, value: Decimal) -> Fact {
        match (self.filer, self.currency.as_deref()) {
            (Filer::Cvm, _) => Fact::number(label, value, Unit::Brl),
            (Filer::Sec, None | Some("USD")) => Fact::number(label, value, Unit::Usd),
            (Filer::Sec, Some(code)) => {
                Fact::number(format!("{label} ({code})"), value, Unit::Count)
            }
        }
    }

    fn no_data(&self) -> Reason {
        match self.filer {
            Filer::Cvm => Reason::NoCvmData,
            Filer::Sec => Reason::NoSecData,
        }
    }
}

/// O que se sabe de um FII da B3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FundData {
    pub vacancy: Figure,
    pub vacancy_reference: Option<Date>,
    pub nav_per_share: Figure,
    pub nav_reference: Option<Date>,
    /// O último fechamento: a COTAHIST (`market_quotes`), senão o Yahoo
    /// (`price_history`).
    pub close: Option<(Date, Decimal)>,
    /// Volume financeiro médio dos últimos 30 pregões (`domain::fund_market`).
    pub liquidity_30: Figure,
    /// Os imóveis do informe trimestral mais novo.
    pub properties: Option<PropertyReport>,
    /// As datas ex dos rendimentos com valor; `None`: o provedor nunca foi lido.
    pub dividend_dates: Option<Vec<Date>>,
    /// O DY de 12 meses do fundo e o dos FIIs do mesmo tipo (o rastreador);
    /// `None`: o fundo não está no universo ou não tem tipo.
    pub type_yield: Option<TypeYield>,
    /// REIT dos EUA (o balanço é da SEC, não o informe da CVM).
    pub us: bool,
}

/// Os imóveis de um FII no informe trimestral mais novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyReport {
    /// Imóveis declarados, sem terreno.
    pub count: u32,
    /// A maior parte da receita que um imóvel para renda declara (0 a 1); só
    /// as partes de 0 a 1 contam (há preenchimento errado no arquivo).
    pub top_revenue_share: Option<Decimal>,
    pub reference: Date,
}

/// O DY de 12 meses de um FII e o dos fundos do mesmo tipo pelo balanço.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeYield {
    /// O tipo como a pessoa lê ("Tijolo").
    pub fund_type: String,
    pub dividend_yield: Option<Decimal>,
    /// O DY dos fundos do mesmo tipo no universo (com o próprio fundo).
    pub group: Vec<Decimal>,
}

/// O ativo para as regras.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Company(Box<CompanyData>),
    Fund(Box<FundData>),
    /// Um ETF (da B3, BDR de ETF ou dos EUA).
    IndexFund(Box<IndexFundData>),
    /// Sem dado (fora da B3, sem CVM, buscando), com o motivo.
    Unsupported(Reason),
}

/// A resposta de `rule` para `subject` hoje.
pub fn answer(rule: AutoRule, subject: &Subject, today: Date) -> Outcome {
    match subject {
        Subject::Unsupported(reason) => Outcome::without_data(*reason),
        Subject::Company(company) if rule.applies_to(Checklist::Stocks) => {
            company_answer(rule, company, today)
        }
        Subject::Fund(fund) if rule.applies_to(Checklist::RealEstate) => {
            fund_answer(rule, fund, today)
        }
        Subject::IndexFund(data) if is_etf(rule) => etf::answer(rule, data, today),
        _ => Outcome::without_data(Reason::WrongKind),
    }
}

/// As respostas de todas as regras de um checklist.
pub fn answers(checklist: Checklist, subject: &Subject, today: Date) -> Vec<(AutoRule, Outcome)> {
    AutoRule::of(checklist)
        .map(|rule| (rule, answer(rule, subject, today)))
        .collect()
}

/// As respostas de todas as regras do questionário de ETF.
pub fn etf_answers(subject: &Subject, today: Date) -> Vec<(AutoRule, Outcome)> {
    ETF_RULES
        .into_iter()
        .map(|rule| (rule, answer(rule, subject, today)))
        .collect()
}

fn company_answer(rule: AutoRule, c: &CompanyData, today: Date) -> Outcome {
    match rule {
        AutoRule::RoeAbove5History => roe_rule(c, today, Decimal::new(5, 2), true),
        AutoRule::RoeAverage5yAbove10 => roe_rule(c, today, Decimal::new(10, 2), false),
        AutoRule::Growth5yAbove5 => growth_rule(c, today),
        AutoRule::NetDebtEbitdaBelow2For5y => leverage_5y_rule(c, today),
        AutoRule::NetDebtEbitdaBelow2 => leverage_latest_rule(c, today),
        AutoRule::Founded30Years => founded_rule(c, today),
        AutoRule::DividendHistory5y => dividend_rule(c, today),
        AutoRule::StateControl => control_rule(c),
        AutoRule::ProfitIn4Of5Years => profit_rule(c, today),
        _ => Outcome::without_data(Reason::WrongKind),
    }
}

fn fund_answer(rule: AutoRule, f: &FundData, today: Date) -> Outcome {
    match rule {
        AutoRule::VacancyBelow10 => vacancy_rule(f, today),
        AutoRule::PriceToBookBelow1 => price_to_book_rule(f, today),
        AutoRule::LiquidityAbove1m => liquidity_rule(f),
        AutoRule::MoreThan5Properties => properties_rule(f, today),
        AutoRule::ConsistentIncome4y => income_rule(f, today),
        AutoRule::YieldVsTypeMedian => yield_rule(f),
        AutoRule::SinglePropertyDependence => dependence_rule(f, today),
        _ => Outcome::without_data(Reason::WrongKind),
    }
}

// ---------------------------------------------------------------------------
// Ações.

const WINDOW_LEN: usize = WINDOW as usize;

fn history_fact(c: &CompanyData, have: usize) -> Fact {
    Fact::count(format!("exercícios na {} (de 5)", c.agency()), have).key()
}

/// O exercício mais novo e os da janela de 5 até ele que a CVM tem, ou por que
/// não há janela.
fn window(c: &CompanyData, today: Date) -> Result<(i32, Vec<CompanyYear>), Box<Outcome>> {
    let Some(latest) = c.years.iter().map(|y| y.year).max() else {
        return Err(Box::new(Outcome::without_data(c.no_data())));
    };
    if latest < today.year() - MAX_FILING_AGE_YEARS {
        return Err(Box::new(Outcome::blank(
            Reason::StaleData,
            c.source(),
            Period::years(latest, latest),
            vec![Fact::year(format!("exercício mais novo na {}", c.agency()), latest).key()],
        )));
    }
    let first = latest - WINDOW + 1;
    let mut years: Vec<CompanyYear> = c
        .years
        .iter()
        .filter(|y| (first..=latest).contains(&y.year))
        .copied()
        .collect();
    years.sort_by_key(|y| y.year);
    years.dedup_by_key(|y| y.year);
    Ok((latest, years))
}

/// A janela inteira (5 exercícios), ou "menos anos que a pergunta pede".
fn full_window(c: &CompanyData, today: Date) -> Result<(i32, Vec<CompanyYear>), Box<Outcome>> {
    let (latest, years) = window(c, today)?;
    if years.len() < WINDOW_LEN {
        return Err(Box::new(Outcome::blank(
            Reason::InsufficientHistory,
            c.source(),
            Period::years(latest - WINDOW + 1, latest),
            vec![history_fact(c, years.len())],
        )));
    }
    Ok((latest, years))
}

fn year_facts(
    years: &[CompanyYear],
    unit: Unit,
    pick: impl Fn(&CompanyYear) -> Figure,
) -> Vec<Fact> {
    years
        .iter()
        .filter_map(|y| {
            pick(y)
                .value()
                .map(|v| Fact::number(y.year.to_string(), v, unit))
        })
        .collect()
}

/// O primeiro ano da janela sem o número, para o motivo.
fn missing_year(
    years: &[CompanyYear],
    pick: impl Fn(&CompanyYear) -> Figure,
) -> Option<(i32, Gap)> {
    years
        .iter()
        .find_map(|y| pick(y).gap().map(|gap| (y.year, gap)))
}

fn gap_reason(gap: Gap) -> Reason {
    match gap {
        Gap::FinancialTemplate | Gap::Holding | Gap::NonPositiveBase | Gap::NonPositiveEndpoint => {
            Reason::NotApplicable
        }
        Gap::NoFiling | Gap::InsufficientHistory => Reason::InsufficientHistory,
        _ => Reason::MissingFigure,
    }
}

/// ROE: média dos 5 exercícios acima de `threshold` (e, com
/// `no_negative_year`, nenhum ano negativo).
fn roe_rule(c: &CompanyData, today: Date, threshold: Decimal, no_negative_year: bool) -> Outcome {
    let (latest, years) = match full_window(c, today) {
        Ok(w) => w,
        Err(blank) => return *blank,
    };
    let period = Period::years(latest - WINDOW + 1, latest);
    let mut facts = year_facts(&years, Unit::Percent, |y| y.roe);
    if let Some((year, gap)) = missing_year(&years, |y| y.roe) {
        facts.push(Fact::year("ano sem ROE", year).key());
        return Outcome::blank(gap_reason(gap), c.source(), period, facts);
    }
    let values: Vec<Decimal> = years.iter().filter_map(|y| y.roe.value()).collect();
    let average =
        (values.iter().copied().sum::<Decimal>() / Decimal::from(values.len())).round_dp(6);
    let negative = values.iter().filter(|v| **v < Decimal::ZERO).count();
    facts.push(Fact::number("ROE médio", average, Unit::Percent).key());
    if no_negative_year && negative > 0 {
        facts.push(Fact::count("anos com ROE negativo", negative).key());
    }
    let yes = average > threshold && (!no_negative_year || negative == 0);
    Outcome::yes_no(yes, c.source(), period, facts)
}

/// Crescimento anual composto entre duas pontas positivas.
pub fn cagr(start: Decimal, end: Decimal, periods: i32) -> Option<Decimal> {
    if start <= Decimal::ZERO || end <= Decimal::ZERO || periods <= 0 {
        return None;
    }
    let rate = (end / start).to_f64()?.powf(1.0 / f64::from(periods)) - 1.0;
    Decimal::from_f64(rate).map(|r| r.round_dp(6))
}

/// A receita conta no crescimento só no plano comercial e fora de holding
/// (como o CAGR da tela de fundamentos).
fn revenue_applies(c: &CompanyData) -> bool {
    matches!(c.template, Some(Template::Commercial)) && !c.holding
}

fn growth_rule(c: &CompanyData, today: Date) -> Outcome {
    let (latest, years) = match window(c, today) {
        Ok(w) => w,
        Err(blank) => return *blank,
    };
    let first_year = latest - WINDOW + 1;
    let period = Period::years(first_year, latest);
    let (Some(first), Some(last)) = (
        years.iter().find(|y| y.year == first_year),
        years.iter().find(|y| y.year == latest),
    ) else {
        return Outcome::blank(
            Reason::InsufficientHistory,
            c.source(),
            period,
            vec![history_fact(c, years.len())],
        );
    };
    let periods = latest - first_year;
    let revenue_counts = revenue_applies(c);
    let rate = |a: Figure, b: Figure| {
        a.value()
            .zip(b.value())
            .and_then(|(x, y)| cagr(x, y, periods))
    };
    let revenue = if revenue_counts {
        rate(first.revenue, last.revenue)
    } else {
        None
    };
    let profit = rate(first.net_income, last.net_income);
    let mut facts = Vec::new();
    if let Some(r) = revenue {
        facts.push(Fact::number("crescimento anual da receita", r, Unit::Percent).key());
    }
    if let Some(p) = profit {
        facts.push(Fact::number("crescimento anual do lucro", p, Unit::Percent).key());
    }
    let mut ends = Vec::new();
    if revenue_counts {
        ends.push((format!("receita {first_year}"), first.revenue));
        ends.push((format!("receita {latest}"), last.revenue));
    }
    ends.push((format!("lucro {first_year}"), first.net_income));
    ends.push((format!("lucro {latest}"), last.net_income));
    facts.extend(
        ends.into_iter()
            .filter_map(|(label, f)| f.value().map(|v| c.money(label, v))),
    );
    let limit = Decimal::new(5, 2);
    let above = |x: Option<Decimal>| x.is_some_and(|v| v > limit);
    if above(revenue) || above(profit) {
        return Outcome::yes_no(true, c.source(), period, facts);
    }
    if revenue.is_some() && profit.is_some() {
        return Outcome::yes_no(false, c.source(), period, facts);
    }
    // Uma das contas não dá taxa (prejuízo numa ponta, banco sem receita): a
    // outra abaixo de 5% não basta para dizer Não.
    Outcome::blank(Reason::NotApplicable, c.source(), period, facts)
}

fn leverage_not_applicable(c: &CompanyData) -> bool {
    matches!(c.template, Some(Template::Bank | Template::Insurer)) || c.holding
}

fn leverage_5y_rule(c: &CompanyData, today: Date) -> Outcome {
    let (latest, years) = match window(c, today) {
        Ok(w) => w,
        Err(blank) => return *blank,
    };
    let period = Period::years(latest - WINDOW + 1, latest);
    if leverage_not_applicable(c) {
        return Outcome::blank(Reason::NotApplicable, c.source(), period, Vec::new());
    }
    let mut facts = year_facts(&years, Unit::Multiple, |y| y.net_debt_to_ebitda);
    let highest = years
        .iter()
        .filter_map(|y| y.net_debt_to_ebitda.value())
        .max();
    if let Some(h) = highest {
        facts.push(Fact::number("maior Dív. líquida/EBITDA", h, Unit::Multiple).key());
    }
    if highest.is_some_and(|h| h >= Decimal::TWO) {
        return Outcome::yes_no(false, c.source(), period, facts);
    }
    if years.len() < WINDOW_LEN {
        facts.push(history_fact(c, years.len()));
        return Outcome::blank(Reason::InsufficientHistory, c.source(), period, facts);
    }
    if let Some((year, gap)) = missing_year(&years, |y| y.net_debt_to_ebitda) {
        facts.push(Fact::year("ano sem o indicador", year).key());
        return Outcome::blank(gap_reason(gap), c.source(), period, facts);
    }
    Outcome::yes_no(true, c.source(), period, facts)
}

fn leverage_latest_rule(c: &CompanyData, today: Date) -> Outcome {
    let (latest, years) = match window(c, today) {
        Ok(w) => w,
        Err(blank) => return *blank,
    };
    let period = Period::years(latest, latest);
    if leverage_not_applicable(c) {
        return Outcome::blank(Reason::NotApplicable, c.source(), period, Vec::new());
    }
    let Some(last) = years.iter().find(|y| y.year == latest) else {
        return Outcome::without_data(c.no_data());
    };
    match last.net_debt_to_ebitda.value() {
        Some(v) => Outcome::yes_no(
            v < Decimal::TWO,
            c.source(),
            period,
            vec![Fact::number("Dív. líquida/EBITDA", v, Unit::Multiple).key()],
        ),
        None => Outcome::blank(
            gap_reason(last.net_debt_to_ebitda.gap().unwrap_or(Gap::NotReported)),
            c.source(),
            period,
            Vec::new(),
        ),
    }
}

fn profit_rule(c: &CompanyData, today: Date) -> Outcome {
    let (latest, years) = match full_window(c, today) {
        Ok(w) => w,
        Err(blank) => return *blank,
    };
    let period = Period::years(latest - WINDOW + 1, latest);
    let mut facts: Vec<Fact> = years
        .iter()
        .filter_map(|y| y.net_income.value().map(|v| c.money(y.year.to_string(), v)))
        .collect();
    if let Some((year, gap)) = missing_year(&years, |y| y.net_income) {
        facts.push(Fact::year("ano sem lucro informado", year).key());
        return Outcome::blank(gap_reason(gap), c.source(), period, facts);
    }
    let positive = years
        .iter()
        .filter(|y| y.net_income.value().is_some_and(|v| v > Decimal::ZERO))
        .count();
    facts.push(Fact::count("anos com lucro (de 5)", positive).key());
    Outcome::yes_no(positive >= 4, c.source(), period, facts)
}

/// Anos completos entre `from` e `today`.
pub fn full_years(from: Date, today: Date) -> i32 {
    let mut years = today.year() - from.year();
    if (u8::from(today.month()), today.day()) < (u8::from(from.month()), from.day()) {
        years -= 1;
    }
    years
}

fn founded_rule(c: &CompanyData, today: Date) -> Outcome {
    if c.filer == Filer::Sec {
        return Outcome::blank(
            Reason::NoFoundingDataUs,
            EvidenceSource::SecRegistry,
            None,
            Vec::new(),
        );
    }
    let source = EvidenceSource::CvmRegistry;
    let Some(since) = c.constituted_on else {
        return Outcome::blank(Reason::NoRegistrationDate, source, None, Vec::new());
    };
    let age = full_years(since, today);
    let facts = vec![
        Fact::date("constituição na CVM", since),
        Fact::number("anos desde a constituição", age.into(), Unit::Years).key(),
    ];
    // A data já vai nos números: sem período (a linha curta seria "29 anos
    // em 01/03/1997").
    if age >= 30 {
        Outcome::yes_no(true, source, None, facts)
    } else {
        Outcome::blank(Reason::YoungRegistration, source, None, facts)
    }
}

fn dividend_rule(c: &CompanyData, today: Date) -> Outcome {
    let source = EvidenceSource::Dividends;
    let (first, last) = (today.year() - WINDOW, today.year() - 1);
    let period = Period::years(first, last);
    let Some(dates) = &c.dividend_dates else {
        return Outcome::blank(Reason::NoDividendData, source, period, Vec::new());
    };
    let paid = (first..=last)
        .filter(|year| dates.iter().any(|d| d.year() == *year))
        .count();
    let mut facts: Vec<Fact> = (first..=last)
        .map(|year| {
            Fact::count(
                year.to_string(),
                dates.iter().filter(|d| d.year() == year).count(),
            )
        })
        .collect();
    facts.push(Fact::count("anos com provento (de 5)", paid).key());
    if paid == WINDOW_LEN {
        return Outcome::yes_no(true, source, period, facts);
    }
    if paid > 0 {
        return Outcome::blank(Reason::MixedDividends, source, period, facts);
    }
    // Nenhum provento no provedor: só diz Não com a DVA da CVM concordando
    // (nada distribuído em nenhum dos 5 exercícios). Buraco no provedor não
    // vira Não.
    let none_distributed = (first..=last).all(|year| {
        c.years
            .iter()
            .find(|y| y.year == year)
            .and_then(|y| y.distributions.value())
            .is_some_and(|v| v.is_zero())
    });
    if none_distributed {
        let label = match c.filer {
            Filer::Cvm => "exercícios sem distribuição na DVA (de 5)",
            Filer::Sec => "exercícios sem dividendo pago no fluxo de caixa da SEC (de 5)",
        };
        facts.push(Fact::count(label, WINDOW_LEN));
        return Outcome::yes_no(false, source, period, facts);
    }
    Outcome::blank(Reason::NoDividendData, source, period, facts)
}

fn control_rule(c: &CompanyData) -> Outcome {
    if c.filer == Filer::Sec {
        return Outcome::blank(
            Reason::NoControlDataUs,
            EvidenceSource::SecRegistry,
            None,
            Vec::new(),
        );
    }
    let source = EvidenceSource::CvmRegistry;
    let Some(control) = c
        .share_control
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Outcome::blank(Reason::NoControlData, source, None, Vec::new());
    };
    let facts = vec![Fact {
        label: "controle acionário".to_owned(),
        value: control.to_owned(),
        unit: Unit::Text,
        key: true,
    }];
    let folded = fold(control);
    if folded.contains("estatal") {
        Outcome::yes_no(false, source, None, facts)
    } else if folded.contains("privad") || folded.contains("estrangeir") {
        Outcome::blank(Reason::PrivateControl, source, None, facts)
    } else {
        Outcome::blank(Reason::NoControlData, source, None, facts)
    }
}

// ---------------------------------------------------------------------------
// FIIs.

pub(super) fn too_old(reference: Date, today: Date, max_days: i64) -> bool {
    (today - reference).whole_days() > max_days
}

/// A fonte dos imóveis: o informe trimestral da CVM ou o 10-K do REIT.
fn property_source(f: &FundData) -> EvidenceSource {
    if f.us {
        EvidenceSource::SecFiling
    } else {
        EvidenceSource::CvmFundQuarterly
    }
}

/// O 10-K sai uma vez por ano: o número de imóveis do REIT vale até ~15 meses.
const MAX_ANNUAL_AGE_DAYS: i64 = 450;

fn vacancy_rule(f: &FundData, today: Date) -> Outcome {
    if f.us {
        return Outcome::blank(
            Reason::NoOccupancyData,
            EvidenceSource::SecFiling,
            None,
            Vec::new(),
        );
    }
    let source = EvidenceSource::CvmFundQuarterly;
    let period = f.vacancy_reference.and_then(Period::day);
    if f.vacancy_reference
        .is_some_and(|r| too_old(r, today, MAX_QUARTERLY_AGE_DAYS))
    {
        return Outcome::blank(Reason::StaleData, source, period, Vec::new());
    }
    match f.vacancy.value() {
        Some(v) => Outcome::yes_no(
            v < Decimal::new(10, 2),
            source,
            period,
            vec![Fact::number("vacância física", v, Unit::Percent).key()],
        ),
        None => {
            let reason = match f.vacancy.gap() {
                Some(Gap::NoRentalProperty) => Reason::NotApplicable,
                Some(Gap::NoQuarterlyReport) | None => Reason::NoCvmData,
                Some(_) => Reason::MissingFigure,
            };
            Outcome::blank(reason, source, period, Vec::new())
        }
    }
}

fn price_to_book_rule(f: &FundData, today: Date) -> Outcome {
    if f.us {
        return Outcome::blank(
            Reason::GaapBookValue,
            EvidenceSource::SecFiling,
            None,
            Vec::new(),
        );
    }
    let source = EvidenceSource::CvmFundMonthly;
    let Some((day, close)) = f
        .close
        .filter(|(day, close)| !too_old(*day, today, MAX_CLOSE_AGE_DAYS) && *close > Decimal::ZERO)
    else {
        return Outcome::blank(Reason::NoQuote, source, None, Vec::new());
    };
    let period = Period::day(day);
    if f.nav_reference
        .is_none_or(|r| too_old(r, today, MAX_MONTHLY_AGE_DAYS))
    {
        return Outcome::blank(Reason::StaleData, source, period, Vec::new());
    }
    let Some(nav) = f.nav_per_share.value().filter(|v| *v > Decimal::ZERO) else {
        return Outcome::blank(Reason::MissingFigure, source, period, Vec::new());
    };
    let ratio = (close / nav).round_dp(4);
    let mut facts = vec![
        Fact::number("P/VP", ratio, Unit::Multiple).key(),
        Fact::number("fechamento", close, Unit::Brl),
        Fact::number("valor patrimonial por cota", nav.round_dp(2), Unit::Brl),
    ];
    if let Some(r) = f.nav_reference {
        facts.push(Fact::date("informe mensal de", r));
    }
    Outcome::yes_no(ratio < Decimal::ONE, source, period, facts)
}

fn liquidity_rule(f: &FundData) -> Outcome {
    let source = if f.us {
        EvidenceSource::UsTrading
    } else {
        EvidenceSource::B3Trading
    };
    match f.liquidity_30.value() {
        Some(v) => Outcome::yes_no(
            v > Decimal::from(1_000_000),
            source,
            None,
            vec![Fact::number("volume médio diário (30 pregões)", v.round_dp(0), Unit::Brl).key()],
        ),
        None => Outcome::blank(Reason::NoTradedValue, source, None, Vec::new()),
    }
}

/// Os imóveis do informe, se ele não é velho demais.
fn fresh_properties(f: &FundData, today: Date) -> Result<PropertyReport, Box<Outcome>> {
    let source = property_source(f);
    let Some(report) = f.properties else {
        return Err(Box::new(Outcome::blank(
            if f.us {
                Reason::NoSecData
            } else {
                Reason::NoCvmData
            },
            source,
            None,
            Vec::new(),
        )));
    };
    let max_age = if f.us {
        MAX_ANNUAL_AGE_DAYS
    } else {
        MAX_QUARTERLY_AGE_DAYS
    };
    if too_old(report.reference, today, max_age) {
        return Err(Box::new(Outcome::blank(
            Reason::StaleData,
            source,
            Period::day(report.reference),
            Vec::new(),
        )));
    }
    Ok(report)
}

fn property_count_fact(count: u32) -> Fact {
    Fact::count(
        "imóveis no informe",
        usize::try_from(count).unwrap_or(usize::MAX),
    )
}

fn properties_rule(f: &FundData, today: Date) -> Outcome {
    let report = match fresh_properties(f, today) {
        Ok(r) => r,
        Err(blank) => return *blank,
    };
    Outcome::yes_no(
        report.count > 5,
        property_source(f),
        Period::day(report.reference),
        vec![property_count_fact(report.count).key()],
    )
}

/// A parte da receita a partir da qual um imóvel é "quase toda a receita".
pub const DEPENDENCE_SHARE: Decimal = Decimal::from_parts(9, 0, 0, false, 1);

fn dependence_rule(f: &FundData, today: Date) -> Outcome {
    let source = property_source(f);
    let report = match fresh_properties(f, today) {
        Ok(r) => r,
        Err(blank) => return *blank,
    };
    let period = Period::day(report.reference);
    if report.count == 0 {
        return Outcome::blank(
            Reason::NotApplicable,
            source,
            period,
            vec![property_count_fact(0)],
        );
    }
    let mut facts = vec![property_count_fact(report.count).key()];
    if let Some(share) = report.top_revenue_share {
        facts.push(Fact::number("maior parte da receita num imóvel", share, Unit::Percent).key());
    }
    let dependent = report.count == 1
        || report
            .top_revenue_share
            .is_some_and(|s| s >= DEPENDENCE_SHARE);
    if dependent {
        Outcome::yes_no(false, source, period, facts)
    } else {
        Outcome::blank(Reason::NoTenantData, source, period, facts)
    }
}

/// Quantos meses a janela de proventos olha.
pub const INCOME_MONTHS: i32 = 48;
/// Meses com provento (de 48) para o Sim do fundo que paga todo mês.
pub const INCOME_MONTHS_YES: usize = 44;
/// Até isto de meses com provento (de 48), o Não (um ano inteiro de buracos).
pub const INCOME_MONTHS_NO: usize = 36;

/// O primeiro dia do mês `months` meses antes do mês de `day`.
fn month_start_before(day: Date, months: i32) -> Date {
    let index = day.year() * 12 + i32::from(u8::from(day.month())) - 1 - months;
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
    let month =
        time::Month::try_from(u8::try_from(month).unwrap_or(1)).unwrap_or(time::Month::January);
    Date::from_calendar_date(year, month, 1).unwrap_or(day)
}

fn income_rule(f: &FundData, today: Date) -> Outcome {
    let source = EvidenceSource::Dividends;
    let start = month_start_before(today, INCOME_MONTHS);
    let end = month_start_before(today, 0);
    let period = Some(Period {
        from: iso(start),
        to: iso(end.previous_day().unwrap_or(end)),
    });
    let Some(dates) = &f.dividend_dates else {
        return Outcome::blank(Reason::NoDividendData, source, period, Vec::new());
    };
    let month_of = |d: &Date| d.year() * 12 + i32::from(u8::from(d.month()));
    let first_month = month_of(&start);
    let months: std::collections::BTreeSet<i32> = dates
        .iter()
        .filter(|d| (start..end).contains(*d))
        .map(month_of)
        .collect();
    let mut facts = vec![Fact::count("meses com provento (de 48)", months.len()).key()];
    // O histórico começa depois do começo da janela (mais de dois meses):
    // menos de 4 anos pagando.
    let first = dates.iter().min().copied();
    if let Some(d) = first {
        facts.push(Fact::date("primeiro provento no histórico", d));
    }
    if first.is_none_or(|d| d > start + time::Duration::days(62)) {
        return Outcome::yes_no(false, source, period, facts);
    }
    // Cada bloco de 12 meses da janela: quantos meses pagaram.
    let blocks: Vec<usize> = (0..4)
        .map(|b| {
            let from = first_month + b * 12;
            months
                .iter()
                .filter(|m| (from..from + 12).contains(*m))
                .count()
        })
        .collect();
    let monthly = blocks.iter().any(|n| *n >= 6);
    if monthly {
        let paid = months.len();
        if paid >= INCOME_MONTHS_YES {
            return Outcome::yes_no(true, source, period, facts);
        }
        if paid <= INCOME_MONTHS_NO {
            return Outcome::yes_no(false, source, period, facts);
        }
        return Outcome::blank(Reason::MixedDividends, source, period, facts);
    }
    // Fundo que não paga todo mês (semestral, anual): um provento em cada ano.
    let years = blocks.iter().filter(|n| **n > 0).count();
    facts.push(Fact::count("anos com provento (de 4)", years).key());
    match years {
        4 => Outcome::yes_no(true, source, period, facts),
        3 => Outcome::blank(Reason::MixedDividends, source, period, facts),
        _ => Outcome::yes_no(false, source, period, facts),
    }
}

/// Quantos fundos do mesmo tipo, com DY, a comparação pede.
pub const MIN_TYPE_GROUP: usize = 10;

/// A mediana (a média dos dois do meio, com quantidade par).
pub fn median(values: &[Decimal]) -> Option<Decimal> {
    let mut sorted = values.to_vec();
    sorted.sort();
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => sorted.get(n / 2).copied(),
        _ => Some((sorted[n / 2 - 1] + sorted[n / 2]) / Decimal::TWO),
    }
}

fn yield_rule(f: &FundData) -> Outcome {
    let source = EvidenceSource::FundTypes;
    if f.us {
        return Outcome::blank(Reason::NoUsUniverse, source, None, Vec::new());
    }
    let Some(t) = &f.type_yield else {
        return Outcome::blank(Reason::NoFundType, source, None, Vec::new());
    };
    let Some(dy) = t.dividend_yield else {
        return Outcome::blank(Reason::NoDividendData, source, None, Vec::new());
    };
    let mut facts = vec![
        Fact::number("DY de 12 meses", dy.round_dp(6), Unit::Percent).key(),
        Fact::count(
            format!("FIIs de {} com DY", t.fund_type.to_lowercase()),
            t.group.len(),
        ),
    ];
    if t.group.len() < MIN_TYPE_GROUP {
        return Outcome::blank(Reason::SmallGroup, source, None, facts);
    }
    let Some(mid) = median(&t.group) else {
        return Outcome::blank(Reason::SmallGroup, source, None, facts);
    };
    facts.insert(
        1,
        Fact::number(
            format!("mediana dos FIIs de {}", t.fund_type.to_lowercase()),
            mid.round_dp(6),
            Unit::Percent,
        )
        .key(),
    );
    Outcome::yes_no(dy >= mid, source, None, facts)
}
