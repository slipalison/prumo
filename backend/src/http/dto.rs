//! O JSON da API: o que entra e o que sai.
//!
//! Dinheiro sai como número JSON (o navegador soma e formata) e entra como
//! número convertido pela representação decimal — `0.1` vira `0.1` exato, não
//! o `0.1000000000000000055…` do ponto flutuante.

use super::auto_answers::{AutoAnswerDto, AutoChangeDto};
use crate::domain::auto_answers::AutoRule;
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::income::PlanIncomeDto;
use super::price_references::PriceReferenceDto;
use super::profit::ProfitDto;
use super::references::{source_name, CeilingDto, CeilingRequest};
use crate::domain::allocation::{ClassOutcome, Notice, PartReason, Plan};
use crate::domain::analysis::references::ReferenceGap;
use crate::domain::asset_class::{AssetClass, Checklist};
use crate::domain::ceiling::{Ceiling, CeilingMethod};
use crate::domain::ledger::Performance;
use crate::domain::portfolio::PortfolioId;
use crate::domain::scoring::ScoreSource;
use crate::domain::tax_book::TaxInstrument;
use crate::service::{AssetPart, AssetView, ClassView, PortfolioView};
use crate::store::{Contribution, ContributionItem, Question};

pub(crate) mod decimal_out {
    use rust_decimal::prelude::ToPrimitive;
    use rust_decimal::Decimal;
    use serde::Serializer;

    pub fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(value.to_f64().unwrap_or(0.0))
    }

    pub mod option {
        use super::{Decimal, Serializer};

        pub fn serialize<S: Serializer>(
            value: &Option<Decimal>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            match value {
                Some(v) => super::serialize(v, serializer),
                None => serializer.serialize_none(),
            }
        }
    }
}

/// Número JSON (ou texto numérico) → `Decimal` exato.
fn parse_number(value: serde_json::Value) -> Result<Decimal, String> {
    let text = match value {
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => s,
        other => return Err(format!("esperado numero, veio {other}")),
    };
    Decimal::from_str(text.trim())
        .or_else(|_| Decimal::from_scientific(text.trim()))
        .map_err(|_| format!("numero invalido: {text}"))
}

pub fn decimal<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
    parse_number(serde_json::Value::deserialize(deserializer)?).map_err(serde::de::Error::custom)
}

pub fn optional_decimal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Decimal>, D::Error> {
    match Option::<serde_json::Value>::deserialize(deserializer)? {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => parse_number(value)
            .map(Some)
            .map_err(serde::de::Error::custom),
    }
}

/// Três estados: ausente (`None`), `null` (`Some(None)`) e valor (`Some(Some)`).
pub fn patch_decimal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<Decimal>>, D::Error> {
    optional_decimal(deserializer).map(Some)
}

/// Três estados para qualquer valor: ausente, `null` e valor.
pub fn patch_value<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(deserializer).map(Some)
}

pub fn patch_i64<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<i64>>, D::Error> {
    Option::<i64>::deserialize(deserializer).map(Some)
}

// ---------------------------------------------------------------- entrada --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalsRequest {
    pub targets: HashMap<AssetClass, serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAssetRequest {
    pub asset_class: AssetClass,
    #[serde(default)]
    pub symbol: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub quantity: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub amount: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub manual_price: Option<Decimal>,
    #[serde(default)]
    pub score_override: Option<i64>,
    #[serde(default)]
    pub listed_on_b3: Option<bool>,
    /// Título do Tesouro Direto: `symbol` é a chave do título (`TD-IPCA-20350515`,
    /// a que `GET /symbols` devolve).
    #[serde(default)]
    pub treasury: Option<bool>,
    /// O teto de preço (`docs/api.md` § Teto de preço). Ausente ou `null` =
    /// sem teto: ativo novo nasce sem teto, a não ser que a pessoa escolha um.
    #[serde(default)]
    pub ceiling: Option<CeilingRequest>,
    /// Preço médio de entrada, em reais (por unidade). Sem ele, o saldo
    /// inicial fica de custo desconhecido.
    #[serde(default, deserialize_with = "optional_decimal")]
    pub average_price: Option<Decimal>,
    /// Renda fixa por valor: quanto foi aplicado.
    #[serde(default, deserialize_with = "optional_decimal")]
    pub invested: Option<Decimal>,
    /// Levar as respostas de estudo do símbolo para o ativo (padrão: não).
    #[serde(default)]
    pub bring_study_answers: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateAssetRequest {
    #[serde(default, deserialize_with = "optional_decimal")]
    pub quantity: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub amount: Option<Decimal>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "patch_decimal")]
    pub manual_price: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "patch_i64")]
    pub score_override: Option<Option<i64>>,
    #[serde(default)]
    pub answers: Option<HashMap<Uuid, Option<bool>>>,
    #[serde(default)]
    pub listed_on_b3: Option<bool>,
    /// A escolha do teto: ausente fica como está, `null` tira o teto,
    /// `{"method": "graham"}` ou `{"method": "manual", "value": 30.5}`.
    #[serde(default, deserialize_with = "patch_value")]
    pub ceiling: Option<Option<CeilingRequest>>,
    /// Instrumento fiscal; `null` volta ao padrão.
    #[serde(default, deserialize_with = "patch_value")]
    pub tax_instrument: Option<Option<TaxInstrument>>,
    /// O questionário ("Trocar tipo": `stocks`, `real_estate`, `etf_broad`,
    /// `etf_sector`, `etf_fixed_income`, `etf_crypto`); `null` volta ao padrão
    /// do Prumo. As respostas de antes ficam guardadas.
    #[serde(default, deserialize_with = "patch_value")]
    pub questionnaire: Option<Option<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionRequest {
    pub prompt: String,
}

/// `PATCH /checklist-questions/{id}`: o texto e/ou a regra. `auto_rule`
/// ausente fica como está; `null` tira a regra ("só você responde").
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionPatchRequest {
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default, deserialize_with = "patch_value")]
    pub auto_rule: Option<Option<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanRequest {
    #[serde(deserialize_with = "decimal")]
    pub amount: Decimal,
    /// A estratégia (`docs/estrategias.md`); ausente = pela meta da carteira,
    /// o plano de sempre.
    #[serde(default)]
    pub strategy: Option<super::strategy::StrategyRequest>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContributionItemRequest {
    pub asset_id: Uuid,
    #[serde(deserialize_with = "decimal")]
    pub quantity: Decimal,
    #[serde(deserialize_with = "decimal")]
    pub unit_price: Decimal,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContributionRequest {
    #[serde(deserialize_with = "decimal")]
    pub amount: Decimal,
    /// Quanto do aporte veio do caixa (ver `GET /cash`). Ausente = nada: o
    /// aporte inteiro é dinheiro de fora.
    #[serde(default, deserialize_with = "optional_decimal")]
    pub cash_used: Option<Decimal>,
    pub items: Vec<ContributionItemRequest>,
    /// A estratégia escolhida no Aportar; o servidor calcula o antes e o
    /// depois e grava junto.
    #[serde(default)]
    pub strategy: Option<super::strategy::StrategyRequest>,
}

#[derive(Debug, Deserialize)]
pub struct SymbolQuery {
    pub query: String,
}

// ------------------------------------------------------------------ saída --

#[derive(Debug, Serialize)]
pub struct InfoResponse {
    pub version: String,
    pub commit: String,
}

#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub email: String,
}

#[derive(Debug, Serialize)]
pub struct QuestionDto {
    pub id: Uuid,
    pub position: i32,
    pub prompt: String,
    /// A regra que responde sozinha (`GET /auto-rules`); `null`: só a pessoa.
    pub auto_rule: Option<&'static str>,
}

impl From<&Question> for QuestionDto {
    fn from(q: &Question) -> Self {
        Self {
            id: q.id,
            position: q.position,
            prompt: q.prompt.clone(),
            auto_rule: q.auto_rule.map(AutoRule::code),
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ClassDto {
    pub asset_class: AssetClass,
    #[serde(with = "decimal_out")]
    pub target_percent: Decimal,
    #[serde(with = "decimal_out")]
    pub current_value: Decimal,
    #[serde(with = "decimal_out")]
    pub current_percent: Decimal,
    pub asset_count: usize,
    pub eligible: bool,
}

impl From<&ClassView> for ClassDto {
    fn from(c: &ClassView) -> Self {
        Self {
            asset_class: c.asset_class,
            target_percent: c.target_percent,
            current_value: c.current_value,
            current_percent: c.current_percent,
            asset_count: c.asset_count,
            eligible: c.eligible,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AssetDto {
    pub id: Uuid,
    pub asset_class: AssetClass,
    pub symbol: Option<String>,
    pub display_name: String,
    pub listed_on_b3: bool,
    pub treasury: bool,
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out::option")]
    pub unit_price: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub manual_price: Option<Decimal>,
    /// O teto de preço escolhido, com o valor de hoje; `null` = sem teto.
    pub ceiling: Option<CeilingDto>,
    pub currency: String,
    pub price_source: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    pub quote_updated_at: Option<OffsetDateTime>,
    #[serde(with = "decimal_out")]
    pub current_value: Decimal,
    #[serde(with = "decimal_out")]
    pub class_percent: Decimal,
    #[serde(with = "decimal_out")]
    pub ideal_class_percent: Decimal,
    /// Sins − nãos no checklist (pode ser negativa) ou a manual, de 0 a 10.
    pub score: i16,
    pub score_source: ScoreSource,
    pub score_override: Option<u8>,
    /// As respostas dadas à mão (vencem sempre).
    pub answers: BTreeMap<Uuid, bool>,
    /// A resposta automática de cada pergunta ligada a uma regra; conta na
    /// nota só onde a pessoa não respondeu (docs/respostas-automaticas.md).
    pub auto_answers: BTreeMap<Uuid, AutoAnswerDto>,
    /// As mudanças das automáticas que contam na nota hoje (último ano), da
    /// mais nova para a mais velha.
    pub auto_changes: Vec<AutoChangeDto>,
    /// Setor, subsetor e segmento da fonte pública (B3 nas ações, CVM nos
    /// FIIs); nulos onde não há fonte ou ela ainda não respondeu.
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
    /// Do livro (ver docs/api.md § Lançamentos). Nulo = desconhecido.
    #[serde(with = "decimal_out::option")]
    pub average_price: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub cost_basis: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub unrealized_gain: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub realized_gain: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub return_percent: Option<Decimal>,
    /// O que o ativo é para o IR, e o que o Prumo escolheria sozinho.
    pub tax_instrument: TaxInstrument,
    pub tax_instrument_default: TaxInstrument,
    /// A posição por carteira: uma parte numa carteira; em "Todas", uma por
    /// carteira que tem o papel (a linha é a soma delas).
    pub portfolios: Vec<AssetPartDto>,
    /// Qual questionário, por quê e o que dá para escolher
    /// (`docs/questionario-etf.md`).
    pub questionnaire: super::questionnaire::QuestionnaireDto,
}

/// O pedaço de uma posição que está numa carteira.
#[derive(Debug, Serialize)]
pub struct AssetPartDto {
    pub portfolio_id: PortfolioId,
    /// O ativo naquela carteira (em "Todas", o `id` da linha é o da primeira).
    pub asset_id: Uuid,
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out")]
    pub current_value: Decimal,
    /// Do livro daquela carteira. Nulo = desconhecido.
    #[serde(with = "decimal_out::option")]
    pub cost_basis: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub average_price: Option<Decimal>,
}

impl AssetPartDto {
    fn new(part: &AssetPart, unit: crate::domain::asset_class::UnitKind) -> Self {
        let Performance {
            cost_basis,
            average_price,
            ..
        } = crate::domain::ledger::performance(&part.position, None, unit);
        Self {
            portfolio_id: part.portfolio_id,
            asset_id: part.asset_id,
            quantity: part.quantity,
            current_value: part.current_value,
            cost_basis,
            average_price,
        }
    }
}

impl AssetDto {
    /// O ativo com o teto de hoje (`crate::ceiling::resolve_ceilings`).
    pub fn new(a: &AssetView, ceiling: Ceiling) -> Self {
        Self {
            id: a.asset.id,
            asset_class: a.asset.asset_class,
            symbol: a.asset.symbol.clone(),
            display_name: a.asset.display_name.clone(),
            listed_on_b3: a.asset.listed_on_b3,
            treasury: a.asset.treasury,
            quantity: a.asset.quantity,
            unit_price: a.unit_price,
            manual_price: a.asset.manual_price,
            ceiling: CeilingDto::of(ceiling),
            currency: a.currency.clone(),
            price_source: a.price_source.as_str(),
            quote_updated_at: a.quote_updated_at,
            current_value: a.current_value,
            class_percent: a.class_percent,
            ideal_class_percent: a.ideal_class_percent,
            score: a.score,
            score_source: a.score_source,
            score_override: a.asset.score_override,
            answers: a.answers.iter().map(|(k, v)| (*k, *v)).collect(),
            auto_answers: super::auto_answers::answers_dto(&a.auto_answers),
            auto_changes: a.auto_changes.iter().map(AutoChangeDto::from).collect(),
            sector: a.sector.as_ref().map(|s| s.sector.clone()),
            subsector: a.sector.as_ref().and_then(|s| s.subsector.clone()),
            segment: a.sector.as_ref().and_then(|s| s.segment.clone()),
            average_price: a.performance.average_price,
            cost_basis: a.performance.cost_basis,
            unrealized_gain: a.performance.unrealized_gain,
            realized_gain: a.performance.realized_gain,
            return_percent: a.performance.return_percent,
            tax_instrument: a.asset.tax_instrument,
            tax_instrument_default: a.asset.tax_instrument_default(),
            portfolios: a
                .parts
                .iter()
                .map(|part| AssetPartDto::new(part, a.asset.market().unit_kind()))
                .collect(),
            questionnaire: super::questionnaire::QuestionnaireDto::of(a),
        }
    }
}

/// As perguntas de cada checklist, pelo código (`stocks`, `real_estate`,
/// `etf_core`, `etf_broad`, `etf_sector`, `etf_fixed_income`, `etf_crypto`,
/// `etf_foreign`, `etf_feeder`).
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct ChecklistsDto(pub BTreeMap<&'static str, Vec<QuestionDto>>);

impl ChecklistsDto {
    pub fn from_questions(questions: &[Question]) -> Self {
        Self(
            Checklist::ALL
                .into_iter()
                .map(|c| {
                    (
                        c.as_str(),
                        questions
                            .iter()
                            .filter(|q| q.checklist == c)
                            .map(QuestionDto::from)
                            .collect(),
                    )
                })
                .collect(),
        )
    }
}

/// De qual carteira a resposta fala: `{ "id", "name" }` de uma, ou `"all"`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(untagged)]
pub enum ScopeDto {
    One { id: PortfolioId, name: String },
    All(&'static str),
}

impl ScopeDto {
    pub fn all() -> Self {
        ScopeDto::All("all")
    }
}

#[derive(Debug, Serialize)]
pub struct PortfolioDto {
    /// A carteira da resposta, ou `"all"` em "Todas" (que não tem meta: o
    /// `target_percent` de toda classe é 0).
    pub scope: ScopeDto,
    #[serde(with = "decimal_out")]
    pub total_value: Decimal,
    #[serde(with = "time::serde::rfc3339::option")]
    pub quotes_updated_at: Option<OffsetDateTime>,
    pub classes: Vec<ClassDto>,
    pub assets: Vec<AssetDto>,
    /// Lucro total: ganho de capital + proventos recebidos (docs/api.md § Lucro total).
    pub profit: ProfitDto,
    pub checklists: ChecklistsDto,
}

impl PortfolioDto {
    /// A carteira com o teto de hoje de cada ativo.
    pub fn new(scope: ScopeDto, p: &PortfolioView, ceilings: &HashMap<Uuid, Ceiling>) -> Self {
        Self {
            scope,
            total_value: p.total_value,
            quotes_updated_at: p.quotes_updated_at,
            classes: p.classes.iter().map(ClassDto::from).collect(),
            assets: p
                .assets
                .iter()
                .map(|a| AssetDto::new(a, ceilings.get(&a.asset.id).copied().unwrap_or_default()))
                .collect(),
            profit: ProfitDto::from(&p.profit),
            checklists: ChecklistsDto::from_questions(&p.questions),
        }
    }
}

/// O evento `prices` do stream da carteira: só o que muda com o preço. O
/// resto (metas, notas, checklists) a tela já tem do `GET /portfolio`.
#[derive(Debug, Serialize, PartialEq)]
pub struct LivePricesDto {
    #[serde(with = "decimal_out")]
    pub total_value: Decimal,
    #[serde(with = "time::serde::rfc3339::option")]
    pub quotes_updated_at: Option<OffsetDateTime>,
    pub classes: Vec<ClassDto>,
    pub assets: Vec<LiveAssetDto>,
    /// Muda com o preço (o ganho não realizado): o total ao vivo sai daqui.
    pub profit: ProfitDto,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct LiveAssetDto {
    pub id: Uuid,
    #[serde(with = "decimal_out::option")]
    pub unit_price: Option<Decimal>,
    pub currency: String,
    pub price_source: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    pub quote_updated_at: Option<OffsetDateTime>,
    #[serde(with = "decimal_out")]
    pub current_value: Decimal,
    #[serde(with = "decimal_out")]
    pub class_percent: Decimal,
    #[serde(with = "decimal_out")]
    pub ideal_class_percent: Decimal,
    /// Mudam com o preço: sem eles, a linha ao vivo mostraria o ganho velho.
    #[serde(with = "decimal_out::option")]
    pub unrealized_gain: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub return_percent: Option<Decimal>,
}

impl From<&PortfolioView> for LivePricesDto {
    fn from(p: &PortfolioView) -> Self {
        Self {
            total_value: p.total_value,
            quotes_updated_at: p.quotes_updated_at,
            classes: p.classes.iter().map(ClassDto::from).collect(),
            assets: p
                .assets
                .iter()
                .map(|a| LiveAssetDto {
                    id: a.asset.id,
                    unit_price: a.unit_price,
                    currency: a.currency.clone(),
                    price_source: a.price_source.as_str(),
                    quote_updated_at: a.quote_updated_at,
                    current_value: a.current_value,
                    class_percent: a.class_percent,
                    ideal_class_percent: a.ideal_class_percent,
                    unrealized_gain: a.performance.unrealized_gain,
                    return_percent: a.performance.return_percent,
                })
                .collect(),
            profit: ProfitDto::from(&p.profit),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct GoalsResponse {
    pub targets: BTreeMap<AssetClass, f64>,
}

#[derive(Debug, Serialize)]
pub struct PlanItemDto {
    pub asset_id: Uuid,
    pub asset_class: AssetClass,
    pub symbol: Option<String>,
    pub display_name: String,
    pub listed_on_b3: bool,
    pub treasury: bool,
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out")]
    pub unit_price: Decimal,
    #[serde(with = "decimal_out")]
    pub value: Decimal,
    pub divisible: bool,
    #[serde(with = "decimal_out")]
    pub class_percent_after: Decimal,
    /// Renda mensal que o item soma, estimada (`null` sem histórico do ativo).
    #[serde(with = "decimal_out::option")]
    pub estimated_monthly_income: Option<Decimal>,
    /// As referências públicas do ativo (Bazin e Graham nas ações, VP e
    /// Rendimento nos FIIs), só informativas: presente quando o ativo não tem
    /// teto e há ao menos uma. `null` nos demais.
    pub price_references: Option<Vec<PriceReferenceDto>>,
}

#[derive(Debug, Serialize)]
pub struct PlanClassDto {
    pub asset_class: AssetClass,
    #[serde(with = "decimal_out")]
    pub target_percent: Decimal,
    #[serde(with = "decimal_out")]
    pub percent_before: Decimal,
    #[serde(with = "decimal_out")]
    pub percent_after: Decimal,
    #[serde(with = "decimal_out")]
    pub allocated: Decimal,
    pub status: &'static str,
}

impl From<&ClassOutcome> for PlanClassDto {
    fn from(c: &ClassOutcome) -> Self {
        Self {
            asset_class: c.asset_class,
            target_percent: c.target_percent,
            percent_before: c.percent_before,
            percent_after: c.percent_after,
            allocated: c.allocated,
            status: c.status.as_str(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum NoticeDto {
    ClassBlocked {
        asset_class: AssetClass,
        #[serde(with = "decimal_out")]
        amount: Decimal,
        reason: &'static str,
    },
    AssetsWithoutPrice {
        symbols: Vec<String>,
    },
    AssetsWithoutScore {
        symbols: Vec<String>,
    },
    AssetsWithNegativeScore {
        symbols: Vec<String>,
    },
    NoTargets,
    AssetAboveCeiling {
        asset_id: Uuid,
        symbol: String,
        #[serde(with = "decimal_out")]
        unit_price: Decimal,
        #[serde(with = "decimal_out")]
        max_price: Decimal,
        /// `manual` (valor próprio) ou o método que deu o teto.
        method: &'static str,
    },
    AssetCeilingUnavailable {
        asset_id: Uuid,
        symbol: String,
        method: CeilingMethod,
        reason: ReferenceGap,
    },
    ConcentrationLimit {
        #[serde(with = "decimal_out")]
        max_percent: Decimal,
        asset_ids: Vec<Uuid>,
        symbols: Vec<String>,
        #[serde(with = "decimal_out")]
        amount: Decimal,
    },
    /// Na cesta: a parte de uma classe que não compra nenhum membro da
    /// carteira e para onde ela foi (`to` vazio: ficou de fora).
    BasketPartMoved {
        asset_class: AssetClass,
        #[serde(with = "decimal_out")]
        amount: Decimal,
        /// `no_member_in_portfolio`, `price_above_part` ou
        /// `members_cannot_receive`.
        reason: &'static str,
        /// `price_above_part`: o membro mais barato; `members_cannot_receive`:
        /// os membros da carteira na classe.
        symbols: Vec<String>,
        /// `price_above_part`: o preço de uma unidade dele.
        #[serde(with = "decimal_out::option")]
        unit_price: Option<Decimal>,
        to: Vec<AssetClass>,
    },
}

fn part_reason(reason: &PartReason) -> (&'static str, Vec<String>, Option<Decimal>) {
    match reason {
        PartReason::NoMemberInPortfolio => ("no_member_in_portfolio", Vec::new(), None),
        PartReason::PriceAbovePart { label, price } => {
            ("price_above_part", vec![label.clone()], Some(*price))
        }
        PartReason::MembersCannotReceive { labels } => {
            ("members_cannot_receive", labels.clone(), None)
        }
    }
}

impl From<&Notice> for NoticeDto {
    fn from(n: &Notice) -> Self {
        match n {
            Notice::ClassBlocked {
                asset_class,
                amount,
                reason,
            } => NoticeDto::ClassBlocked {
                asset_class: *asset_class,
                amount: *amount,
                reason: reason.as_str(),
            },
            Notice::AssetsWithoutPrice { labels } => NoticeDto::AssetsWithoutPrice {
                symbols: labels.clone(),
            },
            Notice::AssetsWithoutScore { labels } => NoticeDto::AssetsWithoutScore {
                symbols: labels.clone(),
            },
            Notice::AssetsWithNegativeScore { labels } => NoticeDto::AssetsWithNegativeScore {
                symbols: labels.clone(),
            },
            Notice::NoTargets => NoticeDto::NoTargets,
            Notice::AssetAboveCeiling {
                asset_id,
                label,
                price,
                max_price,
                source,
            } => NoticeDto::AssetAboveCeiling {
                asset_id: *asset_id,
                symbol: label.clone(),
                unit_price: *price,
                max_price: *max_price,
                method: source_name(*source),
            },
            Notice::AssetCeilingUnavailable {
                asset_id,
                label,
                method,
                reason,
            } => NoticeDto::AssetCeilingUnavailable {
                asset_id: *asset_id,
                symbol: label.clone(),
                method: *method,
                reason: *reason,
            },
            Notice::ConcentrationLimit {
                max_percent,
                assets,
                amount,
            } => NoticeDto::ConcentrationLimit {
                max_percent: *max_percent,
                asset_ids: assets.iter().map(|(id, _)| *id).collect(),
                symbols: assets.iter().map(|(_, label)| label.clone()).collect(),
                amount: *amount,
            },
            Notice::BasketPartMoved {
                asset_class,
                amount,
                reason,
                to,
            } => {
                let (reason, symbols, unit_price) = part_reason(reason);
                NoticeDto::BasketPartMoved {
                    asset_class: *asset_class,
                    amount: *amount,
                    reason,
                    symbols,
                    unit_price,
                    to: to.clone(),
                }
            }
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PlanDto {
    #[serde(with = "decimal_out")]
    pub amount: Decimal,
    #[serde(with = "decimal_out")]
    pub invested: Decimal,
    #[serde(with = "decimal_out")]
    pub change: Decimal,
    #[serde(with = "decimal_out")]
    pub unallocated: Decimal,
    #[serde(with = "decimal_out")]
    pub total_before: Decimal,
    #[serde(with = "decimal_out")]
    pub total_after: Decimal,
    pub items: Vec<PlanItemDto>,
    pub classes: Vec<PlanClassDto>,
    pub notices: Vec<NoticeDto>,
    /// A renda estimada que o aporte soma; `null` sem estimativa de nenhum ativo.
    pub income: Option<PlanIncomeDto>,
}

impl PlanDto {
    pub fn new(plan: &Plan, view: &PortfolioView) -> Self {
        let mut items: Vec<PlanItemDto> = plan
            .items
            .iter()
            .map(|item| {
                let asset = view.asset(item.asset_id).map(|a| &a.asset);
                PlanItemDto {
                    asset_id: item.asset_id,
                    asset_class: item.asset_class,
                    symbol: asset.and_then(|a| a.symbol.clone()),
                    display_name: asset.map(|a| a.display_name.clone()).unwrap_or_default(),
                    listed_on_b3: asset.is_some_and(|a| a.listed_on_b3),
                    treasury: asset.is_some_and(|a| a.treasury),
                    quantity: item.quantity,
                    unit_price: item.unit_price,
                    value: item.value,
                    divisible: item.divisible,
                    class_percent_after: item.class_percent_after,
                    estimated_monthly_income: None,
                    price_references: None,
                }
            })
            .collect();
        items.sort_by_key(|i| std::cmp::Reverse(i.value));
        Self {
            amount: plan.amount,
            invested: plan.invested,
            change: plan.change,
            unallocated: plan.unallocated,
            total_before: plan.total_before,
            total_after: plan.total_after,
            items,
            classes: plan.classes.iter().map(PlanClassDto::from).collect(),
            notices: plan.notices.iter().map(NoticeDto::from).collect(),
            income: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ContributionItemDto {
    pub asset_id: Option<Uuid>,
    pub symbol: Option<String>,
    pub display_name: String,
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out")]
    pub unit_price: Decimal,
    #[serde(with = "decimal_out")]
    pub value: Decimal,
}

impl From<&ContributionItem> for ContributionItemDto {
    fn from(i: &ContributionItem) -> Self {
        Self {
            asset_id: i.asset_id,
            symbol: i.symbol.clone(),
            display_name: i.display_name.clone(),
            quantity: i.quantity,
            unit_price: i.unit_price,
            value: i.value,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ContributionDto {
    pub id: Uuid,
    pub portfolio_id: PortfolioId,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "decimal_out")]
    pub amount: Decimal,
    /// A parte do aporte que saiu do caixa.
    #[serde(with = "decimal_out")]
    pub cash_used: Decimal,
    #[serde(with = "decimal_out")]
    pub invested: Decimal,
    pub items: Vec<ContributionItemDto>,
    /// A estratégia registrada, com a distância da meta e o objetivo antes e
    /// depois; `null` no aporte sem estratégia registrada.
    pub strategy: Option<super::strategy::ContributionStrategyDto>,
}

impl From<&Contribution> for ContributionDto {
    fn from(c: &Contribution) -> Self {
        Self {
            id: c.id,
            portfolio_id: c.portfolio_id,
            created_at: c.created_at,
            amount: c.amount,
            cash_used: c.cash_used,
            invested: c.items.iter().map(|i| i.value).sum(),
            items: c.items.iter().map(ContributionItemDto::from).collect(),
            strategy: c
                .strategy
                .as_ref()
                .map(super::strategy::ContributionStrategyDto::from),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SymbolDto {
    pub symbol: String,
    pub display_name: String,
    pub exchange: String,
    pub suggested_class: AssetClass,
    pub listed_on_b3: bool,
    /// Título do Tesouro Direto: quem escolhe a sugestão cadastra com
    /// `treasury: true`.
    pub treasury: bool,
}

#[derive(Debug, Serialize)]
pub struct RefreshDto {
    pub refreshed: usize,
    pub failed: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn numbers_become_exact_decimals() {
        let plan: PlanRequest = serde_json::from_str(r#"{"amount": 6000.10}"#).unwrap();
        assert_eq!(plan.amount, dec!(6000.10));
        let plan: PlanRequest = serde_json::from_str(r#"{"amount": "0.1"}"#).unwrap();
        assert_eq!(plan.amount, dec!(0.1));
        let plan: PlanRequest = serde_json::from_str(r#"{"amount": 1e3}"#).unwrap();
        assert_eq!(plan.amount, dec!(1000));
        assert!(serde_json::from_str::<PlanRequest>(r#"{"amount": true}"#).is_err());
        assert!(serde_json::from_str::<PlanRequest>(r#"{"amount": "abc"}"#).is_err());
        assert!(serde_json::from_str::<PlanRequest>(r#"{"amount": 1, "extra": 2}"#).is_err());
    }

    #[test]
    fn patch_distinguishes_absent_null_and_value() {
        let absent: UpdateAssetRequest = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.manual_price, None);
        assert_eq!(absent.score_override, None);
        let null: UpdateAssetRequest =
            serde_json::from_str(r#"{"manual_price": null, "score_override": null}"#).unwrap();
        assert_eq!(null.manual_price, Some(None));
        assert_eq!(null.score_override, Some(None));
        let value: UpdateAssetRequest =
            serde_json::from_str(r#"{"manual_price": 9.5, "score_override": 7, "quantity": 3}"#)
                .unwrap();
        assert_eq!(value.manual_price, Some(Some(dec!(9.5))));
        assert_eq!(value.score_override, Some(Some(7)));
        assert_eq!(value.quantity, Some(dec!(3)));
        let ceiling: UpdateAssetRequest =
            serde_json::from_str(r#"{"ceiling": {"method": "manual", "value": 30.5}}"#).unwrap();
        assert_eq!(
            ceiling.ceiling,
            Some(Some(CeilingRequest {
                method: "manual".into(),
                value: Some(dec!(30.5))
            }))
        );
        let by_method: UpdateAssetRequest =
            serde_json::from_str(r#"{"ceiling": {"method": "graham"}}"#).unwrap();
        assert_eq!(
            by_method.ceiling,
            Some(Some(CeilingRequest {
                method: "graham".into(),
                value: None
            }))
        );
        let cleared: UpdateAssetRequest = serde_json::from_str(r#"{"ceiling": null}"#).unwrap();
        assert_eq!(cleared.ceiling, Some(None));
        assert_eq!(absent.ceiling, None);
        // O campo antigo não existe mais: quem o mandar recebe erro, não um teto ignorado.
        assert!(serde_json::from_str::<UpdateAssetRequest>(r#"{"max_price": 30}"#).is_err());
        let etf: UpdateAssetRequest = serde_json::from_str(r#"{"tax_instrument": "etf"}"#).unwrap();
        assert_eq!(etf.tax_instrument, Some(Some(TaxInstrument::Etf)));
        let back: UpdateAssetRequest = serde_json::from_str(r#"{"tax_instrument": null}"#).unwrap();
        assert_eq!(back.tax_instrument, Some(None));
        assert_eq!(absent.tax_instrument, None);
        assert!(
            serde_json::from_str::<UpdateAssetRequest>(r#"{"tax_instrument": "option"}"#).is_err()
        );
    }

    #[test]
    fn notices_carry_their_code() {
        let json = serde_json::to_value(NoticeDto::from(&Notice::ClassBlocked {
            asset_class: AssetClass::IntlStocks,
            amount: dec!(145921.30),
            reason: crate::domain::allocation::BlockReason::NoAssets,
        }))
        .unwrap();
        assert_eq!(json["code"], "class_blocked");
        assert_eq!(json["reason"], "no_assets");
        assert_eq!(json["asset_class"], "intl_stocks");
        assert_eq!(json["amount"], 145921.3);
        let json = serde_json::to_value(NoticeDto::from(&Notice::NoTargets)).unwrap();
        assert_eq!(json["code"], "no_targets");
        let json = serde_json::to_value(NoticeDto::from(&Notice::AssetsWithoutPrice {
            labels: vec!["X".into()],
        }))
        .unwrap();
        assert_eq!(json["symbols"][0], "X");
        let json = serde_json::to_value(NoticeDto::from(&Notice::AssetsWithoutScore {
            labels: vec!["Y".into()],
        }))
        .unwrap();
        assert_eq!(json["code"], "assets_without_score");
        let json = serde_json::to_value(NoticeDto::from(&Notice::AssetsWithNegativeScore {
            labels: vec!["Z".into()],
        }))
        .unwrap();
        assert_eq!(json["code"], "assets_with_negative_score");
        assert_eq!(json["symbols"][0], "Z");
        let json = serde_json::to_value(NoticeDto::from(&Notice::ClassBlocked {
            asset_class: AssetClass::BrStocks,
            amount: dec!(10),
            reason: crate::domain::allocation::BlockReason::NegativeScores,
        }))
        .unwrap();
        assert_eq!(json["reason"], "negative_scores");
        let id = Uuid::new_v4();
        let json = serde_json::to_value(NoticeDto::from(&Notice::AssetAboveCeiling {
            asset_id: id,
            label: "XPTO3".into(),
            price: dec!(32.5),
            max_price: dec!(30),
            source: crate::domain::ceiling::CeilingSource::Method(CeilingMethod::Bazin),
        }))
        .unwrap();
        assert_eq!(json["code"], "asset_above_ceiling");
        assert_eq!(json["asset_id"], id.to_string());
        assert_eq!(json["symbol"], "XPTO3");
        assert_eq!(json["unit_price"], 32.5);
        assert_eq!(json["max_price"], 30.0);
        assert_eq!(json["method"], "bazin");
        let json = serde_json::to_value(NoticeDto::from(&Notice::AssetCeilingUnavailable {
            asset_id: id,
            label: "XPTO3".into(),
            method: CeilingMethod::Graham,
            reason: ReferenceGap::Loss,
        }))
        .unwrap();
        assert_eq!(json["code"], "asset_ceiling_unavailable");
        assert_eq!(json["method"], "graham");
        assert_eq!(json["reason"], "loss");
        let json = serde_json::to_value(NoticeDto::from(&Notice::ConcentrationLimit {
            max_percent: dec!(15),
            assets: vec![(id, "XPTO3".into())],
            amount: dec!(120.5),
        }))
        .unwrap();
        assert_eq!(json["code"], "concentration_limit");
        assert_eq!(json["max_percent"], 15.0);
        assert_eq!(json["asset_ids"][0], id.to_string());
        assert_eq!(json["symbols"][0], "XPTO3");
        assert_eq!(json["amount"], 120.5);
        let json = serde_json::to_value(NoticeDto::from(&Notice::BasketPartMoved {
            asset_class: AssetClass::IntlStocks,
            amount: dec!(464.80),
            reason: PartReason::PriceAbovePart {
                label: "INTL".into(),
                price: dec!(761.74),
            },
            to: vec![AssetClass::BrStocks, AssetClass::BrReits],
        }))
        .unwrap();
        assert_eq!(json["code"], "basket_part_moved");
        assert_eq!(json["asset_class"], "intl_stocks");
        assert_eq!(json["amount"], 464.8);
        assert_eq!(json["reason"], "price_above_part");
        assert_eq!(json["symbols"][0], "INTL");
        assert_eq!(json["unit_price"], 761.74);
        assert_eq!(json["to"], serde_json::json!(["br_stocks", "br_reits"]));
        for (reason, code, symbols) in [
            (PartReason::NoMemberInPortfolio, "no_member_in_portfolio", 0),
            (
                PartReason::MembersCannotReceive {
                    labels: vec!["A".into(), "B".into()],
                },
                "members_cannot_receive",
                2,
            ),
        ] {
            let json = serde_json::to_value(NoticeDto::from(&Notice::BasketPartMoved {
                asset_class: AssetClass::IntlStocks,
                amount: dec!(1),
                reason,
                to: Vec::new(),
            }))
            .unwrap();
            assert_eq!(json["reason"], code);
            assert_eq!(json["symbols"].as_array().unwrap().len(), symbols);
            assert!(json["unit_price"].is_null());
        }
    }
}
