//! A cesta pelos seus critérios (proposta § 4.3, `docs/estrategias.md`):
//! a **parte calculável** da nota de qualquer ativo, dentro ou fora da
//! carteira, e a regra que escolhe os membros da cesta de uma classe.
//!
//! ```text
//! fora da régua   regra sem resposta por motivo ESTRUTURAL (não se aplica ao
//!                 ativo, ou não tem como responder ali): sai do numerador e do
//!                 denominador
//! S   = sins − nãos                       a parte calculável da nota
//! P⁺  = regras que podem dizer Sim;       P⁻ = regras que podem dizer Não
//! aderência = (S + P⁻) ÷ (P⁺ + P⁻)        de 0 a 1
//! cobertura = respondidas ÷ regras na régua
//! nota completa possível = [S − r, S + r], r = perguntas ainda sem resposta
//! ```
//!
//! A medida é função só das respostas do cache (por símbolo, iguais para
//! todo mundo) e das perguntas da pessoa ligadas a uma regra: o mesmo ativo
//! tem a mesma aderência dentro e fora da carteira. A ordem usa a parte
//! calculável para todos; a nota completa de quem está na carteira só veta
//! (negativa fica fora).
//!
//! Regra pura: sem banco, sem rede. Nada aqui é "o melhor": é a régua da
//! pessoa aplicada ao dado público, para ela estudar.

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::HashMap;

use rust_decimal::Decimal;
use serde::Serialize;

use super::payer::Payer;
use crate::domain::auto_answers::{AutoRule, Reason};

/// Cobertura mínima para entrar na cesta (metade das regras na régua).
pub const MIN_COVERAGE: Decimal = Decimal::from_parts(5, 0, 0, false, 1);
/// Respostas mínimas para entrar na cesta.
pub const MIN_ANSWERED: u32 = 3;
/// Com menos membros que isto, a cesta da classe sai incompleta.
pub const MIN_MEMBERS: usize = 3;
/// O padrão e os limites do tamanho da cesta por classe.
pub const DEFAULT_BASKET_SIZE: u8 = 5;
pub const BASKET_SIZE_RANGE: (u8, u8) = (3, 10);
/// O padrão e os limites de membros por subsetor (ações) ou por tipo e
/// segmento (FIIs).
pub const DEFAULT_MAX_PER_SEGMENT: u8 = 2;
pub const MAX_PER_SEGMENT_RANGE: (u8, u8) = (1, 10);
/// A liquidez mínima padrão: R$ 1 milhão por dia, o limiar que as perguntas
/// de FII e de ETF do Prumo já usam.
pub const DEFAULT_MIN_LIQUIDITY: Decimal = Decimal::from_parts(1_000_000, 0, 0, false, 0);

// ---------------------------------------------------------------- a régua --

/// Se o motivo de uma regra sem resposta é **estrutural**: a regra não se
/// aplica àquele ativo ou não tem como responder ali. Estrutural sai da régua;
/// o resto é falta de dado e fica na régua, valendo zero. O `match` é
/// exaustivo: motivo novo não compila sem a classificação.
pub fn structural(reason: Reason) -> bool {
    match reason {
        Reason::NotApplicable
        | Reason::YoungRegistration
        | Reason::PrivateControl
        | Reason::NoTenantData
        | Reason::WrongKind
        | Reason::NotListedOnB3
        | Reason::NoFoundingDataUs
        | Reason::NoControlDataUs
        | Reason::NoOccupancyData
        | Reason::GaapBookValue
        | Reason::NoUsUniverse
        | Reason::NotAnEtf
        | Reason::IndexNotOpen
        | Reason::NotAnIndexFund
        | Reason::NoOpenData
        | Reason::FeederFund
        | Reason::SecDisabled => true,
        Reason::NoCvmData
        | Reason::Pending
        | Reason::InsufficientHistory
        | Reason::StaleData
        | Reason::MissingFigure
        | Reason::NoRegistrationDate
        | Reason::NoControlData
        | Reason::MixedDividends
        | Reason::NoDividendData
        | Reason::NoQuote
        | Reason::NoTradedValue
        | Reason::NoFundType
        | Reason::SmallGroup
        | Reason::NoSecData
        | Reason::EtfDataPending
        | Reason::ConfidentialPortfolio
        | Reason::NoLedgerData
        | Reason::EstimateNearThreshold
        | Reason::UnadjustedPrice => false,
    }
}

/// O que uma regra pode responder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polarity {
    pub can_yes: bool,
    pub can_no: bool,
}

/// Cada regra pode dizer Sim e Não, exceto três: `founded_30_years` (só Sim),
/// `state_control` e `single_property_dependence` (só Não).
pub fn polarity(rule: AutoRule) -> Polarity {
    match rule {
        AutoRule::Founded30Years => Polarity {
            can_yes: true,
            can_no: false,
        },
        AutoRule::StateControl | AutoRule::SinglePropertyDependence => Polarity {
            can_yes: false,
            can_no: true,
        },
        _ => Polarity {
            can_yes: true,
            can_no: true,
        },
    }
}

/// Onde uma resposta cai na régua.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Yes,
    No,
    /// Na régua, sem dado: vale zero.
    NoData,
    /// Fora da régua (motivo estrutural).
    OutOfScale,
}

/// A resposta do cache numa pergunta ligada: Sim, Não, ou sem resposta com o
/// motivo (sem motivo conta como falta de dado).
pub fn placement(answer: Option<bool>, reason: Option<Reason>) -> Placement {
    match (answer, reason) {
        (Some(true), _) => Placement::Yes,
        (Some(false), _) => Placement::No,
        (None, Some(r)) if structural(r) => Placement::OutOfScale,
        (None, _) => Placement::NoData,
    }
}

/// A parte calculável de um ativo: as perguntas da pessoa ligadas a uma
/// regra, cada uma contada uma vez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PartialScore {
    pub yes: u32,
    pub no: u32,
    pub no_data: u32,
    pub out_of_scale: u32,
    /// `P⁺`: regras na régua que podem dizer Sim.
    pub can_yes: u32,
    /// `P⁻`: regras na régua que podem dizer Não.
    pub can_no: u32,
}

impl PartialScore {
    /// A medida de uma lista de (regra, resposta, motivo).
    pub fn measure(
        items: impl IntoIterator<Item = (AutoRule, Option<bool>, Option<Reason>)>,
    ) -> Self {
        let mut out = Self::default();
        for (rule, answer, reason) in items {
            out.add(rule, answer, reason);
        }
        out
    }

    /// Soma uma pergunta ligada. Uma resposta que a polaridade não previa
    /// (dado que surpreende) conta como possível: a aderência fica entre 0
    /// e 1 sempre.
    pub fn add(&mut self, rule: AutoRule, answer: Option<bool>, reason: Option<Reason>) {
        let place = placement(answer, reason);
        if place == Placement::OutOfScale {
            self.out_of_scale += 1;
            return;
        }
        let p = polarity(rule);
        match place {
            Placement::Yes => self.yes += 1,
            Placement::No => self.no += 1,
            _ => self.no_data += 1,
        }
        self.can_yes += u32::from(p.can_yes || place == Placement::Yes);
        self.can_no += u32::from(p.can_no || place == Placement::No);
    }

    /// `S = sins − nãos`.
    pub fn net(&self) -> i32 {
        i32::try_from(self.yes).unwrap_or(i32::MAX) - i32::try_from(self.no).unwrap_or(i32::MAX)
    }

    /// As regras na régua (respondidas ou sem dado).
    pub fn rules(&self) -> u32 {
        self.yes + self.no + self.no_data
    }

    pub fn answered(&self) -> u32 {
        self.yes + self.no
    }

    /// `(S + P⁻) ÷ (P⁺ + P⁻)`, de 0 a 1; `None` sem regra na régua.
    pub fn adherence(&self) -> Option<Decimal> {
        let denominator = self.can_yes + self.can_no;
        if denominator == 0 {
            return None;
        }
        let numerator = i64::from(self.net()) + i64::from(self.can_no);
        Some(Decimal::from(numerator) / Decimal::from(denominator))
    }

    /// Respondidas ÷ regras na régua; `None` sem regra na régua.
    pub fn coverage(&self) -> Option<Decimal> {
        let rules = self.rules();
        (rules > 0).then(|| Decimal::from(self.answered()) / Decimal::from(rules))
    }

    /// Dado bastante para a cesta: cobertura de pelo menos 50% e 3 respostas.
    pub fn sufficient(&self) -> bool {
        self.answered() >= MIN_ANSWERED && self.coverage().is_some_and(|c| c >= MIN_COVERAGE)
    }

    /// A nota completa possível com `unanswered` perguntas do questionário
    /// ainda sem resposta: `[S − r, S + r]`.
    pub fn full_range(&self, unanswered: u32) -> (i32, i32) {
        let r = i32::try_from(unanswered).unwrap_or(i32::MAX);
        (self.net().saturating_sub(r), self.net().saturating_add(r))
    }
}

// ------------------------------------------------------------- a seleção --

/// Os números que a pessoa ajusta no cabeçalho da cesta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// `K`: até quantos membros por classe (3 a 10).
    pub basket_size: u8,
    /// Liquidez média diária mínima, em reais (zero desliga).
    pub min_liquidity: Decimal,
    /// No máximo quantos por subsetor (ações) ou por tipo e segmento (FIIs).
    pub max_per_segment: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            basket_size: DEFAULT_BASKET_SIZE,
            min_liquidity: DEFAULT_MIN_LIQUIDITY,
            max_per_segment: DEFAULT_MAX_PER_SEGMENT,
        }
    }
}

/// O teto de preço de quem está na carteira (só quando a pessoa escolheu um).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CeilingCheck {
    /// Sem teto, ou o preço está abaixo dele.
    #[default]
    Clear,
    Above,
    Unavailable,
}

/// Um candidato da classe: da carteira ou do universo.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub symbol: String,
    pub in_portfolio: bool,
    pub score: PartialScore,
    /// A nota completa (só de quem está na carteira e foi avaliado).
    pub full_score: Option<i32>,
    pub ceiling: CeilingCheck,
    /// Tem fechamento nos últimos 10 dias.
    pub has_price: bool,
    /// Liquidez média diária de 30 pregões, em reais; `None` sem o dado (não
    /// tira o ativo; vai para o fim no desempate).
    pub liquidity: Option<Decimal>,
    pub judicial_recovery: bool,
    /// Se paga proventos ([`payer`]); só pesa em objetivo de renda.
    pub payer: Payer,
    /// O emissor: no máximo um papel de cada (B3: os quatro primeiros
    /// caracteres do ticker; ETF sem índice reconhecido: a gestora; EUA: o
    /// CIK da SEC).
    pub issuer: String,
    /// O índice que o ETF segue, quando reconhecido: no máximo um ETF por
    /// índice (`None` no resto).
    pub index: Option<String>,
    /// O subsetor (ações) ou o tipo e segmento (FIIs); `None`: sem teto.
    pub segment: Option<String>,
}

/// Por que um candidato fica fora da cesta (a tabela mostra, não esconde).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Excluded {
    /// Nenhuma regra na régua.
    NoCalculableScore,
    /// Cobertura abaixo de 50% ou menos de 3 respostas.
    InsufficientData,
    /// `S < 0`.
    NegativeCalculableScore,
    /// Na carteira, com a nota completa negativa.
    NegativeFullScore,
    /// Na carteira, acima do teto que a pessoa escolheu.
    AboveCeiling,
    /// Na carteira, com o método de teto escolhido sem valor.
    CeilingUnavailable,
    /// Sem fechamento nos últimos 10 dias.
    NoPrice,
    /// Liquidez abaixo do mínimo da pessoa.
    LowLiquidity,
    /// Empresa em recuperação judicial.
    JudicialRecovery,
    /// Objetivo de renda: não pagou nos 12 meses (ou nunca pagou).
    Stopped,
    /// Objetivo de renda: paga há menos de 12 meses.
    InsufficientHistory,
    /// Objetivo de renda: sem dado de provento para dizer se paga (ainda não
    /// lido, sem fonte, fontes discordando com zero).
    NoIncomeData,
}

impl Excluded {
    pub const ALL: [Excluded; 12] = [
        Excluded::NoCalculableScore,
        Excluded::InsufficientData,
        Excluded::NegativeCalculableScore,
        Excluded::NegativeFullScore,
        Excluded::AboveCeiling,
        Excluded::CeilingUnavailable,
        Excluded::NoPrice,
        Excluded::LowLiquidity,
        Excluded::JudicialRecovery,
        Excluded::Stopped,
        Excluded::InsufficientHistory,
        Excluded::NoIncomeData,
    ];

    /// O motivo pelo código (`code`); `None` se não é um motivo.
    pub fn parse(code: &str) -> Option<Excluded> {
        Excluded::ALL.into_iter().find(|e| e.code() == code)
    }

    pub fn code(self) -> &'static str {
        match self {
            Excluded::NoCalculableScore => "no_calculable_score",
            Excluded::InsufficientData => "insufficient_data",
            Excluded::NegativeCalculableScore => "negative_calculable_score",
            Excluded::NegativeFullScore => "negative_full_score",
            Excluded::AboveCeiling => "above_ceiling",
            Excluded::CeilingUnavailable => "ceiling_unavailable",
            Excluded::NoPrice => "no_price",
            Excluded::LowLiquidity => "low_liquidity",
            Excluded::JudicialRecovery => "judicial_recovery",
            Excluded::Stopped => "stopped",
            Excluded::InsufficientHistory => "insufficient_history",
            Excluded::NoIncomeData => "no_income_data",
        }
    }
}

/// O motivo de renda que tira da cesta de um objetivo de renda: só `Pays`
/// fica (o FII novo, `Young`, sai pelo histórico curto).
fn income_exclusion(payer: Payer) -> Option<Excluded> {
    match payer {
        Payer::Pays => None,
        Payer::Young => Some(Excluded::InsufficientHistory),
        Payer::Stopped | Payer::NeverPaid => Some(Excluded::Stopped),
        Payer::Unknown => Some(Excluded::NoIncomeData),
    }
}

/// Se o candidato pode entrar, ou o primeiro motivo que o tira.
pub fn eligibility(
    candidate: &Candidate,
    settings: &Settings,
    income_objective: bool,
) -> Result<(), Excluded> {
    let score = &candidate.score;
    if score.rules() == 0 {
        return Err(Excluded::NoCalculableScore);
    }
    if !score.sufficient() {
        return Err(Excluded::InsufficientData);
    }
    if score.net() < 0 {
        return Err(Excluded::NegativeCalculableScore);
    }
    if candidate.in_portfolio && candidate.full_score.is_some_and(|s| s < 0) {
        return Err(Excluded::NegativeFullScore);
    }
    if candidate.in_portfolio {
        match candidate.ceiling {
            CeilingCheck::Above => return Err(Excluded::AboveCeiling),
            CeilingCheck::Unavailable => return Err(Excluded::CeilingUnavailable),
            CeilingCheck::Clear => {}
        }
    }
    if !candidate.has_price {
        return Err(Excluded::NoPrice);
    }
    if candidate
        .liquidity
        .is_some_and(|l| l < settings.min_liquidity)
    {
        return Err(Excluded::LowLiquidity);
    }
    if candidate.judicial_recovery {
        return Err(Excluded::JudicialRecovery);
    }
    match income_exclusion(candidate.payer) {
        Some(reason) if income_objective => Err(reason),
        _ => Ok(()),
    }
}

/// A ordem fixa e visível: aderência ↓; cobertura ↓; quem está na carteira
/// antes; liquidez ↓ (sem dado no fim); ticker ↑.
pub fn order(a: &Candidate, b: &Candidate) -> Ordering {
    let zero = Decimal::ZERO;
    b.score
        .adherence()
        .unwrap_or(zero)
        .cmp(&a.score.adherence().unwrap_or(zero))
        .then_with(|| {
            b.score
                .coverage()
                .unwrap_or(zero)
                .cmp(&a.score.coverage().unwrap_or(zero))
        })
        .then_with(|| b.in_portfolio.cmp(&a.in_portfolio))
        .then_with(|| match (a.liquidity, b.liquidity) {
            (Some(x), Some(y)) => y.cmp(&x),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        })
        .then_with(|| a.symbol.cmp(&b.symbol))
}

/// Por que um candidato elegível ficou fora: a diversificação mínima.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Skipped {
    /// Outro papel do mesmo emissor já entrou.
    SameIssuer { same_issuer_as: String },
    /// Outro ETF do mesmo índice já entrou.
    SameIndex { same_index_as: String },
    /// O subsetor ou segmento já tem o máximo.
    SegmentFull { segment: String },
}

/// Onde cada candidato ficou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Na cesta, na posição dada (1, 2, …) da caminhada pela ordem.
    Selected {
        rank: u32,
    },
    /// Elegível, pulado pela diversificação.
    Skipped(Skipped),
    /// Elegível, depois que a cesta encheu.
    Beyond,
    Excluded(Excluded),
}

/// A cesta de uma classe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Basket {
    /// Alinhado com os candidatos de entrada.
    pub statuses: Vec<Status>,
    /// Os membros (índices na entrada), na ordem da caminhada.
    pub members: Vec<usize>,
    /// Menos de 3 membros.
    pub incomplete: bool,
}

/// Escolhe a cesta: tira os inelegíveis (cada um com o motivo), anda pela
/// ordem fixa com no máximo um papel por emissor, um ETF por índice e
/// `max_per_segment` por segmento, e para em `basket_size`. Determinística, e não depende da ordem
/// de entrada (os símbolos são únicos).
pub fn select(candidates: &[Candidate], settings: &Settings, income_objective: bool) -> Basket {
    let mut statuses: Vec<Status> = vec![Status::Beyond; candidates.len()];
    let mut eligible: Vec<usize> = Vec::new();
    for (i, c) in candidates.iter().enumerate() {
        match eligibility(c, settings, income_objective) {
            Ok(()) => eligible.push(i),
            Err(reason) => statuses[i] = Status::Excluded(reason),
        }
    }
    eligible.sort_by(|a, b| order(&candidates[*a], &candidates[*b]));
    let size = usize::from(settings.basket_size);
    let mut members: Vec<usize> = Vec::new();
    let mut issuers: HashMap<&str, &str> = HashMap::new();
    let mut indexes: HashMap<&str, &str> = HashMap::new();
    let mut segments: HashMap<&str, u8> = HashMap::new();
    for i in eligible {
        if members.len() >= size {
            break;
        }
        let c = &candidates[i];
        if let Some(first) = c.index.as_deref().and_then(|x| indexes.get(x)) {
            statuses[i] = Status::Skipped(Skipped::SameIndex {
                same_index_as: (*first).to_owned(),
            });
            continue;
        }
        if let Some(first) = issuers.get(c.issuer.as_str()) {
            statuses[i] = Status::Skipped(Skipped::SameIssuer {
                same_issuer_as: (*first).to_owned(),
            });
            continue;
        }
        if let Some(segment) = &c.segment {
            let used = segments.get(segment.as_str()).copied().unwrap_or(0);
            if used >= settings.max_per_segment {
                statuses[i] = Status::Skipped(Skipped::SegmentFull {
                    segment: segment.clone(),
                });
                continue;
            }
            segments.insert(segment.as_str(), used + 1);
        }
        issuers.insert(c.issuer.as_str(), c.symbol.as_str());
        if let Some(index) = c.index.as_deref() {
            indexes.insert(index, c.symbol.as_str());
        }
        members.push(i);
        statuses[i] = Status::Selected {
            rank: u32::try_from(members.len()).unwrap_or(u32::MAX),
        };
    }
    Basket {
        incomplete: members.len() < MIN_MEMBERS,
        statuses,
        members,
    }
}

/// A ordem da regra na régua inteira da classe: os membros pela posição na
/// caminhada; depois os elegíveis que sobraram quando a cesta encheu
/// (`Beyond`), os pulados e os de fora, cada grupo pela ordem fixa
/// ([`order`]). Devolve a posição (0, 1, …) de cada candidato, na ordem de
/// entrada (a de `basket.statuses`).
pub fn rule_positions<C: Borrow<Candidate>>(candidates: &[C], basket: &Basket) -> Vec<usize> {
    let group = |i: usize| match &basket.statuses[i] {
        Status::Selected { rank } => (0, *rank),
        Status::Beyond => (1, 0),
        Status::Skipped(_) => (2, 0),
        Status::Excluded(_) => (3, 0),
    };
    let mut walk: Vec<usize> = (0..candidates.len()).collect();
    walk.sort_by(|a, b| {
        group(*a)
            .cmp(&group(*b))
            .then_with(|| order(candidates[*a].borrow(), candidates[*b].borrow()))
    });
    let mut positions = vec![0; candidates.len()];
    for (position, i) in walk.into_iter().enumerate() {
        positions[i] = position;
    }
    positions
}

/// O emissor de um papel da B3: os quatro primeiros caracteres do ticker (ON,
/// PN e unit da mesma companhia não entram juntos).
pub fn b3_issuer(symbol: &str) -> String {
    symbol.chars().take(4).collect::<String>().to_uppercase()
}

#[cfg(test)]
mod tests;
