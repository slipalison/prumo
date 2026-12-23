//! O Selo Prumo (docs/selo.md, contrato em docs/api.md § Selo Prumo): os
//! limites e as notas de estabilidade da pessoa (`/seal/settings`), o selo de um ou
//! de vários ativos (`/seals`) e o selo de cada linha do Rastreador.
//!
//! Percentual vai em percentual (5 = 5%) em todo o selo. A regra está em
//! `domain::seal`; a leitura, em `crate::seal`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axum::extract::State as AppStateOf;
use axum::Json;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::auto_answers::Period;
use crate::domain::income::today_in_brazil;
use crate::domain::seal::catalog::{Catalog, CatalogSegment};
use crate::domain::seal::facts::PaperFacts;
use crate::domain::seal::grades::{Grade, GradeScope};
use crate::domain::seal::limits::{definitions, Bound, LimitError, LimitKey, LimitRole};
use crate::domain::seal::{
    seal, Choices, Counts, Criterion, CriterionReading, Level, NoSeal, Note, Reason, Seal,
    SealFact, SealKind, SealSource, SealUnit, State,
};
use crate::domain::stability::{History, Stability};
use crate::error::{ApiError, ApiResult};
use crate::seal::{seals_of, PaperSeal};
use crate::store::assistant_changes::NewChange;
use crate::store::seal::SealPatch;
use crate::store::Store;

/// Quantos símbolos um pedido de selos aceita.
pub const MAX_SYMBOLS: usize = 200;
/// Quantas notas um pedido muda.
pub const MAX_GRADES: usize = 200;
/// O tamanho de um símbolo e da chave de uma nota.
const MAX_SYMBOL_TEXT: usize = 60;
const MAX_KEY_TEXT: usize = 300;
/// Quanto de um texto que não vale volta no erro.
const ECHO_TEXT: usize = 60;

fn number(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

/// Um percentual da nota calculada, com até quatro casas: com uma só, o segmento e
/// a bolsa podem ficar iguais numa nota que diz que um passa do outro. Arredondar
/// para ler é de quem mostra.
fn four_places(percent: Decimal) -> f64 {
    number(percent.round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero))
}

fn echo(text: &str) -> String {
    text.chars().take(ECHO_TEXT).collect()
}

impl From<LimitError> for ApiError {
    fn from(error: LimitError) -> Self {
        ApiError::validation(error.to_string())
    }
}

// ------------------------------------------------------------ escolhas --

/// Um limite, com o padrão e a faixa que ele aceita.
#[derive(Debug, Serialize)]
pub struct LimitDto {
    pub key: &'static str,
    pub criterion: Criterion,
    pub kind: SealKind,
    pub role: LimitRole,
    pub bound: Bound,
    pub unit: SealUnit,
    pub value: f64,
    pub default: i64,
    pub min: i64,
    pub max: i64,
    pub integer: bool,
    /// A pessoa mudou.
    pub custom: bool,
}

#[derive(Debug, Serialize)]
pub struct GradeDto {
    pub scope: GradeScope,
    pub key: String,
    pub grade: Grade,
}

#[derive(Debug, Serialize)]
pub struct SegmentDto {
    pub key: String,
    pub subsector: Option<String>,
    pub name: Option<String>,
    pub count: u32,
    pub examples: Vec<String>,
    /// `null` enquanto não há conta.
    pub calculated: Option<SegmentStabilityDto>,
}

/// A nota calculada do segmento, sem o histórico de empresa nenhuma.
#[derive(Debug, Serialize)]
pub struct SegmentStabilityDto {
    pub grade: Grade,
    /// A parte dos anos com prejuízo da operação, em percentual.
    pub loss_percent: f64,
    pub essential: bool,
    /// As companhias do próprio segmento na conta.
    pub companies: u32,
}

impl From<Stability> for SegmentStabilityDto {
    fn from(s: Stability) -> Self {
        Self {
            grade: s.segment_grade(),
            loss_percent: four_places(s.segment_loss_percent),
            essential: s.essential,
            companies: s.segment_companies,
        }
    }
}

/// Um segmento de FII: sem o subsetor e a nota calculada, que são da B3.
#[derive(Debug, Serialize)]
pub struct FundSegmentDto {
    pub key: String,
    pub name: Option<String>,
    pub count: u32,
    pub examples: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SectorDto {
    pub name: String,
    pub count: u32,
    pub segments: Vec<SegmentDto>,
}

#[derive(Debug, Serialize)]
pub struct CatalogDto {
    pub sectors: Vec<SectorDto>,
    /// A parte dos anos com prejuízo da operação na bolsa; `null` sem a conta.
    pub market_loss_percent: Option<f64>,
    pub fund_segments: Vec<FundSegmentDto>,
}

#[derive(Debug, Serialize)]
pub struct CoverageDto {
    pub companies: u32,
    pub companies_graded: u32,
    pub companies_calculated: u32,
    pub funds: u32,
    pub funds_graded: u32,
}

#[derive(Debug, Serialize)]
pub struct SealSettingsDto {
    pub limits: Vec<LimitDto>,
    pub grades: Vec<GradeDto>,
    pub catalog: CatalogDto,
    pub coverage: CoverageDto,
}

impl From<CatalogSegment> for SegmentDto {
    fn from(s: CatalogSegment) -> Self {
        Self {
            key: s.key,
            subsector: s.subsector,
            name: s.name,
            count: s.count,
            examples: s.examples,
            calculated: s.stability.map(Into::into),
        }
    }
}

impl From<CatalogSegment> for FundSegmentDto {
    fn from(s: CatalogSegment) -> Self {
        Self {
            key: s.key,
            name: s.name,
            count: s.count,
            examples: s.examples,
        }
    }
}

impl SealSettingsDto {
    fn new(choices: &Choices, catalog: Catalog) -> Self {
        let coverage = catalog.coverage;
        Self {
            limits: definitions()
                .map(|def| LimitDto {
                    key: def.name,
                    criterion: def.criterion,
                    kind: def.kind(),
                    role: def.role,
                    bound: def.bound,
                    unit: def.unit,
                    value: number(choices.limits.value(def.key)),
                    default: def.default,
                    min: def.min,
                    max: def.max,
                    integer: def.integer,
                    custom: choices.limits.custom(def.key).is_some(),
                })
                .collect(),
            grades: choices
                .grades
                .iter()
                .map(|(scope, key, grade)| GradeDto {
                    scope,
                    key: key.to_owned(),
                    grade,
                })
                .collect(),
            catalog: CatalogDto {
                sectors: catalog
                    .sectors
                    .into_iter()
                    .map(|s| SectorDto {
                        name: s.name,
                        count: s.count,
                        segments: s.segments.into_iter().map(SegmentDto::from).collect(),
                    })
                    .collect(),
                market_loss_percent: catalog.market_loss_percent.map(four_places),
                fund_segments: catalog
                    .fund_segments
                    .into_iter()
                    .map(FundSegmentDto::from)
                    .collect(),
            },
            coverage: CoverageDto {
                companies: coverage.companies,
                companies_graded: coverage.companies_graded,
                companies_calculated: coverage.companies_calculated,
                funds: coverage.funds,
                funds_graded: coverage.funds_graded,
            },
        }
    }
}

/// Os limites, as notas e o catálogo de segmentos, para as escolhas dadas.
async fn settings_with(store: &Store, choices: &Choices) -> ApiResult<SealSettingsDto> {
    let papers = store.seal_catalog_papers().await?;
    let catalog = Catalog::of(&papers, &choices.grades);
    Ok(SealSettingsDto::new(choices, catalog))
}

/// O corpo do `GET /seal/settings`, que o assistente também lê (`get_seal` sem
/// símbolos).
pub(crate) async fn settings_of(store: &Store, user: Uuid) -> ApiResult<SealSettingsDto> {
    let choices = store.seal_choices(user).await?;
    settings_with(store, &choices).await
}

/// `GET /seal/settings`.
pub async fn settings(
    AppStateOf(state): AppStateOf<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<SealSettingsDto>> {
    Ok(Json(settings_of(&state.store, user.id).await?))
}

/// A nota que o pedido manda pôr, ou `null` para tirar. É um tipo próprio, e não
/// um `Option` solto, porque o serde lê o `Option` ausente como `None`: quem
/// esquecesse o campo tiraria a nota sem querer.
#[derive(Debug, Clone, Deserialize)]
pub struct GradeOrNull(Option<String>);

/// Uma nota do pedido; `grade: null` tira. O campo é obrigatório: sem ele, o
/// pedido não diz se é para pôr ou tirar.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradeRequest {
    pub scope: String,
    pub key: String,
    pub grade: GradeOrNull,
}

/// O que muda: um limite `null` volta ao padrão.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealSettingsRequest {
    #[serde(default)]
    pub limits: BTreeMap<String, Option<Decimal>>,
    #[serde(default)]
    pub grades: Vec<GradeRequest>,
}

/// Uma nota do pedido com o escopo, a chave e a nota lidos.
fn grade_of(request: &GradeRequest) -> ApiResult<(GradeScope, String, Option<Grade>)> {
    let scope = GradeScope::parse(&request.scope).ok_or_else(|| {
        ApiError::validation(format!(
            "O escopo '{}' não existe: use sector, segment, fund_segment ou asset.",
            echo(&request.scope)
        ))
    })?;
    let grade = match request.grade.0.as_deref() {
        None => None,
        Some(text) => Some(Grade::parse(text).ok_or_else(|| {
            ApiError::validation(format!(
                "A nota '{}' não existe: use perennial, intermediate ou unstable.",
                echo(text)
            ))
        })?),
    };
    let key = match scope {
        GradeScope::Asset => request.key.trim().to_uppercase(),
        _ => request.key.trim().to_owned(),
    };
    if key.is_empty() || key.chars().count() > MAX_KEY_TEXT {
        return Err(ApiError::validation(format!(
            "A chave de uma nota tem de 1 a {MAX_KEY_TEXT} caracteres."
        )));
    }
    Ok((scope, key, grade))
}

/// O pedido lido, sem o que depende do banco.
fn patch_of(request: &SealSettingsRequest) -> ApiResult<SealPatch> {
    if request.grades.len() > MAX_GRADES {
        return Err(ApiError::validation(format!(
            "Um pedido muda até {MAX_GRADES} notas."
        )));
    }
    let limits = request
        .limits
        .iter()
        .map(|(name, value)| {
            let key = LimitKey::parse(name).ok_or_else(|| {
                ApiError::validation(format!("O limite '{}' não existe.", echo(name)))
            })?;
            Ok((key, *value))
        })
        .collect::<ApiResult<Vec<_>>>()?;
    let grades = request
        .grades
        .iter()
        .map(grade_of)
        .collect::<ApiResult<Vec<_>>>()?;
    let distinct: BTreeSet<(GradeScope, &str)> =
        grades.iter().map(|(s, k, _)| (*s, k.as_str())).collect();
    if distinct.len() != grades.len() {
        return Err(ApiError::validation(
            "A mesma chave veio em mais de uma nota do pedido.",
        ));
    }
    Ok(SealPatch { limits, grades })
}

/// A nota nova é só para o que existe hoje no catálogo.
async fn known_keys(store: &Store, patch: &SealPatch) -> ApiResult<()> {
    let added: Vec<&(GradeScope, String, Option<Grade>)> = patch
        .grades
        .iter()
        .filter(|(_, _, grade)| grade.is_some())
        .collect();
    if added.is_empty() {
        return Ok(());
    }
    let papers = store.seal_catalog_papers().await?;
    let catalog = Catalog::of(&papers, &Default::default());
    match added
        .iter()
        .find(|(scope, key, _)| !catalog.has(*scope, key))
    {
        None => Ok(()),
        Some((GradeScope::Asset, key, _)) => Err(ApiError::validation(format!(
            "O ativo '{}' não tem selo para receber nota.",
            echo(key)
        ))),
        Some((scope, key, _)) => Err(ApiError::validation(format!(
            "A chave '{}' não existe no escopo {}.",
            echo(key),
            scope.as_str()
        ))),
    }
}

/// Mudar os limites e as notas, a mesma regra da tela e do assistente
/// (`change`: a ação do assistente, no histórico na mesma transação). O pedido
/// vale inteiro ou não vale. Devolve se algo mudou.
pub(crate) async fn change_settings_in(
    store: &Store,
    user: Uuid,
    request: &SealSettingsRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<(Choices, bool)> {
    let patch = patch_of(request)?;
    known_keys(store, &patch).await?;
    Ok(store.change_seal(user, &patch, change).await??)
}

/// `PATCH /seal/settings`: só o que muda; responde o corpo do `GET`.
pub async fn change_settings(
    AppStateOf(state): AppStateOf<AppState>,
    user: CurrentUser,
    ApiJson(request): ApiJson<SealSettingsRequest>,
) -> ApiResult<Json<SealSettingsDto>> {
    let (choices, _) = change_settings_in(&state.store, user.id, &request, None).await?;
    Ok(Json(settings_with(&state.store, &choices).await?))
}

// ---------------------------------------------------------------- selo --

/// Os dois limites do critério; `listed_*`, só no lucro.
#[derive(Debug, Serialize)]
pub struct CriterionLimitsDto {
    pub met: f64,
    pub caution: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listed_met: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listed_caution: Option<f64>,
}

/// O tempo em bolsa (só no lucro).
#[derive(Debug, Serialize)]
pub struct ListingDto {
    pub listed_years: Option<i32>,
    pub listed_since: Option<String>,
}

/// A nota calculada da empresa e a conta dela.
#[derive(Debug, Serialize)]
pub struct StabilityDto {
    pub grade: Grade,
    pub segment_grade: Grade,
    pub history: History,
    pub segment_loss_percent: f64,
    pub market_loss_percent: f64,
    pub segment_companies: u32,
    pub essential: bool,
    pub loss_years: u32,
    /// Quais são os `loss_years`, em ordem crescente.
    pub loss_year_list: Vec<i32>,
    pub measured_years: u32,
    pub period: Option<Period>,
}

impl From<Stability> for StabilityDto {
    fn from(s: Stability) -> Self {
        Self {
            grade: s.grade(),
            segment_grade: s.segment_grade(),
            history: s.history(),
            segment_loss_percent: four_places(s.segment_loss_percent),
            market_loss_percent: four_places(s.market_loss_percent),
            segment_companies: s.segment_companies,
            essential: s.essential,
            loss_years: s.losses(),
            measured_years: s.measured_years,
            period: s.period(),
            loss_year_list: s.loss_years,
        }
    }
}

/// O segmento e a nota que valeu (só no critério da estabilidade).
#[derive(Debug, Serialize)]
pub struct SegmentReadingDto {
    pub grade: Option<Grade>,
    pub grade_scope: Option<GradeScope>,
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
    pub segment_key: Option<String>,
    /// Também com a nota da pessoa valendo; `null` onde não há conta.
    pub calculated: Option<StabilityDto>,
}

#[derive(Debug, Serialize)]
pub struct CriterionDto {
    pub criterion: Criterion,
    pub state: State,
    pub reason: Option<Reason>,
    pub value: Option<f64>,
    pub unit: Option<SealUnit>,
    pub limits: Option<CriterionLimitsDto>,
    pub facts: Vec<SealFact>,
    pub period: Option<Period>,
    pub source: SealSource,
    pub note: Option<Note>,
    #[serde(flatten)]
    pub listing: Option<ListingDto>,
    #[serde(flatten)]
    pub segment: Option<SegmentReadingDto>,
}

fn day(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

impl From<CriterionReading> for CriterionDto {
    fn from(c: CriterionReading) -> Self {
        Self {
            criterion: c.criterion,
            state: c.state,
            reason: c.reason,
            value: c.value.map(number),
            unit: c.unit,
            limits: c.limits.map(|l| CriterionLimitsDto {
                met: number(l.met),
                caution: number(l.caution),
                listed_met: l.listed.map(|(met, _)| number(met)),
                listed_caution: l.listed.map(|(_, caution)| number(caution)),
            }),
            facts: c.facts,
            period: c.period,
            source: c.source,
            note: c.note,
            listing: c.listing.map(|l| ListingDto {
                listed_years: l.years,
                listed_since: l.since.map(day),
            }),
            segment: c.segment.map(|s| SegmentReadingDto {
                grade: s.grade,
                grade_scope: s.grade_scope,
                sector: s.sector,
                subsector: s.subsector,
                segment: s.segment,
                segment_key: s.segment_key,
                calculated: s.calculated.map(Into::into),
            }),
        }
    }
}

/// O selo de um ativo.
#[derive(Debug, Serialize)]
pub struct SealDto {
    pub symbol: String,
    pub kind: Option<SealKind>,
    pub level: Level,
    pub reason: Option<NoSeal>,
    pub counts: Counts,
    pub criteria: Vec<CriterionDto>,
    /// Quando os números foram calculados; `null` se nunca foram.
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
}

impl From<PaperSeal> for SealDto {
    fn from(p: PaperSeal) -> Self {
        Self {
            symbol: p.symbol,
            kind: p.seal.kind,
            level: p.seal.level,
            reason: p.seal.reason,
            counts: p.seal.counts,
            criteria: p.seal.criteria.into_iter().map(Into::into).collect(),
            computed_at: p.computed_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SealsDto {
    /// A última rodada da tarefa; `null` antes da primeira.
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
    pub seals: BTreeMap<String, SealDto>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealsRequest {
    pub symbols: Vec<String>,
}

/// Um símbolo como os fatos o guardam: sem espaço nas pontas, em maiúsculas.
fn symbol_of(raw: &str) -> Option<String> {
    let symbol = raw.trim().to_uppercase();
    (1..=MAX_SYMBOL_TEXT)
        .contains(&symbol.chars().count())
        .then_some(symbol)
}

/// Os selos de até `max` símbolos (a tela e o assistente).
pub(crate) async fn seals_in(
    store: &Store,
    user: Uuid,
    raw: &[String],
    max: usize,
) -> ApiResult<SealsDto> {
    if raw.is_empty() || raw.len() > max {
        return Err(ApiError::validation(format!(
            "O pedido leva de 1 a {max} ativos."
        )));
    }
    let symbols: Vec<String> = raw
        .iter()
        .map(|s| symbol_of(s))
        .collect::<Option<BTreeSet<_>>>()
        .ok_or_else(|| {
            ApiError::validation(format!(
                "O código de um ativo tem de 1 a {MAX_SYMBOL_TEXT} caracteres."
            ))
        })?
        .into_iter()
        .collect();
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let read = seals_of(store, user, &symbols, today).await?;
    Ok(SealsDto {
        computed_at: read.computed_at,
        seals: read
            .seals
            .into_iter()
            .map(|p| (p.symbol.clone(), p.into()))
            .collect(),
    })
}

/// `POST /seals`: os selos de vários ativos. No corpo, não na URL: a carteira
/// não vai para log de endereço.
pub async fn seals(
    AppStateOf(state): AppStateOf<AppState>,
    user: CurrentUser,
    ApiJson(request): ApiJson<SealsRequest>,
) -> ApiResult<Json<SealsDto>> {
    Ok(Json(
        seals_in(&state.store, user.id, &request.symbols, MAX_SYMBOLS).await?,
    ))
}

/// `GET /seals/{symbol}`: o selo de um ativo.
pub async fn one(
    AppStateOf(state): AppStateOf<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<Json<SealDto>> {
    let symbol = symbol_of(&symbol).ok_or_else(ApiError::not_found)?;
    seals_in(&state.store, user.id, std::slice::from_ref(&symbol), 1)
        .await?
        .seals
        .remove(&symbol)
        .map(Json)
        .ok_or_else(ApiError::not_found)
}

// ---------------------------------------------------------- rastreador --

/// O selo na linha do Rastreador: o nível e o estado de cada critério.
#[derive(Debug, Serialize)]
pub struct RowSealDto {
    pub level: Level,
    pub reason: Option<NoSeal>,
    pub counts: Counts,
    pub states: BTreeMap<Criterion, State>,
}

impl From<&Seal> for RowSealDto {
    fn from(s: &Seal) -> Self {
        Self {
            level: s.level,
            reason: s.reason,
            counts: s.counts,
            states: s.criteria.iter().map(|c| (c.criterion, c.state)).collect(),
        }
    }
}

/// Os selos de um universo do Rastreador, com as escolhas da pessoa.
pub(super) struct UniverseSeals {
    seals: HashMap<String, Seal>,
    /// O papel que a tarefa ainda não calculou.
    pending: Seal,
}

impl UniverseSeals {
    pub(super) fn new(facts: HashMap<String, PaperFacts>, choices: &Choices, today: Date) -> Self {
        Self {
            seals: facts
                .into_iter()
                .map(|(symbol, facts)| {
                    let found = seal(&symbol, &facts, choices, today);
                    (symbol, found)
                })
                .collect(),
            pending: Seal::none(None, NoSeal::Pending),
        }
    }

    pub(super) fn of(&self, symbol: &str) -> &Seal {
        self.seals.get(symbol).unwrap_or(&self.pending)
    }

    /// Quantos papéis há em cada nível, com os seis sempre, entre os
    /// `universe` da tabela.
    pub(super) fn facets(&self, universe: i64) -> BTreeMap<Level, i64> {
        let mut out: BTreeMap<Level, i64> = Level::ALL.into_iter().map(|l| (l, 0)).collect();
        for found in self.seals.values() {
            *out.entry(found.level).or_default() += 1;
        }
        let known: i64 = out.values().sum();
        *out.entry(Level::None).or_default() += (universe - known).max(0);
        out
    }
}
