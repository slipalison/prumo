//! Estratégias de aporte (`docs/estrategias.md`): os caminhos lado a lado de
//! um objetivo (`GET /objectives/{id}/strategies`), a estratégia escolhida do
//! objetivo (`PUT`/`DELETE /objectives/{id}/strategy`) e o que o plano e o
//! registro do aporte ganham com ela (`strategy`, `goal_effect`,
//! `objective_effects`).
//!
//! Tudo aqui informa: a conta diz o que acontece com o objetivo e com a meta
//! da carteira em cada caminho; quem escolhe é a pessoa.

use std::collections::HashMap;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::dto::{decimal, decimal_out, NoticeDto, PlanDto};
use super::objectives::{AssumptionsDto, Evaluator, ProjectionDto};
use super::portfolios::WritablePortfolio;
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::allocation::{class_index, Plan};
use crate::domain::asset_class::AssetClass;
use crate::domain::income::{ObjectiveKind, YearMonth};
use crate::domain::objectives::{Eta, MAX_MONTHS};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::projection::goal::{
    ceiling, months_to, IncomeMode, Measure, Premises, Start, TargetBasis,
};
use crate::domain::projection::income::Shape;
use crate::domain::projection::need::{required_contribution, NoContribution, Required};
use crate::domain::projection::{to_decimal, to_f64, Scenario};
use crate::domain::strategy::distance::{self, ClassValues, Verdict};
use crate::domain::strategy::timeline::{
    months_to_floor, required_floor_contribution, Calendars, FloorGoal,
};
use crate::domain::strategy::yields::{Mark, MAX_WINDOWS};
use crate::domain::strategy::{shares_by_target, Basis, Book, ClassShare, NoCapital, Strategy};
use crate::error::{ApiError, ApiResult};
use crate::store::{ContributionStrategy, Objective, StoredStrategy, StrategyKind};
use crate::strategy::Loaded;

const HUNDRED: Decimal = Decimal::ONE_HUNDRED;
const TWELVE: Decimal = Decimal::from_parts(12, 0, 0, false, 0);
/// As duas bases diferem "muito" acima disto (guarda 4 do rendimento do
/// cenário): o título diz as duas.
const BASES_DIVERGE: Decimal = Decimal::from_parts(10, 0, 0, false, 2);
/// O aporte de prova do rendimento quando não há capital nem aporte.
const PROBE_AMOUNT: Decimal = Decimal::from_parts(10_000, 0, 0, false, 0);
/// Quantos caminhos uma chamada calcula, no máximo (um balanceado, um por
/// classe e o sob medida).
const MAX_DIRECTED: usize = 7;

// ---------------------------------------------------------------- entrada --

/// A estratégia pedida (`/plans`, `/contributions`, `PUT …/strategy`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyRequest {
    pub kind: StrategyKind,
    #[serde(default)]
    pub classes: Option<Vec<ShareRequest>>,
    #[serde(default)]
    pub objective_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareRequest {
    pub asset_class: AssetClass,
    #[serde(deserialize_with = "decimal")]
    pub share: Decimal,
}

fn shares_must_sum_100(detail: impl Into<String>) -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "shares_must_sum_100",
        title: "As partes precisam somar 100%",
        detail: detail.into(),
    }
}

fn strategy_class_required() -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "strategy_class_required",
        title: "Escolha pelo menos uma classe",
        detail: "O direcionado precisa de pelo menos uma classe.".into(),
    }
}

fn strategy_unavailable() -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "strategy_unavailable",
        title: "Estrategia ainda nao disponivel",
        detail: "A cesta pelos seus criterios chega numa proxima versao.".into(),
    }
}

fn deadline_in_the_past() -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "deadline_in_the_past",
        title: "Prazo no passado",
        detail: "O prazo precisa ser um mes depois do mes de hoje.".into(),
    }
}

/// Confere as partes de um direcionado: de 1 a 7 classes, sem repetir, cada
/// parte positiva com até duas casas, somando 100.
fn checked_shares(shares: Vec<ShareRequest>) -> ApiResult<Vec<ClassShare>> {
    if shares.is_empty() {
        return Err(strategy_class_required());
    }
    if shares.len() > AssetClass::ALL.len() {
        return Err(ApiError::validation("No maximo 7 classes."));
    }
    let mut out: Vec<ClassShare> = Vec::with_capacity(shares.len());
    for s in shares {
        if out.iter().any(|c| c.asset_class == s.asset_class) {
            return Err(ApiError::validation("Cada classe aparece uma vez."));
        }
        if s.share <= Decimal::ZERO || s.share > HUNDRED || s.share.round_dp(2) != s.share {
            return Err(ApiError::validation(
                "Cada parte vai de 0,01 a 100, com ate duas casas.",
            ));
        }
        out.push(ClassShare {
            asset_class: s.asset_class,
            share: s.share.round_dp(2),
        });
    }
    let sum: Decimal = out.iter().map(|c| c.share).sum();
    if sum != HUNDRED {
        return Err(shares_must_sum_100(format!(
            "As partes somam {}; precisam somar 100.",
            sum.normalize()
        )));
    }
    Ok(out)
}

/// A estratégia de um pedido. Sem pedido, o balanceado (o plano de sempre).
pub fn checked_strategy(request: Option<StrategyRequest>) -> ApiResult<(Strategy, Option<Uuid>)> {
    let Some(request) = request else {
        return Ok((Strategy::Balanced, None));
    };
    let strategy = match request.kind {
        StrategyKind::Balanced => {
            if request.classes.as_ref().is_some_and(|c| !c.is_empty()) {
                return Err(ApiError::validation(
                    "Pela meta da carteira nao leva classes.",
                ));
            }
            Strategy::Balanced
        }
        StrategyKind::Directed => {
            Strategy::Directed(checked_shares(request.classes.unwrap_or_default())?)
        }
        StrategyKind::Basket => return Err(strategy_unavailable()),
    };
    Ok((strategy, request.objective_id))
}

// ------------------------------------------------------------------ saída --

#[derive(Debug, Clone, Serialize)]
pub struct ShareDto {
    asset_class: AssetClass,
    #[serde(with = "decimal_out")]
    share: Decimal,
}

/// Uma estratégia, como a API a devolve.
#[derive(Debug, Clone, Serialize)]
pub struct StrategyDto {
    kind: StrategyKind,
    classes: Vec<ShareDto>,
    objective_id: Option<Uuid>,
}

impl StrategyDto {
    pub fn of(strategy: &Strategy, objective_id: Option<Uuid>) -> Self {
        Self::stored(&StoredStrategy::of(strategy), objective_id)
    }

    pub fn stored(stored: &StoredStrategy, objective_id: impl Into<Option<Uuid>>) -> Self {
        Self {
            kind: stored.kind,
            classes: stored
                .classes
                .iter()
                .map(|c| ShareDto {
                    asset_class: c.asset_class,
                    share: c.share,
                })
                .collect(),
            objective_id: objective_id.into(),
        }
    }
}

/// O aporte de antes, com a estratégia registrada.
#[derive(Debug, Serialize)]
pub struct ContributionStrategyDto {
    #[serde(flatten)]
    strategy: StrategyDto,
    #[serde(with = "decimal_out::option")]
    goal_distance_before: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    goal_distance_after: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    objective_before: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    objective_after: Option<Decimal>,
}

impl From<&ContributionStrategy> for ContributionStrategyDto {
    fn from(c: &ContributionStrategy) -> Self {
        Self {
            strategy: StrategyDto::stored(&c.strategy, c.objective_id),
            goal_distance_before: c.goal_distance_before,
            goal_distance_after: c.goal_distance_after,
            objective_before: c.objective_before,
            objective_after: c.objective_after,
        }
    }
}

/// A capacidade de renda da carteira de hoje, nas duas bases (meta de renda).
#[derive(Debug, Serialize)]
pub struct IncomeCapacityDto {
    /// `I0`: a renda média por mês pela média de até 5 anos.
    #[serde(with = "decimal_out")]
    monthly: Decimal,
    /// `I0_12`: pelos 12 meses.
    #[serde(with = "decimal_out")]
    monthly_12m: Decimal,
    /// `F0`: o mês mais fraco pelo cenário.
    #[serde(with = "decimal_out")]
    floor: Decimal,
    #[serde(with = "decimal_out")]
    floor_12m: Decimal,
    /// O mês (1 a 12) do piso.
    floor_month: u8,
    /// O que a carteira paga em cada mês (janeiro a dezembro), pelo cenário.
    months: Vec<MoneyDto>,
    months_12m: Vec<MoneyDto>,
    /// Quantos dos 12 meses chegam à meta, pelo cenário.
    covered_months: u8,
    /// O que falta, no modo da meta (média ou piso), pelo cenário.
    #[serde(with = "decimal_out")]
    missing: Decimal,
    #[serde(with = "decimal_out")]
    missing_12m: Decimal,
    /// As duas bases diferem mais de 10%.
    bases_diverge: bool,
    /// Ativos que não pagaram nada em 12 meses: contam zero.
    stopped: Vec<String>,
    /// Ativos sem o histórico longo lido: contam os 12 meses.
    history_pending: Vec<String>,
    /// Ativos que pagam há menos de um ano: fora da conta.
    insufficient_history: Vec<String>,
    /// Ativos que pagam provento e ficaram sem fonte nenhuma.
    no_data: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(transparent)]
pub struct MoneyDto(#[serde(with = "decimal_out")] Decimal);

fn money(values: &[Decimal]) -> Vec<MoneyDto> {
    values.iter().map(|v| MoneyDto(v.round_dp(2))).collect()
}

fn diverge(main: Decimal, side: Decimal) -> bool {
    main > Decimal::ZERO && (side / main - Decimal::ONE).abs() > BASES_DIVERGE
}

fn labels_with(loaded: &Loaded, code: &str) -> Vec<String> {
    loaded
        .assets
        .iter()
        .filter(|a| a.income.as_ref().is_some_and(|i| i.has(code)))
        .map(|a| a.label.clone())
        .collect()
}

impl IncomeCapacityDto {
    pub fn new(loaded: &Loaded, target: Decimal, mode: IncomeMode) -> Self {
        let book = &loaded.book;
        let monthly = book.capacity(Basis::Scenario).round_dp(2);
        let monthly_12m = book.capacity(Basis::Recent).round_dp(2);
        let floor = book.floor(Basis::Scenario).round_dp(2);
        let floor_12m = book.floor(Basis::Recent).round_dp(2);
        let months = book.months(Basis::Scenario);
        let floor_month = (1u8..=12)
            .zip(months.iter())
            .min_by(|a, b| a.1.cmp(b.1))
            .map_or(1, |(m, _)| m);
        let (now, now_12m) = match mode {
            IncomeMode::Average => (monthly, monthly_12m),
            IncomeMode::Floor => (floor, floor_12m),
        };
        Self {
            monthly,
            monthly_12m,
            floor,
            floor_12m,
            floor_month,
            months: money(months),
            months_12m: money(book.months(Basis::Recent)),
            covered_months: u8::try_from(months.iter().filter(|m| **m >= target).count())
                .unwrap_or(12),
            missing: (target - now).max(Decimal::ZERO).round_dp(2),
            missing_12m: (target - now_12m).max(Decimal::ZERO).round_dp(2),
            bases_diverge: diverge(monthly, monthly_12m),
            stopped: labels_with(loaded, "stopped"),
            history_pending: labels_with(loaded, "history_pending"),
            insufficient_history: labels_with(loaded, "insufficient_history"),
            no_data: loaded.missing.clone(),
        }
    }
}

/// O rendimento do dinheiro novo (em % ao ano) pela meta da carteira numa
/// base: `12·(meta − I0) ÷ x*` no caminho do balanceado; com a meta já
/// alcançada, o de um aporte da premissa; sem metas por classe ou sem
/// capital, o da carteira de hoje (`12·I0 ÷ patrimônio`).
pub fn new_money_yield(book: &Book, target: Decimal, monthly: Decimal, basis: Basis) -> Decimal {
    let start = book.capacity(basis);
    if book.targets.sum() > 0 {
        match book
            .capital_for_average(&Strategy::Balanced, target, basis)
            .amount
        {
            Ok(x) if x > Decimal::ZERO => {
                return (TWELVE * (target - start) / x * HUNDRED).round_dp(4);
            }
            Ok(_) if monthly > Decimal::ZERO => {
                if let Some(y) = book.yield_of(&Strategy::Balanced, monthly, basis) {
                    return (y * HUNDRED).round_dp(4);
                }
            }
            _ => {}
        }
    }
    let total: Decimal = book.holdings.iter().map(|h| h.value).sum();
    if total > Decimal::ZERO {
        (TWELVE * start / total * HUNDRED).round_dp(4)
    } else {
        Decimal::ZERO
    }
}

/// O calendário (média 1) de um ano de pagamentos em reais.
pub fn calendar_shape(months: &[Decimal; 12]) -> Shape {
    Shape::from_months(months.map(to_f64))
}

/// A classe e o valor de cada classe depois de `per_holding`.
fn after(values: &ClassValues, added: &ClassValues) -> ClassValues {
    let mut out = *values;
    for (slot, a) in out.iter_mut().zip(added) {
        *slot += *a;
    }
    out
}

#[derive(Debug, Serialize)]
pub struct ClassEffectDto {
    asset_class: AssetClass,
    #[serde(with = "decimal_out")]
    target_percent: Decimal,
    #[serde(with = "decimal_out")]
    percent_before: Decimal,
    #[serde(with = "decimal_out")]
    percent_after: Decimal,
    #[serde(with = "decimal_out")]
    added: Decimal,
}

#[derive(Debug, Serialize)]
pub struct LargestAssetDto {
    asset_id: Uuid,
    symbol: String,
    #[serde(with = "decimal_out")]
    percent: Decimal,
}

/// O que um aporte (ou o caminho inteiro) faz com a meta da carteira, com a
/// renda e com a concentração.
#[derive(Debug, Serialize)]
pub struct GoalEffectDto {
    #[serde(with = "decimal_out")]
    invested: Decimal,
    #[serde(with = "decimal_out")]
    unallocated: Decimal,
    /// `D` em p.p.; `null` sem metas por classe.
    #[serde(with = "decimal_out::option")]
    distance_before: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    distance_after: Option<Decimal>,
    verdict: Option<Verdict>,
    /// Até quanto o direcionado a uma classe abaixo da meta aproxima.
    #[serde(with = "decimal_out::option")]
    turning_point: Option<Decimal>,
    /// O direcionado a uma classe já na meta ou acima: afasta desde o
    /// primeiro real.
    moves_away_from_start: bool,
    #[serde(with = "decimal_out")]
    back_to_target_before: Decimal,
    #[serde(with = "decimal_out")]
    back_to_target_after: Decimal,
    /// Classes acima da meta com meta zero: não voltam sem vender.
    needs_selling_after: Vec<AssetClass>,
    largest_asset_after: Option<LargestAssetDto>,
    /// O limite de concentração da carteira, quando ligado.
    #[serde(with = "decimal_out::option")]
    max_asset_percent: Option<Decimal>,
    /// A parte da renda (cenário) que vem dos 3 maiores pagadores, depois.
    #[serde(with = "decimal_out::option")]
    top_payers_percent_after: Option<Decimal>,
    /// A renda média por mês que entra, nas duas bases.
    #[serde(with = "decimal_out")]
    income_added: Decimal,
    #[serde(with = "decimal_out")]
    income_added_12m: Decimal,
    #[serde(with = "decimal_out")]
    income_after: Decimal,
    #[serde(with = "decimal_out")]
    income_after_12m: Decimal,
    #[serde(with = "decimal_out")]
    floor_after: Decimal,
    #[serde(with = "decimal_out")]
    floor_after_12m: Decimal,
    /// O que a carteira paga em cada mês depois, pelo cenário.
    months_after: Vec<MoneyDto>,
    classes: Vec<ClassEffectDto>,
}

fn pct(part: Decimal, whole: Decimal) -> Decimal {
    if whole > Decimal::ZERO {
        (part * HUNDRED / whole).round_dp(2)
    } else {
        Decimal::ZERO
    }
}

/// O efeito de pôr `per_holding` (na ordem de `book.holdings`).
fn goal_effect(
    loaded: &Loaded,
    strategy: &Strategy,
    per_holding: &[Decimal],
    unallocated: Decimal,
) -> GoalEffectDto {
    let book = &loaded.book;
    let values = book.class_values();
    let added = book.class_added(per_holding);
    let effect = distance::effect(&values, &added, book.targets);
    let back_before = distance::back_to_target(&values, book.targets);
    let end = after(&values, &added);
    let back_after = distance::back_to_target(&end, book.targets);
    let total_before: Decimal = values.iter().copied().sum();
    let invested: Decimal = per_holding.iter().copied().sum();
    let total_after = total_before + invested;
    let (turning_point, moves_away_from_start) = match strategy {
        Strategy::Directed(shares) if shares.len() == 1 => {
            let class = shares[0].asset_class;
            let turn = distance::turning_point(&values, book.targets, class);
            let at_or_above = book.targets.get(class) > 0 && turn.is_none();
            (turn, at_or_above)
        }
        _ => (None, false),
    };
    let largest = book
        .holdings
        .iter()
        .zip(per_holding)
        .map(|(h, a)| (h, h.value + *a))
        .max_by(|a, b| a.1.cmp(&b.1))
        .filter(|(_, v)| *v > Decimal::ZERO)
        .map(|(h, v)| LargestAssetDto {
            asset_id: h.asset_id,
            symbol: h.label.clone(),
            percent: pct(v, total_after),
        });
    let mut incomes: Vec<Decimal> = book
        .holdings
        .iter()
        .zip(&book.yields)
        .zip(per_holding)
        .map(|((h, y), a)| (h.value + *a) * y.scenario.unwrap_or(Decimal::ZERO))
        .collect();
    incomes.sort_by(|a, b| b.cmp(a));
    let income_total: Decimal = incomes.iter().copied().sum();
    let top: Decimal = incomes.iter().take(3).copied().sum();
    let income_added = book.income_added(per_holding, Basis::Scenario);
    let income_added_12m = book.income_added(per_holding, Basis::Recent);
    let floor_after = |basis: Basis| {
        let add = book.calendar_added(per_holding, basis);
        book.months(basis)
            .iter()
            .zip(add)
            .map(|(i, a)| *i + a)
            .min()
            .unwrap_or(Decimal::ZERO)
    };
    let months_after: Vec<Decimal> = book
        .months(Basis::Scenario)
        .iter()
        .zip(book.calendar_added(per_holding, Basis::Scenario))
        .map(|(i, a)| *i + a)
        .collect();
    let target_sum = Decimal::from(book.targets.sum().max(1));
    let classes = AssetClass::ALL
        .into_iter()
        .filter(|c| {
            let i = class_index(*c);
            book.targets.get(*c) > 0 || values[i] > Decimal::ZERO || added[i] > Decimal::ZERO
        })
        .map(|c| {
            let i = class_index(c);
            ClassEffectDto {
                asset_class: c,
                target_percent: (Decimal::from(book.targets.get(c)) * HUNDRED / target_sum)
                    .round_dp(2),
                percent_before: pct(values[i], total_before),
                percent_after: pct(end[i], total_after),
                added: added[i].round_dp(2),
            }
        })
        .collect();
    GoalEffectDto {
        invested: invested.round_dp(2),
        unallocated: unallocated.round_dp(2),
        distance_before: effect.as_ref().map(|e| e.distance_before.round_dp(2)),
        distance_after: effect.as_ref().map(|e| e.distance_after.round_dp(2)),
        verdict: effect.as_ref().map(|e| e.verdict),
        turning_point,
        moves_away_from_start,
        back_to_target_before: back_before.amount.round_dp(2),
        back_to_target_after: back_after.amount.round_dp(2),
        needs_selling_after: back_after.needs_selling,
        largest_asset_after: largest,
        max_asset_percent: book
            .limits
            .max_asset_bp
            .map(|bp| Decimal::from(bp) / HUNDRED),
        top_payers_percent_after: (income_total > Decimal::ZERO).then(|| pct(top, income_total)),
        income_added: income_added.round_dp(2),
        income_added_12m: income_added_12m.round_dp(2),
        income_after: (book.capacity(Basis::Scenario) + income_added).round_dp(2),
        income_after_12m: (book.capacity(Basis::Recent) + income_added_12m).round_dp(2),
        floor_after: floor_after(Basis::Scenario).round_dp(2),
        floor_after_12m: floor_after(Basis::Recent).round_dp(2),
        months_after: money(&months_after),
        classes,
    }
}

/// O que um plano comprou, por ativo, na ordem de `book.holdings`.
fn bought(book: &Book, plan: &Plan) -> Vec<Decimal> {
    let mut out = vec![Decimal::ZERO; book.holdings.len()];
    for item in &plan.items {
        if let Some(i) = book
            .holdings
            .iter()
            .position(|h| h.asset_id == item.asset_id)
        {
            out[i] += item.value;
        }
    }
    out
}

// ----------------------------------------------------- objective_effects --

#[derive(Debug, Serialize)]
pub struct ProjectionPairDto {
    today: ProjectionDto,
    nominal: ProjectionDto,
}

/// Um objetivo antes e depois de um aporte.
#[derive(Debug, Serialize)]
pub struct ObjectiveEffectDto {
    objective_id: Uuid,
    kind: ObjectiveKind,
    asset_class: Option<AssetClass>,
    income_mode: Option<IncomeMode>,
    /// `portfolio` (o objetivo da carteira) ou `all` (o de "Todas").
    scope: &'static str,
    #[serde(with = "decimal_out")]
    target: Decimal,
    /// A medida do objetivo: renda média ou piso (cenário) por mês, ou valor.
    #[serde(with = "decimal_out")]
    before: Decimal,
    #[serde(with = "decimal_out")]
    after: Decimal,
    #[serde(with = "decimal_out")]
    missing_after: Decimal,
    /// Só na meta de renda: pelos 12 meses.
    #[serde(with = "decimal_out::option")]
    before_12m: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    after_12m: Option<Decimal>,
    /// O cenário base, nas duas leituras da meta.
    projection_before: ProjectionPairDto,
    projection_after: ProjectionPairDto,
}

impl ObjectiveEffectDto {
    pub fn measures(&self) -> (Decimal, Decimal) {
        (self.before, self.after)
    }
}

/// Uma compra do aporte: o ativo, as unidades e o valor.
#[derive(Debug, Clone, Copy)]
pub struct Purchase {
    pub asset_id: Uuid,
    pub quantity: Decimal,
    pub value: Decimal,
}

fn pair(eta: impl Fn(TargetBasis) -> (Eta, Option<f64>), today: Date) -> ProjectionPairDto {
    let (t, tc) = eta(TargetBasis::Today);
    let (n, nc) = eta(TargetBasis::Nominal);
    ProjectionPairDto {
        today: ProjectionDto::with_ceiling(t, today, tc),
        nominal: ProjectionDto::with_ceiling(n, today, nc),
    }
}

async fn effect_of(
    evaluator: &mut Evaluator<'_>,
    objective: &Objective,
    purchases: &[Purchase],
    scope: &'static str,
) -> ApiResult<ObjectiveEffectDto> {
    let assumptions = evaluator.assumptions(objective).await?;
    let premises = assumptions.premises();
    let start = assumptions.start();
    let today = evaluator.today;
    let invested: Decimal = purchases.iter().map(|p| p.value).sum();
    let target = to_f64(objective.target);
    if objective.kind == ObjectiveKind::MonthlyIncome {
        let mode = objective.income_mode.unwrap_or_default();
        let loaded = evaluator.scenario().await?;
        let mut added = [Decimal::ZERO; 12];
        let mut added_12m = [Decimal::ZERO; 12];
        for p in purchases {
            if let Some(found) = loaded.assets.iter().find(|a| a.asset_id == p.asset_id) {
                if let Some(income) = &found.income {
                    for (slot, v) in added.iter_mut().zip(income.months) {
                        *slot += p.quantity * v;
                    }
                    for (slot, v) in added_12m.iter_mut().zip(income.months_12m) {
                        *slot += p.quantity * v;
                    }
                }
            }
        }
        let book = &loaded.book;
        let plus = |basis: Basis, add: &[Decimal; 12]| {
            let months: Vec<Decimal> = book
                .months(basis)
                .iter()
                .zip(add)
                .map(|(i, a)| *i + *a)
                .collect();
            let array: [Decimal; 12] = std::array::from_fn(|k| months[k]);
            array
        };
        let measure_of = |months: &[Decimal; 12]| match mode {
            IncomeMode::Average => months.iter().copied().sum::<Decimal>() / TWELVE,
            IncomeMode::Floor => months.iter().copied().min().unwrap_or(Decimal::ZERO),
        };
        let now = *book.months(Basis::Scenario);
        let later = plus(Basis::Scenario, &added);
        let now_12m = *book.months(Basis::Recent);
        let later_12m = plus(Basis::Recent, &added_12m);
        let projection = |months: &[Decimal; 12], value: f64| {
            let average = to_f64(months.iter().copied().sum::<Decimal>() / TWELVE);
            let start = Start {
                value,
                monthly_income: average,
            };
            let measure = match mode {
                IncomeMode::Average => Measure::IncomeAverage,
                IncomeMode::Floor => Measure::IncomeFloor {
                    shape: calendar_shape(months),
                    start: YearMonth::of(today),
                },
            };
            pair(
                |basis| {
                    (
                        months_to(start, target, measure, &premises, Scenario::Base, basis),
                        ceiling(start, measure, &premises, Scenario::Base),
                    )
                },
                today,
            )
        };
        let after_value = measure_of(&later).round_dp(2);
        return Ok(ObjectiveEffectDto {
            objective_id: objective.id,
            kind: objective.kind,
            asset_class: objective.asset_class,
            income_mode: Some(mode),
            scope,
            target: objective.target,
            before: measure_of(&now).round_dp(2),
            after: after_value,
            missing_after: (objective.target - after_value)
                .max(Decimal::ZERO)
                .round_dp(2),
            before_12m: Some(measure_of(&now_12m).round_dp(2)),
            after_12m: Some(measure_of(&later_12m).round_dp(2)),
            projection_before: projection(&now, start.value),
            projection_after: projection(&later, start.value + to_f64(invested)),
        });
    }
    // Valor: a carteira inteira ou a classe do objetivo.
    let class = match objective.kind {
        ObjectiveKind::ClassValue => objective.asset_class,
        _ => None,
    };
    let gain: Decimal = match class {
        Some(class) => purchases
            .iter()
            .filter(|p| {
                evaluator
                    .view
                    .asset(p.asset_id)
                    .is_some_and(|a| a.asset.asset_class == class)
            })
            .map(|p| p.value)
            .sum(),
        None => invested,
    };
    let before = assumptions_value(&assumptions);
    let projection = |value: Decimal| {
        let start = Start {
            value: to_f64(value),
            ..start
        };
        pair(
            |basis| {
                (
                    months_to(
                        start,
                        target,
                        Measure::Value,
                        &premises,
                        Scenario::Base,
                        basis,
                    ),
                    ceiling(start, Measure::Value, &premises, Scenario::Base),
                )
            },
            today,
        )
    };
    Ok(ObjectiveEffectDto {
        objective_id: objective.id,
        kind: objective.kind,
        asset_class: objective.asset_class,
        income_mode: None,
        scope,
        target: objective.target,
        before: before.round_dp(2),
        after: (before + gain).round_dp(2),
        missing_after: (objective.target - before - gain)
            .max(Decimal::ZERO)
            .round_dp(2),
        before_12m: None,
        after_12m: None,
        projection_before: projection(before),
        projection_after: projection(before + gain),
    })
}

fn assumptions_value(assumptions: &AssumptionsDto) -> Decimal {
    to_decimal(assumptions.start().value, 2)
}

/// Os objetivos ativos da carteira e os de "Todas" da pessoa, antes e depois
/// das compras.
pub async fn objective_effects(
    state: &AppState,
    user: Uuid,
    portfolio: PortfolioId,
    purchases: &[Purchase],
) -> ApiResult<Vec<ObjectiveEffectDto>> {
    let all = Scope::All {
        user,
        ids: state.store.active_portfolio_ids(user).await?,
    };
    let mut out = Vec::new();
    for (scope, label) in [(Scope::One(portfolio), "portfolio"), (all, "all")] {
        let objectives: Vec<Objective> = state
            .store
            .objectives(&scope)
            .await?
            .into_iter()
            .filter(|o| o.achieved_at.is_none())
            .collect();
        if objectives.is_empty() {
            continue;
        }
        let mut evaluator = Evaluator::new(state, user, &scope).await?;
        for objective in &objectives {
            out.push(effect_of(&mut evaluator, objective, purchases, label).await?);
        }
    }
    Ok(out)
}

/// Se o objetivo é da carteira ou de "Todas" da pessoa.
async fn objective_in_reach(
    state: &AppState,
    user: Uuid,
    portfolio: PortfolioId,
    id: Uuid,
) -> ApiResult<bool> {
    let all = Scope::All {
        user,
        ids: state.store.active_portfolio_ids(user).await?,
    };
    for scope in [Scope::One(portfolio), all] {
        if state
            .store
            .objectives(&scope)
            .await?
            .iter()
            .any(|o| o.id == id)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

// ------------------------------------------------------------ /plans ------

/// O plano de sempre e o que a estratégia soma: a estratégia normalizada, o
/// efeito na meta da carteira e nos objetivos. `study` fica vazio até a cesta.
#[derive(Debug, Serialize)]
pub struct StrategyPlanDto {
    #[serde(flatten)]
    plan: PlanDto,
    strategy: StrategyDto,
    goal_effect: GoalEffectDto,
    objective_effects: Vec<ObjectiveEffectDto>,
    study: Vec<serde_json::Value>,
}

/// O plano por uma estratégia. `objective_id`, quando dado, precisa ser da
/// carteira ou de "Todas" da pessoa.
pub async fn plan(
    state: &AppState,
    user: Uuid,
    portfolio: PortfolioId,
    amount: Decimal,
    request: Option<StrategyRequest>,
) -> ApiResult<StrategyPlanDto> {
    let (strategy, objective_id) = checked_strategy(request)?;
    if let Some(id) = objective_id {
        if !objective_in_reach(state, user, portfolio, id).await? {
            return Err(ApiError::not_found());
        }
    }
    let now = time::OffsetDateTime::now_utc();
    let loaded = crate::strategy::load(&state.store, user, &Scope::One(portfolio), now).await?;
    let plan = loaded.book.plan(&strategy, amount);
    let today = loaded.today;
    let income = state.income.estimate(&loaded.view, today).await;
    let references =
        crate::ceiling::plan_references(&state.store, user, &plan, &loaded.view, today).await?;
    let per_holding = bought(&loaded.book, &plan);
    let purchases: Vec<Purchase> = plan
        .items
        .iter()
        .map(|i| Purchase {
            asset_id: i.asset_id,
            quantity: i.quantity,
            value: i.value,
        })
        .collect();
    let goal_effect = goal_effect(&loaded, &strategy, &per_holding, plan.unallocated);
    let objective_effects = objective_effects(state, user, portfolio, &purchases).await?;
    Ok(StrategyPlanDto {
        plan: PlanDto::new(&plan, &loaded.view)
            .with_income(&income)
            .with_price_references(&references),
        strategy: StrategyDto::of(&strategy, objective_id),
        goal_effect,
        objective_effects,
        study: Vec::new(),
    })
}

/// O registro do aporte com a estratégia: o servidor lê a carteira de antes,
/// soma o que de fato foi comprado e calcula a distância e o objetivo antes e
/// depois.
pub async fn contribution_record(
    state: &AppState,
    user: Uuid,
    portfolio: PortfolioId,
    request: StrategyRequest,
    purchases: &[Purchase],
) -> ApiResult<ContributionStrategy> {
    let (strategy, objective_id) = checked_strategy(Some(request))?;
    if let Some(id) = objective_id {
        if !objective_in_reach(state, user, portfolio, id).await? {
            return Err(ApiError::not_found());
        }
    }
    let now = time::OffsetDateTime::now_utc();
    let loaded = crate::strategy::load(&state.store, user, &Scope::One(portfolio), now).await?;
    let book = &loaded.book;
    let mut per_holding = vec![Decimal::ZERO; book.holdings.len()];
    for p in purchases {
        if let Some(i) = book.holdings.iter().position(|h| h.asset_id == p.asset_id) {
            per_holding[i] += p.value;
        }
    }
    let effect = distance::effect(
        &book.class_values(),
        &book.class_added(&per_holding),
        book.targets,
    );
    let (objective_before, objective_after) = match objective_id {
        Some(id) => objective_effects(state, user, portfolio, purchases)
            .await?
            .iter()
            .find(|e| e.objective_id == id)
            .map(|e| e.measures())
            .map_or((None, None), |(b, a)| (Some(b), Some(a))),
        None => (None, None),
    };
    Ok(ContributionStrategy {
        strategy: StoredStrategy::of(&strategy),
        objective_id,
        goal_distance_before: effect.as_ref().map(|e| e.distance_before.round_dp(2)),
        goal_distance_after: effect.as_ref().map(|e| e.distance_after.round_dp(2)),
        objective_before,
        objective_after,
    })
}

// ------------------------------------------ PUT/DELETE …/strategy ---------

pub async fn put_strategy(
    State(state): State<AppState>,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<StrategyRequest>,
) -> ApiResult<Json<StrategyDto>> {
    if body.objective_id.is_some_and(|o| o != id) {
        return Err(ApiError::validation(
            "O objetivo do corpo e o do caminho diferem.",
        ));
    }
    let (strategy, _) = checked_strategy(Some(body))?;
    let stored = StoredStrategy::of(&strategy);
    if !state
        .store
        .set_objective_strategy(&Scope::One(portfolio), id, &stored)
        .await?
    {
        return Err(ApiError::not_found());
    }
    Ok(Json(StrategyDto::stored(&stored, id)))
}

pub async fn delete_strategy(
    State(state): State<AppState>,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<impl IntoResponse> {
    if !state
        .store
        .clear_objective_strategy(&Scope::One(portfolio), id)
        .await?
    {
        return Err(ApiError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------- GET …/strategies -------------

/// A consulta: `deadline=AAAA-MM`, `amount`, `directed=<classe>` (repetível;
/// sem ele, um por classe com meta ou valor) e `mix=br_reits:60,br_stocks:40`.
#[derive(Debug, Default)]
struct StrategiesQuery {
    deadline: Option<YearMonth>,
    amount: Option<Decimal>,
    directed: Vec<AssetClass>,
    mix: Option<Vec<ClassShare>>,
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn class_param(value: &str) -> ApiResult<AssetClass> {
    AssetClass::parse(value.trim())
        .ok_or_else(|| ApiError::validation(format!("Classe desconhecida: {value}.")))
}

fn parse_query(raw: Option<&str>) -> ApiResult<StrategiesQuery> {
    let mut q = StrategiesQuery::default();
    for pair in raw.unwrap_or("").split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = percent_decode(value);
        match percent_decode(key).as_str() {
            "deadline" => {
                let (y, m) = value
                    .split_once('-')
                    .and_then(|(y, m)| Some((y.parse::<i32>().ok()?, m.parse::<u8>().ok()?)))
                    .filter(|(y, m)| (1..=12).contains(m) && (1900..=9999).contains(y))
                    .ok_or_else(|| ApiError::validation("O prazo vai como AAAA-MM."))?;
                q.deadline = Some(YearMonth { year: y, month: m });
            }
            "amount" => {
                let amount: Decimal = value
                    .trim()
                    .parse()
                    .map_err(|_| ApiError::validation("O valor do aporte e um numero."))?;
                if amount < Decimal::ZERO || amount > Decimal::from(1_000_000_000_000_i64) {
                    return Err(ApiError::validation(
                        "O valor do aporte precisa ser positivo.",
                    ));
                }
                q.amount = Some(amount.round_dp(2));
            }
            "directed" => {
                for part in value.split(',').filter(|p| !p.trim().is_empty()) {
                    let class = class_param(part)?;
                    if !q.directed.contains(&class) {
                        q.directed.push(class);
                    }
                }
                if q.directed.len() > MAX_DIRECTED {
                    return Err(ApiError::validation("No maximo 7 direcionados."));
                }
            }
            "mix" => {
                let mut shares = Vec::new();
                for part in value.split(',').filter(|p| !p.trim().is_empty()) {
                    let (class, share) = part.split_once(':').ok_or_else(|| {
                        ApiError::validation(
                            "A divisao vai como classe:parte, separadas por virgula.",
                        )
                    })?;
                    shares.push(ShareRequest {
                        asset_class: class_param(class)?,
                        share: share
                            .trim()
                            .parse()
                            .map_err(|_| ApiError::validation("A parte e um numero."))?,
                    });
                }
                q.mix = Some(checked_shares(shares)?);
            }
            other => {
                return Err(ApiError::validation(format!(
                    "Parametro desconhecido: {other}."
                )))
            }
        }
    }
    Ok(q)
}

#[derive(Debug, Serialize)]
pub struct ObjectiveRefDto {
    id: Uuid,
    kind: ObjectiveKind,
    asset_class: Option<AssetClass>,
    income_mode: Option<IncomeMode>,
    #[serde(with = "decimal_out")]
    target: Decimal,
    achieved: bool,
}

#[derive(Debug, Serialize)]
pub struct BackDto {
    #[serde(with = "decimal_out")]
    amount: Decimal,
    needs_selling: Vec<AssetClass>,
}

#[derive(Debug, Serialize)]
pub struct ClassNowDto {
    asset_class: AssetClass,
    #[serde(with = "decimal_out")]
    value: Decimal,
    #[serde(with = "decimal_out")]
    percent: Decimal,
    #[serde(with = "decimal_out")]
    target_percent: Decimal,
}

#[derive(Debug, Serialize)]
pub struct MarkDto {
    code: &'static str,
    /// `cut`, `grew`: quanto os 12 meses ficaram da média dos anos anteriores.
    #[serde(with = "decimal_out::option")]
    percent: Option<Decimal>,
    /// `short_history`: as janelas que entraram.
    years: Option<u8>,
    /// `outlier_year`: a janela fora do padrão (0 = os 12 meses).
    window: Option<u8>,
    /// `amortization_excluded`: o valor por cota que ficou fora.
    #[serde(with = "decimal_out::option")]
    amount: Option<Decimal>,
    /// `sources_disagree`: os dois totais da janela 0 por cota.
    #[serde(with = "decimal_out::option")]
    yahoo: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    b3: Option<Decimal>,
}

impl From<&Mark> for MarkDto {
    fn from(mark: &Mark) -> Self {
        let mut dto = MarkDto {
            code: mark.code(),
            percent: None,
            years: None,
            window: None,
            amount: None,
            yahoo: None,
            b3: None,
        };
        match *mark {
            Mark::ShortHistory { years } => dto.years = Some(years),
            Mark::Cut { percent } | Mark::Grew { percent } => dto.percent = Some(percent),
            Mark::OutlierYear { window } => dto.window = Some(window),
            Mark::AmortizationExcluded { amount } => dto.amount = Some(amount.round_dp(6)),
            Mark::SourcesDisagree { yahoo, b3 } => {
                dto.yahoo = Some(yahoo.round_dp(6));
                dto.b3 = Some(b3.round_dp(6));
            }
            _ => {}
        }
        dto
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(transparent)]
pub struct WindowDto(#[serde(with = "decimal_out::option")] Option<Decimal>);

/// O rendimento do cenário de um ativo da carteira.
#[derive(Debug, Serialize)]
pub struct AssetYieldDto {
    asset_id: Uuid,
    symbol: String,
    asset_class: AssetClass,
    #[serde(with = "decimal_out::option")]
    price: Option<Decimal>,
    /// Bruto por cota de hoje, da janela mais nova (os 12 meses) para a mais
    /// velha; `null` é janela sem dado, 0 é janela sem pagamento.
    windows: Vec<WindowDto>,
    /// Quantas janelas entram na média.
    years: u8,
    #[serde(with = "decimal_out::option")]
    average_gross: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    recent_gross: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    net_factor: Option<Decimal>,
    /// Líquido por cota por ano: pela média e pelos 12 meses.
    #[serde(with = "decimal_out::option")]
    unit_income: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    unit_income_12m: Option<Decimal>,
    /// `u ÷ preço` e `u12 ÷ preço`, em % ao ano.
    #[serde(with = "decimal_out::option")]
    yield_percent: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    yield_12m_percent: Option<Decimal>,
    marks: Vec<MarkDto>,
    /// Os caminhos que compram o ativo (na ordem de `strategies`).
    in_strategies: Vec<usize>,
}

#[derive(Debug, Serialize)]
pub struct RequiredEntryDto {
    #[serde(with = "decimal_out::option")]
    amount: Option<Decimal>,
    already_enough: bool,
    reason: Option<NoContribution>,
}

impl From<Result<Required, NoContribution>> for RequiredEntryDto {
    fn from(r: Result<Required, NoContribution>) -> Self {
        match r {
            Ok(found) => Self {
                amount: Some(found.amount),
                already_enough: found.already_enough,
                reason: None,
            },
            Err(reason) => Self {
                amount: None,
                already_enough: false,
                reason: Some(reason),
            },
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RequiredDto {
    today: RequiredEntryDto,
    nominal: RequiredEntryDto,
}

#[derive(Debug, Serialize)]
pub struct EtaDto {
    pessimistic: ProjectionPairDto,
    base: ProjectionPairDto,
    optimistic: ProjectionPairDto,
}

/// Por que um capital não sai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    AlreadyThere,
    NoYield,
    NothingToBuy,
    NotReached,
    UncoveredMonths,
    NotThisObjective,
}

impl From<NoCapital> for Reason {
    fn from(r: NoCapital) -> Self {
        match r {
            NoCapital::NoYield => Reason::NoYield,
            NoCapital::NothingToBuy => Reason::NothingToBuy,
            NoCapital::NotReached => Reason::NotReached,
            NoCapital::UncoveredMonths => Reason::UncoveredMonths,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CapitalDto {
    #[serde(with = "decimal_out::option")]
    capital: Option<Decimal>,
    reason: Option<Reason>,
    #[serde(with = "decimal_out::option")]
    capital_12m: Option<Decimal>,
    reason_12m: Option<Reason>,
    /// Piso: os meses (1 a 12) que mandam e os que a estratégia não paga.
    binding_months: Vec<u8>,
    uncovered_months: Vec<u8>,
    /// O que ficou sem destino no maior aporte testado (com `not_reached`).
    #[serde(with = "decimal_out")]
    unallocated: Decimal,
}

#[derive(Debug, Serialize)]
pub struct BuyDto {
    asset_id: Uuid,
    symbol: String,
    asset_class: AssetClass,
    /// No aporte de hoje (cotas inteiras).
    #[serde(with = "decimal_out")]
    value_once: Decimal,
    /// No caminho inteiro até o capital.
    #[serde(with = "decimal_out")]
    value_path: Decimal,
}

/// Um caminho, com os números lado a lado.
#[derive(Debug, Serialize)]
pub struct StrategyEntryDto {
    #[serde(flatten)]
    strategy: StrategyDto,
    /// O sob medida (`mix`).
    custom: bool,
    /// A estratégia escolhida do objetivo.
    chosen: bool,
    /// O rendimento do dinheiro novo, em % ao ano, nas duas bases.
    #[serde(with = "decimal_out::option")]
    net_yield_percent: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    net_yield_12m_percent: Option<Decimal>,
    /// O capital à vista no modo do objetivo (renda média, piso ou valor).
    capital: CapitalDto,
    /// Meta de renda: o capital no outro modo (a tela mostra os dois).
    capital_other_mode: Option<CapitalDto>,
    bases_diverge: bool,
    /// Prazo com o aporte das premissas, nas duas bases.
    eta: Option<EtaDto>,
    eta_12m: Option<EtaDto>,
    /// Aporte por mês para o prazo (cenário base), nas duas bases.
    required_contribution: Option<RequiredDto>,
    required_contribution_12m: Option<RequiredDto>,
    goal_effect_once: GoalEffectDto,
    goal_effect_path: Option<GoalEffectDto>,
    buys: Vec<BuyDto>,
    notices: Vec<NoticeDto>,
}

#[derive(Debug, Serialize)]
pub struct SourcesDto {
    /// O dado de provento mais velho que entrou na conta.
    #[serde(with = "time::serde::rfc3339::option")]
    income_updated_at: Option<time::OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    quotes_updated_at: Option<time::OffsetDateTime>,
    /// O ano da regra de imposto aplicada ao líquido.
    tax_rule_year: i32,
}

#[derive(Debug, Serialize)]
pub struct StrategiesDto {
    objective: ObjectiveRefDto,
    #[serde(with = "iso_date")]
    today: Date,
    /// O aporte de hoje dos efeitos `goal_effect_once`.
    #[serde(with = "decimal_out")]
    amount: Decimal,
    /// `AAAA-MM`, e os meses até ele.
    deadline: Option<String>,
    deadline_months: Option<u32>,
    assumptions: AssumptionsDto,
    capacity: IncomeCapacityDto,
    #[serde(with = "decimal_out::option")]
    distance_now: Option<Decimal>,
    back_to_target_now: BackDto,
    classes: Vec<ClassNowDto>,
    strategies: Vec<StrategyEntryDto>,
    assets: Vec<AssetYieldDto>,
    chosen: Option<StrategyDto>,
    sources: SourcesDto,
}

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

fn months_until(today: Date, deadline: YearMonth) -> i32 {
    let now = YearMonth::of(today);
    (deadline.year - now.year) * 12 + i32::from(deadline.month) - i32::from(now.month)
}

/// O que a conta de um caminho precisa, junto.
struct Context<'a> {
    loaded: &'a Loaded,
    objective: &'a Objective,
    premises: Premises,
    start: Start,
    amount: Decimal,
    deadline: Option<u32>,
    today: Date,
}

impl Context<'_> {
    fn mode(&self) -> Option<IncomeMode> {
        (self.objective.kind == ObjectiveKind::MonthlyIncome)
            .then(|| self.objective.income_mode.unwrap_or_default())
    }

    fn class(&self) -> Option<AssetClass> {
        match self.objective.kind {
            ObjectiveKind::ClassValue => self.objective.asset_class,
            _ => None,
        }
    }

    fn capital(&self, strategy: &Strategy, mode: Option<IncomeMode>) -> CapitalDto {
        let book = &self.loaded.book;
        let target = self.objective.target;
        let one = |basis: Basis| match mode {
            Some(IncomeMode::Average) => book.capital_for_average(strategy, target, basis),
            Some(IncomeMode::Floor) => book.capital_for_floor(strategy, target, basis),
            None => book.capital_for_value(strategy, self.class(), target),
        };
        let not_this = self.objective.kind == ObjectiveKind::ClassValue
            && matches!(strategy, Strategy::Directed(_))
            && self
                .class()
                .is_some_and(|c| !strategy.classes().contains(&c));
        if not_this {
            return CapitalDto {
                capital: None,
                reason: Some(Reason::NotThisObjective),
                capital_12m: None,
                reason_12m: Some(Reason::NotThisObjective),
                binding_months: Vec::new(),
                uncovered_months: Vec::new(),
                unallocated: Decimal::ZERO,
            };
        }
        let main = one(Basis::Scenario);
        let side = one(Basis::Recent);
        let split = |r: &Result<Decimal, NoCapital>| match r {
            Ok(x) if x.is_zero() => (Some(Decimal::ZERO), Some(Reason::AlreadyThere)),
            Ok(x) => (Some(*x), None),
            Err(e) => (None, Some(Reason::from(*e))),
        };
        let (capital, reason) = split(&main.amount);
        let (capital_12m, reason_12m) = split(&side.amount);
        CapitalDto {
            capital,
            reason,
            capital_12m,
            reason_12m,
            binding_months: main.binding_months,
            uncovered_months: main.uncovered_months,
            unallocated: main.unallocated,
        }
    }

    /// O rendimento do dinheiro novo (fração) no caminho até `x`, ou num
    /// aporte de prova.
    fn path_yield(&self, strategy: &Strategy, x: Option<Decimal>, basis: Basis) -> Option<Decimal> {
        let book = &self.loaded.book;
        let probe = match x {
            Some(x) if x > Decimal::ZERO => x,
            _ if self.amount > Decimal::ZERO => self.amount,
            _ => PROBE_AMOUNT,
        };
        book.yield_of(strategy, probe, basis)
    }

    /// O calendário (média 1) do dinheiro novo num caminho.
    fn strategy_calendar(&self, strategy: &Strategy, x: Decimal, basis: Basis) -> [f64; 12] {
        let book = &self.loaded.book;
        let add = book.calendar_added(&book.desired(strategy, x).per_holding, basis);
        Calendars::weights(&add.map(to_f64))
    }

    fn eta(&self, strategy: &Strategy, x: Decimal, y: Decimal, basis: Basis) -> EtaDto {
        let book = &self.loaded.book;
        let premises = Premises {
            income_yield: to_f64(y),
            ..self.premises
        };
        let start = Start {
            monthly_income: to_f64(book.capacity(basis)),
            ..self.start
        };
        let target = to_f64(self.objective.target);
        let calendars = Calendars {
            portfolio: Calendars::weights(&book.months(basis).map(to_f64)),
            strategy: self.strategy_calendar(strategy, x, basis),
        };
        let floor_goal = FloorGoal {
            start_income: start.monthly_income,
            target,
            calendars,
            start: YearMonth::of(self.today),
        };
        let one = |scenario: Scenario| {
            pair(
                |b| match self.mode() {
                    Some(IncomeMode::Floor) => {
                        (months_to_floor(&floor_goal, &premises, scenario, b), None)
                    }
                    Some(IncomeMode::Average) => (
                        months_to(
                            start,
                            target,
                            Measure::IncomeAverage,
                            &premises,
                            scenario,
                            b,
                        ),
                        ceiling(start, Measure::IncomeAverage, &premises, scenario),
                    ),
                    None => (
                        months_to(
                            self.start,
                            target,
                            Measure::Value,
                            &self.premises,
                            scenario,
                            b,
                        ),
                        ceiling(self.start, Measure::Value, &self.premises, scenario),
                    ),
                },
                self.today,
            )
        };
        EtaDto {
            pessimistic: one(Scenario::Pessimistic),
            base: one(Scenario::Base),
            optimistic: one(Scenario::Optimistic),
        }
    }

    fn required(
        &self,
        strategy: &Strategy,
        x: Decimal,
        y: Decimal,
        basis: Basis,
    ) -> Option<RequiredDto> {
        let months = self.deadline?;
        let book = &self.loaded.book;
        let premises = Premises {
            income_yield: to_f64(y),
            ..self.premises
        };
        let start = Start {
            monthly_income: to_f64(book.capacity(basis)),
            ..self.start
        };
        let target = to_f64(self.objective.target);
        let floor_goal = FloorGoal {
            start_income: start.monthly_income,
            target,
            calendars: Calendars {
                portfolio: Calendars::weights(&book.months(basis).map(to_f64)),
                strategy: self.strategy_calendar(strategy, x, basis),
            },
            start: YearMonth::of(self.today),
        };
        let one = |b: TargetBasis| -> RequiredEntryDto {
            match self.mode() {
                Some(IncomeMode::Floor) => {
                    required_floor_contribution(&floor_goal, &premises, Scenario::Base, b, months)
                }
                Some(IncomeMode::Average) => required_contribution(
                    start,
                    target,
                    Measure::IncomeAverage,
                    &premises,
                    Scenario::Base,
                    b,
                    months,
                ),
                None => required_contribution(
                    self.start,
                    target,
                    Measure::Value,
                    &self.premises,
                    Scenario::Base,
                    b,
                    months,
                ),
            }
            .into()
        };
        Some(RequiredDto {
            today: one(TargetBasis::Today),
            nominal: one(TargetBasis::Nominal),
        })
    }

    fn entry(
        &self,
        strategy: Strategy,
        custom: bool,
        chosen: Option<&StoredStrategy>,
    ) -> StrategyEntryDto {
        let loaded = self.loaded;
        let book = &loaded.book;
        let mode = self.mode();
        let capital = self.capital(&strategy, mode);
        let capital_other_mode = mode.map(|m| {
            self.capital(
                &strategy,
                Some(match m {
                    IncomeMode::Average => IncomeMode::Floor,
                    IncomeMode::Floor => IncomeMode::Average,
                }),
            )
        });
        let not_this = capital.reason == Some(Reason::NotThisObjective);
        let x = capital.capital.filter(|x| *x > Decimal::ZERO);
        let x_12m = capital.capital_12m.filter(|x| *x > Decimal::ZERO);
        let y = self.path_yield(&strategy, x, Basis::Scenario);
        let y_12m = self.path_yield(&strategy, x_12m, Basis::Recent);
        let probe = |x: Option<Decimal>| {
            x.unwrap_or(if self.amount > Decimal::ZERO {
                self.amount
            } else {
                PROBE_AMOUNT
            })
        };
        let has_yield = |y: Option<Decimal>| y.is_some_and(|y| y > Decimal::ZERO) || mode.is_none();
        let eta = (!not_this && has_yield(y))
            .then(|| self.eta(&strategy, probe(x), y.unwrap_or_default(), Basis::Scenario));
        let eta_12m = (!not_this && has_yield(y_12m)).then(|| {
            self.eta(
                &strategy,
                probe(x_12m),
                y_12m.unwrap_or_default(),
                Basis::Recent,
            )
        });
        let required = if not_this {
            None
        } else {
            self.required(&strategy, probe(x), y.unwrap_or_default(), Basis::Scenario)
        };
        let required_12m = if not_this {
            None
        } else {
            self.required(
                &strategy,
                probe(x_12m),
                y_12m.unwrap_or_default(),
                Basis::Recent,
            )
        };
        let plan = book.plan(&strategy, self.amount);
        let once = bought(book, &plan);
        let goal_effect_once = goal_effect(loaded, &strategy, &once, plan.unallocated);
        let path = x.map(|x| book.desired(&strategy, x));
        let goal_effect_path = path
            .as_ref()
            .map(|d| goal_effect(loaded, &strategy, &d.per_holding, d.unallocated));
        let buys = book
            .holdings
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let value_once = once[i];
                let value_path = path.as_ref().map_or(Decimal::ZERO, |d| d.per_holding[i]);
                (value_once > Decimal::ZERO || value_path > Decimal::ZERO).then(|| BuyDto {
                    asset_id: h.asset_id,
                    symbol: h.label.clone(),
                    asset_class: h.asset_class,
                    value_once: value_once.round_dp(2),
                    value_path: value_path.round_dp(2),
                })
            })
            .collect();
        let bases_diverge = match (capital.capital, capital.capital_12m) {
            (Some(main), Some(side)) => diverge(main, side),
            _ => false,
        };
        let stored = StoredStrategy::of(&strategy);
        StrategyEntryDto {
            chosen: chosen.is_some_and(|c| *c == stored),
            strategy: StrategyDto::stored(&stored, None),
            custom,
            net_yield_percent: y.map(|y| (y * HUNDRED).round_dp(2)),
            net_yield_12m_percent: y_12m.map(|y| (y * HUNDRED).round_dp(2)),
            capital,
            capital_other_mode,
            bases_diverge,
            eta,
            eta_12m,
            required_contribution: required,
            required_contribution_12m: required_12m,
            goal_effect_once,
            goal_effect_path,
            buys,
            notices: plan.notices.iter().map(NoticeDto::from).collect(),
        }
    }
}

fn asset_dto(loaded: &Loaded, index: usize, in_strategies: Vec<usize>) -> AssetYieldDto {
    let a = &loaded.assets[index];
    let income = a.income.as_ref();
    let mut windows = vec![WindowDto(None); MAX_WINDOWS];
    if let Some(i) = income {
        for (slot, w) in windows.iter_mut().zip(i.windows) {
            *slot = WindowDto(w.map(|v| v.round_dp(6)));
        }
    }
    let yield_of = |v: Option<Decimal>| match (v, a.price) {
        (Some(v), Some(p)) if p > Decimal::ZERO => Some((v / p * HUNDRED).round_dp(2)),
        _ => None,
    };
    AssetYieldDto {
        asset_id: a.asset_id,
        symbol: a.label.clone(),
        asset_class: a.asset_class,
        price: a.price,
        windows,
        years: income.map_or(0, |i| i.count),
        average_gross: income.map(|i| i.average_gross.round_dp(6)),
        recent_gross: income.map(|i| i.recent_gross.round_dp(6)),
        net_factor: income.map(|i| i.net_factor.round_dp(6)),
        unit_income: income.and_then(|i| i.unit).map(|u| u.round_dp(6)),
        unit_income_12m: income.map(|i| i.unit_12m.round_dp(6)),
        yield_percent: yield_of(income.and_then(|i| i.unit)),
        yield_12m_percent: yield_of(income.map(|i| i.unit_12m)),
        marks: income.map_or_else(Vec::new, |i| i.marks.iter().map(MarkDto::from).collect()),
        in_strategies,
    }
}

pub async fn strategies(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<StrategiesDto>> {
    let query = parse_query(raw.as_deref())?;
    let scope = Scope::One(portfolio);
    let objective = state
        .store
        .objectives(&scope)
        .await?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or_else(ApiError::not_found)?;
    let mut evaluator = Evaluator::new(&state, user.id, &scope).await?;
    let assumptions = evaluator.assumptions(&objective).await?;
    let today = evaluator.today;
    let deadline = match query.deadline {
        Some(d) => {
            let months = months_until(today, d);
            if months <= 0 {
                return Err(deadline_in_the_past());
            }
            Some((
                d,
                u32::try_from(months).unwrap_or(MAX_MONTHS).min(MAX_MONTHS),
            ))
        }
        None => None,
    };
    let chosen = state.store.objective_strategies(&[id]).await?.remove(&id);
    let loaded = evaluator.scenario().await?;
    let book = &loaded.book;
    let amount = query
        .amount
        .unwrap_or_else(|| assumptions_amount(&assumptions));
    let values = book.class_values();
    let mut list: Vec<(Strategy, bool)> = vec![(Strategy::Balanced, false)];
    let directed: Vec<AssetClass> = if query.directed.is_empty() {
        AssetClass::ALL
            .into_iter()
            .filter(|c| book.targets.get(*c) > 0 || values[class_index(*c)] > Decimal::ZERO)
            .collect()
    } else {
        query.directed.clone()
    };
    for class in directed {
        list.push((
            Strategy::Directed(shares_by_target(&[class], book.targets)),
            false,
        ));
    }
    if let Some(mix) = query.mix.clone() {
        list.push((Strategy::Directed(mix), true));
    }
    // A escolhida que não está no quadro entra no fim, para a marca aparecer.
    if let Some(found) = chosen.as_ref().and_then(StoredStrategy::strategy) {
        if !list.iter().any(|(s, _)| *s == found) {
            list.push((found, true));
        }
    }
    let ctx = Context {
        loaded,
        objective: &objective,
        premises: assumptions.premises(),
        start: assumptions.start(),
        amount,
        deadline: deadline.map(|(_, m)| m),
        today,
    };
    let entries: Vec<StrategyEntryDto> = list
        .into_iter()
        .map(|(s, custom)| ctx.entry(s, custom, chosen.as_ref()))
        .collect();
    let mut in_strategies: HashMap<Uuid, Vec<usize>> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        for b in &e.buys {
            in_strategies.entry(b.asset_id).or_default().push(i);
        }
    }
    let assets = (0..loaded.assets.len())
        .filter(|i| {
            let a = &loaded.assets[*i];
            a.income.is_some() || in_strategies.contains_key(&a.asset_id)
        })
        .map(|i| {
            let tags = in_strategies
                .get(&loaded.assets[i].asset_id)
                .cloned()
                .unwrap_or_default();
            asset_dto(loaded, i, tags)
        })
        .collect();
    let total: Decimal = values.iter().copied().sum();
    let target_sum = Decimal::from(book.targets.sum().max(1));
    let classes = AssetClass::ALL
        .into_iter()
        .filter(|c| book.targets.get(*c) > 0 || values[class_index(*c)] > Decimal::ZERO)
        .map(|c| ClassNowDto {
            asset_class: c,
            value: values[class_index(c)].round_dp(2),
            percent: pct(values[class_index(c)], total),
            target_percent: (Decimal::from(book.targets.get(c)) * HUNDRED / target_sum).round_dp(2),
        })
        .collect();
    let back = distance::back_to_target(&values, book.targets);
    let mode = objective.income_mode.unwrap_or_default();
    Ok(Json(StrategiesDto {
        objective: ObjectiveRefDto {
            id: objective.id,
            kind: objective.kind,
            asset_class: objective.asset_class,
            income_mode: (objective.kind == ObjectiveKind::MonthlyIncome).then_some(mode),
            target: objective.target,
            achieved: objective.achieved_at.is_some(),
        },
        today,
        amount,
        deadline: deadline.map(|(d, _)| d.label()),
        deadline_months: deadline.map(|(_, m)| m),
        capacity: IncomeCapacityDto::new(loaded, objective.target, mode),
        assumptions,
        distance_now: distance::distance(&values, book.targets).map(|d| d.round_dp(2)),
        back_to_target_now: BackDto {
            amount: back.amount.round_dp(2),
            needs_selling: back.needs_selling,
        },
        classes,
        strategies: entries,
        assets,
        chosen: chosen.as_ref().map(|c| StrategyDto::stored(c, id)),
        sources: SourcesDto {
            income_updated_at: loaded.updated_at,
            quotes_updated_at: loaded.view.quotes_updated_at,
            tax_rule_year: today.year(),
        },
    }))
}

fn assumptions_amount(assumptions: &AssumptionsDto) -> Decimal {
    to_decimal(assumptions.premises().monthly_contribution, 2).max(Decimal::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn the_query_reads_repeated_classes_and_the_mix() {
        let q = parse_query(Some(
            "directed=br_reits&directed=br_stocks&mix=br_reits%3A60%2Cbr_stocks%3A40&amount=1500&deadline=2028-12",
        ))
        .unwrap();
        assert_eq!(q.directed, vec![AssetClass::BrReits, AssetClass::BrStocks]);
        assert_eq!(q.amount, Some(dec!(1500)));
        assert_eq!(
            q.deadline,
            Some(YearMonth {
                year: 2028,
                month: 12
            })
        );
        assert_eq!(
            q.mix,
            Some(vec![
                ClassShare {
                    asset_class: AssetClass::BrReits,
                    share: dec!(60)
                },
                ClassShare {
                    asset_class: AssetClass::BrStocks,
                    share: dec!(40)
                },
            ])
        );
        assert!(parse_query(Some("mix=br_reits:60,br_stocks:30")).is_err());
        assert!(parse_query(Some("directed=gold")).is_err());
        assert!(parse_query(Some("other=1")).is_err());
        assert!(parse_query(Some("deadline=2028-13")).is_err());
        assert_eq!(percent_decode("a%2Cb+c%"), "a,b c%");
    }

    #[test]
    fn shares_are_checked() {
        let share = |c, s| ShareRequest {
            asset_class: c,
            share: s,
        };
        assert_eq!(
            checked_shares(vec![]).unwrap_err().code,
            "strategy_class_required"
        );
        assert_eq!(
            checked_shares(vec![share(AssetClass::BrReits, dec!(90))])
                .unwrap_err()
                .code,
            "shares_must_sum_100"
        );
        assert!(checked_shares(vec![share(AssetClass::BrReits, dec!(33.333))]).is_err());
        assert!(checked_shares(vec![
            share(AssetClass::BrReits, dec!(50)),
            share(AssetClass::BrReits, dec!(50))
        ])
        .is_err());
        assert!(checked_shares(vec![
            share(AssetClass::BrReits, dec!(58.33)),
            share(AssetClass::BrStocks, dec!(41.67))
        ])
        .is_ok());
        let basket = StrategyRequest {
            kind: StrategyKind::Basket,
            classes: None,
            objective_id: None,
        };
        assert_eq!(
            checked_strategy(Some(basket)).unwrap_err().code,
            "strategy_unavailable"
        );
    }

    #[test]
    fn months_count_from_this_month() {
        let today = time::macros::date!(2026 - 12 - 04);
        assert_eq!(
            months_until(
                today,
                YearMonth {
                    year: 2028,
                    month: 12
                }
            ),
            24
        );
        assert_eq!(
            months_until(
                today,
                YearMonth {
                    year: 2026,
                    month: 12
                }
            ),
            0
        );
    }
}
