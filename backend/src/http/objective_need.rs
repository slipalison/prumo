//! `GET /objectives/{id}/need?deadline=AAAA-MM`: quanto falta e quanto aportar
//! por mês para chegar no prazo, nos três cenários e nas duas leituras da
//! meta (reais de hoje primeiro), com a tabela "e se" e o prazo com outros
//! aportes. A conta está em `domain::projection::need`; o método, em
//! `docs/projecao.md` § "Quanto falta e o aporte para o prazo".
//!
//! O prazo da consulta **não é guardado**: a tela troca o mês "só para ver" e
//! grava com o `PATCH` de sempre. Sem prazo na consulta, vale o guardado; sem
//! nenhum, a resposta traz o que não depende dele.

use axum::extract::State;
use axum::Json;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::dto::decimal_out;
use super::objectives::{
    choose_deadline, deadline_label, AssumptionsDto, Evaluator, ProjectionDto,
};
use super::{ApiPath, ApiQuery, AppState, CurrentUser};
use crate::domain::income::YearMonth;
use crate::domain::objectives::Eta;
use crate::domain::portfolio::Scope;
use crate::domain::projection::goal::{Measure, Premises, Start, TargetBasis};
use crate::domain::projection::need::{
    eta_by_contribution, missing, required_contribution, sensitivity, target_in_todays_money,
    Lever, NoContribution, Required,
};
use crate::domain::projection::{percent, to_decimal, to_f64, Scenario};
use crate::error::{ApiError, ApiResult};
use crate::income::IncomeService;
use crate::store::{Objective, Store};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeedQuery {
    /// `AAAA-MM`, depois do mês de hoje. Ausente: o prazo guardado.
    #[serde(default)]
    pub deadline: Option<String>,
}

/// O aporte por mês para o prazo, ou o motivo de não haver.
#[derive(Debug, Serialize)]
pub struct RequiredDto {
    /// Reais de hoje por mês; `null` com `reason`.
    #[serde(with = "decimal_out::option")]
    amount: Option<Decimal>,
    /// O aporte das premissas já basta para o prazo.
    already_enough: bool,
    /// `no_yield`, `uncovered_month` ou `out_of_reach`; `null` com valor.
    reason: Option<NoContribution>,
}

impl From<Result<Required, NoContribution>> for RequiredDto {
    fn from(result: Result<Required, NoContribution>) -> Self {
        match result {
            Ok(r) => Self {
                amount: Some(r.amount),
                already_enough: r.already_enough,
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

/// O aporte de um cenário nas duas leituras da meta.
#[derive(Debug, Serialize)]
pub struct RequiredPairDto {
    /// A meta com o poder de compra de hoje (a do título).
    today: RequiredDto,
    /// A meta como número fixo, em reais da época.
    nominal: RequiredDto,
}

#[derive(Debug, Serialize)]
pub struct RequiredScenariosDto {
    pessimistic: RequiredPairDto,
    base: RequiredPairDto,
    optimistic: RequiredPairDto,
}

#[derive(Debug, Serialize)]
pub struct SensitivityRowDto {
    /// A taxa da linha, em % ao ano.
    #[serde(with = "decimal_out")]
    rate_percent: Decimal,
    /// A linha é a premissa da pessoa.
    premise: bool,
    /// O aporte por mês para o prazo (meta em reais de hoje); `null` sem prazo.
    required_contribution: Option<RequiredDto>,
    /// Quando chega com o aporte das premissas (meta em reais de hoje).
    eta: ProjectionDto,
    /// Só na renda: o capital à vista para a meta a esse rendimento.
    #[serde(with = "decimal_out::option")]
    capital: Option<Decimal>,
}

#[derive(Debug, Serialize)]
pub struct SensitivityDto {
    /// `real_return` (patrimônio e classe) ou `income_yield` (renda).
    lever: Lever,
    rows: Vec<SensitivityRowDto>,
}

#[derive(Debug, Serialize)]
pub struct ContributionRowDto {
    #[serde(with = "decimal_out")]
    factor: Decimal,
    #[serde(with = "decimal_out")]
    monthly_contribution: Decimal,
    /// Cenário base, meta em reais de hoje.
    eta: ProjectionDto,
}

#[derive(Debug, Serialize)]
pub struct NeedDto {
    objective_id: Uuid,
    /// `value`, `income_average` ou `income_floor`.
    measure: &'static str,
    /// O prazo da conta, `AAAA-MM`: o da consulta, senão o guardado.
    deadline: Option<String>,
    /// `query` (só para ver) ou `saved`; `null` sem prazo.
    deadline_source: Option<&'static str>,
    /// O prazo guardado no objetivo.
    saved_deadline: Option<String>,
    /// O prazo guardado é o mês de hoje ou já passou: não há conta para ele.
    deadline_passed: bool,
    /// Meses do mês de hoje até o prazo.
    months: Option<u32>,
    /// Quanto falta em reais de hoje (o título).
    #[serde(with = "decimal_out")]
    missing: Decimal,
    /// Com prazo: a meta lida como número fixo (reais da época) e trazida a
    /// reais de hoje no mês do prazo, e quanto falta para ela.
    #[serde(with = "decimal_out::option")]
    target_nominal_today: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    missing_nominal: Option<Decimal>,
    /// O aporte para o prazo nos três cenários e nas duas leituras; `null`
    /// sem prazo.
    required_contribution: Option<RequiredScenariosDto>,
    /// Quantas vezes o aporte das premissas é o aporte do base (reais de
    /// hoje); `null` sem prazo, sem aporte ou sem conta.
    #[serde(with = "decimal_out::option")]
    times_average: Option<Decimal>,
    sensitivity: SensitivityDto,
    months_by_contribution: Vec<ContributionRowDto>,
    /// As premissas da conta, as mesmas de `GET /objectives`.
    assumptions: AssumptionsDto,
}

fn measure_name(measure: Measure) -> &'static str {
    match measure {
        Measure::Value => "value",
        Measure::IncomeAverage => "income_average",
        Measure::IncomeFloor { .. } => "income_floor",
    }
}

fn decimal(value: f64, places: u32) -> Decimal {
    to_decimal(value, places)
}

/// O aporte do base em reais de hoje sobre o aporte das premissas.
fn times(required: &RequiredDto, premise: f64) -> Option<Decimal> {
    let amount = required.amount?;
    (premise > 0.0).then(|| decimal(to_f64(amount) / premise, 2))
}

struct Inputs {
    start: Start,
    target: f64,
    measure: Measure,
    premises: Premises,
    today: Date,
}

impl Inputs {
    fn required(&self, scenario: Scenario, basis: TargetBasis, months: u32) -> RequiredDto {
        required_contribution(
            self.start,
            self.target,
            self.measure,
            &self.premises,
            scenario,
            basis,
            months,
        )
        .into()
    }

    fn pair(&self, scenario: Scenario, months: u32) -> RequiredPairDto {
        RequiredPairDto {
            today: self.required(scenario, TargetBasis::Today, months),
            nominal: self.required(scenario, TargetBasis::Nominal, months),
        }
    }

    fn projection(&self, eta: Eta, ceiling: Option<f64>) -> ProjectionDto {
        ProjectionDto::with_ceiling(eta, self.today, ceiling)
    }
}

pub async fn need(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<NeedQuery>,
) -> ApiResult<Json<NeedDto>> {
    let mut found = needs(
        &state.store,
        &state.income,
        user.id,
        &scope,
        &[(id, query.deadline.as_deref())],
    )
    .await?;
    found.pop().map(Json).ok_or_else(ApiError::internal)
}

/// A conta de `GET /objectives/{id}/need` de cada objetivo pedido (com o
/// prazo "só para ver", ou o guardado), com a carteira lida uma vez: a rota
/// pede um; o assistente (`get_objectives`), os em andamento da página. Um id
/// fora do alcance é 404.
pub async fn needs(
    store: &Store,
    income: &IncomeService,
    user: Uuid,
    scope: &Scope,
    asked: &[(Uuid, Option<&str>)],
) -> ApiResult<Vec<NeedDto>> {
    let stored = store.objectives(scope).await?;
    let mut evaluator = Evaluator::over(store, income, user, scope).await?;
    let mut out = Vec::with_capacity(asked.len());
    for (id, deadline) in asked {
        let objective = stored
            .iter()
            .find(|o| o.id == *id)
            .ok_or_else(ApiError::not_found)?;
        out.push(need_of(&mut evaluator, objective, *deadline).await?);
    }
    Ok(out)
}

/// Quanto falta e o aporte para o prazo de um objetivo.
async fn need_of(
    evaluator: &mut Evaluator<'_>,
    objective: &Objective,
    deadline: Option<&str>,
) -> ApiResult<NeedDto> {
    let today = evaluator.today;
    let choice = choose_deadline(deadline, objective.target_date, today)?;
    let (deadline, source, months) = (choice.month, choice.source, choice.months);
    let assumptions = evaluator.assumptions(objective).await?;
    let inputs = Inputs {
        start: assumptions.start(),
        target: to_f64(objective.target),
        measure: evaluator.measure(objective),
        premises: assumptions.premises(),
        today,
    };
    let current = evaluator
        .current_measure(objective, inputs.start, inputs.measure)
        .await?;

    let target_nominal_today = months.map(|n| {
        target_in_todays_money(
            objective.target,
            TargetBasis::Nominal,
            inputs.premises.inflation,
            n,
        )
    });
    let required = months.map(|n| RequiredScenariosDto {
        pessimistic: inputs.pair(Scenario::Pessimistic, n),
        base: inputs.pair(Scenario::Base, n),
        optimistic: inputs.pair(Scenario::Optimistic, n),
    });
    let times_average = required
        .as_ref()
        .and_then(|r| times(&r.base.today, inputs.premises.monthly_contribution));
    let rows = sensitivity(
        inputs.start,
        inputs.target,
        inputs.measure,
        &inputs.premises,
        TargetBasis::Today,
        months,
    )
    .into_iter()
    .map(|row| SensitivityRowDto {
        rate_percent: percent(row.rate),
        premise: row.premise,
        required_contribution: row.required.map(RequiredDto::from),
        eta: inputs.projection(row.eta, row.ceiling),
        capital: row.capital,
    })
    .collect();
    let months_by_contribution = eta_by_contribution(
        inputs.start,
        inputs.target,
        inputs.measure,
        &inputs.premises,
        TargetBasis::Today,
    )
    .into_iter()
    .map(|row| ContributionRowDto {
        factor: Decimal::from_f64(row.factor).unwrap_or_default(),
        monthly_contribution: decimal(row.monthly_contribution, 2),
        eta: inputs.projection(row.eta, row.ceiling),
    })
    .collect();

    Ok(NeedDto {
        objective_id: objective.id,
        measure: measure_name(inputs.measure),
        deadline: deadline.map(YearMonth::label),
        deadline_source: source,
        saved_deadline: objective.target_date.map(deadline_label),
        deadline_passed: choice.passed(),
        months,
        missing: missing(current, objective.target),
        missing_nominal: target_nominal_today.map(|t| missing(current, t)),
        target_nominal_today,
        required_contribution: required,
        times_average,
        sensitivity: SensitivityDto {
            lever: Lever::of(inputs.measure),
            rows,
        },
        months_by_contribution,
        assumptions,
    })
}
