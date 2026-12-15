//! `GET /objectives/{id}/strategies`: os caminhos de um objetivo lado a
//! lado (capital, prazo, aporte para o prazo, meta da carteira, renda), a
//! curva de cada um no tempo e o "e se" do rendimento ou da rentabilidade.

use std::collections::HashMap;

use axum::extract::{RawQuery, State};
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use time::Date;
use uuid::Uuid;

use super::super::dto::{decimal_out, NoticeDto};
use super::super::objectives::{
    choose_deadline, deadline_label, AssumptionsDto, Evaluator, ProjectionDto, ReceivedEtaDto,
};
use super::super::portfolios::WritablePortfolio;
use super::super::{ApiPath, AppState, CurrentUser};
use super::basket::{self, BasketEntryDto};
use super::{
    bought, checked_shares, diverge, goal_effect, pair, pct, GoalEffectDto, IncomeCapacityDto,
    PlanSources, ProjectionPairDto, ShareRequest, StrategyDto, HUNDRED, MAX_DIRECTED, PROBE_AMOUNT,
};
use crate::domain::allocation::{class_index, Desired};
use crate::domain::asset_class::AssetClass;
use crate::domain::income::{ObjectiveKind, YearMonth};
use crate::domain::objectives::{month_label, Eta, MAX_MONTHS};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::projection::goal::{
    ceiling, chart_horizon, chart_step, measure_series, months_to, simulate, IncomeMode, Measure,
    Premises, Start, TargetBasis,
};
use crate::domain::projection::need::{
    parse_month, required_contribution, sensitivity, NoContribution, Required, INCOME_YIELD_STEPS,
};
use crate::domain::projection::progress::received_reaches_along;
use crate::domain::projection::{growth, percent, to_decimal, to_f64, Scenario};
use crate::domain::strategy::distance;
use crate::domain::strategy::timeline::{
    floor_curve, months_to_floor, paid_series, required_floor_contribution, simulate_two,
    Calendars, FloorGoal,
};
use crate::domain::strategy::yields::{Mark, MAX_WINDOWS};
use crate::domain::strategy::{
    payer, shares_by_target, Basis, Book, ClassShare, NoCapital, Payer, Strategy,
};
use crate::error::{ApiError, ApiResult};
use crate::store::{Objective, StoredStrategy, StrategyKind};
use crate::strategy::Loaded;

/// A consulta: `deadline=AAAA-MM`, `amount`, `directed=<classe>` (repetível;
/// sem ele, um por classe com meta ou valor), `mix=br_reits:60,br_stocks:40`
/// e `basket=` (as classes e partes da cesta, no mesmo formato).
#[derive(Debug, Default)]
pub struct StrategiesQuery {
    /// `AAAA-MM`, validado em [`board`] contra o mês de hoje (o mesmo do
    /// `/need`).
    pub deadline: Option<String>,
    pub amount: Option<Decimal>,
    pub directed: Vec<AssetClass>,
    pub mix: Option<Vec<ClassShare>>,
    pub basket: Option<Vec<ClassShare>>,
}

/// `classe:parte,classe:parte`, somando 100.
fn shares_param(value: &str) -> ApiResult<Vec<ClassShare>> {
    let mut shares = Vec::new();
    for part in value.split(',').filter(|p| !p.trim().is_empty()) {
        let (class, share) = part.split_once(':').ok_or_else(|| {
            ApiError::validation("A divisao vai como classe:parte, separadas por virgula.")
        })?;
        shares.push(ShareRequest {
            asset_class: class_param(class)?,
            share: share
                .trim()
                .parse()
                .map_err(|_| ApiError::validation("A parte e um numero."))?,
        });
    }
    checked_shares(shares)
}

pub(crate) fn percent_decode(raw: &str) -> String {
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

pub(super) fn parse_query(raw: Option<&str>) -> ApiResult<StrategiesQuery> {
    let mut q = StrategiesQuery::default();
    for pair in raw.unwrap_or("").split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = percent_decode(value);
        match percent_decode(key).as_str() {
            "deadline" => {
                parse_month(&value).ok_or_else(|| {
                    ApiError::validation("O prazo precisa estar no formato AAAA-MM.")
                })?;
                q.deadline = Some(value);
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
            "mix" => q.mix = Some(shares_param(&value)?),
            "basket" => q.basket = Some(shares_param(&value)?),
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
    /// Se paga proventos (`pays`, `young`, `stopped`, `never_paid`,
    /// `unknown`). No objetivo de renda, quem não paga fica fora dos
    /// caminhos (`in_strategies` vazio).
    payer: Payer,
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
    /// Só ativos da carteira (quem está fora da cesta nunca leva valor).
    buys: Vec<BuyDto>,
    notices: Vec<NoticeDto>,
    /// O cenário base com o aporte das premissas, mês a mês, na mesma grade
    /// em todos os caminhos (visão "No tempo"); vazio sem conta.
    curve: Vec<StrategyCurvePointDto>,
    /// Só na cesta: as classes e os membros.
    basket: Option<BasketEntryDto>,
    /// Valor e Tempo do caminho, já escolhidos pela base do objetivo;
    /// `null` no caminho que não serve ao objetivo (`not_this_objective`).
    headline: Option<HeadlineDto>,
}

/// A base da manchete: a do objetivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadlineBasis {
    Average,
    Floor,
    Value,
}

/// Valor e Tempo de um caminho (previsão, cenário base).
#[derive(Debug, Serialize)]
pub struct HeadlineDto {
    basis: HeadlineBasis,
    /// O que falta investir à vista neste caminho, pela previsão (no
    /// patrimônio, igual em todos); `null` sem capital (com o motivo em
    /// `capital.reason`).
    #[serde(with = "decimal_out::option")]
    capital: Option<Decimal>,
    /// O aporte por mês da premissa.
    #[serde(with = "decimal_out")]
    monthly: Decimal,
    /// Quando a previsão chega com o aporte da premissa, nas duas leituras
    /// da meta; `null` se alguma não chega no horizonte.
    time: Option<HeadlineTimeDto>,
    /// Só renda: quando os 12 meses fechados recebidos chegam à meta neste
    /// caminho, em reais de hoje.
    received: Option<ReceivedPointDto>,
    /// `monthly × time.today.months`.
    #[serde(with = "decimal_out::option")]
    contributed: Option<Decimal>,
    /// O aporte por mês até o prazo (o `required_contribution.today`); só
    /// com prazo.
    #[serde(with = "decimal_out::option")]
    deadline_monthly: Option<Decimal>,
}

#[derive(Debug, Serialize)]
pub struct HeadlineTimeDto {
    today: TimePointDto,
    nominal: TimePointDto,
}

/// Um prazo do cenário base, com a faixa do otimista ao pessimista.
#[derive(Debug, Serialize)]
pub struct TimePointDto {
    months: u32,
    /// `AAAA-MM`.
    date: String,
    /// O otimista; `null` se não chega no horizonte.
    from: Option<String>,
    /// O pessimista; `null` se não chega no horizonte.
    to: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReceivedPointDto {
    months: u32,
    /// `AAAA-MM`.
    date: String,
}

/// Um ponto da curva de um caminho: a medida do objetivo (valor, renda média
/// ou o menor mês dos 12 seguintes) no cenário base.
#[derive(Debug, Serialize)]
pub struct StrategyCurvePointDto {
    months: u32,
    /// `AAAA-MM`.
    month: String,
    /// Em reais da época.
    #[serde(with = "decimal_out")]
    base: Decimal,
    /// Em reais de hoje.
    #[serde(with = "decimal_out")]
    base_today: Decimal,
}

/// Uma linha do "e se": renda, o rendimento do dinheiro novo (4 a 12% e o de
/// cada caminho); patrimônio e classe, a rentabilidade real (0 a 8% e a
/// premissa). Cenário base, meta em reais de hoje.
#[derive(Debug, Serialize)]
pub struct SensitivityDto {
    #[serde(with = "decimal_out")]
    rate_percent: Decimal,
    /// O caminho (índice em `strategies`) cujo rendimento é a linha.
    path: Option<usize>,
    /// A premissa do objetivo (patrimônio e classe).
    premise: bool,
    /// Renda: o capital à vista para a meta.
    #[serde(with = "decimal_out::option")]
    capital: Option<Decimal>,
    /// O aporte por mês para o prazo; `null` sem prazo ou sem conta.
    #[serde(with = "decimal_out::option")]
    required_contribution: Option<Decimal>,
    /// Quando chega com o aporte das premissas.
    eta: ProjectionDto,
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
    /// `AAAA-MM`, e os meses até ele: o da consulta, senão o guardado.
    deadline: Option<String>,
    deadline_months: Option<u32>,
    /// `query` (só para ver) ou `saved`; `null` sem prazo.
    deadline_source: Option<&'static str>,
    /// O prazo guardado no objetivo.
    saved_deadline: Option<String>,
    /// O prazo guardado é o mês de hoje ou já passou: sem conta para ele.
    deadline_passed: bool,
    assumptions: AssumptionsDto,
    capacity: IncomeCapacityDto,
    /// Só na meta de renda: o recebido nos 12 meses fechados no modo dela (a
    /// base do "quanto falta", decisão do dono de 2026-12-04; o capital sai
    /// da capacidade, que é o que dinheiro novo muda).
    #[serde(with = "decimal_out::option")]
    received: Option<Decimal>,
    /// Só na meta de renda com o recebido abaixo da meta: quando ele chega lá
    /// só com os ativos de hoje.
    received_eta: Option<ReceivedEtaDto>,
    #[serde(with = "decimal_out::option")]
    distance_now: Option<Decimal>,
    back_to_target_now: BackDto,
    classes: Vec<ClassNowDto>,
    strategies: Vec<StrategyEntryDto>,
    assets: Vec<AssetYieldDto>,
    chosen: Option<StrategyDto>,
    sources: SourcesDto,
    sensitivity: Vec<SensitivityDto>,
}

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// A simulação de um caminho numa base: a renda de partida e o rendimento do
/// dinheiro novo dessa base e, no piso, o calendário do caminho.
struct PathSim {
    mode: Option<IncomeMode>,
    start: Start,
    premises: Premises,
    target: f64,
    floor: FloorGoal,
}

impl PathSim {
    /// A medida da simulação de um calendário (valor ou renda média).
    fn measure(&self) -> Measure {
        match self.mode {
            None => Measure::Value,
            Some(_) => Measure::IncomeAverage,
        }
    }

    /// O prazo num cenário e numa leitura da meta, com o teto da conta.
    fn eta(&self, scenario: Scenario, basis: TargetBasis) -> (Eta, Option<f64>) {
        if self.mode == Some(IncomeMode::Floor) {
            return (
                months_to_floor(&self.floor, &self.premises, scenario, basis),
                None,
            );
        }
        let measure = self.measure();
        (
            months_to(
                self.start,
                self.target,
                measure,
                &self.premises,
                scenario,
                basis,
            ),
            ceiling(self.start, measure, &self.premises, scenario),
        )
    }

    fn eta_dto(&self, today: Date) -> EtaDto {
        let one = |scenario| pair(|basis| self.eta(scenario, basis), today);
        EtaDto {
            pessimistic: one(Scenario::Pessimistic),
            base: one(Scenario::Base),
            optimistic: one(Scenario::Optimistic),
        }
    }

    /// O aporte por mês para o prazo, no cenário base: a busca de
    /// `projection::need`, com dois calendários no piso.
    fn required(&self, basis: TargetBasis, months: u32) -> Result<Required, NoContribution> {
        if self.mode == Some(IncomeMode::Floor) {
            return required_floor_contribution(
                &self.floor,
                &self.premises,
                Scenario::Base,
                basis,
                months,
            );
        }
        required_contribution(
            self.start,
            self.target,
            self.measure(),
            &self.premises,
            Scenario::Base,
            basis,
            months,
        )
    }

    /// O aporte para o prazo nas duas leituras da meta. O caminho que não
    /// compra renda (capital `no_yield`) fica sem conta pelo mesmo motivo,
    /// também com a meta já coberta pela previsão: ele não é caminho de renda.
    fn required_dto(&self, months: u32, capital: Option<Reason>) -> RequiredDto {
        let one = |basis| match capital {
            Some(Reason::NoYield) => Err(NoContribution::NoYield),
            _ => self.required(basis, months),
        };
        RequiredDto {
            today: one(TargetBasis::Today).into(),
            nominal: one(TargetBasis::Nominal).into(),
        }
    }

    /// A medida no cenário base, de hoje até `horizon`, em reais de hoje.
    fn base_series(&self, horizon: u32) -> Vec<f64> {
        if self.mode == Some(IncomeMode::Floor) {
            return floor_curve(&self.floor, &self.premises, Scenario::Base, horizon);
        }
        let states = simulate(self.start, &self.premises, Scenario::Base, horizon);
        measure_series(&states, self.measure())
    }

    /// Os meses até a meta num cenário e numa leitura; `None` se não chega
    /// no horizonte.
    fn months(&self, scenario: Scenario, basis: TargetBasis) -> Option<u32> {
        match self.eta(scenario, basis).0 {
            Eta::Reached => Some(0),
            Eta::In(months) => Some(months),
            Eta::Unreachable | Eta::Beyond => None,
        }
    }

    /// O prazo do cenário base numa leitura, com a faixa.
    fn time_point(&self, basis: TargetBasis, today: Date) -> Option<TimePointDto> {
        let months = self.months(Scenario::Base, basis)?;
        let label = |m: u32| month_label(today, m);
        Some(TimePointDto {
            months,
            date: label(months),
            from: self.months(Scenario::Optimistic, basis).map(label),
            to: self.months(Scenario::Pessimistic, basis).map(label),
        })
    }

    /// O que o caminho paga em cada mês a partir do de hoje (`[0]`), no
    /// cenário base e em reais de hoje: a renda média de cada mês, e no piso
    /// a dos dois calendários.
    fn paid_series(&self, horizon: u32) -> Vec<f64> {
        if self.mode == Some(IncomeMode::Floor) {
            let states = simulate_two(
                self.floor.start_income,
                &self.premises,
                Scenario::Base,
                horizon,
            );
            return paid_series(&states, &self.floor.calendars, self.floor.start);
        }
        simulate(self.start, &self.premises, Scenario::Base, horizon)
            .iter()
            .map(|s| s.monthly_income)
            .collect()
    }

    /// A curva do cenário base na grade da tela: `(meses, reais de hoje,
    /// reais da época)`.
    fn curve(&self, months: &[u32]) -> Vec<(u32, f64, f64)> {
        let horizon = months.last().copied().unwrap_or(0);
        let series = self.base_series(horizon);
        months
            .iter()
            .map(|m| {
                let today = series.get(*m as usize).copied().unwrap_or(0.0);
                (
                    *m,
                    today,
                    today * growth(self.premises.inflation, f64::from(*m)),
                )
            })
            .collect()
    }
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
    /// Só renda: o recebido nos 12 meses fechados, do mais velho ao mais
    /// novo (de onde a janela do "recebido chega" parte).
    closed: Option<[Decimal; 12]>,
}

impl<'a> Context<'a> {
    /// O mesmo contexto, para trocar a carteira (a da cesta).
    fn with_loaded(&self) -> Context<'a> {
        Context {
            loaded: self.loaded,
            objective: self.objective,
            premises: self.premises,
            start: self.start,
            amount: self.amount,
            deadline: self.deadline,
            today: self.today,
            closed: self.closed,
        }
    }
}

/// A cesta de um objetivo como Estratégias e a página Cesta abrem: a da
/// estratégia escolhida (cesta com classes), senão a padrão ([`default_basket`]).
pub fn basket_shares(book: &Book, chosen: Option<&StoredStrategy>) -> Option<Vec<ClassShare>> {
    chosen
        .filter(|c| c.kind == StrategyKind::Basket && !c.classes.is_empty())
        .map(|c| c.classes.clone())
        .or_else(|| default_basket(book))
}

/// A cesta padrão de um objetivo: as classes com régua que têm meta ou valor
/// na carteira, com as partes pela meta; `None` sem nenhuma.
pub(super) fn default_basket(book: &Book) -> Option<Vec<ClassShare>> {
    let listed = listed_classes(book);
    let classes: Vec<AssetClass> = crate::basket::default_classes()
        .into_iter()
        .filter(|c| listed.contains(c))
        .collect();
    (!classes.is_empty()).then(|| shares_by_target(&classes, book.targets))
}

/// Um caminho calculado: a linha do quadro e a simulação pela média de até 5
/// anos (`None` sem conta: o direcionado que não soma ao objetivo, ou sem
/// rendimento), que a curva e o "e se" reusam.
struct Computed {
    entry: StrategyEntryDto,
    sim: Option<PathSim>,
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

    /// O direcionado (ou a cesta) que não passa pela classe do objetivo de
    /// classe.
    fn not_this(&self, strategy: &Strategy) -> bool {
        self.objective.kind == ObjectiveKind::ClassValue
            && matches!(strategy, Strategy::Directed(_) | Strategy::Basket(_))
            && self
                .class()
                .is_some_and(|c| !strategy.classes().contains(&c))
    }

    fn capital(&self, strategy: &Strategy, mode: Option<IncomeMode>) -> CapitalDto {
        if self.not_this(strategy) {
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
        let book = &self.loaded.book;
        let target = self.objective.target;
        let one = |basis: Basis| match mode {
            Some(IncomeMode::Average) => book.capital_for_average(strategy, target, basis),
            Some(IncomeMode::Floor) => book.capital_for_floor(strategy, target, basis),
            None => book.capital_for_value(strategy, self.class(), target),
        };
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

    /// O aporte com que se mede o rendimento e o calendário de um caminho:
    /// o capital, senão o aporte da consulta, senão um aporte de prova.
    fn probe(&self, x: Option<Decimal>) -> Decimal {
        match x {
            Some(x) if x > Decimal::ZERO => x,
            _ if self.amount > Decimal::ZERO => self.amount,
            _ => PROBE_AMOUNT,
        }
    }

    /// O rendimento do dinheiro novo (fração) no caminho até `x`, ou num
    /// aporte de prova.
    fn path_yield(&self, strategy: &Strategy, x: Option<Decimal>, basis: Basis) -> Option<Decimal> {
        self.loaded.book.yield_of(strategy, self.probe(x), basis)
    }

    /// O calendário (média 1) do dinheiro novo num caminho.
    fn strategy_calendar(&self, strategy: &Strategy, x: Decimal, basis: Basis) -> [f64; 12] {
        let book = &self.loaded.book;
        let add = book.calendar_added(&book.desired(strategy, x).per_holding, basis);
        Calendars::weights(&add.map(to_f64))
    }

    /// A simulação de um caminho numa base, com o rendimento `y` (fração).
    fn sim(&self, strategy: &Strategy, x: Decimal, y: Decimal, basis: Basis) -> PathSim {
        let book = &self.loaded.book;
        let mode = self.mode();
        let (start, premises) = match mode {
            None => (self.start, self.premises),
            Some(_) => (
                Start {
                    monthly_income: to_f64(book.capacity(basis)),
                    ..self.start
                },
                Premises {
                    income_yield: to_f64(y),
                    ..self.premises
                },
            ),
        };
        let portfolio = Calendars::weights(&book.months(basis).map(to_f64));
        // O calendário do caminho só pesa no piso; nos outros modos, o da
        // carteira, sem pedir o motor de novo.
        let strategy = if mode == Some(IncomeMode::Floor) {
            self.strategy_calendar(strategy, x, basis)
        } else {
            portfolio
        };
        let target = to_f64(self.objective.target);
        PathSim {
            mode,
            start,
            premises,
            target,
            floor: FloorGoal {
                start_income: start.monthly_income,
                target,
                calendars: Calendars {
                    portfolio,
                    strategy,
                },
                start: YearMonth::of(self.today),
            },
        }
    }

    /// O que cada ativo receberia: num aporte de hoje e no caminho inteiro.
    fn buys(&self, once: &[Decimal], path: Option<&Desired>) -> Vec<BuyDto> {
        self.loaded
            .book
            .holdings
            .iter()
            .enumerate()
            .filter(|(_, h)| !h.excluded)
            .filter_map(|(i, h)| {
                let value_once = once[i];
                let value_path = path.map_or(Decimal::ZERO, |d| d.per_holding[i]);
                (value_once > Decimal::ZERO || value_path > Decimal::ZERO).then(|| BuyDto {
                    asset_id: h.asset_id,
                    symbol: h.label.clone(),
                    asset_class: h.asset_class,
                    value_once: value_once.round_dp(2),
                    value_path: value_path.round_dp(2),
                })
            })
            .collect()
    }

    /// Valor e Tempo de um caminho: o capital no modo do objetivo, o prazo
    /// da previsão (só onde o caminho tem prazo, `timed`), o aporte somado
    /// até lá e, na renda, quando o recebido chega.
    fn headline_of(
        &self,
        capital: &CapitalDto,
        sim: Option<&PathSim>,
        timed: bool,
        required: Option<&RequiredDto>,
    ) -> HeadlineDto {
        let monthly = to_decimal(self.premises.monthly_contribution, 2).max(Decimal::ZERO);
        let time = sim.filter(|_| timed).and_then(|s| {
            Some(HeadlineTimeDto {
                today: s.time_point(TargetBasis::Today, self.today)?,
                nominal: s.time_point(TargetBasis::Nominal, self.today)?,
            })
        });
        HeadlineDto {
            basis: match self.mode() {
                Some(IncomeMode::Average) => HeadlineBasis::Average,
                Some(IncomeMode::Floor) => HeadlineBasis::Floor,
                None => HeadlineBasis::Value,
            },
            capital: capital.capital,
            monthly,
            contributed: time
                .as_ref()
                .map(|t| (monthly * Decimal::from(t.today.months)).round_dp(2)),
            time,
            received: sim.and_then(|s| self.received_along(s)),
            deadline_monthly: required.and_then(|r| r.today.amount),
        }
    }

    /// Só renda: o mês em que os 12 meses fechados recebidos chegam à meta
    /// ao longo do caminho (a série da simulação, em reais de hoje).
    fn received_along(&self, sim: &PathSim) -> Option<ReceivedPointDto> {
        let mode = self.mode()?;
        let closed = self.closed.as_ref()?;
        let projected: Vec<Decimal> = sim
            .paid_series(MAX_MONTHS + 12)
            .into_iter()
            .map(|v| to_decimal(v, 2))
            .collect();
        let months = received_reaches_along(closed, &projected, mode, self.objective.target)?;
        Some(ReceivedPointDto {
            months,
            date: month_label(self.today, months),
        })
    }

    fn other_mode(&self, strategy: &Strategy) -> Option<CapitalDto> {
        self.mode().map(|m| {
            let other = match m {
                IncomeMode::Average => IncomeMode::Floor,
                IncomeMode::Floor => IncomeMode::Average,
            };
            self.capital(strategy, Some(other))
        })
    }

    fn entry(&self, strategy: Strategy, custom: bool, chosen: Option<&StoredStrategy>) -> Computed {
        let book = &self.loaded.book;
        let capital = self.capital(&strategy, self.mode());
        let not_this = capital.reason == Some(Reason::NotThisObjective);
        let x = capital.capital.filter(|x| *x > Decimal::ZERO);
        let x_12m = capital.capital_12m.filter(|x| *x > Decimal::ZERO);
        let y = self.path_yield(&strategy, x, Basis::Scenario);
        let y_12m = self.path_yield(&strategy, x_12m, Basis::Recent);
        // Sem rendimento na renda, o prazo não anda; o aporte para o prazo
        // ainda sai, com o motivo (`no_yield`). A meta já alcançada nessa base
        // (`already_there`) tem prazo (já chega) e curva, rendendo ou não; o
        // caminho que só teria quem não paga provento nunca é `already_there`
        // (é `no_yield`, coberta a meta ou não).
        let there = |reason: Option<Reason>| reason == Some(Reason::AlreadyThere);
        let (there_now, there_12m) = (there(capital.reason), there(capital.reason_12m));
        let yields = |y: Option<Decimal>, there: bool| {
            there || self.mode().is_none() || y.is_some_and(|y| y > Decimal::ZERO)
        };
        let sim = (!not_this).then(|| {
            self.sim(
                &strategy,
                self.probe(x),
                y.unwrap_or_default(),
                Basis::Scenario,
            )
        });
        let sim_12m = (!not_this).then(|| {
            self.sim(
                &strategy,
                self.probe(x_12m),
                y_12m.unwrap_or_default(),
                Basis::Recent,
            )
        });
        let eta = sim
            .as_ref()
            .filter(|_| yields(y, there_now))
            .map(|s| s.eta_dto(self.today));
        let eta_12m = sim_12m
            .as_ref()
            .filter(|_| yields(y_12m, there_12m))
            .map(|s| s.eta_dto(self.today));
        let required = |s: &Option<PathSim>, reason: Option<Reason>| {
            s.as_ref()
                .zip(self.deadline)
                .map(|(s, months)| s.required_dto(months, reason))
        };
        let required_now = required(&sim, capital.reason);
        let required_12m = required(&sim_12m, capital.reason_12m);
        let headline = (!not_this).then(|| {
            self.headline_of(&capital, sim.as_ref(), eta.is_some(), required_now.as_ref())
        });
        let plan = book.plan(&strategy, self.amount);
        let once = bought(book, &plan);
        let path = x.map(|x| book.desired(&strategy, x));
        let bases_diverge = match (capital.capital, capital.capital_12m) {
            (Some(main), Some(side)) => diverge(main, side),
            _ => false,
        };
        let stored = StoredStrategy::of(&strategy);
        let entry = StrategyEntryDto {
            // A cesta escolhida guarda as classes; os membros são os de agora.
            chosen: chosen.is_some_and(|c| c.kind == stored.kind && c.classes == stored.classes),
            strategy: StrategyDto::stored(&stored, None),
            custom,
            net_yield_percent: y.map(|y| (y * HUNDRED).round_dp(2)),
            net_yield_12m_percent: y_12m.map(|y| (y * HUNDRED).round_dp(2)),
            capital_other_mode: self.other_mode(&strategy),
            capital,
            bases_diverge,
            eta,
            eta_12m,
            required_contribution: required_now,
            required_contribution_12m: required_12m,
            goal_effect_once: goal_effect(self.loaded, &strategy, &once, plan.unallocated),
            goal_effect_path: path
                .as_ref()
                .map(|d| goal_effect(self.loaded, &strategy, &d.per_holding, d.unallocated)),
            buys: self.buys(&once, path.as_ref()),
            notices: plan.notices.iter().map(NoticeDto::from).collect(),
            curve: Vec::new(),
            basket: None,
            headline,
        };
        Computed {
            entry,
            sim: sim.filter(|_| yields(y, there_now)),
        }
    }
}

/// A curva de cada caminho na mesma grade de meses: até a data mais
/// distante que a tela cita (o base de cada caminho, nas duas leituras) e o
/// prazo, como a curva dos objetivos.
fn fill_curves(computed: &mut [Computed], deadline: Option<u32>, today: Date) {
    let mut etas: Vec<Eta> = computed
        .iter()
        .filter_map(|c| c.sim.as_ref())
        .flat_map(|s| {
            [
                s.eta(Scenario::Base, TargetBasis::Today).0,
                s.eta(Scenario::Base, TargetBasis::Nominal).0,
            ]
        })
        .collect();
    etas.push(deadline.map_or(Eta::Reached, Eta::In));
    let horizon = chart_horizon(&etas);
    let step = chart_step(horizon);
    let mut months: Vec<u32> = (0..=horizon).step_by(step as usize).collect();
    if months.last() != Some(&horizon) {
        months.push(horizon);
    }
    let month_zero = YearMonth::of(today);
    for c in computed.iter_mut() {
        let Some(sim) = c.sim.as_ref() else { continue };
        c.entry.curve = sim
            .curve(&months)
            .into_iter()
            .map(|(m, base_today, base)| StrategyCurvePointDto {
                months: m,
                month: month_zero.shift(i32::try_from(m).unwrap_or(0)).label(),
                base: to_decimal(base, 2),
                base_today: to_decimal(base_today, 2),
            })
            .collect();
    }
}

/// O "e se" da página: as linhas fixas da conta inversa dos objetivos
/// (`projection::need::sensitivity`, a mesma do `/need`) e, na renda, uma
/// linha por caminho com o rendimento, o capital, o aporte e o prazo dele.
fn sensitivity_rows(ctx: &Context, measure: Measure, computed: &[Computed]) -> Vec<SensitivityDto> {
    let income = ctx.mode().is_some();
    let same = |a: f64, b: f64| (a * 10_000.0).round() == (b * 10_000.0).round();
    let mut rows: Vec<SensitivityDto> = sensitivity(
        ctx.start,
        to_f64(ctx.objective.target),
        measure,
        &ctx.premises,
        TargetBasis::Today,
        ctx.deadline,
    )
    .into_iter()
    // Na renda, a linha da premissa é o rendimento do balanceado, que já
    // entra como caminho.
    .filter(|r| !income || INCOME_YIELD_STEPS.iter().any(|s| same(*s, r.rate)))
    .map(|r| SensitivityDto {
        rate_percent: percent(r.rate),
        path: None,
        premise: r.premise && !income,
        capital: r.capital,
        required_contribution: r.required.and_then(Result::ok).map(|x| x.amount),
        eta: ProjectionDto::with_ceiling(r.eta, ctx.today, r.ceiling),
    })
    .collect();
    if income {
        for (i, c) in computed.iter().enumerate() {
            let (Some(sim), Some(rate)) = (c.sim.as_ref(), c.entry.net_yield_percent) else {
                continue;
            };
            let (eta, top) = sim.eta(Scenario::Base, TargetBasis::Today);
            rows.push(SensitivityDto {
                rate_percent: rate,
                path: Some(i),
                premise: false,
                capital: c.entry.capital.capital,
                required_contribution: ctx
                    .deadline
                    .and_then(|n| sim.required(TargetBasis::Today, n).ok())
                    .map(|r| r.amount),
                eta: ProjectionDto::with_ceiling(eta, ctx.today, top),
            });
        }
    }
    rows.sort_by_key(|r| r.rate_percent);
    rows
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
        // Sem janela inteira (`insufficient_history`, `never_paid`) não há média.
        average_gross: income
            .filter(|i| i.count > 0)
            .map(|i| i.average_gross.round_dp(6)),
        recent_gross: income.map(|i| i.recent_gross.round_dp(6)),
        net_factor: income.map(|i| i.net_factor.round_dp(6)),
        unit_income: income.and_then(|i| i.unit).map(|u| u.round_dp(6)),
        unit_income_12m: income.map(|i| i.unit_12m.round_dp(6)),
        yield_percent: yield_of(income.and_then(|i| i.unit)),
        yield_12m_percent: yield_of(income.map(|i| i.unit_12m)),
        marks: income.map_or_else(Vec::new, |i| i.marks.iter().map(MarkDto::from).collect()),
        payer: payer(income),
        in_strategies,
    }
}

/// As classes de um direcionado por classe no quadro: cada classe com meta ou
/// valor, na ordem da Carteira.
pub(super) fn listed_classes(book: &Book) -> Vec<AssetClass> {
    let values = book.class_values();
    AssetClass::ALL
        .into_iter()
        .filter(|c| book.targets.get(*c) > 0 || values[class_index(*c)] > Decimal::ZERO)
        .collect()
}

/// Os caminhos, na ordem fixa: o balanceado, um direcionado por classe (os
/// pedidos, senão um por classe com meta ou valor) e o sob medida. A
/// escolhida que não está na lista entra no fim, para a marca aparecer.
pub(super) fn path_list(
    book: &Book,
    directed: &[AssetClass],
    mix: Option<Vec<ClassShare>>,
    chosen: Option<&StoredStrategy>,
) -> Vec<(Strategy, bool)> {
    let classes = if directed.is_empty() {
        listed_classes(book)
    } else {
        directed.to_vec()
    };
    let mut list: Vec<(Strategy, bool)> = vec![(Strategy::Balanced, false)];
    for class in classes {
        list.push((
            Strategy::Directed(shares_by_target(&[class], book.targets)),
            false,
        ));
    }
    if let Some(mix) = mix {
        list.push((Strategy::Directed(mix), true));
    }
    if let Some(found) = chosen.and_then(StoredStrategy::strategy) {
        if !list.iter().any(|(s, _)| *s == found) {
            list.push((found, true));
        }
    }
    list
}

/// Os ativos com rendimento ou que algum caminho compra, com os caminhos de
/// cada um e se pagam provento. No objetivo de renda vêm todos os ativos: os
/// que não pagam, sem caminho nenhum, para a tela dizer quantos e quais.
fn assets_of(loaded: &Loaded, entries: &[StrategyEntryDto], income: bool) -> Vec<AssetYieldDto> {
    let mut in_strategies: HashMap<Uuid, Vec<usize>> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        for b in &e.buys {
            in_strategies.entry(b.asset_id).or_default().push(i);
        }
    }
    (0..loaded.assets.len())
        .filter(|i| {
            let a = &loaded.assets[*i];
            income || a.income.is_some() || in_strategies.contains_key(&a.asset_id)
        })
        .map(|i| {
            let tags = in_strategies
                .get(&loaded.assets[i].asset_id)
                .cloned()
                .unwrap_or_default();
            asset_dto(loaded, i, tags)
        })
        .collect()
}

/// As classes com meta ou valor, hoje, contra a meta.
fn classes_now(book: &Book) -> Vec<ClassNowDto> {
    let values = book.class_values();
    let total: Decimal = values.iter().copied().sum();
    let target_sum = Decimal::from(book.targets.sum().max(1));
    listed_classes(book)
        .into_iter()
        .map(|c| ClassNowDto {
            asset_class: c,
            value: values[class_index(c)].round_dp(2),
            percent: pct(values[class_index(c)], total),
            target_percent: (Decimal::from(book.targets.get(c)) * HUNDRED / target_sum).round_dp(2),
        })
        .collect()
}

pub async fn strategies(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<StrategiesDto>> {
    let query = parse_query(raw.as_deref())?;
    let sources = PlanSources::of(&state);
    Ok(Json(board(sources, user.id, portfolio, id, query).await?))
}

/// A conta de `GET /objectives/{id}/strategies` (o objetivo da carteira): a
/// rota e o assistente (`get_objective_strategies`, sem o `AppState`) chamam
/// esta mesma função, com o mesmo número.
pub async fn board(
    sources: PlanSources<'_>,
    user: Uuid,
    portfolio: PortfolioId,
    id: Uuid,
    query: StrategiesQuery,
) -> ApiResult<StrategiesDto> {
    let store = sources.store;
    let scope = Scope::One(portfolio);
    let objective = store
        .objectives(&scope)
        .await?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or_else(ApiError::not_found)?;
    let mut evaluator = Evaluator::over(store, sources.income, user, &scope).await?;
    let today = evaluator.today;
    let deadline = choose_deadline(query.deadline.as_deref(), objective.target_date, today)?;
    let assumptions = evaluator.assumptions(&objective).await?;
    let chosen = store.objective_strategies(&[id]).await?.remove(&id);
    let income = objective.kind == ObjectiveKind::MonthlyIncome;
    let (received, received_eta, closed) = if income {
        (
            evaluator.income_received(&objective).await?,
            evaluator.received_eta(&objective).await?,
            Some(evaluator.closed_received().await?),
        )
    } else {
        (None, None, None)
    };
    let scenario = evaluator.scenario().await?;
    // No objetivo de renda, quem não paga provento fica fora dos caminhos.
    let paying = income.then(|| scenario.for_income());
    let loaded = paying.as_ref().unwrap_or(scenario);
    // O calendário do piso pelo cenário: o de `Evaluator::measure` com a
    // carteira das estratégias já carregada.
    let measure = match objective.income_mode.unwrap_or_default() {
        _ if objective.kind != ObjectiveKind::MonthlyIncome => Measure::Value,
        IncomeMode::Average => Measure::IncomeAverage,
        IncomeMode::Floor => Measure::IncomeFloor {
            shape: super::calendar_shape(loaded.book.months(Basis::Scenario)),
            start: YearMonth::of(today),
        },
    };
    let book = &loaded.book;
    let ctx = Context {
        loaded,
        objective: &objective,
        premises: assumptions.premises(),
        start: assumptions.start(),
        amount: query
            .amount
            .unwrap_or_else(|| assumptions_amount(&assumptions)),
        deadline: deadline.months.map(|m| m.min(MAX_MONTHS)),
        today,
        closed,
    };
    let mut computed: Vec<Computed> = path_list(book, &query.directed, query.mix, chosen.as_ref())
        .into_iter()
        .map(|(s, custom)| ctx.entry(s, custom, chosen.as_ref()))
        .collect();
    // A cesta: as classes da consulta, senão as da escolhida, senão as que
    // servem ao objetivo e têm meta ou valor (partes pela meta).
    let custom_basket = query.basket.is_some();
    if let Some(shares) = query
        .basket
        .or_else(|| basket_shares(book, chosen.as_ref()))
    {
        let resolved = basket::resolve(
            store,
            user,
            loaded,
            basket::unresolved(shares.clone()),
            income,
        )
        .await?;
        let extended = Loaded {
            book: resolved.book(loaded).clone(),
            ..loaded.clone()
        };
        let with_outside = Context {
            loaded: &extended,
            ..ctx.with_loaded()
        };
        let mut c = with_outside.entry(resolved.strategy.clone(), custom_basket, chosen.as_ref());
        c.entry.basket = Some(BasketEntryDto::of(&resolved.baskets, &shares));
        // A cesta vem antes do sob medida (o direcionado montado na consulta).
        let at = computed
            .iter()
            .position(|x| x.entry.custom)
            .unwrap_or(computed.len());
        computed.insert(at, c);
    }
    fill_curves(&mut computed, ctx.deadline, today);
    let sensitivity = sensitivity_rows(&ctx, measure, &computed);
    let amount = ctx.amount;
    let strategies: Vec<StrategyEntryDto> = computed.into_iter().map(|c| c.entry).collect();
    let values = book.class_values();
    let back = distance::back_to_target(&values, book.targets);
    let mode = objective.income_mode.unwrap_or_default();
    Ok(StrategiesDto {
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
        deadline: deadline.month.map(YearMonth::label),
        deadline_months: ctx.deadline,
        deadline_source: deadline.source,
        saved_deadline: objective.target_date.map(deadline_label),
        deadline_passed: deadline.passed(),
        capacity: IncomeCapacityDto::new(loaded, objective.target, mode),
        received,
        received_eta,
        assumptions,
        distance_now: distance::distance(&values, book.targets).map(|d| d.round_dp(2)),
        back_to_target_now: BackDto {
            amount: back.amount.round_dp(2),
            needs_selling: back.needs_selling,
        },
        classes: classes_now(book),
        assets: assets_of(loaded, &strategies, income),
        strategies,
        chosen: chosen.as_ref().map(|c| StrategyDto::stored(c, id)),
        sources: SourcesDto {
            income_updated_at: loaded.updated_at,
            quotes_updated_at: loaded.view.quotes_updated_at,
            tax_rule_year: today.year(),
        },
        sensitivity,
    })
}

fn assumptions_amount(assumptions: &AssumptionsDto) -> Decimal {
    to_decimal(assumptions.premises().monthly_contribution, 2).max(Decimal::ZERO)
}
