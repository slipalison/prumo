//! "Seus critérios" e a cesta (proposta § 4.3, `docs/estrategias.md`):
//!
//! - `GET`/`PUT /settings/strategy`: os números da cesta (tamanho, liquidez
//!   mínima, teto por segmento);
//! - `GET /strategies/candidates`: a régua inteira de uma classe, pelo
//!   ticker, com quem entra na cesta, quem foi pulado e quem ficou fora (com
//!   o motivo);
//! - `GET /market/assets/{symbol}/criteria` e `GET /market/us/{symbol}/criteria`:
//!   a folha "De onde vem" da Página do ativo.
//!
//! Tudo informa: a régua é da pessoa, o dado é público, a ordem padrão é a
//! da regra (os membros pela posição, depois os elegíveis que sobraram, os
//! pulados e os de fora, cada grupo pela ordem fixa da caminhada), os filtros
//! nunca escondem sem contar (`facets`), e quem está fora da carteira vem
//! marcado para estudar (`needs_study`). Nada aqui entra num plano.

use axum::extract::{RawQuery, State};
use axum::Json;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::{decimal, decimal_out};
use super::strategy::{percent_decode, MarkDto};
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::basket::{ClassBasket, Inputs, Row};
use crate::criteria::{self, percent, scale_code, LinkedAnswer, Measured};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::auto_answers::Reason;
use crate::domain::income::ObjectiveKind;
use crate::domain::income_auto::parse_ticker;
use crate::domain::market::Kind;
use crate::domain::portfolio::Scope;
use crate::domain::questionnaire::{class_questionnaire, OffClass, Questionnaire};
use crate::domain::sorting::{lookup, sorted, Direction, KeyEntry, Order, TextKey};
use crate::domain::strategy::basket::{
    Excluded, Placement, Settings, Skipped, Status, BASKET_SIZE_RANGE, MAX_PER_SEGMENT_RANGE,
};
use crate::domain::strategy::yields::MAX_WINDOWS;
use crate::domain::strategy::Payer;
use crate::error::{ApiError, ApiResult};
use crate::service::{self, PortfolioView};
use crate::store::assistant_changes::NewChange;
use crate::store::market_income::PaperKind;
use crate::store::{SettingsPatch, Store, StoredStrategy};
use crate::study_list::StudyStatus;

const HUNDRED: Decimal = Decimal::ONE_HUNDRED;
/// Linhas por página da régua: a de uma classe inteira cabe em uma.
const MAX_PAGE_SIZE: usize = 1000;
const DEFAULT_PAGE_SIZE: usize = 1000;
/// Liquidez mínima: até 18 dígitos inteiros (a coluna é `numeric(20, 2)`).
const MAX_LIQUIDITY_DIGITS: u32 = 18;

// ------------------------------------------------------------ a régua ----

#[derive(Debug, Clone, Copy, Serialize)]
pub struct RangeDto {
    pub min: i32,
    pub max: i32,
}

/// A parte calculável de um ativo, como as telas leem ("6 sim · 1 não · 2
/// sem dado", "81% da régua", "dado insuficiente (2 de 9)").
#[derive(Debug, Clone, Serialize)]
pub struct CriteriaDto {
    /// A régua que mediu: `stocks`, `real_estate` ou `etf`.
    pub scale: &'static str,
    pub yes: u32,
    pub no: u32,
    pub no_data: u32,
    pub out_of_scale: u32,
    /// Regras na régua (respondidas e sem dado).
    pub rules: u32,
    pub answered: u32,
    /// `S = sins − nãos`.
    pub calculable_score: i32,
    /// `(S + P⁻) ÷ (P⁺ + P⁻)`, em %; `null` sem regra na régua.
    #[serde(with = "decimal_out::option")]
    pub adherence_percent: Option<Decimal>,
    /// Respondidas ÷ regras na régua, em %.
    #[serde(with = "decimal_out::option")]
    pub coverage_percent: Option<Decimal>,
    /// Cobertura de pelo menos 50% e 3 respostas.
    pub sufficient: bool,
    pub in_portfolio: bool,
    /// A nota completa: só de quem está na carteira e foi avaliado.
    pub full_score: Option<i32>,
    /// A nota completa possível com as perguntas ainda sem resposta; `null`
    /// com nota manual.
    pub full_score_range: Option<RangeDto>,
    /// Quantas perguntas o questionário da pessoa tem.
    pub questions: u32,
}

impl CriteriaDto {
    pub fn of(m: &Measured) -> Self {
        Self {
            scale: scale_code(m.questionnaire),
            yes: m.score.yes,
            no: m.score.no,
            no_data: m.score.no_data,
            out_of_scale: m.score.out_of_scale,
            rules: m.score.rules(),
            answered: m.score.answered(),
            calculable_score: m.score.net(),
            adherence_percent: percent(m.score.adherence()),
            coverage_percent: percent(m.score.coverage()),
            sufficient: m.score.sufficient(),
            in_portfolio: m.in_portfolio,
            full_score: m.full_score,
            full_score_range: m.full_range().map(|(min, max)| RangeDto { min, max }),
            questions: m.questions,
        }
    }
}

// --------------------------------------------------------- os números ----

#[derive(Debug, Serialize, PartialEq)]
pub struct StrategySettingsDto {
    pub basket_size: u8,
    #[serde(with = "decimal_out")]
    pub min_liquidity: Decimal,
    pub max_per_segment: u8,
}

impl From<Settings> for StrategySettingsDto {
    fn from(s: Settings) -> Self {
        Self {
            basket_size: s.basket_size,
            min_liquidity: s.min_liquidity,
            max_per_segment: s.max_per_segment,
        }
    }
}

/// O corpo do `PUT`: os três campos, obrigatórios.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategySettingsRequest {
    pub basket_size: u8,
    #[serde(deserialize_with = "decimal")]
    pub min_liquidity: Decimal,
    pub max_per_segment: u8,
}

impl StrategySettingsRequest {
    fn checked(&self) -> ApiResult<Settings> {
        let settings = Settings {
            basket_size: self.basket_size,
            min_liquidity: self.min_liquidity,
            max_per_segment: self.max_per_segment,
        };
        let checked = checked_settings(&SettingsPatch::full(&settings))?;
        Ok(Settings {
            min_liquidity: checked.min_liquidity.unwrap_or(settings.min_liquidity),
            ..settings
        })
    }
}

/// Confere a faixa de cada número que o pedido traz (o que não vem fica como
/// está): o mesmo do `PUT` da tela e do assistente.
pub(crate) fn checked_settings(patch: &SettingsPatch) -> ApiResult<SettingsPatch> {
    if let Some(size) = patch.basket_size {
        if !(BASKET_SIZE_RANGE.0..=BASKET_SIZE_RANGE.1).contains(&size) {
            return Err(ApiError::validation(
                "O tamanho da cesta vai de 3 a 10 por classe.",
            ));
        }
    }
    if let Some(segment) = patch.max_per_segment {
        if !(MAX_PER_SEGMENT_RANGE.0..=MAX_PER_SEGMENT_RANGE.1).contains(&segment) {
            return Err(ApiError::validation("O teto por segmento vai de 1 a 10."));
        }
    }
    if let Some(liquidity) = patch.min_liquidity {
        let ceiling = Decimal::from(10_i64.pow(MAX_LIQUIDITY_DIGITS));
        if liquidity < Decimal::ZERO || liquidity >= ceiling || liquidity.round_dp(2) != liquidity {
            return Err(ApiError::validation(
                "A liquidez minima e um valor em reais, de zero para cima, com ate duas casas.",
            ));
        }
    }
    Ok(SettingsPatch {
        min_liquidity: patch.min_liquidity.map(|l| l.normalize()),
        ..*patch
    })
}

pub async fn settings(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<StrategySettingsDto>> {
    Ok(Json(state.store.strategy_settings(user.id).await?.into()))
}

pub async fn save_settings(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<StrategySettingsRequest>,
) -> ApiResult<Json<StrategySettingsDto>> {
    let patch = SettingsPatch::full(&body.checked()?);
    let (settings, _) = save_settings_in(&state.store, user.id, &patch, None).await?;
    Ok(Json(settings.into()))
}

/// Grava os números da cesta, a mesma regra da tela e do assistente
/// (`change`: a ação do assistente, no histórico na mesma transação, só das
/// chaves que mudaram). O que o pedido não traz fica como está. Devolve os
/// números de agora e se algo mudou.
pub(crate) async fn save_settings_in(
    store: &Store,
    user: Uuid,
    patch: &SettingsPatch,
    change: Option<&NewChange<'_>>,
) -> ApiResult<(Settings, bool)> {
    let patch = checked_settings(patch)?;
    Ok(store.change_strategy_settings(user, &patch, change).await?)
}

// ------------------------------------------------------- os candidatos ----

pub fn market_code(market: Market) -> &'static str {
    match market {
        Market::B3 => "b3",
        Market::Us => "us",
        Market::Crypto => "crypto",
        Market::Treasury => "treasury",
        Market::UsTreasury => "us_treasury",
        Market::Manual => "manual",
    }
}

/// O rendimento do cenário de uma linha, em % ao ano, nas duas bases, e as
/// janelas.
#[derive(Debug, Serialize)]
pub struct RowYieldDto {
    #[serde(with = "decimal_out::option")]
    pub yield_percent: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub yield_12m_percent: Option<Decimal>,
    /// Bruto por cota de hoje, da janela mais nova (os 12 meses) para a mais
    /// velha; `null` é janela sem dado.
    pub windows: Vec<Option<f64>>,
    /// Quantas janelas entram na média.
    pub years: u8,
    pub marks: Vec<MarkDto>,
    /// A renda por cota ainda não foi lida (sem rendimento na conta). O papel
    /// que o provedor não tem não está pendente: vem com a marca
    /// `no_source_history`.
    pub income_pending: bool,
}

impl RowYieldDto {
    pub fn of(row: &Row) -> Self {
        let y = row.yields();
        let income = row.income.as_ref();
        let pct = |v: Decimal| (v * HUNDRED).round_dp(2);
        let mut windows = vec![None; MAX_WINDOWS];
        if let Some(i) = income {
            for (slot, w) in windows.iter_mut().zip(i.windows) {
                *slot = w.and_then(|v| v.round_dp(6).to_f64());
            }
        }
        let priced = row.price.is_some_and(|p| p > Decimal::ZERO);
        Self {
            yield_percent: y.scenario.filter(|_| priced).map(pct),
            // Sem histórico na fonte única (`unit` sem número): nem os 12 meses.
            yield_12m_percent: income
                .filter(|i| priced && i.unit.is_some())
                .map(|_| pct(y.recent)),
            windows,
            years: income.map_or(0, |i| i.count),
            marks: income.map_or_else(Vec::new, |i| i.marks.iter().map(MarkDto::from).collect()),
            income_pending: income.is_none(),
        }
    }
}

/// Uma linha da régua de uma classe.
#[derive(Debug, Serialize)]
pub struct CandidateDto {
    pub symbol: String,
    pub market: &'static str,
    pub name: String,
    /// `stock`, `unit`, `fund` ou `etf` na B3; `stock`, `reit` ou `etf` nos
    /// EUA; `null` só na carteira sem tipo conhecido.
    pub kind: Option<PaperKind>,
    pub asset_class: AssetClass,
    pub in_portfolio: bool,
    pub asset_id: Option<Uuid>,
    /// Fora da carteira: precisa ser estudado e ter todas as perguntas
    /// respondidas antes de qualquer aporte (o aviso fixo da tela).
    pub needs_study: bool,
    /// `null`: sem questionário (nenhuma régua).
    pub criteria: Option<CriteriaDto>,
    #[serde(with = "decimal_out::option")]
    pub liquidity: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub price: Option<Decimal>,
    pub price_date: Option<String>,
    pub issuer: String,
    pub segment: Option<String>,
    #[serde(flatten)]
    pub income: RowYieldDto,
    /// `selected`, `skipped`, `eligible` (depois que a cesta encheu) ou
    /// `excluded`.
    pub status: &'static str,
    pub selected: bool,
    /// A posição na caminhada da cesta (1, 2, …), só de quem entrou.
    pub rank: Option<u32>,
    pub excluded_reason: Option<&'static str>,
    pub skipped_reason: Option<Skipped>,
    /// A parte dentro da classe no cenário (partes iguais entre os membros).
    #[serde(with = "decimal_out::option")]
    pub weight_percent: Option<Decimal>,
    /// Se paga proventos (`pays`, `young`, `stopped`, `never_paid`,
    /// `unknown`): a regra única de `domain::strategy::payer`, independente
    /// do primeiro motivo de fora.
    pub payer: Payer,
    /// EUA: a leitura da SEC ainda não deu a régua (`pending`,
    /// `sec_disabled`, `no_sec_data`); ausente quando está pronta.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<StudyStatus>,
    /// A posição na ordem da regra da classe inteira (a ordem padrão e o
    /// desempate de toda `sort`): [`ClassBasket::rule_positions`].
    #[serde(skip)]
    pub rule_position: usize,
}

pub fn day(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

impl CandidateDto {
    /// A linha `index` da classe, na posição `rule_position` da ordem da
    /// regra.
    pub fn of(class: &ClassBasket, index: usize, rule_position: usize) -> Self {
        let row = &class.rows[index];
        let members = class.basket.members.len();
        let (status, rank, excluded, skipped) = match class.status(index) {
            Status::Selected { rank } => ("selected", Some(*rank), None, None),
            Status::Skipped(s) => ("skipped", None, None, Some(s.clone())),
            Status::Beyond => ("eligible", None, None, None),
            Status::Excluded(e) => ("excluded", None, Some(e.code()), None),
        };
        Self {
            symbol: row.symbol().to_owned(),
            market: market_code(row.market),
            name: row.name.clone(),
            kind: row.kind,
            asset_class: row.asset_class,
            in_portfolio: row.candidate.in_portfolio,
            asset_id: row.measured.as_ref().and_then(|m| m.asset_id),
            needs_study: !row.candidate.in_portfolio,
            criteria: row.measured.as_ref().map(CriteriaDto::of),
            liquidity: row.candidate.liquidity.map(|l| l.round_dp(2)),
            price: row.price.map(|p| p.round_dp(6)),
            price_date: row.price_date.map(day),
            issuer: row.candidate.issuer.clone(),
            segment: row.candidate.segment.clone(),
            income: RowYieldDto::of(row),
            status,
            selected: rank.is_some(),
            rank,
            excluded_reason: excluded,
            skipped_reason: skipped,
            weight_percent: rank
                .filter(|_| members > 0)
                .map(|_| (HUNDRED / Decimal::from(members)).round_dp(2)),
            payer: row.candidate.payer,
            reading: row.reading,
            rule_position,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CandidatesDto {
    pub asset_class: AssetClass,
    pub objective_id: Option<Uuid>,
    /// Objetivo de renda: `stopped`, `insufficient_history` e
    /// `no_income_data` tiram da cesta.
    pub income_objective: bool,
    /// A regra que montou a cesta: a guardada, ou a "só para ver" da consulta.
    pub settings: StrategySettingsDto,
    /// A regra veio da consulta (`basket_size`, `min_liquidity` e
    /// `max_per_segment`) e não foi guardada.
    pub preview: bool,
    /// As perguntas da pessoa ligadas a uma regra no questionário da classe
    /// ("pelos seus 7 critérios calculáveis").
    pub criteria_count: u32,
    /// Linhas da régua (a classe inteira, antes dos filtros e da página).
    pub total: usize,
    /// Linhas depois dos filtros, antes da página.
    pub matched: usize,
    /// As contagens dos chips, sobre a classe inteira, sem filtro.
    pub facets: FacetsDto,
    /// Quem entra na cesta.
    pub members: usize,
    pub eligible: usize,
    pub excluded: usize,
    /// Menos de 3 membros.
    pub incomplete: bool,
    pub page: usize,
    pub page_size: usize,
    /// Os filtrados, na ordem pedida (`sort` e `direction`; sem `sort`, a da
    /// regra: os membros pela posição, depois os elegíveis que sobraram, os
    /// pulados e os de fora, cada grupo pela ordem fixa da caminhada), na
    /// página pedida.
    pub rows: Vec<CandidateDto>,
}

/// Quantas linhas da classe cada chip mostraria (sem filtro nenhum ligado).
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct FacetsDto {
    pub total: usize,
    pub members: usize,
    pub in_portfolio: usize,
    /// O que `answers=without_no` mantém (com os membros e os da carteira).
    pub without_no: usize,
    /// O que `payer=paying` mantém.
    pub paying: usize,
    /// O que `answers=without_no` tira, por quê: `with_no + no_criteria` é
    /// `total − without_no`.
    pub answers_out: AnswersOutDto,
    /// O mesmo, só entre os que `payer=paying` mantém (a frase do objetivo de
    /// renda conta em sequência: os que não pagam, depois as respostas).
    pub answers_out_paying: AnswersOutDto,
    /// Os de fora por motivo, do motivo com mais linhas ao com menos.
    pub reasons: Vec<ReasonCountDto>,
    /// As réguas da classe inteira ("6 critérios de ação e 8 de ETF"): a
    /// página vem cortada pelos filtros, e o título e o chip da classe não
    /// podem contar só as linhas dela.
    pub scales: Vec<ScaleRulesDto>,
}

/// Uma régua da classe: o questionário e quantas regras ele tem (o máximo
/// entre as linhas medidas por ele).
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ScaleRulesDto {
    pub scale: &'static str,
    pub rules: u32,
}

/// A ordem das réguas no título: a do papel da classe antes da do ETF.
const SCALE_ORDER: [&str; 6] = [
    "stocks",
    "real_estate",
    "etf",
    "us_stocks",
    "us_reits",
    "us_etf",
];

/// As réguas presentes nas linhas, com o máximo de regras de cada uma.
fn scales_of(rows: &[RowFacts]) -> Vec<ScaleRulesDto> {
    SCALE_ORDER
        .into_iter()
        .filter_map(|scale| {
            rows.iter()
                .filter_map(|r| r.scale.filter(|(s, _)| *s == scale).map(|(_, rules)| rules))
                .max()
                .filter(|rules| *rules > 0)
                .map(|rules| ScaleRulesDto { scale, rules })
        })
        .collect()
}

/// Quem `answers=without_no` tira (membro e da carteira nunca saem).
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct AnswersOutDto {
    /// Com algum "Não" na régua.
    pub with_no: usize,
    /// Sem régua (`criteria` nulo: sem parte calculável).
    pub no_criteria: usize,
}

impl AnswersOutDto {
    fn of<'r, 'a: 'r>(rows: impl Iterator<Item = &'r RowFacts<'a>>) -> Self {
        let mut out = Self::default();
        for row in rows.filter(|r| !r.without_no()) {
            match row.no {
                Some(_) => out.with_no += 1,
                None => out.no_criteria += 1,
            }
        }
        out
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ReasonCountDto {
    pub key: &'static str,
    pub count: usize,
}

/// O que os filtros da régua leem de uma linha.
#[derive(Debug, Clone, Copy)]
struct RowFacts<'a> {
    symbol: &'a str,
    name: &'a str,
    in_portfolio: bool,
    selected: bool,
    /// Os "Não" da régua; `None` sem régua.
    no: Option<u32>,
    /// A régua que mediu e quantas regras ela tem; `None` sem régua.
    scale: Option<(&'static str, u32)>,
    payer: Payer,
    excluded_reason: Option<&'static str>,
}

impl<'a> RowFacts<'a> {
    fn of(row: &'a CandidateDto) -> Self {
        Self {
            symbol: &row.symbol,
            name: &row.name,
            in_portfolio: row.in_portfolio,
            selected: row.selected,
            no: row.criteria.as_ref().map(|c| c.no),
            scale: row.criteria.as_ref().map(|c| (c.scale, c.rules)),
            payer: row.payer,
            excluded_reason: row.excluded_reason,
        }
    }

    /// Sem nenhum "Não" na régua; o membro e o da carteira ficam sempre à
    /// vista (marcados na tela), mesmo com um "Não".
    fn without_no(&self) -> bool {
        self.no == Some(0) || self.selected || self.in_portfolio
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Answers {
    #[default]
    All,
    WithoutNo,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum PayerFilter {
    #[default]
    All,
    Paying,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Holding {
    #[default]
    All,
    In,
    Out,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum StatusFilter {
    #[default]
    All,
    Members,
    Excluded,
}

/// Por onde a régua ordena (`sort`), antes da página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CandidateSort {
    /// A ordem da regra da cesta (`rule_position`): a padrão.
    Rule,
    Symbol,
    /// Os "Não" da régua.
    No,
    Adherence,
    /// A nota completa na carteira; fora dela, o teto do intervalo possível.
    FullScore,
    Yield,
    Yield12m,
    Liquidity,
}

/// As chaves de `sort` e a primeira direção de cada uma (número, maior
/// primeiro; texto e a regra, do começo).
const CANDIDATE_KEYS: [KeyEntry<CandidateSort>; 8] = [
    ("rule", CandidateSort::Rule, Direction::Asc),
    ("symbol", CandidateSort::Symbol, Direction::Asc),
    ("no", CandidateSort::No, Direction::Desc),
    ("adherence", CandidateSort::Adherence, Direction::Desc),
    ("full_score", CandidateSort::FullScore, Direction::Desc),
    ("yield", CandidateSort::Yield, Direction::Desc),
    ("yield_12m", CandidateSort::Yield12m, Direction::Desc),
    ("liquidity", CandidateSort::Liquidity, Direction::Desc),
];

/// A "Nota possível" da linha: a nota completa de quem está na carteira; de
/// quem está fora, o teto do intervalo (o mesmo número da tela).
fn possible_score(row: &CandidateDto) -> Option<i32> {
    let criteria = row.criteria.as_ref()?;
    if row.in_portfolio {
        criteria.full_score
    } else {
        criteria.full_score_range.map(|range| range.max)
    }
}

/// Os filtros da régua (`docs/api.md`): combinados com E, em memória, sobre a
/// cesta montada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CandidateFilter {
    answers: Answers,
    payer: PayerFilter,
    holding: Holding,
    status: StatusFilter,
    reason: Option<&'static str>,
    /// Em minúsculas; contém no ticker ou no nome.
    q: Option<String>,
    /// `None`: a ordem da regra.
    sort: Option<Order<CandidateSort>>,
}

/// Um valor entre os aceitos do parâmetro `key`.
fn choice<T: Copy>(key: &str, value: &str, options: &[(&str, T)]) -> ApiResult<T> {
    options
        .iter()
        .find(|(name, _)| *name == value.trim())
        .map(|(_, v)| *v)
        .ok_or_else(|| ApiError::validation(format!("Valor desconhecido em {key}: {value}.")))
}

impl CandidateFilter {
    /// Lê um parâmetro de filtro; `Ok(false)` quando a chave não é de filtro.
    fn set(&mut self, key: &str, value: &str) -> ApiResult<bool> {
        match key {
            "answers" => {
                let options = [("all", Answers::All), ("without_no", Answers::WithoutNo)];
                self.answers = choice(key, value, &options)?;
            }
            "payer" => {
                let options = [("all", PayerFilter::All), ("paying", PayerFilter::Paying)];
                self.payer = choice(key, value, &options)?;
            }
            "holding" => {
                let options = [
                    ("all", Holding::All),
                    ("in", Holding::In),
                    ("out", Holding::Out),
                ];
                self.holding = choice(key, value, &options)?;
            }
            "status" => {
                let options = [
                    ("all", StatusFilter::All),
                    ("members", StatusFilter::Members),
                    ("excluded", StatusFilter::Excluded),
                ];
                self.status = choice(key, value, &options)?;
            }
            "reason" => self.reason = Some(Self::reason(value)?),
            "q" => self.q = Some(value.trim().to_lowercase()).filter(|q| !q.is_empty()),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn reason(value: &str) -> ApiResult<&'static str> {
        Excluded::parse(value.trim())
            .map(Excluded::code)
            .ok_or_else(|| ApiError::validation(format!("Motivo desconhecido: {value}.")))
    }

    fn keeps(&self, row: &RowFacts) -> bool {
        self.keeps_answers(row)
            && (self.payer == PayerFilter::All || row.payer.pays())
            && self.keeps_holding(row)
            && self.keeps_status(row)
            && self.reason.is_none_or(|r| row.excluded_reason == Some(r))
            && self.q.as_deref().is_none_or(|q| {
                row.symbol.to_lowercase().contains(q) || row.name.to_lowercase().contains(q)
            })
    }

    fn keeps_answers(&self, row: &RowFacts) -> bool {
        match self.answers {
            Answers::All => true,
            Answers::WithoutNo => row.without_no(),
        }
    }

    fn keeps_holding(&self, row: &RowFacts) -> bool {
        match self.holding {
            Holding::All => true,
            Holding::In => row.in_portfolio,
            Holding::Out => !row.in_portfolio,
        }
    }

    fn keeps_status(&self, row: &RowFacts) -> bool {
        match self.status {
            StatusFilter::All => true,
            StatusFilter::Members => row.selected,
            StatusFilter::Excluded => row.excluded_reason.is_some(),
        }
    }

    /// Filtra e ordena as linhas da classe (antes da página): a ordem vale
    /// sobre todos os filtrados, não só sobre a página.
    fn apply(&self, rows: Vec<CandidateDto>) -> Vec<CandidateDto> {
        let mut kept: Vec<CandidateDto> = rows
            .into_iter()
            .filter(|r| self.keeps(&RowFacts::of(r)))
            .collect();
        // A ordem da regra da cesta: os membros pela posição na caminhada,
        // depois os elegíveis que sobraram, os pulados e os de fora, cada
        // grupo pela ordem fixa (`basket::order`). É a padrão e o desempate
        // de toda `sort` (a ordenação é estável; sem dado vai para o fim).
        kept.sort_by_key(|r| r.rule_position);
        let Some(order) = self.sort else {
            return kept;
        };
        let direction = order.direction;
        match order.key {
            CandidateSort::Rule => sorted(kept, direction, |r| Some(r.rule_position)),
            CandidateSort::Symbol => sorted(kept, direction, |r| TextKey::of(&r.symbol)),
            CandidateSort::No => sorted(kept, direction, |r| r.criteria.as_ref().map(|c| c.no)),
            CandidateSort::Adherence => sorted(kept, direction, |r| {
                r.criteria.as_ref().and_then(|c| c.adherence_percent)
            }),
            CandidateSort::FullScore => sorted(kept, direction, possible_score),
            CandidateSort::Yield => sorted(kept, direction, |r| r.income.yield_percent),
            CandidateSort::Yield12m => sorted(kept, direction, |r| r.income.yield_12m_percent),
            CandidateSort::Liquidity => sorted(kept, direction, |r| r.liquidity),
        }
    }
}

/// As contagens dos chips sobre a classe inteira.
fn facets_of(rows: &[RowFacts]) -> FacetsDto {
    let count = |keep: &dyn Fn(&RowFacts) -> bool| rows.iter().filter(|r| keep(r)).count();
    let mut reasons: Vec<ReasonCountDto> = Excluded::ALL
        .into_iter()
        .map(|e| ReasonCountDto {
            key: e.code(),
            count: count(&|r| r.excluded_reason == Some(e.code())),
        })
        .filter(|r| r.count > 0)
        .collect();
    reasons.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(b.key)));
    FacetsDto {
        total: rows.len(),
        members: count(&|r| r.selected),
        in_portfolio: count(&|r| r.in_portfolio),
        without_no: count(&|r| r.without_no()),
        paying: count(&|r| r.payer.pays()),
        answers_out: AnswersOutDto::of(rows.iter()),
        answers_out_paying: AnswersOutDto::of(rows.iter().filter(|r| r.payer.pays())),
        reasons,
        scales: scales_of(rows),
    }
}

/// O pedido da régua: a consulta de `GET /strategies/candidates` ou, pelo
/// assistente, [`CandidatesQuery::screen`].
#[derive(Debug, Default)]
pub struct CandidatesQuery {
    class: Option<AssetClass>,
    objective_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
    /// A regra "só para ver": os três números juntos, sem gravar.
    basket_size: Option<String>,
    min_liquidity: Option<String>,
    max_per_segment: Option<String>,
    filter: CandidateFilter,
}

impl CandidatesQuery {
    /// A régua como a página Cesta abre (`rulerStory.ts` › `defaultFilter`):
    /// `narrowed` liga "sem nenhum Não" e, com `paying`, "pagam proventos" (o
    /// padrão do objetivo de renda); sem `narrowed`, todos ("Ver todos"). A
    /// ordem é a da regra (os membros primeiro), na página `page` de
    /// `page_size` linhas.
    pub fn screen(
        objective_id: Option<Uuid>,
        narrowed: bool,
        paying: bool,
        page: usize,
        page_size: usize,
    ) -> Self {
        let filter = CandidateFilter {
            answers: if narrowed {
                Answers::WithoutNo
            } else {
                Answers::All
            },
            payer: if narrowed && paying {
                PayerFilter::Paying
            } else {
                PayerFilter::All
            },
            ..CandidateFilter::default()
        };
        Self {
            objective_id,
            page: Some(page),
            page_size: Some(page_size),
            filter,
            ..Self::default()
        }
    }

    /// A regra "só para ver" da consulta, conferida como no `PUT`; `None`
    /// sem ela. Os três números vão juntos.
    fn preview(&self) -> ApiResult<Option<Settings>> {
        let (Some(size), Some(liquidity), Some(segment)) = (
            &self.basket_size,
            &self.min_liquidity,
            &self.max_per_segment,
        ) else {
            if self.basket_size.is_some()
                || self.min_liquidity.is_some()
                || self.max_per_segment.is_some()
            {
                return Err(ApiError::validation(
                    "A regra so para ver vai com os tres numeros: basket_size, min_liquidity e max_per_segment.",
                ));
            }
            return Ok(None);
        };
        let small = |v: &str| {
            v.trim()
                .parse::<u8>()
                .map_err(|_| ApiError::validation("O tamanho e o teto sao numeros inteiros."))
        };
        let request = StrategySettingsRequest {
            basket_size: small(size)?,
            min_liquidity: liquidity
                .trim()
                .parse::<Decimal>()
                .map_err(|_| ApiError::validation("A liquidez minima e um valor em reais."))?,
            max_per_segment: small(segment)?,
        };
        request.checked().map(Some)
    }
}

fn parse_candidates(raw: Option<&str>) -> ApiResult<CandidatesQuery> {
    let mut q = CandidatesQuery::default();
    let (mut sort, mut direction) = (None, None);
    for pair in raw.unwrap_or("").split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = percent_decode(value);
        let number = |v: &str| {
            v.trim()
                .parse::<usize>()
                .map_err(|_| ApiError::validation("A pagina e um numero inteiro."))
        };
        match percent_decode(key).as_str() {
            "class" => {
                q.class = Some(AssetClass::parse(value.trim()).ok_or_else(|| {
                    ApiError::validation(format!("Classe desconhecida: {value}."))
                })?);
            }
            "objective_id" => {
                q.objective_id = Some(
                    Uuid::parse_str(value.trim())
                        .map_err(|_| ApiError::validation("O objetivo e um uuid."))?,
                );
            }
            "page" => q.page = Some(number(&value)?),
            "page_size" => q.page_size = Some(number(&value)?),
            "basket_size" => q.basket_size = Some(value),
            "min_liquidity" => q.min_liquidity = Some(value),
            "max_per_segment" => q.max_per_segment = Some(value),
            "sort" => sort = Some(value),
            "direction" => direction = Some(value),
            other => {
                if !q.filter.set(other, &value)? {
                    return Err(ApiError::validation(format!(
                        "Parametro desconhecido: {other}."
                    )));
                }
            }
        }
    }
    q.filter.sort = super::sorting::requested(sort.as_deref(), direction.as_deref(), |key| {
        lookup(&CANDIDATE_KEYS, key)
    })?;
    Ok(q)
}

/// O objetivo do alcance (ou de "Todas" da pessoa): se é de renda. 404 se não
/// é dela.
pub async fn income_objective(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    id: Option<Uuid>,
) -> ApiResult<bool> {
    let Some(id) = id else { return Ok(false) };
    let all = store.person_scope(user).await?;
    for s in [scope.clone(), all] {
        if let Some(o) = store.objectives(&s).await?.into_iter().find(|o| o.id == id) {
            return Ok(o.kind == ObjectiveKind::MonthlyIncome);
        }
    }
    Err(ApiError::not_found())
}

/// `GET /strategies/candidates?class=…&objective_id=…`.
pub async fn candidates(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<CandidatesDto>> {
    let query = parse_candidates(raw.as_deref())?;
    let class = query
        .class
        .ok_or_else(|| ApiError::validation("Diga a classe (class=...)."))?;
    rulers(
        &state.store,
        user.id,
        &scope,
        &query,
        RulerClasses::One(class),
    )
    .await?
    .pages
    .pop()
    .map(Json)
    .ok_or_else(ApiError::internal)
}

/// As réguas pedidas, com a regra da cesta que valeu (a guardada, ou a "só
/// para ver" da consulta), mesmo quando nenhuma classe entrou.
pub struct Rulers {
    pub settings: StrategySettingsDto,
    pub pages: Vec<CandidatesDto>,
}

/// As classes da régua: uma (a rota), ou as da cesta de um objetivo como a
/// página Cesta abre (a estratégia escolhida, senão a cesta padrão:
/// [`super::strategy::basket_shares`]).
pub enum RulerClasses<'a> {
    One(AssetClass),
    Basket(Option<&'a StoredStrategy>),
}

/// A conta de `GET /strategies/candidates`, de cada classe pedida, com a
/// carteira lida uma vez: a rota pede uma classe; o assistente
/// (`get_basket_candidates`), as da cesta. O mesmo número da tela.
pub async fn rulers(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    query: &CandidatesQuery,
    classes: RulerClasses<'_>,
) -> ApiResult<Rulers> {
    let preview = query.preview()?;
    let income = income_objective(store, user, scope, query.objective_id).await?;
    let now = OffsetDateTime::now_utc();
    let loaded = crate::strategy::load(store, user, scope, now).await?;
    let classes = match classes {
        RulerClasses::One(class) => vec![class],
        RulerClasses::Basket(chosen) => {
            let book = if income {
                loaded.income_book()
            } else {
                loaded.book.clone()
            };
            super::strategy::basket_shares(&book, chosen)
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.asset_class)
                .collect()
        }
    };
    let questions = store.questions(user).await?;
    let settings = match preview {
        Some(settings) => settings,
        None => store.strategy_settings(user).await?,
    };
    let inputs = Inputs {
        user,
        loaded: &loaded,
        questions: &questions,
        settings,
        income_objective: income,
        today: loaded.today,
    };
    let mut pages = Vec::with_capacity(classes.len());
    for class in classes {
        let basket = crate::basket::class_basket(store, &inputs, class).await?;
        pages.push(ruler_page(&basket, query, &inputs, preview.is_some()));
    }
    Ok(Rulers {
        settings: settings.into(),
        pages,
    })
}

/// A régua de uma classe montada, filtrada, ordenada e na página pedida.
fn ruler_page(
    basket: &ClassBasket,
    query: &CandidatesQuery,
    inputs: &Inputs<'_>,
    preview: bool,
) -> CandidatesDto {
    let class = basket.asset_class;
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query
        .page_size
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);
    let total = basket.rows.len();
    let excluded = basket
        .basket
        .statuses
        .iter()
        .filter(|s| matches!(s, Status::Excluded(_)))
        .count();
    let positions = basket.rule_positions();
    let all: Vec<CandidateDto> = positions
        .iter()
        .enumerate()
        .map(|(i, position)| CandidateDto::of(basket, i, *position))
        .collect();
    let facets = facets_of(&all.iter().map(RowFacts::of).collect::<Vec<_>>());
    let kept = query.filter.apply(all);
    let matched = kept.len();
    let rows = kept
        .into_iter()
        .skip((page - 1).saturating_mul(page_size))
        .take(page_size)
        .collect();
    CandidatesDto {
        asset_class: class,
        objective_id: query.objective_id,
        income_objective: inputs.income_objective,
        settings: inputs.settings.into(),
        preview,
        criteria_count: class_questionnaire(class)
            .map_or(0, |q| criteria::linked_count(inputs.questions, q)),
        total,
        matched,
        facets,
        members: basket.basket.members.len(),
        eligible: total - excluded,
        excluded,
        incomplete: basket.basket.incomplete,
        page,
        page_size,
        rows,
    }
}

// ------------------------------------------- a folha da Página do ativo ----

/// Uma pergunta ligada, com a resposta do dado e a evidência.
#[derive(Debug, Serialize)]
pub struct EvidenceItemDto {
    pub question_id: Uuid,
    pub checklist: &'static str,
    /// O texto da pessoa.
    pub prompt: String,
    pub rule: &'static str,
    /// A regra em linguagem comum.
    pub rule_label: &'static str,
    pub answer: Option<bool>,
    pub placement: Placement,
    pub reason: Option<Reason>,
    /// A evidência como o cache guarda (fonte, período, números).
    pub evidence: serde_json::Value,
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
}

impl From<&LinkedAnswer> for EvidenceItemDto {
    fn from(a: &LinkedAnswer) -> Self {
        Self {
            question_id: a.question_id,
            checklist: a.checklist.as_str(),
            prompt: a.prompt.clone(),
            rule: a.rule.code(),
            rule_label: a.rule.label(),
            answer: a.answer,
            placement: a.placement,
            reason: a.reason,
            evidence: a.evidence.clone(),
            computed_at: a.computed_at,
        }
    }
}

/// A folha "De onde vem" de um ativo.
#[derive(Debug, Serialize)]
pub struct AssetCriteriaDto {
    pub symbol: String,
    pub market: &'static str,
    /// A classe do ativo na carteira, ou a sugerida para quem está fora.
    pub asset_class: AssetClass,
    pub in_portfolio: bool,
    pub asset_id: Option<Uuid>,
    pub needs_study: bool,
    pub criteria: CriteriaDto,
    /// As perguntas ligadas, na ordem das da pessoa.
    pub questions: Vec<EvidenceItemDto>,
    /// As perguntas que só a pessoa responde (sem regra).
    pub manual_questions: u32,
    /// EUA: a leitura da SEC ainda não deu a régua; ausente quando pronta.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<StudyStatus>,
    /// ETF da B3 de fora que não cabe em classe nenhuma (`precious_metal`,
    /// `commodity`, `currency`): fica fora da cesta e da régua das classes;
    /// `asset_class` é então a do questionário. Ausente no resto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off_class: Option<OffClass>,
}

fn sheet(symbol: String, market: Market, class: AssetClass, m: &Measured) -> AssetCriteriaDto {
    let linked = u32::try_from(m.answers.len()).unwrap_or(u32::MAX);
    AssetCriteriaDto {
        reading: None,
        off_class: None,
        symbol,
        market: market_code(market),
        asset_class: class,
        in_portfolio: m.in_portfolio,
        asset_id: m.asset_id,
        needs_study: !m.in_portfolio,
        criteria: CriteriaDto::of(m),
        questions: m.answers.iter().map(EvidenceItemDto::from).collect(),
        manual_questions: m.questions.saturating_sub(linked),
    }
}

/// O ativo da pessoa com este símbolo e mercado, medido; `None` se não tem
/// (ou se ele não tem questionário).
fn held(
    view: &PortfolioView,
    symbol: &str,
    market: Market,
    questions: &[crate::store::Question],
) -> Option<(AssetClass, Measured)> {
    view.assets
        .iter()
        .filter(|a| a.asset.market() == market)
        .filter(|a| {
            a.asset
                .symbol
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(symbol))
        })
        .find_map(|a| Some((a.asset.asset_class, criteria::measure_held(a, questions)?)))
}

/// `GET /market/assets/{symbol}/criteria`: ação, unit, FII ou ETF da B3.
pub async fn asset_criteria(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<Json<AssetCriteriaDto>> {
    let upper = symbol.trim().to_ascii_uppercase();
    if parse_ticker(&upper).is_none_or(|t| t.code != upper) {
        return Err(ApiError::not_found());
    }
    let questions = state.store.questions(user.id).await?;
    let scope = state.store.person_scope(user.id).await?;
    let view = service::portfolio(&state.store, user.id, &scope).await?;
    if let Some((class, m)) = held(&view, &upper, Market::B3, &questions) {
        return Ok(Json(sheet(upper, Market::B3, class, &m)));
    }
    let cache = state
        .store
        .auto_answers_for(std::slice::from_ref(&upper))
        .await?;
    let row = state
        .store
        .market_screen_rows(std::slice::from_ref(&upper))
        .await?
        .remove(&upper);
    if let Some(row) = row {
        let questionnaire = criteria::universe_questionnaire(row.kind);
        let m = criteria::measure_outside(&questions, questionnaire, &upper, &cache);
        let class = match row.kind {
            Kind::Fund => AssetClass::BrReits,
            Kind::Stock | Kind::Unit => AssetClass::BrStocks,
        };
        return Ok(Json(sheet(upper, Market::B3, class, &m)));
    }
    // ETF da lista da B3: a classe e o questionário que o cadastro daria.
    let etf = crate::universe_answers::b3_etfs(&state.store)
        .await?
        .into_iter()
        .find(|e| e.paper.symbol == upper)
        .ok_or_else(ApiError::not_found)?;
    let questionnaire = etf.questionnaire().ok_or_else(ApiError::not_found)?;
    let m = criteria::measure_outside(&questions, questionnaire, &upper, &cache);
    Ok(Json(AssetCriteriaDto {
        off_class: etf.class.err(),
        ..sheet(upper, Market::B3, etf.sheet_class(), &m)
    }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsCriteriaQuery {
    /// `intl_stocks` (padrão) ou `us_reits`: o questionário de quem está fora.
    #[serde(default)]
    pub class: Option<AssetClass>,
}

fn valid_us_symbol(raw: &str) -> Option<String> {
    let upper = raw.trim().to_ascii_uppercase();
    let mut chars = upper.chars();
    let first = chars.next()?;
    (first.is_ascii_uppercase()
        && upper.len() <= 10
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.' || c == '-'))
    .then_some(upper)
}

/// `GET /market/us/{symbol}/criteria?class=`: ação ou REIT dos EUA.
pub async fn us_criteria(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
    super::ApiQuery(query): super::ApiQuery<UsCriteriaQuery>,
) -> ApiResult<Json<AssetCriteriaDto>> {
    let upper = valid_us_symbol(&symbol).ok_or_else(ApiError::not_found)?;
    let class = query.class.unwrap_or(AssetClass::IntlStocks);
    if !matches!(class, AssetClass::IntlStocks | AssetClass::UsReits) {
        return Err(ApiError::validation(
            "Nos EUA a classe e intl_stocks ou us_reits.",
        ));
    }
    let questions = state.store.questions(user.id).await?;
    let scope = state.store.person_scope(user.id).await?;
    let view = service::portfolio(&state.store, user.id, &scope).await?;
    let held = held(&view, &upper, Market::Us, &questions);
    let class = held.as_ref().map_or(class, |(c, _)| *c);
    let reading = crate::study_list::readings(&state.store, &[(upper.clone(), class)])
        .await?
        .remove(&upper);
    let status = reading
        .as_ref()
        .map(|r| r.status)
        .filter(|s| *s != StudyStatus::Ready);
    if let Some((held_class, m)) = held {
        let mut dto = sheet(upper, Market::Us, held_class, &m);
        dto.reading = status;
        return Ok(Json(dto));
    }
    // O questionário do mesmo papel cadastrado na classe (ETF pelo Yahoo).
    let kind = reading.as_ref().map_or(PaperKind::Stock, |r| r.kind);
    let name = reading
        .and_then(|r| r.name)
        .unwrap_or_else(|| upper.clone());
    let questionnaire = crate::study_list::resolution(&upper, class, &name, kind)
        .questionnaire
        .unwrap_or(match class {
            AssetClass::UsReits => Questionnaire::RealEstate,
            _ => Questionnaire::Stocks,
        });
    let cache = state
        .store
        .auto_answers_for(std::slice::from_ref(&upper))
        .await?;
    let m = criteria::measure_outside(&questions, questionnaire, &upper, &cache);
    let mut dto = sheet(upper, Market::Us, class, &m);
    dto.reading = status;
    Ok(Json(dto))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn request(size: u8, liquidity: Decimal, segment: u8) -> StrategySettingsRequest {
        StrategySettingsRequest {
            basket_size: size,
            min_liquidity: liquidity,
            max_per_segment: segment,
        }
    }

    #[test]
    fn the_settings_stay_within_range() {
        assert!(request(5, dec!(1000000), 2).checked().is_ok());
        assert!(request(3, dec!(0), 1).checked().is_ok());
        assert!(request(10, dec!(250000.50), 10).checked().is_ok());
        for bad in [
            request(2, dec!(0), 2),
            request(11, dec!(0), 2),
            request(5, dec!(0), 0),
            request(5, dec!(0), 11),
            request(5, dec!(-1), 2),
            request(5, dec!(1.005), 2),
            request(5, dec!(1000000000000000000), 2),
        ] {
            assert!(bad.checked().is_err(), "{bad:?}");
        }
        assert!(serde_json::from_str::<StrategySettingsRequest>(
            r#"{"basket_size": 5, "min_liquidity": 0}"#
        )
        .is_err());
        assert!(serde_json::from_str::<StrategySettingsRequest>(
            r#"{"basket_size": 5, "min_liquidity": "1000000", "max_per_segment": 2, "x": 1}"#
        )
        .is_err());
    }

    #[test]
    fn the_query_names_the_class() {
        let q = parse_candidates(Some("class=br_reits&page=2&page_size=50")).unwrap();
        assert_eq!(q.class, Some(AssetClass::BrReits));
        assert_eq!((q.page, q.page_size), (Some(2), Some(50)));
        assert!(parse_candidates(Some("class=ouro")).is_err());
        assert!(parse_candidates(Some("objective_id=x")).is_err());
    }

    fn facts(symbol: &'static str) -> RowFacts<'static> {
        RowFacts {
            symbol,
            name: "Fundo Ficticio",
            in_portfolio: false,
            selected: false,
            no: Some(0),
            scale: Some(("real_estate", 4)),
            payer: Payer::Pays,
            excluded_reason: None,
        }
    }

    fn filter(query: &str) -> CandidateFilter {
        parse_candidates(Some(query)).unwrap().filter
    }

    #[test]
    fn each_filter_reads_its_own_values() {
        assert_eq!(filter(""), CandidateFilter::default());
        let f = filter(
            "answers=without_no&payer=paying&holding=out&status=members&reason=low_liquidity&q=%20KnRi%20&direction=desc&sort=symbol",
        );
        assert_eq!(f.answers, Answers::WithoutNo);
        assert_eq!(f.payer, PayerFilter::Paying);
        assert_eq!(f.holding, Holding::Out);
        assert_eq!(f.status, StatusFilter::Members);
        assert_eq!(f.reason, Some("low_liquidity"));
        assert_eq!(f.q.as_deref(), Some("knri"));
        assert_eq!(
            f.sort,
            Some(Order {
                key: CandidateSort::Symbol,
                direction: Direction::Desc
            })
        );
        assert_eq!(filter("q=").q, None);
        assert_eq!(filter("holding=in&status=excluded").holding, Holding::In);
        for bad in [
            "answers=none",
            "payer=yes",
            "holding=both",
            "status=skipped",
            "reason=nope",
            "order=rule",
            "order=symbol",
            "sort=preco",
            "sort=symbol&direction=up",
            "direction=asc",
        ] {
            assert!(parse_candidates(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_member_or_a_holding_with_one_no_stays_without_no() {
        let f = filter("answers=without_no");
        let clean = facts("AAAA11");
        let one_no = RowFacts {
            no: Some(1),
            ..facts("BBBB11")
        };
        assert!(f.keeps(&clean));
        assert!(!f.keeps(&one_no));
        assert!(f.keeps(&RowFacts {
            selected: true,
            ..one_no
        }));
        assert!(f.keeps(&RowFacts {
            in_portfolio: true,
            ..one_no
        }));
        // Sem régua não é "sem nenhum Não".
        assert!(!f.keeps(&RowFacts { no: None, ..clean }));
    }

    #[test]
    fn paying_has_no_exception_and_the_filters_combine() {
        let f = filter("payer=paying");
        let member = RowFacts {
            selected: true,
            in_portfolio: true,
            payer: Payer::Unknown,
            ..facts("CCCC11")
        };
        assert!(!f.keeps(&member));
        assert!(f.keeps(&RowFacts {
            payer: Payer::Young,
            ..member
        }));
        for payer in [Payer::Stopped, Payer::NeverPaid, Payer::Unknown] {
            assert!(!f.keeps(&RowFacts {
                payer,
                ..facts("X")
            }));
        }
        let both = filter("holding=in&q=fict&status=members");
        assert!(both.keeps(&member));
        assert!(!both.keeps(&RowFacts {
            in_portfolio: false,
            ..member
        }));
        assert!(!filter("q=zzz").keeps(&member));
        assert!(filter("q=cccc").keeps(&member));
        let low = RowFacts {
            excluded_reason: Some("low_liquidity"),
            ..facts("FFFF11")
        };
        assert!(filter("reason=low_liquidity").keeps(&low));
        assert!(filter("status=excluded").keeps(&low));
        assert!(!filter("reason=stopped").keeps(&low));
        assert!(!filter("status=excluded").keeps(&member));
    }

    #[test]
    fn the_facets_count_the_whole_class() {
        let rows = [
            RowFacts {
                selected: true,
                in_portfolio: true,
                ..facts("KNRI11")
            },
            RowFacts {
                selected: true,
                no: Some(1),
                payer: Payer::Young,
                ..facts("BBBB11")
            },
            RowFacts {
                no: Some(2),
                payer: Payer::Stopped,
                excluded_reason: Some("stopped"),
                ..facts("EEEE11")
            },
            RowFacts {
                no: Some(1),
                payer: Payer::Unknown,
                excluded_reason: Some("no_income_data"),
                ..facts("CCCC11")
            },
            RowFacts {
                payer: Payer::NeverPaid,
                excluded_reason: Some("stopped"),
                ..facts("FFFF11")
            },
        ];
        let facets = facets_of(&rows);
        assert_eq!(facets.total, 5);
        assert_eq!(facets.members, 2);
        assert_eq!(facets.in_portfolio, 1);
        assert_eq!(facets.without_no, 3);
        assert_eq!(facets.paying, 2);
        assert_eq!(
            facets.reasons,
            vec![
                ReasonCountDto {
                    key: "stopped",
                    count: 2
                },
                ReasonCountDto {
                    key: "no_income_data",
                    count: 1
                },
            ]
        );
        assert_eq!(facets_of(&[]).reasons, vec![]);
    }

    /// O que `answers=without_no` tira, separado entre "com algum Não" e "sem
    /// régua", na classe inteira e só entre os que pagam; membro e carteira
    /// nunca contam.
    #[test]
    fn the_scales_come_from_the_whole_class_not_from_the_page() {
        // A página vem cortada pelos filtros: a régua da classe é o máximo de
        // regras entre todas as linhas medidas, uma por questionário.
        let rows = [
            RowFacts {
                scale: Some(("stocks", 5)),
                ..facts("AAAA3")
            },
            RowFacts {
                scale: Some(("stocks", 6)),
                no: Some(2),
                ..facts("BBBB3")
            },
            RowFacts {
                scale: Some(("etf", 8)),
                ..facts("CCCC11")
            },
            RowFacts {
                scale: None,
                no: None,
                ..facts("DDDD3")
            },
        ];
        assert_eq!(
            facets_of(&rows).scales,
            vec![
                ScaleRulesDto {
                    scale: "stocks",
                    rules: 6
                },
                ScaleRulesDto {
                    scale: "etf",
                    rules: 8
                },
            ]
        );
        assert_eq!(facets_of(&rows[..1]).scales[0].rules, 5);
        assert!(facets_of(&[]).scales.is_empty());
    }

    #[test]
    fn the_facets_split_what_without_no_takes_out() {
        let rows = [
            facts("AAAA11"),
            RowFacts {
                no: Some(2),
                ..facts("BBBB11")
            },
            RowFacts {
                no: None,
                ..facts("CCCC11")
            },
            RowFacts {
                no: None,
                payer: Payer::Unknown,
                ..facts("DDDD11")
            },
            RowFacts {
                no: Some(1),
                payer: Payer::Stopped,
                ..facts("EEEE11")
            },
            RowFacts {
                no: Some(1),
                selected: true,
                payer: Payer::Unknown,
                ..facts("FFFF11")
            },
            RowFacts {
                no: None,
                in_portfolio: true,
                ..facts("GGGG11")
            },
        ];
        let facets = facets_of(&rows);
        assert_eq!(facets.without_no, 3);
        assert_eq!(
            facets.answers_out,
            AnswersOutDto {
                with_no: 2,
                no_criteria: 2
            }
        );
        let out = &facets.answers_out;
        assert_eq!(
            out.with_no + out.no_criteria,
            facets.total - facets.without_no
        );
        assert_eq!(
            facets.answers_out_paying,
            AnswersOutDto {
                with_no: 1,
                no_criteria: 1
            }
        );
        let json = serde_json::to_value(&facets).unwrap();
        assert_eq!(
            json["answers_out"],
            serde_json::json!({ "with_no": 2, "no_criteria": 2 })
        );
        assert_eq!(
            json["answers_out_paying"],
            serde_json::json!({ "with_no": 1, "no_criteria": 1 })
        );
        assert_eq!(facets_of(&[]).answers_out, AnswersOutDto::default());
    }

    #[test]
    fn us_symbols_follow_the_listing_pattern() {
        assert_eq!(valid_us_symbol("brk.b"), Some("BRK.B".into()));
        assert_eq!(valid_us_symbol("O"), Some("O".into()));
        assert_eq!(valid_us_symbol("1ABC"), None);
        assert_eq!(valid_us_symbol("ABCDEFGHIJK"), None);
        assert_eq!(valid_us_symbol("AB$"), None);
    }
}
