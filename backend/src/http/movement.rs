//! O movimento dos papéis (docs/movimento.md; contrato em docs/api.md,
//! "Movimentos"): `GET /market/assets/{symbol}/movement`, `GET
//! /market/movements` e `GET /portfolio/movement`. Só lê a última rodada da
//! tarefa (`crate::movement`); nada é calculado na hora, nem busca fora.
//!
//! Percentual em pontos (`-8.4` é −8,40%), razão em vezes, dinheiro em reais.
//! O que falta é `null`, com o motivo no campo ao lado.
//!
//! O MCP (`get_movements`, `get_asset_movement`) lê os mesmos corpos.

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::us_fundamentals::valid_us_symbol;
use super::{ApiPath, ApiQuery, AppState, CurrentUser};
use crate::b3_history::read::normalize_symbol;
use crate::domain::asset_class::Market;
use crate::domain::movement::moment::{Computing, MarketState, NoSession};
use crate::domain::movement::{
    median, session_state, Coverage, Group, Reading, SessionState, StockEvent, UNUSUAL_Z, WINDOW,
};
use crate::domain::portfolio::Scope;
use crate::error::{ApiError, ApiResult};
use crate::store::movement::read::{CrowdRow, DayRow, ListRow, PaperRow, PeriodRow, Periods};
use crate::store::{Asset, Store, StoreError};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// As casas de uma razão e de um percentual, e as da parte dos títulos
/// emitidos, que num papel grande é pequena.
const RATIO_DP: i32 = 4;
const SHARE_DP: i32 = 6;

fn rounded(value: f64, places: i32) -> f64 {
    let unit = 10_f64.powi(places);
    (value * unit).round() / unit
}

fn ratio(value: Option<f64>) -> Option<f64> {
    value.map(|v| rounded(v, RATIO_DP))
}

/// Quantas oscilações normais, sem o sinal.
fn times(z: Option<f64>) -> Option<f64> {
    ratio(z.map(f64::abs))
}

fn percent(fraction: Option<f64>) -> Option<f64> {
    fraction.map(|f| rounded(f * 100.0, RATIO_DP))
}

fn share_percent(fraction: Option<f64>) -> Option<f64> {
    fraction.map(|f| rounded(f * 100.0, SHARE_DP))
}

/// Em que momento do dia a bolsa está, e até onde a leitura vai.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct SessionStateDto {
    pub state: MarketState,
    #[serde(with = "iso_date")]
    pub today: Date,
    pub closure: Option<NoSession>,
    #[serde(with = "iso_date::option")]
    pub last_session: Option<Date>,
    pub computing: Option<Computing>,
}

impl From<SessionState> for SessionStateDto {
    fn from(s: SessionState) -> Self {
        Self {
            state: s.state,
            today: s.today,
            closure: s.closure,
            last_session: s.last_session,
            computing: s.computing,
        }
    }
}

/// O momento de agora e quando a leitura saiu.
async fn moment(
    store: &Store,
    now: OffsetDateTime,
) -> Result<(SessionStateDto, Option<OffsetDateTime>), StoreError> {
    let published = store.movement_published().await?;
    let known = match published {
        Some(_) => WINDOW,
        None => store.movement_known_sessions(WINDOW).await?,
    };
    let state = session_state(now, published.map(|p| p.session), known);
    Ok((state.into(), published.map(|p| p.computed_at)))
}

// -------------------------------------------------------- um papel --

/// A leitura do último pregão, para a faixa de números da página do ativo.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LastReadingDto {
    #[serde(with = "iso_date")]
    pub session: Date,
    pub reading: String,
}

/// O que a página do ativo mostra antes de abrir a seção.
pub(super) async fn last_reading(
    store: &Store,
    symbol: &str,
    now: OffsetDateTime,
) -> Result<(SessionStateDto, Option<LastReadingDto>), StoreError> {
    let (state, _) = moment(store, now).await?;
    let Some(session) = state.last_session else {
        return Ok((state, None));
    };
    let found = store.movement_of(session, &[symbol.to_owned()]).await?;
    let reading = found.into_iter().next().map(|row| LastReadingDto {
        session,
        reading: row.reading,
    });
    Ok((state, reading))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SectorDto {
    pub name: String,
    /// Os papéis do setor que negociaram no último pregão.
    pub papers: i32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SiblingDto {
    pub symbol: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SiblingDayDto {
    pub change_percent: Option<f64>,
    pub reading: String,
}

/// Os 5 ou os 20 pregões até o dia.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PeriodDto {
    /// O pregão de partida.
    pub from: Option<String>,
    pub change_percent: Option<f64>,
    pub beyond_market_percent: Option<f64>,
    pub times_usual: Option<f64>,
    pub unusual: Option<bool>,
    pub volume_ratio: Option<f64>,
    pub gap: Option<String>,
}

impl From<&PeriodRow> for PeriodDto {
    fn from(p: &PeriodRow) -> Self {
        Self {
            from: p.from.clone(),
            change_percent: percent(p.change),
            beyond_market_percent: percent(p.beyond_market),
            times_usual: times(p.z),
            unusual: p.z.map(|z| z.abs() >= UNUSUAL_Z),
            volume_ratio: ratio(p.value_ratio),
            gap: p.gap.clone(),
        }
    }
}

type PeriodsDto = BTreeMap<String, PeriodDto>;

fn periods(rows: &Periods) -> PeriodsDto {
    rows.iter()
        .map(|(sessions, period)| (sessions.clone(), period.into()))
        .collect()
}

/// O que o papel teve na abertura do dia, já descontado na variação.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NoteDto {
    /// Abriu sem o provento de `amount` reais por título.
    ExIncome {
        amount: f64,
    },
    Split,
    ReverseSplit,
    Bonus,
}

fn notes(day: &DayRow) -> Vec<NoteDto> {
    let income = (day.cash > 0.0).then_some(NoteDto::ExIncome { amount: day.cash });
    let event = day.stock_event.as_deref().and_then(StockEvent::parse);
    let event = event.map(|event| match event {
        StockEvent::Split => NoteDto::Split,
        StockEvent::ReverseSplit => NoteDto::ReverseSplit,
        StockEvent::Bonus => NoteDto::Bonus,
    });
    income.into_iter().chain(event).collect()
}

/// Um pregão do papel.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MovementDayDto {
    #[serde(with = "iso_date")]
    pub session: Date,
    pub reading: String,
    pub reasons: Vec<String>,
    /// O último negócio antes deste pregão.
    #[serde(with = "iso_date::option")]
    pub last_trade_session: Option<Date>,
    pub sessions_since_trade: Option<i32>,
    pub last_trade_price: Option<f64>,
    pub valid_days: i32,
    pub close: Option<f64>,
    pub average_price: Option<f64>,
    pub previous_close: Option<f64>,
    pub adjusted_close: Option<f64>,
    pub change_percent: Option<f64>,
    pub average_change_percent: Option<f64>,
    pub market_change_percent: Option<f64>,
    pub market_times_usual: Option<f64>,
    pub beyond_market_percent: Option<f64>,
    pub usual_move_percent: Option<f64>,
    pub times_usual: Option<f64>,
    pub follow_through: Option<f64>,
    pub trades: Option<f64>,
    pub normal_trades: Option<f64>,
    pub volume: Option<f64>,
    pub normal_volume: Option<f64>,
    pub volume_ratio: Option<f64>,
    pub quantity: Option<f64>,
    pub normal_quantity: Option<f64>,
    pub issued_share_percent: Option<f64>,
    pub normal_issued_share_percent: Option<f64>,
    pub issued_gap: Option<String>,
    pub sector_change_percent: Option<f64>,
    pub sector_papers: i32,
    pub sibling: Option<SiblingDayDto>,
    pub periods: PeriodsDto,
    pub notes: Vec<NoteDto>,
}

impl MovementDayDto {
    fn new(day: &DayRow, issued_gap: Option<&String>) -> Self {
        Self {
            session: day.trade_date,
            reading: day.reading.clone(),
            reasons: day.reasons.clone(),
            last_trade_session: day.last_trade,
            sessions_since_trade: day.idle_sessions,
            last_trade_price: day.last_price,
            valid_days: day.valid_days,
            close: day.close,
            average_price: ratio(day.average),
            previous_close: day.close.and(day.last_price),
            adjusted_close: ratio(day.adjusted_close),
            change_percent: percent(day.change),
            average_change_percent: percent(day.average_change),
            market_change_percent: percent(Some(day.market)),
            market_times_usual: times(day.market_z),
            beyond_market_percent: percent(day.beyond_market),
            usual_move_percent: percent(day.usual_move),
            times_usual: times(day.z),
            follow_through: ratio(day.follow_through),
            trades: day.trades,
            normal_trades: day.usual_trades,
            volume: day.value,
            normal_volume: day.usual_value,
            volume_ratio: ratio(day.value_ratio),
            quantity: day.quantity,
            normal_quantity: ratio(day.usual_quantity),
            issued_share_percent: share_percent(day.turnover),
            normal_issued_share_percent: share_percent(day.usual_turnover),
            issued_gap: issued_gap.cloned(),
            sector_change_percent: percent(day.sector_change),
            sector_papers: day.sector_papers,
            sibling: day.sibling_reading.clone().map(|reading| SiblingDayDto {
                change_percent: percent(day.sibling_change),
                reading,
            }),
            periods: periods(&day.periods.0),
            notes: notes(day),
        }
    }
}

/// O pregão de hoje, em andamento ou à espera do arquivo: preço e quantidade,
/// sem leitura.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LiveDto {
    pub status: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    pub as_of: Option<OffsetDateTime>,
    pub price: Option<f64>,
    pub change_percent: Option<f64>,
    pub previous_close: Option<f64>,
    #[serde(with = "iso_date::option")]
    pub previous_session: Option<Date>,
    pub quantity: Option<f64>,
    pub normal_quantity: Option<f64>,
    pub usual_move_percent: Option<f64>,
    pub issued_share_percent: Option<f64>,
    pub normal_issued_share_percent: Option<f64>,
}

/// `GET /market/assets/{symbol}/movement`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AssetMovementDto {
    pub symbol: String,
    pub coverage: Coverage,
    pub group: Option<String>,
    pub kind: Option<String>,
    pub share_class: Option<String>,
    pub session_state: SessionStateDto,
    pub sector: Option<SectorDto>,
    pub sibling: Option<SiblingDto>,
    pub judicial_recovery: bool,
    pub typical_unusual_days: Option<i64>,
    /// Do mais velho ao mais novo, com os sem leitura e os sem negócio.
    pub days: Vec<MovementDayDto>,
    pub live: Option<LiveDto>,
}

impl AssetMovementDto {
    /// O papel sem dias: tipo sem leitura, ou nenhuma rodada ainda.
    fn without_days(symbol: String, coverage: Coverage, session_state: SessionStateDto) -> Self {
        Self {
            symbol,
            coverage,
            group: None,
            kind: None,
            share_class: None,
            session_state,
            sector: None,
            sibling: None,
            judicial_recovery: false,
            typical_unusual_days: None,
            days: Vec::new(),
            live: None,
        }
    }

    fn of_paper(paper: &PaperRow, session_state: SessionStateDto) -> Self {
        Self {
            group: Some(paper.crowd.clone()),
            kind: Some(paper.kind.clone()),
            share_class: paper.share_class.clone(),
            sector: paper.sector.clone().map(|name| SectorDto {
                name,
                papers: paper.sector_papers.unwrap_or_default(),
            }),
            sibling: paper.sibling.clone().map(|symbol| SiblingDto { symbol }),
            // Contagem de pregões: cabe em `i64`.
            typical_unusual_days: paper.typical_unusual_days.map(|days| days.round() as i64),
            ..Self::without_days(paper.symbol.clone(), Coverage::Covered, session_state)
        }
    }
}

/// `GET /market/assets/{symbol}/movement`: os últimos 60 pregões do papel.
pub async fn asset(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<Json<AssetMovementDto>> {
    let now = OffsetDateTime::now_utc();
    Ok(Json(
        asset_movement_of(&state.store, user.id, &symbol, now).await?,
    ))
}

/// O corpo de [`asset`], que o assistente também lê.
pub(crate) async fn asset_movement_of(
    store: &Store,
    user: Uuid,
    raw: &str,
    now: OffsetDateTime,
) -> ApiResult<AssetMovementDto> {
    let symbol = normalize_symbol(raw);
    let (session_state, _) = moment(store, now).await?;
    let Some(paper) = store.movement_paper(&symbol).await? else {
        let coverage = coverage_of(store, user, &symbol).await?;
        return Ok(AssetMovementDto::without_days(
            symbol,
            coverage,
            session_state,
        ));
    };
    let days = store.movement_days(&paper).await?;
    let listed = store
        .market_screen_rows(std::slice::from_ref(&symbol))
        .await?;
    let gap = paper.issued_gap.as_ref();
    Ok(AssetMovementDto {
        judicial_recovery: listed
            .get(&symbol)
            .is_some_and(|row| row.judicial_recovery == Some(true)),
        days: days.iter().map(|d| MovementDayDto::new(d, gap)).collect(),
        ..AssetMovementDto::of_paper(&paper, session_state)
    })
}

/// O que é o papel que a rodada não tem; `404` se o app não o conhece: não
/// está no histórico da B3, não é ativo da pessoa e a SEC não o lista.
async fn coverage_of(store: &Store, user: Uuid, symbol: &str) -> ApiResult<Coverage> {
    let own = store.assets(&store.person_scope(user).await?).await?;
    let own: Vec<Asset> = own
        .into_iter()
        .filter(|asset| symbol_of(asset).as_deref() == Some(symbol))
        .collect();
    if let Some(asset) = own.iter().find(|asset| asset.market() != Market::B3) {
        return Ok(Coverage::of_market(asset.market()));
    }
    let symbols = [symbol.to_owned()];
    if let Some(kind) = store.history_kinds(&symbols).await?.get(symbol) {
        return Ok(Coverage::of_kind(*kind));
    }
    if !own.is_empty() {
        return Ok(Coverage::Other);
    }
    match valid_us_symbol(symbol) {
        Some(_) if !store.sec_ciks(&symbols).await?.is_empty() => Ok(Coverage::Us),
        _ => Err(ApiError::not_found()),
    }
}

/// O símbolo como o histórico o escreve.
fn symbol_of(asset: &Asset) -> Option<String> {
    asset.symbol.as_deref().map(normalize_symbol)
}

// ------------------------------------------------- os da pessoa --

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct UncoveredDto {
    pub coverage: Coverage,
    pub count: usize,
}

/// Quantos ativos do alcance têm leitura, e quantos são de cada outro tipo.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OwnedDto {
    pub covered: usize,
    pub uncovered: Vec<UncoveredDto>,
}

/// Os ativos do alcance. O mesmo papel em duas carteiras conta uma vez.
struct Owned {
    counts: OwnedDto,
    /// Os com leitura, e o primeiro ativo de cada um.
    covered: HashMap<String, Uuid>,
}

async fn owned(store: &Store, scope: &Scope) -> Result<Owned, StoreError> {
    let assets = store.assets(scope).await?;
    let symbols: Vec<String> = assets.iter().filter_map(symbol_of).collect();
    let kinds = store.history_kinds(&symbols).await?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut covered = HashMap::new();
    let mut others: BTreeMap<Coverage, usize> = BTreeMap::new();
    for asset in &assets {
        let symbol = symbol_of(asset);
        // O ativo sem símbolo (renda fixa por valor) é só ele mesmo.
        if !seen.insert(symbol.clone().unwrap_or_else(|| asset.id.to_string())) {
            continue;
        }
        let kind = symbol.as_ref().and_then(|s| kinds.get(s));
        let coverage = match kind {
            Some(kind) if asset.market() == Market::B3 => Coverage::of_kind(*kind),
            _ => Coverage::of_market(asset.market()),
        };
        match symbol {
            Some(symbol) if coverage == Coverage::Covered => {
                covered.insert(symbol, asset.id);
            }
            _ => *others.entry(coverage).or_default() += 1,
        }
    }
    Ok(Owned {
        counts: OwnedDto {
            covered: covered.len(),
            uncovered: others
                .into_iter()
                .map(|(coverage, count)| UncoveredDto { coverage, count })
                .collect(),
        },
        covered,
    })
}

// ----------------------------------------------------- o mercado --

/// Os fora do comum de um grupo num pregão.
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
pub struct GroupCountsDto {
    pub unusual_up: i32,
    pub unusual_down: i32,
    pub unusual_flat: i32,
    pub euphoria: i32,
    pub panic: i32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SessionCountsDto {
    #[serde(with = "iso_date")]
    pub session: Date,
    pub stocks: GroupCountsDto,
    pub funds: GroupCountsDto,
}

/// O dia de um grupo.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GroupDto {
    pub group: String,
    /// Os papéis que negociaram, e os que têm leitura.
    pub papers: i32,
    pub with_reading: i32,
    pub market_change_percent: Option<f64>,
    pub market_times_usual: Option<f64>,
    pub volume_ratio: Option<f64>,
    pub strong_up: i32,
    pub strong_down: i32,
    pub strong_base: i32,
    /// Quantos papéis saem do comum num pregão típico dos guardados.
    pub typical_unusual: Option<f64>,
}

/// O dia de um setor. `change_percent` é nulo com menos de cinco papéis.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SectorDayDto {
    pub group: String,
    pub name: String,
    pub papers: i32,
    pub change_percent: Option<f64>,
    pub volume_ratio: Option<f64>,
    pub strong_up: i32,
    pub strong_down: i32,
    pub unusual: i32,
}

/// Um papel no pregão.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MovementRowDto {
    pub symbol: String,
    pub name: String,
    pub kind: String,
    pub group: String,
    pub sector: Option<String>,
    pub in_portfolio: bool,
    pub followed: bool,
    pub reading: String,
    pub reasons: Vec<String>,
    pub change_percent: Option<f64>,
    pub average_change_percent: Option<f64>,
    pub times_usual: Option<f64>,
    pub trades: Option<f64>,
    pub normal_trades: Option<f64>,
    pub volume: Option<f64>,
    pub normal_volume: Option<f64>,
    pub volume_ratio: Option<f64>,
    pub issued_share_percent: Option<f64>,
    pub normal_issued_share_percent: Option<f64>,
    pub issued_gap: Option<String>,
    pub periods: PeriodsDto,
}

impl MovementRowDto {
    fn new(row: ListRow, in_portfolio: bool, followed: bool) -> Self {
        Self {
            change_percent: percent(row.change),
            average_change_percent: percent(row.average_change),
            times_usual: times(row.z),
            trades: row.trades,
            normal_trades: row.usual_trades,
            volume: row.value,
            normal_volume: row.usual_value,
            volume_ratio: ratio(row.value_ratio),
            issued_share_percent: share_percent(row.turnover),
            normal_issued_share_percent: share_percent(row.usual_turnover),
            periods: periods(&row.periods.0),
            symbol: row.symbol,
            name: row.name,
            kind: row.kind,
            group: row.crowd,
            sector: row.sector,
            in_portfolio,
            followed,
            reading: row.reading,
            reasons: row.reasons,
            issued_gap: row.issued_gap,
        }
    }
}

/// `GET /market/movements`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MovementsDto {
    pub session_state: SessionStateDto,
    /// `null` antes da primeira leitura.
    #[serde(with = "iso_date::option")]
    pub session: Option<Date>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
    /// Do mais velho ao mais novo.
    pub sessions: Vec<SessionCountsDto>,
    pub groups: Vec<GroupDto>,
    pub sectors: Vec<SectorDayDto>,
    pub rows: Vec<MovementRowDto>,
    pub owned: OwnedDto,
}

fn unusual(row: &CrowdRow) -> i32 {
    row.unusual_up + row.unusual_down + row.unusual_flat
}

/// O dia de cada grupo em `session`, com o típico dos pregões guardados.
fn groups(crowds: &[CrowdRow], session: Date) -> Vec<GroupDto> {
    let of_group = |row: &&CrowdRow, group: &str| row.sector.is_none() && row.crowd == group;
    crowds
        .iter()
        .filter(|row| row.trade_date == session && row.sector.is_none())
        .map(|row| GroupDto {
            group: row.crowd.clone(),
            papers: row.papers,
            with_reading: row.with_reading,
            market_change_percent: percent(row.change),
            market_times_usual: times(row.z),
            volume_ratio: ratio(row.value_ratio),
            strong_up: row.strong_up,
            strong_down: row.strong_down,
            strong_base: row.strong_base,
            typical_unusual: median(
                &mut crowds
                    .iter()
                    .filter(|other| of_group(other, &row.crowd))
                    .map(|other| f64::from(unusual(other)))
                    .collect::<Vec<_>>(),
            ),
        })
        .collect()
}

fn sectors(crowds: &[CrowdRow], session: Date) -> Vec<SectorDayDto> {
    crowds
        .iter()
        .filter(|row| row.trade_date == session)
        .filter_map(|row| {
            Some(SectorDayDto {
                group: row.crowd.clone(),
                name: row.sector.clone()?,
                papers: row.papers,
                change_percent: percent(row.change),
                volume_ratio: ratio(row.value_ratio),
                strong_up: row.strong_up,
                strong_down: row.strong_down,
                unusual: unusual(row),
            })
        })
        .collect()
}

fn session_counts(crowds: &[CrowdRow]) -> Vec<SessionCountsDto> {
    let mut out: BTreeMap<Date, SessionCountsDto> = BTreeMap::new();
    for row in crowds.iter().filter(|row| row.sector.is_none()) {
        let day = out
            .entry(row.trade_date)
            .or_insert_with(|| SessionCountsDto {
                session: row.trade_date,
                stocks: GroupCountsDto::default(),
                funds: GroupCountsDto::default(),
            });
        let counts = GroupCountsDto {
            unusual_up: row.unusual_up,
            unusual_down: row.unusual_down,
            unusual_flat: row.unusual_flat,
            euphoria: row.euphoria,
            panic: row.panic,
        };
        if row.crowd == Group::Stocks.as_str() {
            day.stocks = counts;
        } else {
            day.funds = counts;
        }
    }
    out.into_values().collect()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementsQuery {
    #[serde(default, with = "iso_date::option")]
    pub session: Option<Date>,
}

/// `GET /market/movements`: o pregão no mercado inteiro.
pub async fn movements(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<MovementsQuery>,
) -> ApiResult<Json<MovementsDto>> {
    let now = OffsetDateTime::now_utc();
    Ok(Json(
        movements_of(&state.store, user.id, &scope, query.session, now).await?,
    ))
}

/// O corpo de [`movements`], que o assistente também lê. `asked`: um dos
/// pregões guardados; sem ele, o último.
pub(crate) async fn movements_of(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    asked: Option<Date>,
    now: OffsetDateTime,
) -> ApiResult<MovementsDto> {
    let (session_state, computed_at) = moment(store, now).await?;
    let owned = owned(store, scope).await?;
    let mut out = MovementsDto {
        session: asked.or(session_state.last_session),
        session_state,
        computed_at,
        sessions: Vec::new(),
        groups: Vec::new(),
        sectors: Vec::new(),
        rows: Vec::new(),
        owned: owned.counts,
    };
    let Some(session) = out.session else {
        return Ok(out);
    };
    let crowds = store.movement_crowds(session).await?;
    if !crowds.iter().any(|row| row.trade_date == session) {
        return Err(ApiError::validation(format!(
            "O pregao precisa ser um dos ultimos {WINDOW}."
        )));
    }
    let followed: HashSet<String> = store
        .market_follows(user)
        .await?
        .into_iter()
        .map(|(symbol, _)| symbol)
        .collect();
    let mine: Vec<String> = followed
        .iter()
        .chain(owned.covered.keys())
        .cloned()
        .collect();
    let rows = store.movement_list(session, &mine).await?;
    out.sessions = session_counts(&crowds);
    out.groups = groups(&crowds, session);
    out.sectors = sectors(&crowds, session);
    out.rows = rows
        .into_iter()
        .map(|row| {
            let held = owned.covered.contains_key(&row.symbol);
            let followed = followed.contains(&row.symbol);
            MovementRowDto::new(row, held, followed)
        })
        .collect();
    Ok(out)
}

// ---------------------------------------------------- a carteira --

/// O que o mercado de um grupo andou.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MarketDayDto {
    pub group: String,
    pub change_percent: Option<f64>,
    pub times_usual: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PortfolioItemDto {
    pub asset_id: Uuid,
    pub symbol: String,
    pub reading: String,
    pub change_percent: Option<f64>,
    pub times_usual: Option<f64>,
}

/// `GET /portfolio/movement`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PortfolioMovementDto {
    pub session_state: SessionStateDto,
    #[serde(with = "iso_date::option")]
    pub session: Option<Date>,
    #[serde(flatten)]
    pub owned: OwnedDto,
    /// Quantos foram junto com o mercado.
    pub with_market: usize,
    pub market: Vec<MarketDayDto>,
    /// Os fora do comum, do que mais se afastou do costume para o que menos.
    pub items: Vec<PortfolioItemDto>,
}

/// `GET /portfolio/movement`: o último pregão nos ativos da carteira.
pub async fn portfolio(
    State(state): State<AppState>,
    scope: Scope,
) -> ApiResult<Json<PortfolioMovementDto>> {
    let store = &state.store;
    let (session_state, _) = moment(store, OffsetDateTime::now_utc()).await?;
    let owned = owned(store, &scope).await?;
    let mut out = PortfolioMovementDto {
        session: session_state.last_session,
        session_state,
        owned: owned.counts,
        with_market: 0,
        market: Vec::new(),
        items: Vec::new(),
    };
    let Some(session) = out.session else {
        return Ok(Json(out));
    };
    let symbols: Vec<String> = owned.covered.keys().cloned().collect();
    let mut rows: Vec<(Reading, ListRow)> = store
        .movement_of(session, &symbols)
        .await?
        .into_iter()
        .filter_map(|row| Some((Reading::parse(&row.reading)?, row)))
        .collect();
    out.with_market = rows
        .iter()
        .filter(|(reading, _)| *reading == Reading::WithMarket)
        .count();
    rows.retain(|(reading, _)| reading.is_unusual());
    let distance = |row: &ListRow| row.z.unwrap_or_default().abs();
    rows.sort_by(|(_, a), (_, b)| distance(b).total_cmp(&distance(a)));
    out.items = rows
        .into_iter()
        .filter_map(|(_, row)| {
            Some(PortfolioItemDto {
                asset_id: *owned.covered.get(&row.symbol)?,
                reading: row.reading,
                change_percent: percent(row.change),
                times_usual: times(row.z),
                symbol: row.symbol,
            })
        })
        .collect();
    out.market = groups(&store.movement_crowds(session).await?, session)
        .into_iter()
        .map(|group| MarketDayDto {
            group: group.group,
            change_percent: group.market_change_percent,
            times_usual: group.market_times_usual,
        })
        .collect();
    Ok(Json(out))
}
