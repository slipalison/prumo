//! Estratégias de aporte (`docs/estrategias.md`): os caminhos lado a lado de
//! um objetivo (`GET /objectives/{id}/strategies`), a estratégia escolhida do
//! objetivo (`PUT`/`DELETE /objectives/{id}/strategy`) e o que o plano e o
//! registro do aporte ganham com ela (`strategy`, `goal_effect`,
//! `objective_effects`).
//!
//! Tudo aqui informa: a conta diz o que acontece com o objetivo e com a meta
//! da carteira em cada caminho; quem escolhe é a pessoa.

mod basket;
mod board;
mod paths;

pub use board::{basket_shares, board, strategies, StrategiesQuery};
pub(crate) use board::{percent_decode, MarkDto};
pub use paths::{paths, same_amount, PathsRequest};

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::dto::{decimal, decimal_out, PlanDto};
use super::objectives::{AssumptionsDto, Evaluator, ProjectionDto};
use super::portfolios::WritablePortfolio;
use super::{ApiJson, ApiPath, AppState};
use crate::domain::allocation::{class_index, Plan};
use crate::domain::asset_class::AssetClass;
use crate::domain::ceiling::Ceiling;
use crate::domain::income::{ObjectiveKind, YearMonth};
use crate::domain::objectives::Eta;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::projection::goal::{
    ceiling, months_to, IncomeMode, Measure, Start, TargetBasis,
};
use crate::domain::projection::income::Shape;
use crate::domain::projection::need::missing as need_missing;
use crate::domain::projection::{to_decimal, to_f64, Scenario};
use crate::domain::strategy::distance::{self, ClassValues, Verdict};
use crate::domain::strategy::{Basis, Book, ClassShare, Strategy};
use crate::error::{ApiError, ApiResult};
use crate::income::IncomeService;
use crate::store::assistant_changes::NewChange;
use crate::store::{ContributionStrategy, Objective, Store, StoredStrategy, StrategyKind};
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
        extensions: Vec::new(),
    }
}

fn strategy_class_required() -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "strategy_class_required",
        title: "Escolha pelo menos uma classe",
        detail: "O direcionado e a cesta precisam de pelo menos uma classe.".into(),
        extensions: Vec::new(),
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
/// A cesta sai sem membros: quem faz a conta a monta com o dado de agora
/// ([`basket::resolve`]).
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
        StrategyKind::Basket => {
            basket::unresolved(checked_shares(request.classes.unwrap_or_default())?)
        }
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
    /// Na cesta montada: os símbolos dos membros (dentro e fora da carteira).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    symbols: Vec<String>,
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
            symbols: stored.symbols.clone(),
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
    /// Ativos que pagam há menos de um ano: sem média, contam os 12 meses.
    insufficient_history: Vec<String>,
    /// Ativos sem nenhum provento conhecido: contam zero.
    never_paid: Vec<String>,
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
            missing: need_missing(now, target),
            missing_12m: need_missing(now_12m, target),
            bases_diverge: diverge(monthly, monthly_12m),
            stopped: labels_with(loaded, "stopped"),
            history_pending: labels_with(loaded, "history_pending"),
            insufficient_history: labels_with(loaded, "insufficient_history"),
            never_paid: labels_with(loaded, "never_paid"),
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
    // As posições de verdade são as da carteira: os membros de fora da cesta
    // entram depois delas (`basket::scenario_book`) e não são posição de
    // ninguém. Quem está fora do motor por não pagar provento continua sendo.
    let largest = book
        .holdings
        .iter()
        .zip(per_holding)
        .take(loaded.assets.len())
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
            missing_after: need_missing(after_value, objective.target),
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
        missing_after: need_missing(before + gain, objective.target),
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
    sources: PlanSources<'_>,
    user: Uuid,
    portfolio: PortfolioId,
    purchases: &[Purchase],
) -> ApiResult<Vec<ObjectiveEffectDto>> {
    let all = Scope::All {
        user,
        ids: sources.store.active_portfolio_ids(user).await?,
    };
    let mut out = Vec::new();
    for (scope, label) in [(Scope::One(portfolio), "portfolio"), (all, "all")] {
        let objectives: Vec<Objective> = sources
            .store
            .objectives(&scope)
            .await?
            .into_iter()
            .filter(|o| o.achieved_at.is_none())
            .collect();
        if objectives.is_empty() {
            continue;
        }
        let mut evaluator = Evaluator::over(sources.store, sources.income, user, &scope).await?;
        for objective in &objectives {
            out.push(effect_of(&mut evaluator, objective, purchases, label).await?);
        }
    }
    Ok(out)
}

/// Os objetivos que o aporte numa carteira alcança, conquistados inclusive:
/// os dela (`portfolio`) e os de "Todas" da pessoa (`all`), nessa ordem.
pub async fn objectives_in_reach(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
) -> ApiResult<Vec<(Objective, &'static str)>> {
    let all = Scope::All {
        user,
        ids: store.active_portfolio_ids(user).await?,
    };
    let mut out = Vec::new();
    for (scope, label) in [(Scope::One(portfolio), "portfolio"), (all, "all")] {
        out.extend(
            store
                .objectives(&scope)
                .await?
                .into_iter()
                .map(|o| (o, label)),
        );
    }
    Ok(out)
}

/// Se o objetivo é da carteira ou de "Todas" da pessoa.
async fn objective_in_reach(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    id: Uuid,
) -> ApiResult<bool> {
    Ok(objectives_in_reach(store, user, portfolio)
        .await?
        .iter()
        .any(|(o, _)| o.id == id))
}

// ------------------------------------------------------------ /plans ------

/// O plano de sempre e o que a estratégia soma: a estratégia normalizada, o
/// efeito na meta da carteira e nos objetivos. `study`: na cesta, os membros
/// de fora da carteira (para estudar, sem valor; nunca em `items`).
#[derive(Debug, Serialize)]
pub struct StrategyPlanDto {
    #[serde(flatten)]
    pub plan: PlanDto,
    pub strategy: StrategyDto,
    pub goal_effect: GoalEffectDto,
    pub objective_effects: Vec<ObjectiveEffectDto>,
    /// Os objetivos "ganhar de um índice": a conta de empate antes e depois.
    pub benchmark_effects: Vec<super::benchmark_objectives::BenchmarkEffectDto>,
    pub study: Vec<basket::StudyDto>,
}

/// Se o objetivo pedido é de renda: a cesta tira quem não paga provento só
/// nele, e os caminhos usam o [`Loaded::income_book`].
async fn income_flag(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    objective_id: Option<Uuid>,
) -> ApiResult<bool> {
    super::criteria::income_objective(store, user, &Scope::One(portfolio), objective_id).await
}

/// O que a conta do aporte lê: o banco e a estimativa de renda (só o cache).
/// A tela passa os do `AppState`; o assistente, pelo MCP, os dele — a mesma
/// conta, o mesmo número.
#[derive(Clone, Copy)]
pub struct PlanSources<'a> {
    pub store: &'a Store,
    pub income: &'a IncomeService,
}

impl<'a> PlanSources<'a> {
    pub fn of(state: &'a AppState) -> Self {
        Self {
            store: &state.store,
            income: &state.income,
        }
    }
}

/// O caminho que o plano segue.
pub enum PlanAsk {
    /// A estratégia como a tela manda (`POST /plans`), conferida por
    /// [`checked_strategy`]; sem ela, pela meta da carteira.
    Request(Option<StrategyRequest>),
    /// A cesta sem classes: as que servem à cesta e têm meta ou valor, com as
    /// partes pela meta — a mesma linha da cesta de `POST /plans/paths`. Só o
    /// assistente pede assim (a tela manda as classes).
    DefaultBasket { objective_id: Option<Uuid> },
}

/// A cesta pedida sem classes e sem nenhuma classe que sirva a ela.
fn no_basket_class() -> ApiError {
    ApiError {
        detail: "Nenhuma classe da carteira serve a cesta com meta ou valor: diga as classes."
            .into(),
        ..strategy_class_required()
    }
}

/// O plano e o teto de hoje de cada ativo da carteira, o mesmo que o motor
/// usou (o assistente mostra o teto ao lado de cada item; a tela já o tem na
/// carteira).
pub struct Planned {
    pub dto: StrategyPlanDto,
    pub ceilings: HashMap<Uuid, Ceiling>,
}

/// O plano por uma estratégia, para o valor (de 0 a 10^15). `objective_id`,
/// quando dado, precisa ser da carteira ou de "Todas" da pessoa. A rota e o
/// assistente chamam esta mesma função.
pub async fn plan(
    sources: PlanSources<'_>,
    user: Uuid,
    portfolio: PortfolioId,
    amount: Decimal,
    ask: PlanAsk,
) -> ApiResult<Planned> {
    let amount = super::handlers::non_negative("O valor do aporte", amount)?;
    let (strategy, objective_id) = match ask {
        PlanAsk::Request(request) => {
            let (strategy, objective_id) = checked_strategy(request)?;
            (Some(strategy), objective_id)
        }
        PlanAsk::DefaultBasket { objective_id } => (None, objective_id),
    };
    let store = sources.store;
    if let Some(id) = objective_id {
        if !objective_in_reach(store, user, portfolio, id).await? {
            return Err(ApiError::not_found());
        }
    }
    let now = time::OffsetDateTime::now_utc();
    let loaded = crate::strategy::load(store, user, &Scope::One(portfolio), now).await?;
    let income = income_flag(store, user, portfolio, objective_id).await?;
    // No objetivo de renda, quem não paga provento fica fora do plano.
    let loaded = if income { loaded.for_income() } else { loaded };
    let strategy = match strategy {
        Some(strategy) => strategy,
        None => {
            basket::unresolved(board::default_basket(&loaded.book).ok_or_else(no_basket_class)?)
        }
    };
    let resolved = basket::resolve(store, user, &loaded, strategy, income).await?;
    let strategy = &resolved.strategy;
    let plan = resolved.book(&loaded).plan(strategy, amount);
    let today = loaded.today;
    let income_estimate = sources.income.estimate(&loaded.view, today).await;
    let references =
        crate::ceiling::plan_references(store, user, &plan, &loaded.view, today).await?;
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
    let goal_effect = goal_effect(&loaded, strategy, &per_holding, plan.unallocated);
    let objective_effects = objective_effects(sources, user, portfolio, &purchases).await?;
    let by_class: Vec<super::benchmark_objectives::ClassPurchase> = plan
        .items
        .iter()
        .map(|i| super::benchmark_objectives::ClassPurchase {
            asset_class: i.asset_class,
            value: i.value,
        })
        .collect();
    let benchmark_effects =
        super::benchmark_objectives::benchmark_effects(store, user, portfolio, &by_class).await?;
    let ceilings = loaded
        .book
        .holdings
        .iter()
        .map(|h| (h.asset_id, h.ceiling))
        .collect();
    Ok(Planned {
        dto: StrategyPlanDto {
            plan: PlanDto::new(&plan, &loaded.view)
                .with_income(&income_estimate)
                .with_price_references(&references),
            strategy: StrategyDto::of(strategy, objective_id),
            goal_effect,
            objective_effects,
            benchmark_effects,
            study: resolved.study,
        },
        ceilings,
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
    let store = &state.store;
    if let Some(id) = objective_id {
        if !objective_in_reach(store, user, portfolio, id).await? {
            return Err(ApiError::not_found());
        }
    }
    let now = time::OffsetDateTime::now_utc();
    let loaded = crate::strategy::load(store, user, &Scope::One(portfolio), now).await?;
    // A cesta registrada leva os símbolos daquele dia.
    let income = income_flag(store, user, portfolio, objective_id).await?;
    let strategy = basket::resolve(store, user, &loaded, strategy, income)
        .await?
        .strategy;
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
        Some(id) => objective_effects(PlanSources::of(state), user, portfolio, purchases)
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
    let stored = objective_strategy(id, body)?;
    put_in(&state.store, portfolio, id, &stored, None).await?;
    Ok(Json(StrategyDto::stored(&stored, id)))
}

/// A estratégia a deixar escolhida no objetivo `id`, conferida (o objetivo
/// do corpo, se vier, é o do caminho; as classes e as partes do
/// direcionado e da cesta). A regra da tela e do assistente.
pub(crate) fn objective_strategy(id: Uuid, body: StrategyRequest) -> ApiResult<StoredStrategy> {
    if body.objective_id.is_some_and(|o| o != id) {
        return Err(ApiError::validation(
            "O objetivo do corpo e o do caminho diferem.",
        ));
    }
    let (strategy, _) = checked_strategy(Some(body))?;
    Ok(StoredStrategy::of(&strategy))
}

/// Deixar a estratégia escolhida num objetivo da carteira, a regra da tela e
/// do assistente (`change`: a ação do assistente, no histórico na mesma
/// transação; a mesma escolha de antes não grava nada). O objetivo fora da
/// carteira (de outra, ou de "Todas") é 404.
pub(crate) async fn put_in(
    store: &Store,
    portfolio: PortfolioId,
    id: Uuid,
    stored: &StoredStrategy,
    change: Option<&NewChange<'_>>,
) -> ApiResult<()> {
    if store
        .set_objective_strategy(&Scope::One(portfolio), id, stored, change)
        .await?
    {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

pub async fn delete_strategy(
    State(state): State<AppState>,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<impl IntoResponse> {
    delete_in(&state.store, portfolio, id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Tirar a estratégia escolhida de um objetivo da carteira, a regra da tela
/// e do assistente (`change`: a ação do assistente, no histórico na mesma
/// transação; sem escolha guardada, nada se grava). O objetivo fora da
/// carteira é 404.
pub(crate) async fn delete_in(
    store: &Store,
    portfolio: PortfolioId,
    id: Uuid,
    change: Option<&NewChange<'_>>,
) -> ApiResult<()> {
    if store
        .clear_objective_strategy(&Scope::One(portfolio), id, change)
        .await?
    {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

#[cfg(test)]
mod tests;
