//! Mercado (docs/mercado.md, contrato em docs/api.md § Mercado): o rastreador,
//! a página de qualquer ativo da B3, os ativos seguidos e os filtros guardados.
//! Nada aqui é da carteira: não entra no aporte nem no patrimônio.

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use super::criteria::CriteriaDto;
use super::fundamentals::{AssetFundamentalsDto, FundMarketDto, RatesDto};
use super::movement::{last_reading, LastReadingDto, SessionStateDto};
use super::references::{CdiDto, RealRateDto};
use super::seal::{RowSealDto, UniverseSeals};
use super::{ApiJson, ApiPath, ApiQuery, AppState, CurrentUser};
use crate::criteria::{self, percent, Measured};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::fundamentals::AssetFundamentals;
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::parse_ticker;
use crate::domain::market::{
    change, reprice, stale_price, Criteria, CriteriaError, Direction, Kind, ScreenRow, SortField,
    SortKey,
};
use crate::domain::returns::{AssetReturn, Window};
use crate::domain::seal::Level;
use crate::error::{ApiError, ApiResult};
use crate::follows::{self, Follow};
use crate::fund_indicators;
use crate::market::probe_asset;
use crate::period_returns::{self, BenchmarkValue};
use crate::store::assistant_changes::NewChange;
use crate::store::market::{Facets, SavedScreen, ScreenLine};
use crate::store::{Store, StoreError};

/// Linhas por página do rastreador: a tabela inteira de um tipo cabe em uma.
pub const MAX_PAGE_SIZE: u32 = 500;
const DEFAULT_PAGE_SIZE: u32 = 500;

fn number(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

fn day(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// Os critérios recusados: `422`, com o código do benchmark desconhecido
/// (`benchmark_unknown`, com o texto pedido em `benchmark`) ou o de dado
/// inválido.
impl From<CriteriaError> for ApiError {
    fn from(error: CriteriaError) -> Self {
        match &error {
            CriteriaError::UnknownBenchmark(text) => {
                ApiError::benchmark_unknown(text, error.to_string())
            }
            _ => ApiError::validation(error.to_string()),
        }
    }
}

/// Os pregões efetivos do retorno no período de uma linha: o do
/// fechamento-base e o do fim (a nota de data da célula quando a linha foge
/// da janela comum).
#[derive(Debug, Serialize)]
pub struct ReturnDatesDto {
    pub base: String,
    pub end: String,
}

impl ReturnDatesDto {
    /// `None` quando o papel não tem a base ou o fim (o motivo vai em `gaps`).
    pub fn of(r: &AssetReturn) -> Option<Self> {
        Some(Self {
            base: day(r.base_price_date?),
            end: day(r.price_date?),
        })
    }
}

/// O período do retorno de um pedido do Rastreador, com a janela dele (a
/// resposta leva `null` no lugar antes da primeira montagem da tabela: sem
/// pregão, não há janela).
#[derive(Debug, Serialize)]
pub struct PeriodDto {
    /// `ytd` ou `12m`.
    pub code: &'static str,
    /// A janela nominal, a mesma de todos os papéis e benchmarks.
    pub base_date: String,
    /// A base efetiva comum: o último pregão em ou antes de `base_date`.
    pub base_session: Option<String>,
    pub end_date: String,
}

impl PeriodDto {
    /// `None` sem janela (a tabela ainda não foi montada).
    pub fn of(window: Option<Window>, base_session: Option<Date>) -> Option<Self> {
        window.map(|w| Self {
            code: w.period.as_str(),
            base_date: day(w.base_date),
            base_session: base_session.map(day),
            end_date: day(w.end_date),
        })
    }
}

/// Um benchmark do pedido, com o retorno dele no período.
#[derive(Debug, Serialize)]
pub struct BenchmarkDto {
    /// `IBOV`, `IFIX`, `SMLL`, `IDIV`, `IBXX`, `CDI` ou o ticker.
    pub code: String,
    pub label: String,
    /// `index`, `rate` (o CDI) ou `asset`.
    pub kind: &'static str,
    /// Fração; `null` só no padrão da classe ainda sem dado (com `gap`).
    pub total_return: Option<f64>,
    pub base_date: Option<String>,
    pub end_date: Option<String>,
    pub value_as_of: Option<String>,
    pub gap: Option<&'static str>,
}

impl From<&BenchmarkValue> for BenchmarkDto {
    fn from(b: &BenchmarkValue) -> Self {
        Self {
            code: b.benchmark.code().to_owned(),
            label: b.label.clone(),
            kind: b.kind(),
            total_return: b.total_return.map(number),
            base_date: b.window.map(|w| day(w.base_date)),
            end_date: b.window.map(|w| day(w.end_date)),
            value_as_of: b.value_as_of.map(day),
            gap: b.gap.map(|g| g.as_str()),
        }
    }
}

/// Uma linha como a tela lê: os números em `values`, os motivos em `gaps`.
#[derive(Debug, Serialize)]
pub struct MarketRowDto {
    pub symbol: String,
    pub kind: Kind,
    pub name: String,
    pub issuer: String,
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
    pub price: f64,
    pub price_date: String,
    pub liquidity: Option<f64>,
    pub sessions: i32,
    pub values: BTreeMap<&'static str, f64>,
    pub gaps: BTreeMap<&'static str, String>,
    pub judicial_recovery: Option<bool>,
    pub followed: bool,
    pub in_portfolio: bool,
    /// "Seus critérios": a parte calculável da nota pela régua da pessoa
    /// (`null` só fora do rastreador).
    pub criteria: Option<CriteriaDto>,
    /// O Selo Prumo, com os limites e as notas da pessoa (`null` fora do
    /// rastreador: lá vale o `/seals`).
    pub seal: Option<RowSealDto>,
    /// Os pregões efetivos do retorno no período do pedido (`null` fora do
    /// rastreador, ou sem a base ou o fim: o motivo vai em `gaps`).
    pub return_dates: Option<ReturnDatesDto>,
    /// O papel é um benchmark do pedido (só no rastreador).
    pub is_benchmark: bool,
    /// O fechamento (`price_date`) ficou mais de 5 pregões atrás do pregão da
    /// tabela (`as_of`), pelo calendário da B3 (`domain::market::stale_price`;
    /// só no rastreador).
    pub stale_price: bool,
}

impl MarketRowDto {
    fn new(row: &ScreenRow, followed: bool, in_portfolio: bool) -> Self {
        Self {
            symbol: row.symbol.clone(),
            kind: row.kind,
            name: row.name.clone(),
            issuer: row.issuer.clone(),
            sector: row.sector.clone(),
            subsector: row.subsector.clone(),
            segment: row.segment.clone(),
            price: number(row.price),
            price_date: day(row.price_date),
            liquidity: row.liquidity.map(number),
            sessions: row.sessions,
            values: row
                .values
                .iter()
                .map(|(i, v)| (i.column(), number(*v)))
                .collect(),
            gaps: row
                .gaps
                .iter()
                .map(|(i, g)| (i.column(), g.clone()))
                .collect(),
            judicial_recovery: row.judicial_recovery,
            followed,
            in_portfolio,
            criteria: None,
            seal: None,
            return_dates: None,
            is_benchmark: false,
            stale_price: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct FacetDto {
    pub name: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct FacetsDto {
    pub sectors: Vec<FacetDto>,
    pub segments: Vec<FacetDto>,
    /// Papéis na tabela do tipo, sem filtro.
    pub universe: i64,
    /// Desses, quantos ainda esperam o histórico para a valorização no
    /// período do pedido (`history_pending`).
    pub returns_pending: i64,
    /// Quantos papéis da tabela do tipo, sem filtro, há em cada nível do Selo
    /// Prumo da pessoa: os seis níveis sempre, somando `universe`.
    pub seals: BTreeMap<Level, i64>,
}

impl FacetsDto {
    fn new(facets: Facets, seals: &UniverseSeals) -> Self {
        let list = |items: Vec<(String, i64)>| {
            items
                .into_iter()
                .map(|(name, count)| FacetDto { name, count })
                .collect()
        };
        Self {
            sectors: list(facets.sectors),
            segments: list(facets.segments),
            universe: facets.total,
            returns_pending: facets.returns_pending,
            seals: seals.facets(facets.total),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ScreenPageDto {
    /// O pregão mais novo da tabela; `null` antes da primeira leitura.
    pub as_of: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub rows: Vec<MarketRowDto>,
    pub facets: FacetsDto,
    /// O período do retorno (`price_return`, `total_return`,
    /// `excess_return`) e a janela; `null` antes da primeira montagem da
    /// tabela.
    pub period: Option<PeriodDto>,
    /// Contra o que o `excess_return` mede, na ordem do pedido; sem escolha,
    /// o padrão da classe.
    pub benchmarks: Vec<BenchmarkDto>,
}

#[derive(Debug, Deserialize)]
pub struct ScreenRequest {
    #[serde(deserialize_with = "criteria_in_first_direction")]
    pub criteria: Criteria,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub page_size: Option<u32>,
}

/// Os critérios do `POST /market/screen`. Sem `direction`, a ordem pedida
/// abre na primeira direção do tipo da chave (número, maior primeiro; texto,
/// de A a Z), como o primeiro clique na tela. O filtro guardado e o
/// assistente (MCP) leem `Criteria` direto e continuam com o `asc` de
/// sempre: nada guardado muda de sentido.
fn criteria_in_first_direction<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Criteria, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let named = value.get("direction").is_some();
    let mut criteria: Criteria = serde_json::from_value(value).map_err(serde::de::Error::custom)?;
    if let Some(sort) = criteria.sort.filter(|_| !named) {
        criteria.direction = sort.first_direction();
    }
    Ok(criteria)
}

/// O que a pessoa segue e o que tem na carteira, para marcar as linhas.
pub(super) async fn marks(
    store: &Store,
    user: Uuid,
) -> ApiResult<(HashSet<String>, HashMap<String, Uuid>)> {
    let followed = store
        .market_follows(user)
        .await?
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    let held = store
        .assets(&store.person_scope(user).await?)
        .await?
        .into_iter()
        .filter(|a| matches!(a.asset_class, AssetClass::BrStocks | AssetClass::BrReits))
        .filter_map(|a| a.symbol.map(|s| (s.to_uppercase(), a.id)))
        .collect();
    Ok((followed, held))
}

/// A régua da pessoa nas linhas do rastreador: quem ela tem é medido pela
/// leitura da carteira (com a nota completa ao lado); o resto, pelo cache.
async fn measured_rows(
    store: &Store,
    user: Uuid,
    lines: &[ScreenLine],
    held: &HashMap<String, Uuid>,
) -> ApiResult<HashMap<String, Measured>> {
    let questions = store.questions(user).await?;
    let rows: Vec<&ScreenRow> = lines.iter().map(|l| &l.row).collect();
    let symbols: Vec<String> = rows.iter().map(|r| r.symbol.clone()).collect();
    let cache = store.auto_answers_for(&symbols).await?;
    let mut out = HashMap::with_capacity(rows.len());
    if rows.iter().any(|r| held.contains_key(&r.symbol)) {
        let scope = store.person_scope(user).await?;
        let view = crate::service::portfolio(store, user, &scope).await?;
        for a in &view.assets {
            let Some(symbol) = a.asset.symbol.as_deref().map(str::to_uppercase) else {
                continue;
            };
            if a.asset.market() == Market::B3 && held.contains_key(&symbol) {
                if let Some(m) = criteria::measure_held(a, &questions) {
                    out.insert(symbol, m);
                }
            }
        }
    }
    for row in rows {
        if !out.contains_key(&row.symbol) {
            let questionnaire = criteria::universe_questionnaire(row.kind);
            out.insert(
                row.symbol.clone(),
                criteria::measure_outside(&questions, questionnaire, &row.symbol, &cache),
            );
        }
    }
    Ok(out)
}

/// Os mínimos de "Seus critérios" (em %): quem não tem o número não passa.
fn passes(criteria: &Criteria, m: &Measured) -> bool {
    let at_least = |min: Option<Decimal>, value: Option<Decimal>| {
        min.is_none_or(|min| value.is_some_and(|v| v >= min))
    };
    at_least(criteria.adherence_min, percent(m.score.adherence()))
        && at_least(criteria.coverage_min, percent(m.score.coverage()))
}

/// A página pela régua da pessoa: da tabela inteira (`all`), as linhas que
/// passam nos mínimos dela, na ordem da aderência quando ela pede, e o total
/// das que passam.
fn personal_page(
    criteria: &Criteria,
    all: Vec<ScreenLine>,
    measured: &HashMap<String, Measured>,
    offset: i64,
    page_size: u32,
) -> (i64, Vec<ScreenLine>) {
    let mut kept: Vec<ScreenLine> = all
        .into_iter()
        .filter(|l| {
            measured
                .get(&l.row.symbol)
                .is_some_and(|m| passes(criteria, m))
        })
        .collect();
    if criteria.sort == Some(SortKey::Field(SortField::Criteria)) {
        let adherence = |l: &ScreenLine| {
            measured
                .get(&l.row.symbol)
                .and_then(|m| m.score.adherence())
        };
        kept.sort_by(|a, b| match (adherence(a), adherence(b)) {
            (Some(x), Some(y)) => match criteria.direction {
                Direction::Asc => x.cmp(&y),
                Direction::Desc => y.cmp(&x),
            }
            .then_with(|| a.row.symbol.cmp(&b.row.symbol)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.row.symbol.cmp(&b.row.symbol),
        });
    }
    let total = i64::try_from(kept.len()).unwrap_or(i64::MAX);
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    let lines: Vec<ScreenLine> = kept
        .into_iter()
        .skip(start)
        .take(page_size as usize)
        .collect();
    (total, lines)
}

/// As linhas cujo selo está entre os níveis pedidos (sem nível, todas).
fn with_seal(
    criteria: &Criteria,
    mut lines: Vec<ScreenLine>,
    seals: &UniverseSeals,
) -> Vec<ScreenLine> {
    if !criteria.seals.is_empty() {
        lines.retain(|l| criteria.seals.contains(&seals.of(&l.row.symbol).level));
    }
    lines
}

/// A tabela inteira de um tipo cabe aqui (o rastreador tem centenas).
const WHOLE_TABLE: i64 = 5000;

/// `POST /market/screen`: as linhas que passam nos critérios da pessoa. A
/// ordem padrão é o ticker; "Seus critérios" só ordena quando ela pede, e o
/// Selo Prumo só filtra. O retorno no período vem no período e contra o
/// benchmark do pedido (`period_returns`).
pub async fn screen(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(request): ApiJson<ScreenRequest>,
) -> ApiResult<Json<ScreenPageDto>> {
    let page = request.page.unwrap_or(1).max(1);
    let page_size = request
        .page_size
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);
    Ok(Json(
        screen_page(&state.store, user.id, &request.criteria, page, page_size).await?,
    ))
}

/// Uma página do rastreador com os critérios conferidos (`Criteria::validate`):
/// a de `POST /market/screen`, que o assistente também lê pelo MCP
/// (`screen_assets`, com páginas menores). `page` começa em 1.
///
/// A rodada, os benchmarks, a página e as contagens vêm de uma leitura só
/// (`Store::market_snapshot`): uma troca da tabela no meio não mistura dois
/// pregões. A leitura fecha antes das marcas, das notas e das escolhas do selo
/// da pessoa (outra conexão do pool).
pub(crate) async fn screen_page(
    store: &Store,
    user: Uuid,
    criteria_in: &Criteria,
    page: u32,
    page_size: u32,
) -> ApiResult<ScreenPageDto> {
    criteria_in.validate()?;
    let offset = i64::from(page - 1) * i64::from(page_size);
    let personal = criteria_in.personal();
    let mut market = store.market_snapshot().await?;
    let run = market.screen_run().await?;
    let returns = period_returns::screen_returns(&mut market, criteria_in, run.session).await?;
    // A régua da pessoa mede a tabela inteira (pelo ticker), filtra, ordena
    // se ela pediu, e só então pagina.
    let (limit, from) = if personal {
        (WHOLE_TABLE, 0)
    } else {
        (i64::from(page_size), offset)
    };
    // Com faixa no `excess_return`, o benchmark que é papel sai do resultado
    // (antes da contagem e da página): a diferença dele para si mesmo é 0.
    let hidden = returns.hidden_benchmarks(criteria_in);
    let (count, read) = market
        .screen_page(
            criteria_in,
            returns.window,
            returns.excess_over,
            &hidden,
            limit,
            from,
        )
        .await?;
    let facets = market
        .screen_facets(criteria_in.universe, returns.period, returns.window)
        .await?;
    let facts = market.seal_facts(criteria_in.universe).await?;
    market.finish().await?;
    let choices = store.seal_choices(user).await?;
    let seals = UniverseSeals::new(facts, &choices, today_in_brazil(OffsetDateTime::now_utc()));
    // O selo filtra antes da régua: só o que passa é medido.
    let read = with_seal(criteria_in, read, &seals);
    let (followed, held) = marks(store, user).await?;
    let measured = measured_rows(store, user, &read, &held).await?;
    let (total, lines) = if personal {
        personal_page(criteria_in, read, &measured, offset, page_size)
    } else {
        (count, read)
    };
    Ok(ScreenPageDto {
        as_of: run.session.map(day),
        computed_at: run.computed_at,
        total,
        page,
        page_size,
        rows: lines
            .iter()
            .map(|l| {
                let symbol = &l.row.symbol;
                let mut dto =
                    MarketRowDto::new(&l.row, followed.contains(symbol), held.contains_key(symbol));
                dto.criteria = measured.get(symbol).map(CriteriaDto::of);
                dto.seal = Some(seals.of(symbol).into());
                dto.return_dates = l.returns.as_ref().and_then(ReturnDatesDto::of);
                dto.is_benchmark = returns.is_benchmark(symbol);
                dto.stale_price = run
                    .session
                    .is_some_and(|as_of| stale_price(l.row.price_date, as_of));
                dto
            })
            .collect(),
        facets: FacetsDto::new(facets, &seals),
        period: PeriodDto::of(returns.window, returns.base_session),
        benchmarks: returns.benchmarks.iter().map(BenchmarkDto::from).collect(),
    })
}

/// O preço de agora de um papel: o ao vivo (o mesmo `quotes` da carteira),
/// quando ele é mais novo que o fechamento da tabela; a variação do dia contra
/// o fechamento do pregão anterior ao dele.
#[derive(Debug, Serialize)]
pub struct PriceNowDto {
    pub price: f64,
    /// `live`: cotação ao vivo (Yahoo, com o atraso do dado gratuito);
    /// `close`: o fechamento da série diária da B3.
    pub source: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    pub as_of: OffsetDateTime,
    pub previous_close: Option<f64>,
    pub previous_date: Option<String>,
    /// Fração (0,012 = +1,2%).
    pub day_change: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct MarketAssetDto {
    #[serde(flatten)]
    pub row: MarketRowDto,
    pub isin: String,
    pub now: PriceNowDto,
    /// O id do ativo na carteira, se a pessoa tem.
    pub asset_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
}

fn brazil_date(at: OffsetDateTime) -> Date {
    UtcOffset::from_hms(-3, 0, 0).map_or(at.date(), |o| at.to_offset(o).date())
}

fn close_time(date: Date) -> OffsetDateTime {
    // O fechamento da B3 é às 17h de Brasília (20h UTC); a hora é só a marca.
    date.with_hms(20, 0, 0).map_or(
        OffsetDateTime::UNIX_EPOCH,
        time::PrimitiveDateTime::assume_utc,
    )
}

/// Põe o preço de agora nas linhas (o ao vivo, quando mais novo).
pub(super) async fn priced(
    store: &Store,
    rows: Vec<ScreenRow>,
) -> ApiResult<Vec<(ScreenRow, PriceNowDto)>> {
    let symbols: Vec<String> = rows
        .iter()
        .filter_map(|r| Market::B3.quote_symbol(&r.symbol))
        .collect();
    let live = store.quotes(&symbols).await?;
    let mut out = Vec::with_capacity(rows.len());
    let mut wanted_before: Vec<(usize, Date)> = Vec::new();
    for mut row in rows {
        let quote = Market::B3
            .quote_symbol(&row.symbol)
            .and_then(|s| live.get(&s))
            .filter(|q| q.currency == "BRL" && q.price > Decimal::ZERO)
            .filter(|q| brazil_date(q.as_of()) >= row.price_date);
        let now = match quote {
            Some(q) => {
                let at = q.as_of();
                reprice(&mut row, q.price);
                wanted_before.push((out.len(), brazil_date(at)));
                PriceNowDto {
                    price: number(q.price),
                    source: "live",
                    as_of: at,
                    previous_close: None,
                    previous_date: None,
                    day_change: None,
                }
            }
            None => PriceNowDto {
                price: number(row.price),
                source: "close",
                as_of: close_time(row.price_date),
                previous_close: row.previous_close.map(number),
                previous_date: None,
                day_change: change(row.price, row.previous_close).map(number),
            },
        };
        out.push((row, now));
    }
    // A base do ao vivo: o último fechamento da série antes do dia da cotação.
    for (index, date) in wanted_before {
        let symbol = out[index].0.symbol.clone();
        let before = store
            .market_close_before(std::slice::from_ref(&symbol), date)
            .await?;
        if let Some((previous_date, previous)) = before.get(&symbol) {
            let (row, now) = &mut out[index];
            now.previous_close = Some(number(*previous));
            now.previous_date = Some(day(*previous_date));
            now.day_change = change(row.price, Some(*previous)).map(number);
        }
    }
    Ok(out)
}

pub(super) fn valid_symbol(raw: &str) -> ApiResult<String> {
    let upper = raw.trim().to_ascii_uppercase();
    match parse_ticker(&upper) {
        Some(ticker) if ticker.code == upper => Ok(upper),
        _ => Err(ApiError::not_found()),
    }
}

/// O corpo da página: o papel e a leitura do último pregão dele
/// (docs/movimento.md; `null` sem leitura).
#[derive(Debug, Serialize)]
pub struct AssetPageDto {
    #[serde(flatten)]
    pub asset: MarketAssetDto,
    pub movement: Option<LastReadingDto>,
    pub session_state: SessionStateDto,
}

/// `GET /market/assets/{symbol}`: a página de qualquer ação ou FII da B3.
pub async fn asset(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<Json<AssetPageDto>> {
    let symbol = valid_symbol(&symbol)?;
    let mut found = state
        .store
        .market_screen_rows(std::slice::from_ref(&symbol))
        .await?;
    let row = found.remove(&symbol).ok_or_else(ApiError::not_found)?;
    let run = state.store.market_screen_run().await?;
    let (followed, held) = marks(&state.store, user.id).await?;
    let (row, now) = priced(&state.store, vec![row])
        .await?
        .pop()
        .ok_or_else(ApiError::internal)?;
    let (session_state, movement) =
        last_reading(&state.store, &symbol, OffsetDateTime::now_utc()).await?;
    let asset = MarketAssetDto {
        isin: row.isin.clone(),
        asset_id: held.get(&row.symbol).copied(),
        row: MarketRowDto::new(
            &row,
            followed.contains(&row.symbol),
            held.contains_key(&row.symbol),
        ),
        now,
        computed_at: run.computed_at,
    };
    Ok(Json(AssetPageDto {
        asset,
        movement,
        session_state,
    }))
}

#[derive(Debug, Serialize)]
pub struct FollowDto {
    pub symbol: String,
    #[serde(with = "time::serde::rfc3339")]
    pub followed_at: OffsetDateTime,
    /// `null` quando o papel não está na tabela (deixou de negociar, ou a
    /// tabela ainda não foi montada).
    pub asset: Option<MarketAssetDto>,
    /// O andamento do questionário de estudo; `null` na carteira (lá vale a
    /// nota) ou fora da tabela.
    pub questionnaire: Option<super::answers::QuestionnaireProgressDto>,
}

#[derive(Debug, Serialize)]
pub struct FollowsDto {
    pub follows: Vec<FollowDto>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
}

/// `GET /market/follows`: os ativos que a pessoa segue, com o preço de agora.
pub async fn follows(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<FollowsDto>> {
    let list = state.store.market_follows(user.id).await?;
    let symbols: Vec<String> = list.iter().map(|(s, _)| s.clone()).collect();
    let rows = state.store.market_screen_rows(&symbols).await?;
    let run = state.store.market_screen_run().await?;
    let (_, held) = marks(&state.store, user.id).await?;
    let outside: Vec<String> = symbols
        .iter()
        .filter(|s| !held.contains_key(*s))
        .cloned()
        .collect();
    let progress = crate::answers::b3_progress(&state.store, user.id, &outside).await?;
    let mut priced_rows: HashMap<String, (ScreenRow, PriceNowDto)> =
        priced(&state.store, rows.into_values().collect())
            .await?
            .into_iter()
            .map(|(row, now)| (row.symbol.clone(), (row, now)))
            .collect();
    Ok(Json(FollowsDto {
        follows: list
            .into_iter()
            .map(|(symbol, followed_at)| {
                let asset = priced_rows
                    .remove(&symbol)
                    .map(|(row, now)| MarketAssetDto {
                        isin: row.isin.clone(),
                        asset_id: held.get(&row.symbol).copied(),
                        row: MarketRowDto::new(&row, true, held.contains_key(&row.symbol)),
                        now,
                        computed_at: run.computed_at,
                    });
                FollowDto {
                    questionnaire: progress.get(&symbol).map(Into::into),
                    symbol,
                    followed_at,
                    asset,
                }
            })
            .collect(),
        computed_at: run.computed_at,
    }))
}

/// `PUT /market/follows/{symbol}`: segue um papel do universo (seguir de novo
/// não muda nada). O preço ao vivo passa a acompanhá-lo (a cotação e a
/// assinatura do streamer).
pub async fn follow(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<StatusCode> {
    let symbol = valid_symbol(&symbol).map_err(|_| ApiError::validation("Simbolo invalido."))?;
    let now = OffsetDateTime::now_utc();
    match follows::follow_b3(&state.store, &state.quotes, user.id, &symbol, now, None).await? {
        Some(Follow::Added | Follow::Kept) => Ok(StatusCode::NO_CONTENT),
        Some(Follow::Full) => Err(follow_limit()),
        None => Err(ApiError::validation(
            "Simbolo fora do universo de acoes e FIIs da B3.",
        )),
    }
}

/// O limite de papéis seguidos da B3.
pub(super) fn follow_limit() -> ApiError {
    ApiError::validation(format!(
        "Limite de {} ativos seguidos.",
        follows::MAX_FOLLOWS
    ))
}

/// `DELETE /market/follows/{symbol}`.
pub async fn unfollow(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<StatusCode> {
    let symbol = valid_symbol(&symbol)?;
    if follows::unfollow_b3(&state.store, &state.quotes, user.id, &symbol, None).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

#[derive(Debug, Serialize)]
pub struct SavedScreenDto {
    pub id: Uuid,
    pub name: String,
    pub criteria: serde_json::Value,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl From<SavedScreen> for SavedScreenDto {
    fn from(s: SavedScreen) -> Self {
        Self {
            id: s.id,
            name: s.name,
            criteria: s.criteria,
            created_at: s.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SavedScreensDto {
    pub screens: Vec<SavedScreenDto>,
}

pub async fn saved_screens(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<SavedScreensDto>> {
    let screens = state.store.saved_screens(user.id).await?;
    Ok(Json(SavedScreensDto {
        screens: screens.into_iter().map(SavedScreenDto::from).collect(),
    }))
}

#[derive(Debug, Deserialize)]
pub struct SaveScreenRequest {
    pub name: String,
    pub criteria: serde_json::Value,
}

/// `POST /market/screens`: guarda os critérios com um nome.
pub async fn save_screen(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(request): ApiJson<SaveScreenRequest>,
) -> ApiResult<(StatusCode, Json<SavedScreenDto>)> {
    let saved = save_screen_in(
        &state.store,
        user.id,
        &request,
        OffsetDateTime::now_utc(),
        None,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(saved.into())))
}

/// Guardar um filtro, a mesma regra da tela e do assistente (`change`: a
/// ação do assistente, no histórico na mesma transação): o nome de 1 a 60
/// caracteres, os critérios válidos, o limite de 50 e o nome único.
pub(crate) async fn save_screen_in(
    store: &Store,
    user: Uuid,
    request: &SaveScreenRequest,
    now: OffsetDateTime,
    change: Option<&NewChange<'_>>,
) -> ApiResult<SavedScreen> {
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(ApiError::validation(
            "O nome precisa ter de 1 a 60 caracteres.",
        ));
    }
    let criteria: Criteria = serde_json::from_value(request.criteria.clone())
        .map_err(|e| ApiError::validation(e.to_string()))?;
    criteria.validate()?;
    store
        .save_screen(user, name, &request.criteria, now, change)
        .await
        .map_err(|e| match e {
            StoreError::Duplicate => ApiError {
                status: StatusCode::CONFLICT,
                code: "screen_name_taken",
                title: "Ja existe um filtro com esse nome",
                detail: "Escolha outro nome para o filtro.".to_owned(),
                extensions: Vec::new(),
            },
            other => other.into(),
        })
}

pub async fn delete_screen(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    state.store.delete_screen(user.id, id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct FundamentalsQuery {
    /// `br_stocks` ou `br_reits` (B3), `intl_stocks` ou `us_reits` (SEC); sem
    /// ela, o tipo da tabela do mercado.
    #[serde(default)]
    pub class: Option<AssetClass>,
}

#[derive(Debug, Serialize)]
pub struct SymbolFundamentalsDto {
    pub asset: AssetFundamentalsDto,
    pub rates: RatesDto,
}

/// `GET /market/assets/{symbol}/fundamentals`: os fundamentos de um papel
/// pelo símbolo, da carteira ou não (as seções da folha do ativo e da página
/// de qualquer ativo).
pub async fn fundamentals(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
    ApiQuery(query): ApiQuery<FundamentalsQuery>,
) -> ApiResult<Json<SymbolFundamentalsDto>> {
    // Ações Internacionais e REITs: a SEC (docs/fundamentos.md, seção EUA).
    if query.class.is_some_and(super::us_fundamentals::us_class) {
        return super::us_fundamentals::symbol_fundamentals(&state, user.id, &symbol).await;
    }
    let symbol = valid_symbol(&symbol)?;
    let kind = match query.class {
        Some(AssetClass::BrReits) => Kind::Fund,
        Some(AssetClass::BrStocks) => Kind::Stock,
        Some(_) => return Err(ApiError::validation("Classe sem fundamentos.")),
        None => state
            .store
            .market_screen_rows(std::slice::from_ref(&symbol))
            .await?
            .remove(&symbol)
            .map(|r| r.kind)
            .ok_or_else(ApiError::not_found)?,
    };
    let probe = probe_asset(&symbol, kind);
    let by_symbol = state.store.fundamentals_for_assets(&[&probe]).await?;
    let fundamentals = by_symbol
        .get(&symbol)
        .cloned()
        .unwrap_or(AssetFundamentals::Unsupported(
            crate::domain::fundamentals::Unsupported::Pending,
        ));
    let (_, held) = marks(&state.store, user.id).await?;
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let mut dto = AssetFundamentalsDto::new(
        held.get(&symbol).copied().unwrap_or(Uuid::nil()),
        &symbol,
        &fundamentals,
    );
    if let (Some(fund), AssetFundamentals::Fund(_)) = (dto.fund.as_mut(), &fundamentals) {
        let price = match Market::B3.quote_symbol(&symbol) {
            Some(quote) => state
                .store
                .quotes(std::slice::from_ref(&quote))
                .await?
                .remove(&quote)
                .map(|q| q.price),
            None => None,
        };
        let market =
            fund_indicators::market_of(&state.store, &[(symbol.clone(), price)], today).await?;
        fund.market = market.get(&symbol).map(FundMarketDto::from);
    }
    Ok(Json(SymbolFundamentalsDto {
        asset: dto,
        rates: RatesDto {
            cdi_12m: state.store.cdi_12m(today).await?.map(CdiDto::from),
            real_rate: state.store.real_rate().await?.map(RealRateDto::from),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::market::Indicator;

    fn request(criteria: serde_json::Value) -> Criteria {
        serde_json::from_value::<ScreenRequest>(serde_json::json!({ "criteria": criteria }))
            .unwrap()
            .criteria
    }

    #[test]
    fn without_direction_the_key_opens_in_its_first_direction() {
        let roe = request(serde_json::json!({ "universe": "stocks", "sort": "roe" }));
        assert_eq!(roe.sort, Some(SortKey::Indicator(Indicator::Roe)));
        assert_eq!(roe.direction, Direction::Desc);
        let mine = request(serde_json::json!({ "universe": "funds", "sort": "criteria" }));
        assert_eq!(mine.direction, Direction::Desc);
        let name = request(serde_json::json!({ "universe": "stocks", "sort": "name" }));
        assert_eq!(name.direction, Direction::Asc);
        // Sem `sort`, o ticker de sempre, do A ao Z.
        let plain = request(serde_json::json!({ "universe": "stocks" }));
        assert_eq!((plain.sort, plain.direction), (None, Direction::Asc));
    }

    #[test]
    fn the_named_direction_wins_and_saved_criteria_do_not_change() {
        let asc = request(serde_json::json!({
            "universe": "stocks", "sort": "roe", "direction": "asc"
        }));
        assert_eq!(asc.direction, Direction::Asc);
        // O filtro guardado e o MCP leem `Criteria` direto: o `asc` de sempre.
        let saved: Criteria =
            serde_json::from_value(serde_json::json!({ "universe": "stocks", "sort": "roe" }))
                .unwrap();
        assert_eq!(saved.direction, Direction::Asc);
        assert!(serde_json::from_value::<ScreenRequest>(serde_json::json!({
            "criteria": { "universe": "stocks", "direction": "down" }
        }))
        .is_err());
    }
}
