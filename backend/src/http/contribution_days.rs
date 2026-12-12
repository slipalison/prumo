//! Carteira › Aportes: `GET /contributions/overview`, `GET
//! /contributions/days` e `GET /contributions/entries`, os aportes lidos do
//! livro de lançamentos (numa carteira ou em "Todas"). A regra está em
//! `domain::contribution_days`; o contrato, em `docs/api.md` ("Aportes do
//! livro"). `GET`/`POST /contributions` (os registros do Aportar) continuam
//! em `contributions` e `handlers`, sem mudar.

mod dto;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Deserialize;
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use self::dto::{
    BridgesDto, DayDto, DaysDto, EntriesDto, EntryDto, ObjectivesMonthlyDto, OpeningDto,
    OverviewDto, PerformanceBridgeDto, ReferenceDto,
};
use super::objectives::{choose_deadline, Evaluator};
use super::{ApiQuery, AppState, CurrentUser};
use crate::domain::allocation::round_cents;
use crate::domain::asset_class::AssetClass;
use crate::domain::contribution_days::{
    covers, excluded, flow_days, groups, listing, month_rows, origin_counts, outside_flows, points,
    previous, rolling_12m, streak, totals, value_at_day, window, AssetKey, Block, BookEntry,
    Excluded, Filters, FlowDay, Group, Item, ItemFilter, Listing, MonthRow, OpeningSummary, Origin,
    Period, Point, Role, Rolling, Shown, Streak, Totals, ValueRange, Window,
};
use crate::domain::income::{today_in_brazil, YearMonth};
use crate::domain::ledger::Kind;
use crate::domain::objectives::{average_new_money, new_money_months, CONTRIBUTION_WINDOW_MONTHS};
use crate::domain::performance::{months_before, Position};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::projection::goal::TargetBasis;
use crate::domain::projection::need::required_contribution;
use crate::domain::projection::{to_f64, Scenario};
use crate::domain::sorting::{lookup, rank, sorted, Direction, KeyEntry, Order, TextKey};
use crate::error::{ApiError, ApiResult};
use crate::store::{Contribution, Store, StoreError};

/// A página da lista, sem pedido.
pub(crate) const PAGE_SIZE: usize = 50;
/// A maior página.
const MAX_PAGE_SIZE: usize = 100;

const DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

/// `AAAA-MM-DD`.
pub(crate) fn day_text(date: Date) -> String {
    date.format(DATE).unwrap_or_default()
}

// ------------------------------------------------------------ parâmetros --

/// `GET /contributions/overview`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverviewQuery {
    #[serde(default)]
    period: Option<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    asset_class: Option<String>,
    #[serde(default)]
    symbol: Option<String>,
    /// O id do ativo (o ativo sem símbolo).
    #[serde(default)]
    asset_id: Option<String>,
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    min: Option<String>,
    #[serde(default)]
    max: Option<String>,
}

/// `GET /contributions/days` e `GET /contributions/entries`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    #[serde(default)]
    period: Option<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    asset_class: Option<String>,
    #[serde(default)]
    symbol: Option<String>,
    /// O id do ativo (o ativo sem símbolo).
    #[serde(default)]
    asset_id: Option<String>,
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    min: Option<String>,
    #[serde(default)]
    max: Option<String>,
    /// `buy`, `withdrawal`, `amortization` (padrão: os três).
    #[serde(default)]
    kinds: Option<String>,
    /// `opening`, `transfers` (padrão: nenhum).
    #[serde(default)]
    include: Option<String>,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    page_size: Option<String>,
}

/// O período e os filtros como vieram, de qualquer uma das consultas (e do
/// MCP).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Asked<'q> {
    pub period: Option<&'q str>,
    pub from: Option<&'q str>,
    pub to: Option<&'q str>,
    pub asset_class: Option<&'q str>,
    pub symbol: Option<&'q str>,
    pub asset_id: Option<&'q str>,
    pub origin: Option<&'q str>,
    pub min: Option<&'q str>,
    pub max: Option<&'q str>,
}

impl OverviewQuery {
    fn asked(&self) -> Asked<'_> {
        Asked {
            period: self.period.as_deref(),
            from: self.from.as_deref(),
            to: self.to.as_deref(),
            asset_class: self.asset_class.as_deref(),
            symbol: self.symbol.as_deref(),
            asset_id: self.asset_id.as_deref(),
            origin: self.origin.as_deref(),
            min: self.min.as_deref(),
            max: self.max.as_deref(),
        }
    }
}

impl ListQuery {
    fn asked(&self) -> Asked<'_> {
        Asked {
            period: self.period.as_deref(),
            from: self.from.as_deref(),
            to: self.to.as_deref(),
            asset_class: self.asset_class.as_deref(),
            symbol: self.symbol.as_deref(),
            asset_id: self.asset_id.as_deref(),
            origin: self.origin.as_deref(),
            min: self.min.as_deref(),
            max: self.max.as_deref(),
        }
    }
}

fn unknown(key: &str, value: &str) -> ApiError {
    ApiError::validation(format!("Valor desconhecido em {key}: {value}."))
}

/// O texto sem espaço nas pontas; vazio é ausente.
fn present(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

fn date_param(key: &str, value: &str) -> ApiResult<Date> {
    Date::parse(value.trim(), DATE).map_err(|_| {
        ApiError::validation(format!("Data invalida em {key}: {value} (use AAAA-MM-DD)."))
    })
}

fn money_param(key: &str, value: &str) -> ApiResult<Decimal> {
    value
        .trim()
        .parse::<Decimal>()
        .ok()
        .filter(|v| *v >= Decimal::ZERO)
        .ok_or_else(|| ApiError::validation(format!("Valor invalido em {key}: {value}.")))
}

/// Uma lista separada por vírgula; cada item precisa ser conhecido.
fn list_param<T>(key: &str, text: &str, parse: impl Fn(&str) -> Option<T>) -> ApiResult<Vec<T>> {
    text.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| parse(v).ok_or_else(|| unknown(key, v)))
        .collect()
}

/// O período pedido e as datas de "Datas". `from`/`to` sem `period` são
/// "Datas"; com outro período, recusados.
fn period_of(asked: &Asked<'_>, today: Date) -> ApiResult<(Period, Window)> {
    let from = present(asked.from)
        .map(|v| date_param("from", v))
        .transpose()?;
    let to = present(asked.to).map(|v| date_param("to", v)).transpose()?;
    let period = match present(asked.period) {
        None if from.is_some() || to.is_some() => Period::Custom,
        None => Period::TwelveMonths,
        Some(text) => Period::parse(text).ok_or_else(|| unknown("period", text))?,
    };
    let fallback = Window {
        from: today,
        to: today,
    };
    if period != Period::Custom {
        if from.is_some() || to.is_some() {
            return Err(ApiError::validation("from e to vao com period=custom."));
        }
        return Ok((period, fallback));
    }
    let (Some(from), Some(to)) = (from, to) else {
        return Err(ApiError::validation("Com period=custom, mande from e to."));
    };
    if from > to {
        return Err(ApiError::validation("from vem depois de to."));
    }
    if to > today {
        return Err(ApiError::validation("to nao pode ser depois de hoje."));
    }
    Ok((Period::Custom, Window { from, to }))
}

fn filters_of(asked: &Asked<'_>) -> ApiResult<Filters> {
    let asset_class = present(asked.asset_class)
        .map(|v| AssetClass::parse(v).ok_or_else(|| unknown("asset_class", v)))
        .transpose()?;
    let symbol = present(asked.symbol).map(str::to_ascii_uppercase);
    let asset_id = present(asked.asset_id)
        .map(|v| Uuid::parse_str(v).map_err(|_| unknown("asset_id", v)))
        .transpose()?;
    let origins = present(asked.origin)
        .map(|v| list_param("origin", v, Origin::parse))
        .transpose()?
        .map(|list| list.into_iter().collect::<BTreeSet<Origin>>());
    let min = present(asked.min)
        .map(|v| money_param("min", v))
        .transpose()?;
    let max = present(asked.max)
        .map(|v| money_param("max", v))
        .transpose()?;
    if let (Some(low), Some(high)) = (min, max) {
        if low > high {
            return Err(ApiError::validation("min passa de max."));
        }
    }
    Ok(Filters {
        items: ItemFilter {
            asset_class,
            symbol,
            asset_id,
            origins,
        },
        value: ValueRange { min, max },
    })
}

/// O recorte pedido: o período e os filtros.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Recorte {
    pub period: Period,
    /// As datas de [`Period::Custom`] (nos outros, não vale).
    pub custom: Window,
    pub filters: Filters,
}

impl Recorte {
    pub(crate) fn of(asked: &Asked<'_>, today: Date) -> ApiResult<Self> {
        let (period, custom) = period_of(asked, today)?;
        Ok(Self {
            period,
            custom,
            filters: filters_of(asked)?,
        })
    }

    /// O trecho do período: "Tudo" começa no mês da primeira compra ou
    /// retirada do livro (sem filtro: o período não muda com eles).
    pub(crate) fn window(&self, book: &[BookEntry], today: Date) -> Window {
        let first_flow = book
            .iter()
            .filter(|e| e.role().is_flow() && !e.removed())
            .map(|e| e.trade_date)
            .min();
        window(self.period, today, self.custom, first_flow)
    }
}

/// O ativo do filtro `asset_id` tem de ser do alcance: o id de outra carteira
/// (ou de ativo removido) é um valor desconhecido, como nos outros filtros.
async fn known_asset(
    state: &AppState,
    scope: &Scope,
    recorte: &Recorte,
    asked: &Asked<'_>,
) -> ApiResult<()> {
    let Some(id) = recorte.filters.items.asset_id else {
        return Ok(());
    };
    if state.store.asset(scope, id).await?.is_none() {
        return Err(unknown("asset_id", present(asked.asset_id).unwrap_or("")));
    }
    Ok(())
}

/// O que a lista mostra e em que ordem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Paging {
    page: usize,
    page_size: usize,
}

impl Paging {
    fn of(query: &ListQuery) -> ApiResult<Self> {
        let number = |key: &str, value: Option<&str>, default: usize, max: usize| {
            let Some(text) = present(value) else {
                return Ok(default);
            };
            text.parse::<usize>()
                .ok()
                .filter(|n| (1..=max).contains(n))
                .ok_or_else(|| {
                    ApiError::validation(format!("{key} vai de 1 a {max}; veio {text}."))
                })
        };
        Ok(Self {
            page: number("page", query.page.as_deref(), 1, usize::MAX)?,
            page_size: number(
                "page_size",
                query.page_size.as_deref(),
                PAGE_SIZE,
                MAX_PAGE_SIZE,
            )?,
        })
    }

    fn cut<T>(self, rows: Vec<T>) -> Vec<T> {
        rows.into_iter()
            .skip((self.page - 1).saturating_mul(self.page_size))
            .take(self.page_size)
            .collect()
    }
}

fn shown_of(query: &ListQuery) -> ApiResult<Shown> {
    let mut shown = Shown::default();
    if let Some(kinds) = query.kinds.as_deref() {
        let kinds = list_param("kinds", kinds, |v| {
            ["buy", "withdrawal", "amortization"]
                .contains(&v)
                .then(|| v.to_owned())
        })?;
        let has = |name: &str| kinds.iter().any(|k| k == name);
        shown.buy = has("buy");
        shown.withdrawal = has("withdrawal");
        shown.amortization = has("amortization");
    }
    if let Some(include) = query.include.as_deref() {
        let include = list_param("include", include, |v| {
            ["opening", "transfers"].contains(&v).then(|| v.to_owned())
        })?;
        shown.opening = include.iter().any(|k| k == "opening");
        shown.transfers = include.iter().any(|k| k == "transfers");
    }
    Ok(shown)
}

/// A ordem das carteiras do alcance (a da pessoa).
fn scope_order(scope: &Scope) -> Vec<PortfolioId> {
    scope.ids().into_iter().map(PortfolioId).collect()
}

fn today_now() -> (OffsetDateTime, Date) {
    let now = OffsetDateTime::now_utc();
    (now, today_in_brazil(now))
}

// ---------------------------------------------------------- os números --

/// Tudo o que a visão geral tira do livro, sem banco: os números do
/// período, as séries, o explorador e o que ficou fora.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Summary {
    pub today: Date,
    pub period: Period,
    pub window: Window,
    pub previous: Option<Window>,
    pub covered: bool,
    pub first_buy: Option<Date>,
    pub filtered: bool,
    pub totals: Totals,
    /// Os aportes do período sem filtro nenhum ("14 de 22 aportes").
    pub contributions_unfiltered: usize,
    pub previous_totals: Option<Totals>,
    pub streak: Streak,
    /// O último aporte com os filtros, até o fim do período (de qualquer
    /// data antes dele).
    pub last: Option<Point>,
    pub months: Vec<MonthRow>,
    pub history: Vec<MonthRow>,
    pub rolling: Vec<Rolling>,
    pub points: Vec<Point>,
    /// O aportado do explorador (sem os filtros de classe e ativo).
    pub explorer_total: Decimal,
    pub by_class: Vec<(AssetClass, Group)>,
    pub by_asset: Vec<(AssetKey, Group)>,
    /// Só em "Todas".
    pub by_portfolio: Option<Vec<(PortfolioId, Group)>>,
    pub origins: BTreeMap<Origin, usize>,
    pub excluded: Excluded,
}

fn in_window<'b, 'a>(days: &'b [FlowDay<'a>], window: Window) -> Vec<&'b FlowDay<'a>> {
    days.iter().filter(|d| window.contains(d.date)).collect()
}

/// Os grupos do maior aportado para o menor (o empate na ordem da chave).
fn ranked<K: Ord + Clone>(groups: BTreeMap<K, Group>) -> Vec<(K, Group)> {
    let mut list: Vec<(K, Group)> = groups.into_iter().collect();
    list.sort_by_key(|g| std::cmp::Reverse(g.1.bought));
    list
}

impl Summary {
    pub(crate) fn of(book: &[BookEntry], recorte: &Recorte, today: Date, all: bool) -> Self {
        let window = recorte.window(book, today);
        let filters = &recorte.filters;
        let days = flow_days(book, filters);
        let current = in_window(&days, window);
        let unfiltered = flow_days(book, &Filters::default());
        let previous = previous(recorte.period, window);
        let first_entry = book.iter().map(|e| e.trade_date).min();
        let covered = previous.is_some_and(|p| covers(first_entry, p));
        let previous_totals = previous
            .filter(|_| covered)
            .map(|p| totals(&in_window(&days, p), p.months()));
        let until_end: Vec<&FlowDay<'_>> = days
            .iter()
            .filter(|d| d.is_contribution() && d.date <= window.to)
            .collect();
        let with: BTreeSet<YearMonth> = until_end.iter().map(|d| d.month()).collect();
        let history = match days.first() {
            Some(first) => month_rows(
                &days.iter().collect::<Vec<_>>(),
                first.month(),
                YearMonth::of(today),
                today,
            ),
            None => Vec::new(),
        };
        let explorer_days = flow_days(book, &filters.without_asset());
        let explorer = in_window(&explorer_days, window);
        let origin_days = flow_days(
            book,
            &Filters {
                items: filters.items.without_origin(),
                value: ValueRange::default(),
            },
        );
        Self {
            today,
            period: recorte.period,
            window,
            previous,
            covered,
            first_buy: days.iter().find(|d| d.is_contribution()).map(|d| d.date),
            filtered: !filters.is_empty(),
            totals: totals(&current, window.months()),
            contributions_unfiltered: unfiltered
                .iter()
                .filter(|d| window.contains(d.date) && d.is_contribution())
                .count(),
            previous_totals,
            streak: streak(&with, window.to, today),
            last: until_end.last().and_then(|d| points(&[*d]).pop()),
            months: month_rows(
                &current,
                window.first_month(),
                window.last_month(),
                window.to,
            ),
            rolling: rolling_12m(&history),
            history,
            points: points(&current),
            explorer_total: explorer.iter().map(|d| d.bought).sum(),
            by_class: ranked(groups(&explorer, |_, e| e.asset_class)),
            by_asset: ranked(groups(&explorer, |_, e| e.asset_key())),
            by_portfolio: all.then(|| ranked(groups(&explorer, |d, _| d.portfolio_id))),
            origins: origin_counts(&in_window(&origin_days, window)),
            excluded: excluded(book, window),
        }
    }
}

// ------------------------------------------------- o preço do dia (pontes) --

/// As posições das fotos do Desempenho nos dias dos lançamentos pedidos: o
/// preço do dia em reais de cada ativo. O dia de hoje sem foto gravada vem
/// da foto calculada na hora (a mesma conta da série parcial).
struct DayPrices(HashMap<(PortfolioId, Date), Vec<Position>>);

impl DayPrices {
    async fn load<'a>(
        store: &Store,
        entries: impl Iterator<Item = &'a BookEntry>,
        now: OffsetDateTime,
    ) -> Result<Self, StoreError> {
        let today = crate::performance::local_date(now);
        let mut wanted: BTreeMap<PortfolioId, BTreeSet<Date>> = BTreeMap::new();
        for entry in entries.filter(|e| value_at_day(e, None).is_none()) {
            wanted
                .entry(entry.portfolio_id)
                .or_default()
                .insert(entry.trade_date);
        }
        let mut found = HashMap::new();
        for (portfolio, dates) in wanted {
            let list: Vec<Date> = dates.iter().copied().collect();
            let stored = store.snapshot_positions(portfolio, &list).await?;
            let missing_today = dates.contains(&today) && !stored.contains_key(&today);
            found.extend(stored.into_iter().map(|(d, p)| ((portfolio, d), p)));
            if missing_today {
                let snapshot = crate::performance::compute_snapshot(store, portfolio, now).await?;
                if let Some(snapshot) = snapshot.filter(|s| s.date == today) {
                    found.insert((portfolio, today), snapshot.positions);
                }
            }
        }
        Ok(Self(found))
    }

    /// O preço do dia do ativo do lançamento, em reais; `None` sem foto ou
    /// sem cotação.
    fn price(&self, entry: &BookEntry) -> Option<Decimal> {
        self.0
            .get(&(entry.portfolio_id, entry.trade_date))?
            .iter()
            .find(|p| Some(p.asset_id) == entry.asset_id)?
            .unit_price
            .filter(|p| *p > Decimal::ZERO)
    }
}

/// O saldo inicial do livro inteiro e o valor dele pelo preço do dia em que
/// entrou (o que o Desempenho usa).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpeningValue {
    pub summary: OpeningSummary,
    /// Só dos ativos com preço naquele dia, em reais com duas casas.
    pub value: Decimal,
    /// Ativos sem preço naquele dia (fora de `value`).
    pub unpriced_assets: usize,
}

pub(crate) async fn opening(
    store: &Store,
    book: &[BookEntry],
    now: OffsetDateTime,
) -> Result<Option<OpeningValue>, StoreError> {
    let Some(summary) = crate::domain::contribution_days::opening(book) else {
        return Ok(None);
    };
    let openings: Vec<&BookEntry> = book
        .iter()
        .filter(|e| e.role() == Role::Opening && !e.removed())
        .collect();
    let prices = DayPrices::load(store, openings.iter().copied(), now).await?;
    let mut value = Decimal::ZERO;
    let mut unpriced: BTreeSet<Option<Uuid>> = BTreeSet::new();
    for entry in openings {
        match value_at_day(entry, prices.price(entry)) {
            Some(v) => value += v,
            None => {
                unpriced.insert(entry.asset_id);
            }
        }
    }
    Ok(Some(OpeningValue {
        summary,
        value: round_cents(value),
        unpriced_assets: unpriced.len(),
    }))
}

/// A ponte com o "Aportes" do Desempenho no mesmo trecho; `None` enquanto a
/// série é refeita ou sem série.
async fn performance_bridge(
    state: &AppState,
    scope: &Scope,
    book: &[BookEntry],
    summary: &Summary,
    now: OffsetDateTime,
) -> ApiResult<Option<PerformanceBridgeDto>> {
    if state.store.rebuilding_since(scope).await?.is_some() {
        return Ok(None);
    }
    let window = summary.window;
    let points = crate::performance::series(&state.store, scope, now).await?;
    if points.is_empty() {
        return Ok(None);
    }
    let contributions: Decimal = points
        .iter()
        .filter(|p| window.contains(p.date))
        .map(|p| p.net_flow)
        .sum();
    let outside = book.iter().filter(|e| {
        window.contains(e.trade_date)
            && matches!(
                e.kind,
                Kind::Opening | Kind::Adjustment | Kind::TransferIn | Kind::TransferOut
            )
    });
    let prices = DayPrices::load(&state.store, outside, now).await?;
    let flows = outside_flows(book, window, |e| prices.price(e));
    Ok(Some(PerformanceBridgeDto::new(
        contributions,
        summary.totals.net,
        &flows,
    )))
}

/// As pontes: com o Desempenho e com o aporte médio dos Objetivos. Só sem
/// filtro (o Desempenho e os Objetivos não filtram).
async fn bridges(
    state: &AppState,
    scope: &Scope,
    book: &[BookEntry],
    summary: &Summary,
    now: OffsetDateTime,
) -> ApiResult<BridgesDto> {
    let today = summary.today;
    let since = months_before(today, CONTRIBUTION_WINDOW_MONTHS);
    let flows = state.store.contribution_flows(scope, None, since).await?;
    let value = average_new_money(
        &flows.buys,
        &flows.withdrawals,
        &flows.income,
        flows.first_buy,
        today,
        true,
    );
    Ok(BridgesDto {
        performance: performance_bridge(state, scope, book, summary, now).await?,
        objectives_monthly: ObjectivesMonthlyDto {
            value,
            months: new_money_months(flows.first_buy, today),
            reinvest_income: true,
        },
    })
}

/// O que os objetivos ativos do alcance pedem por mês: o "Para chegar no
/// prazo" (cenário base, reais de hoje) dos que têm prazo e o aporte que a
/// pessoa informou. A conta pesada (a carteira e as premissas) só roda se
/// algum objetivo tem prazo.
async fn references(
    state: &AppState,
    user: Uuid,
    scope: &Scope,
    today: Date,
) -> ApiResult<Vec<ReferenceDto>> {
    let objectives: Vec<_> = state
        .store
        .objectives(scope)
        .await?
        .into_iter()
        .filter(|o| o.achieved_at.is_none())
        .collect();
    let mut out = Vec::new();
    let mut evaluator: Option<Evaluator<'_>> = None;
    for objective in &objectives {
        if let Some(monthly) = objective.premises.monthly_contribution {
            out.push(ReferenceDto::informed(objective, monthly));
        }
        let choice = choose_deadline(None, objective.target_date, today)?;
        let (Some(month), Some(months)) = (choice.month, choice.months) else {
            continue;
        };
        if evaluator.is_none() {
            evaluator = Some(Evaluator::new(state, user, scope).await?);
        }
        let Some(evaluator) = evaluator.as_mut() else {
            continue;
        };
        let assumptions = evaluator.assumptions(objective).await?;
        let required = required_contribution(
            assumptions.start(),
            to_f64(objective.target),
            evaluator.measure(objective),
            &assumptions.premises(),
            Scenario::Base,
            TargetBasis::Today,
            months,
        );
        out.push(ReferenceDto::need(objective, month, required));
    }
    Ok(out)
}

/// `GET /contributions/overview`: os números, as séries, o explorador, as
/// faixas, o que ficou fora e as pontes.
pub async fn overview(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<OverviewQuery>,
) -> ApiResult<Json<OverviewDto>> {
    let (now, today) = today_now();
    let recorte = Recorte::of(&query.asked(), today)?;
    known_asset(&state, &scope, &recorte, &query.asked()).await?;
    let book = state.store.contribution_book(&scope).await?;
    let summary = Summary::of(&book, &recorte, today, scope.is_all());
    let references = references(&state, user.id, &scope, today).await?;
    let opening = opening(&state.store, &book, now)
        .await?
        .map(|o| OpeningDto::new(&o.summary, o.value, o.unpriced_assets));
    let bridges = if summary.filtered {
        None
    } else {
        Some(bridges(&state, &scope, &book, &summary, now).await?)
    };
    Ok(Json(OverviewDto::new(
        &summary, references, opening, bridges,
    )))
}

// ------------------------------------------------------------- a lista --

/// Por onde a lista "Por aporte" ordena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DaySort {
    Date,
    Bought,
    Net,
    Items,
    Portfolio,
}

const DAY_KEYS: [KeyEntry<DaySort>; 5] = [
    ("date", DaySort::Date, Direction::Desc),
    ("bought", DaySort::Bought, Direction::Desc),
    ("net", DaySort::Net, Direction::Desc),
    ("items", DaySort::Items, Direction::Desc),
    ("portfolio", DaySort::Portfolio, Direction::Asc),
];

/// Por onde a lista "Por lançamento" ordena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntrySort {
    Date,
    Symbol,
    AssetClass,
    Kind,
    Quantity,
    UnitPrice,
    Fees,
    Value,
    Origin,
    Portfolio,
}

const ENTRY_KEYS: [KeyEntry<EntrySort>; 10] = [
    ("date", EntrySort::Date, Direction::Desc),
    ("symbol", EntrySort::Symbol, Direction::Asc),
    ("asset_class", EntrySort::AssetClass, Direction::Asc),
    ("kind", EntrySort::Kind, Direction::Asc),
    ("quantity", EntrySort::Quantity, Direction::Desc),
    ("unit_price", EntrySort::UnitPrice, Direction::Desc),
    ("fees", EntrySort::Fees, Direction::Desc),
    ("value", EntrySort::Value, Direction::Desc),
    ("origin", EntrySort::Origin, Direction::Asc),
    ("portfolio", EntrySort::Portfolio, Direction::Asc),
];

/// A ordem fixa dos tipos de lançamento.
const KIND_ORDER: [Kind; 7] = [
    Kind::Buy,
    Kind::Sell,
    Kind::Redemption,
    Kind::Amortization,
    Kind::Opening,
    Kind::TransferIn,
    Kind::TransferOut,
];

/// O nome de cada carteira da pessoa, para ordenar por carteira.
async fn names(
    state: &AppState,
    user: Uuid,
    wanted: bool,
) -> ApiResult<HashMap<PortfolioId, String>> {
    if !wanted {
        return Ok(HashMap::new());
    }
    Ok(state
        .store
        .portfolios(user)
        .await?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect())
}

fn portfolio_key(names: &HashMap<PortfolioId, String>, id: Option<PortfolioId>) -> Option<TextKey> {
    id.and_then(|id| names.get(&id))
        .and_then(|name| TextKey::of(name))
}

fn sorted_blocks<'a>(
    blocks: Vec<Block<'a>>,
    order: Order<DaySort>,
    names: &HashMap<PortfolioId, String>,
) -> Vec<Block<'a>> {
    let direction = order.direction;
    match order.key {
        DaySort::Date => sorted(blocks, direction, |b| Some(b.date)),
        DaySort::Bought => sorted(blocks, direction, |b| b.money.map(|m| m.bought)),
        DaySort::Net => sorted(blocks, direction, |b| b.money.map(|m| m.net)),
        DaySort::Items => sorted(blocks, direction, |b| Some(b.items.len())),
        DaySort::Portfolio => sorted(blocks, direction, |b| portfolio_key(names, b.portfolio_id)),
    }
}

/// Uma linha da lista "Por lançamento".
#[derive(Debug, Clone, Copy)]
struct Row<'a> {
    date: Date,
    portfolio_id: Option<PortfolioId>,
    item: Item<'a>,
}

fn rows<'a>(blocks: &[Block<'a>]) -> Vec<Row<'a>> {
    blocks
        .iter()
        .flat_map(|b| {
            b.items.iter().map(|item| Row {
                date: b.date,
                portfolio_id: b.portfolio_id,
                item: *item,
            })
        })
        .collect()
}

fn sorted_rows<'a>(
    list: Vec<Row<'a>>,
    order: Order<EntrySort>,
    names: &HashMap<PortfolioId, String>,
) -> Vec<Row<'a>> {
    let direction = order.direction;
    let entry = |r: &Row<'a>| r.item.entry;
    match order.key {
        EntrySort::Date => sorted(list, direction, |r| Some(r.date)),
        EntrySort::Symbol => sorted(list, direction, |r| {
            let e = entry(r);
            TextKey::of(e.symbol.as_deref().unwrap_or(&e.display_name))
        }),
        EntrySort::AssetClass => sorted(list, direction, |r| {
            rank(&AssetClass::ALL, &entry(r).asset_class)
        }),
        EntrySort::Kind => sorted(list, direction, |r| rank(&KIND_ORDER, &entry(r).kind)),
        EntrySort::Quantity => sorted(list, direction, |r| Some(entry(r).quantity)),
        EntrySort::UnitPrice => sorted(list, direction, |r| {
            let e = entry(r);
            e.unit_price.map(|p| p * e.fx_rate.unwrap_or(Decimal::ONE))
        }),
        EntrySort::Fees => sorted(list, direction, |r| Some(entry(r).fees_brl())),
        EntrySort::Value => sorted(list, direction, |r| r.item.value()),
        EntrySort::Origin => sorted(list, direction, |r| rank(&Origin::ALL, &entry(r).origin)),
        EntrySort::Portfolio => sorted(list, direction, |r| portfolio_key(names, r.portfolio_id)),
    }
}

/// O que as duas listas leem: o livro, o trecho e a lista do domínio.
struct Read {
    book: Vec<BookEntry>,
    window: Window,
    recorte: Recorte,
    shown: Shown,
    paging: Paging,
}

async fn read(state: &AppState, scope: &Scope, query: &ListQuery) -> ApiResult<Read> {
    let (_, today) = today_now();
    let recorte = Recorte::of(&query.asked(), today)?;
    let shown = shown_of(query)?;
    let paging = Paging::of(query)?;
    known_asset(state, scope, &recorte, &query.asked()).await?;
    let book = state.store.contribution_book(scope).await?;
    let window = recorte.window(&book, today);
    Ok(Read {
        book,
        window,
        recorte,
        shown,
        paging,
    })
}

impl Read {
    fn listing(&self, scope: &Scope) -> Listing<'_> {
        listing(
            &self.book,
            &self.recorte.filters,
            self.window,
            self.shown,
            scope.is_all(),
            &scope_order(scope),
        )
    }
}

/// Os registros do Aportar das compras da página.
async fn registrations(
    state: &AppState,
    scope: &Scope,
    blocks: &[Block<'_>],
) -> ApiResult<HashMap<Uuid, Contribution>> {
    let wanted: BTreeSet<Uuid> = blocks
        .iter()
        .flat_map(|b| b.items.iter().filter_map(|i| i.entry.contribution_id))
        .collect();
    if wanted.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(state
        .store
        .contributions(scope, None)
        .await?
        .into_iter()
        .filter(|c| wanted.contains(&c.id))
        .map(|c| (c.id, c))
        .collect())
}

/// `GET /contributions/days`: a lista "Por aporte", ordenada antes da página.
pub async fn days(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<Json<DaysDto>> {
    let order =
        super::sorting::requested(query.sort.as_deref(), query.direction.as_deref(), |k| {
            lookup(&DAY_KEYS, k)
        })?
        .unwrap_or(Order {
            key: DaySort::Date,
            direction: Direction::Desc,
        });
    let read = read(&state, &scope, &query).await?;
    let Listing {
        blocks,
        counts,
        block_counts,
    } = read.listing(&scope);
    let names = names(&state, user.id, order.key == DaySort::Portfolio).await?;
    let blocks = sorted_blocks(blocks, order, &names);
    let total = blocks.len();
    let page = read.paging.cut(blocks);
    let registrations = registrations(&state, &scope, &page).await?;
    let sort = DAY_KEYS
        .iter()
        .find(|(_, k, _)| *k == order.key)
        .map_or("date", |(name, _, _)| name);
    Ok(Json(DaysDto {
        total,
        page: read.paging.page,
        page_size: read.paging.page_size,
        sort,
        direction: order.direction.as_str(),
        kinds: counts.into(),
        counts: block_counts.into(),
        days: page
            .iter()
            .map(|b| DayDto::new(b, &registrations))
            .collect(),
    }))
}

/// `GET /contributions/entries`: a lista "Por lançamento", ordenada antes da
/// página.
pub async fn entries(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<Json<EntriesDto>> {
    let order =
        super::sorting::requested(query.sort.as_deref(), query.direction.as_deref(), |k| {
            lookup(&ENTRY_KEYS, k)
        })?
        .unwrap_or(Order {
            key: EntrySort::Date,
            direction: Direction::Desc,
        });
    let read = read(&state, &scope, &query).await?;
    let Listing { blocks, counts, .. } = read.listing(&scope);
    let names = names(&state, user.id, order.key == EntrySort::Portfolio).await?;
    let list = sorted_rows(rows(&blocks), order, &names);
    let total = list.len();
    let page = read.paging.cut(list);
    let sort = ENTRY_KEYS
        .iter()
        .find(|(_, k, _)| *k == order.key)
        .map_or("date", |(name, _, _)| name);
    Ok(Json(EntriesDto {
        total,
        page: read.paging.page,
        page_size: read.paging.page_size,
        sort,
        direction: order.direction.as_str(),
        kinds: counts.into(),
        entries: page
            .iter()
            .map(|r| EntryDto::new(r.date, r.portfolio_id, &r.item))
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    const TODAY: Date = date!(2026 - 12 - 11);

    fn asked<'a>(pairs: &[(&str, &'a str)]) -> Asked<'a> {
        let mut a = Asked::default();
        for (key, value) in pairs {
            let v = Some(*value);
            match *key {
                "period" => a.period = v,
                "from" => a.from = v,
                "to" => a.to = v,
                "asset_class" => a.asset_class = v,
                "symbol" => a.symbol = v,
                "asset_id" => a.asset_id = v,
                "origin" => a.origin = v,
                "min" => a.min = v,
                "max" => a.max = v,
                _ => {}
            }
        }
        a
    }

    fn detail(result: ApiResult<Recorte>) -> String {
        result.unwrap_err().detail
    }

    #[test]
    fn the_period_opens_in_twelve_months_and_dates_mean_custom() {
        let r = Recorte::of(&asked(&[]), TODAY).unwrap();
        assert_eq!(r.period, Period::TwelveMonths);
        assert!(r.filters.is_empty());
        let r = Recorte::of(
            &asked(&[("from", "2026-01-05"), ("to", "2026-03-01")]),
            TODAY,
        )
        .unwrap();
        assert_eq!(r.period, Period::Custom);
        assert_eq!(
            r.custom,
            Window {
                from: date!(2026 - 01 - 05),
                to: date!(2026 - 03 - 01)
            }
        );
        assert_eq!(
            detail(Recorte::of(&asked(&[("period", "1y")]), TODAY)),
            "Valor desconhecido em period: 1y."
        );
        assert_eq!(
            detail(Recorte::of(
                &asked(&[("period", "12m"), ("from", "2026-01-01")]),
                TODAY
            )),
            "from e to vao com period=custom."
        );
        assert_eq!(
            detail(Recorte::of(
                &asked(&[("period", "custom"), ("from", "2026-01-01")]),
                TODAY
            )),
            "Com period=custom, mande from e to."
        );
        assert_eq!(
            detail(Recorte::of(
                &asked(&[("from", "2026-05-01"), ("to", "2026-01-01")]),
                TODAY
            )),
            "from vem depois de to."
        );
        assert_eq!(
            detail(Recorte::of(
                &asked(&[("from", "2026-05-01"), ("to", "2026-12-12")]),
                TODAY
            )),
            "to nao pode ser depois de hoje."
        );
        assert!(detail(Recorte::of(
            &asked(&[("from", "01/05/2026"), ("to", "2026-12-01")]),
            TODAY
        ))
        .starts_with("Data invalida em from"));
    }

    #[test]
    fn filters_are_read_or_refused() {
        let r = Recorte::of(
            &asked(&[
                ("asset_class", "br_reits"),
                ("symbol", " knri11 "),
                ("origin", "b3, aportar"),
                ("min", "100"),
                ("max", "2500.50"),
            ]),
            TODAY,
        )
        .unwrap();
        assert_eq!(r.filters.items.asset_class, Some(AssetClass::BrReits));
        assert_eq!(r.filters.items.symbol.as_deref(), Some("KNRI11"));
        assert_eq!(
            r.filters.items.origins,
            Some([Origin::B3, Origin::Aportar].into())
        );
        assert_eq!(r.filters.value.max, Some(Decimal::new(250050, 2)));
        let id = Uuid::from_u128(7);
        let by_id = Recorte::of(&asked(&[("asset_id", &id.to_string())]), TODAY).unwrap();
        assert_eq!(by_id.filters.items.asset_id, Some(id));
        assert!(!by_id.filters.is_empty());
        assert_eq!(by_id.filters.without_asset().items.asset_id, None);
        // Vazio é sem filtro.
        assert!(
            Recorte::of(&asked(&[("origin", ""), ("symbol", " ")]), TODAY)
                .unwrap()
                .filters
                .is_empty()
        );
        for (key, value, message) in [
            (
                "asset_class",
                "fiis",
                "Valor desconhecido em asset_class: fiis.",
            ),
            ("origin", "b3,plan", "Valor desconhecido em origin: plan."),
            (
                "asset_id",
                "cdb-1",
                "Valor desconhecido em asset_id: cdb-1.",
            ),
            ("min", "-1", "Valor invalido em min: -1."),
            ("max", "abc", "Valor invalido em max: abc."),
        ] {
            assert_eq!(detail(Recorte::of(&asked(&[(key, value)]), TODAY)), message);
        }
        assert_eq!(
            detail(Recorte::of(&asked(&[("min", "10"), ("max", "5")]), TODAY)),
            "min passa de max."
        );
    }

    #[test]
    fn the_list_reads_kinds_include_and_pages() {
        let query = ListQuery {
            kinds: Some("buy".into()),
            include: Some("opening,transfers".into()),
            page: Some("2".into()),
            page_size: Some("100".into()),
            ..ListQuery::default()
        };
        let shown = shown_of(&query).unwrap();
        assert!(shown.buy && !shown.withdrawal && !shown.amortization);
        assert!(shown.opening && shown.transfers);
        assert_eq!(
            Paging::of(&query).unwrap(),
            Paging {
                page: 2,
                page_size: 100
            }
        );
        assert_eq!(
            Paging::of(&ListQuery::default()).unwrap(),
            Paging {
                page: 1,
                page_size: PAGE_SIZE
            }
        );
        let refused = |query: ListQuery| shown_of(&query).unwrap_err().detail;
        assert_eq!(
            refused(ListQuery {
                kinds: Some("buy,sell".into()),
                ..ListQuery::default()
            }),
            "Valor desconhecido em kinds: sell."
        );
        assert_eq!(
            refused(ListQuery {
                include: Some("splits".into()),
                ..ListQuery::default()
            }),
            "Valor desconhecido em include: splits."
        );
        for (page, size) in [("0", "50"), ("1", "101"), ("x", "50")] {
            let query = ListQuery {
                page: Some(page.into()),
                page_size: Some(size.into()),
                ..ListQuery::default()
            };
            assert!(Paging::of(&query).is_err(), "{page} {size}");
        }
        let paging = Paging {
            page: 2,
            page_size: 2,
        };
        assert_eq!(paging.cut(vec![1, 2, 3, 4, 5]), [3, 4]);
        assert!(Paging {
            page: 9,
            page_size: 2
        }
        .cut(vec![1, 2])
        .is_empty());
    }
}
