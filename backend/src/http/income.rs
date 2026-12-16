//! Proventos e renda: rotas, DTOs e a renda estimada que o plano de aporte
//! mostra. A regra está em `domain::income`; a estimativa, em `crate::income`.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::{decimal, decimal_out, optional_decimal, PlanDto};
use super::portfolios::WritablePortfolio;
use super::yoc::{PortfolioYieldDto, YieldDto, YieldReport};
use super::{ApiJson, ApiPath, ApiQuery, AppState, CurrentUser};
use crate::domain::asset_class::UnitKind;
use crate::domain::assistant_changes::decimal_text;
use crate::domain::entitlement::{quantity_on, record_date};
use crate::domain::income::estimate::{EstimateSource, LastPayment, UsualEstimate};
use crate::domain::income::{
    amounts, default_withholding, monthly_estimate, summarize, today_in_brazil, AmountsError,
    Entry, GoalProgress, IncomeAmounts, IncomeKind, IncomeSource, IncomeStatus, IncomeSummary,
    ObjectiveKind, Origin, ProgressBasis,
};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::projection::goal::IncomeMode;
use crate::domain::projection::progress::{Estimated, Received};
use crate::domain::sorting::{lookup, rank, sorted, Direction, Order, Reading, TextKey};
use crate::domain::yoc::asset_yield;
use crate::error::{ApiError, ApiResult};
use crate::income::{IncomeService, PortfolioIncome};
use crate::objectives::{estimated_income, income_progress, needs_estimate, received_income};
use crate::service::{self, PortfolioView};
use crate::store::assistant_changes::NewChange;
use crate::store::{
    Asset, IncomeEvent, IncomeFields, IncomeFilter, NewIncomeEvent, Objective, ObjectiveOwner,
    Store, StoreError,
};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// Tamanho padrão e teto de `GET /income`.
const DEFAULT_LIMIT: i64 = 200;
const MAX_LIMIT: i64 = 1000;
/// Quantos "próximos pagamentos" o resumo traz.
const UPCOMING_SHOWN: usize = 20;
/// Datas de pagamento aceitas (um erro de digitação de ano não entra).
const MIN_YEAR: i32 = 2000;
const MAX_YEAR: i32 = 2100;

// ---------------------------------------------------------------- entrada --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncomeQuery {
    #[serde(default, with = "iso_date::option")]
    pub from: Option<Date>,
    #[serde(default, with = "iso_date::option")]
    pub to: Option<Date>,
    #[serde(default)]
    pub status: Option<IncomeStatus>,
    #[serde(default)]
    pub asset: Option<Uuid>,
    #[serde(default)]
    pub limit: Option<i64>,
    /// `pay_date`, `name`, `kind`, `status` ou `value` (`docs/api.md`).
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub direction: Option<String>,
}

/// Por onde `GET /income` ordena, antes do `limit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IncomeSort {
    PayDate,
    /// O ativo: `symbol`, ou o nome sem símbolo.
    Name,
    Kind,
    /// A receber antes de recebido.
    Status,
    /// O líquido.
    Value,
}

/// A ordem fixa dos tipos: a de A a Z dos rótulos da tela (Amortização,
/// Dividendo, JCP, Juros (cupom), Outro, Rendimento).
const KIND_ORDER: [IncomeKind; 6] = [
    IncomeKind::Amortization,
    IncomeKind::Dividend,
    IncomeKind::Jcp,
    IncomeKind::Interest,
    IncomeKind::Other,
    IncomeKind::ReitIncome,
];

/// A situação na ordem "pede atenção primeiro": a receber, depois recebido.
const STATUS_ORDER: [IncomeStatus; 2] = [IncomeStatus::Upcoming, IncomeStatus::Received];

/// A chave de `sort` e a primeira direção dela. A data é passada na lista
/// inteira (mais recente primeiro) e futura no "A receber" (mais próxima
/// primeiro).
fn income_key(key: &str, upcoming: bool) -> Option<(IncomeSort, Direction)> {
    let pay_date = if upcoming {
        Direction::Asc
    } else {
        Direction::Desc
    };
    let keys = [
        ("pay_date", IncomeSort::PayDate, pay_date),
        ("name", IncomeSort::Name, Direction::Asc),
        ("kind", IncomeSort::Kind, Direction::Asc),
        ("status", IncomeSort::Status, Direction::Asc),
        ("value", IncomeSort::Value, Direction::Desc),
    ];
    lookup(&keys, key)
}

/// Como `GET /income` lê o banco: em que ordem ([`IncomeFilter::oldest_first`])
/// e o resto ([`Reading`]): o corte no SQL e a ordem que falta em memória.
///
/// Com `sort` no "A receber", o banco devolve do mais próximo (`pay_date,
/// created_at, id`, o empate da lista); senão, do mais novo (`pay_date desc,
/// created_at desc, id`, a ordem de sem `sort`). Pedir a data no sentido em
/// que o banco já devolve (a ordem padrão de cada lista: "Proventos lançados"
/// e "Próximos pagamentos") é a mesma lista com o `limit` no SQL, sem ler o
/// livro inteiro.
fn reading(
    order: Option<Order<IncomeSort>>,
    upcoming: bool,
    limit: i64,
) -> (bool, Reading<IncomeSort>) {
    let oldest_first = upcoming && order.is_some();
    let natural = Order {
        key: IncomeSort::PayDate,
        direction: if oldest_first {
            Direction::Asc
        } else {
            Direction::Desc
        },
    };
    (oldest_first, Reading::of(order, natural, limit))
}

/// Os proventos na ordem pedida; o empate fica na ordem em que vieram.
fn sorted_events(
    events: Vec<IncomeEvent>,
    order: Order<IncomeSort>,
    today: Date,
) -> Vec<IncomeEvent> {
    let direction = order.direction;
    match order.key {
        IncomeSort::PayDate => sorted(events, direction, |e| Some(e.pay_date)),
        IncomeSort::Name => sorted(events, direction, |e| {
            TextKey::of(e.symbol.as_deref().unwrap_or(&e.display_name))
        }),
        IncomeSort::Kind => sorted(events, direction, |e| rank(&KIND_ORDER, &e.kind)),
        IncomeSort::Status => sorted(events, direction, |e| rank(&STATUS_ORDER, &e.status(today))),
        IncomeSort::Value => sorted(events, direction, |e| Some(e.net)),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateIncomeRequest {
    pub asset_id: Uuid,
    pub kind: IncomeKind,
    #[serde(default, with = "iso_date::option")]
    pub ex_date: Option<Date>,
    #[serde(with = "iso_date")]
    pub pay_date: Date,
    #[serde(deserialize_with = "decimal")]
    pub amount_per_unit: Decimal,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub quantity: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub withholding: Option<Decimal>,
}

/// Três estados: ausente, `null` e valor.
fn patch_date<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<Date>>, D::Error> {
    iso_date::option::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateIncomeRequest {
    #[serde(default)]
    pub kind: Option<IncomeKind>,
    #[serde(default, deserialize_with = "patch_date")]
    pub ex_date: Option<Option<Date>>,
    #[serde(default, with = "iso_date::option")]
    pub pay_date: Option<Date>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub amount_per_unit: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub quantity: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub withholding: Option<Decimal>,
}

/// `GET /income/entitlement`: quantas cotas davam direito a um provento.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntitlementQuery {
    pub asset: Uuid,
    #[serde(default, with = "iso_date::option")]
    pub ex_date: Option<Date>,
    #[serde(default, with = "iso_date::option")]
    pub pay_date: Option<Date>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncomeGoalRequest {
    #[serde(deserialize_with = "decimal")]
    pub target: Decimal,
}

// ------------------------------------------------------------------ saída --

#[derive(Debug, Serialize)]
pub struct IncomeEventDto {
    pub id: Uuid,
    /// A carteira do provento (em "Todas", de qual delas veio).
    pub portfolio_id: PortfolioId,
    pub asset_id: Option<Uuid>,
    pub symbol: Option<String>,
    pub display_name: String,
    pub kind: IncomeKind,
    #[serde(with = "iso_date::option")]
    pub ex_date: Option<Date>,
    #[serde(with = "iso_date")]
    pub pay_date: Date,
    #[serde(with = "decimal_out")]
    pub amount_per_unit: Decimal,
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out")]
    pub gross: Decimal,
    #[serde(with = "decimal_out")]
    pub withholding: Decimal,
    #[serde(with = "decimal_out")]
    pub net: Decimal,
    pub status: IncomeStatus,
    pub source: IncomeSource,
    pub external_ref: Option<String>,
}

impl IncomeEventDto {
    fn new(event: &IncomeEvent, today: Date) -> Self {
        Self {
            id: event.id,
            portfolio_id: event.portfolio_id,
            asset_id: event.asset_id,
            symbol: event.symbol.clone(),
            display_name: event.display_name.clone(),
            kind: event.kind,
            ex_date: event.ex_date,
            pay_date: event.pay_date,
            amount_per_unit: event.amount_per_unit,
            quantity: event.quantity,
            gross: event.gross,
            withholding: event.withholding,
            net: event.net,
            status: event.status(today),
            source: event.source,
            external_ref: event.external_ref.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MonthDto {
    /// `2026-11`.
    pub month: String,
    #[serde(with = "decimal_out")]
    pub received: Decimal,
    #[serde(with = "decimal_out")]
    pub upcoming: Decimal,
}

#[derive(Debug, Serialize)]
pub struct PayerDto {
    pub asset_id: Option<Uuid>,
    pub label: String,
    #[serde(with = "decimal_out")]
    pub total: Decimal,
    #[serde(with = "decimal_out")]
    pub percent: Decimal,
    /// Renda de 12 meses do pagador sobre o custo do ativo.
    pub yield_on_cost: YieldDto,
}

#[derive(Debug, Serialize)]
pub struct YearDto {
    pub year: i32,
    /// Janeiro a dezembro: líquido recebido e a receber.
    #[serde(serialize_with = "serialize_decimals")]
    pub months: [Decimal; 12],
    #[serde(with = "decimal_out")]
    pub total: Decimal,
}

fn serialize_decimals<S: serde::Serializer>(
    values: &[Decimal; 12],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use rust_decimal::prelude::ToPrimitive;
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(values.len()))?;
    for value in values {
        seq.serialize_element(&value.to_f64().unwrap_or(0.0))?;
    }
    seq.end()
}

/// Um valor líquido do IR do JCP e o bruto ao lado.
#[derive(Debug, Serialize)]
pub struct UsualDto {
    /// Quantos anos de 365 dias entraram na média (2 a 5).
    pub years: u32,
    /// Por cota, por ano. O líquido usa a parte de JCP dos 12 meses do ativo
    /// (o histórico longo é do Yahoo, que não separa o JCP).
    #[serde(with = "decimal_out")]
    pub per_unit_year: Decimal,
    #[serde(with = "decimal_out")]
    pub per_unit_year_gross: Decimal,
    /// Com a quantidade de hoje, por mês.
    #[serde(with = "decimal_out")]
    pub monthly: Decimal,
    #[serde(with = "decimal_out")]
    pub monthly_gross: Decimal,
}

impl From<&UsualEstimate> for UsualDto {
    fn from(usual: &UsualEstimate) -> Self {
        Self {
            years: usual.years,
            per_unit_year: usual.per_unit_year.net,
            per_unit_year_gross: usual.per_unit_year.gross,
            monthly: usual.monthly.net,
            monthly_gross: usual.monthly.gross,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct EstimateAssetDto {
    pub asset_id: Uuid,
    pub symbol: Option<String>,
    pub display_name: String,
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    /// De onde veio o valor por cota: `b3` (anúncios da B3, JCP separado) ou
    /// `yahoo` (JCP junto; nos EUA, menos os 30% retidos lá).
    pub source: EstimateSource,
    /// O que uma cota pagou em 12 meses (a **soma** dos pagamentos), em reais,
    /// líquido do IR retido na fonte (o do JCP aqui, os 30% dos EUA lá).
    #[serde(with = "decimal_out")]
    pub per_unit_12m: Decimal,
    #[serde(with = "decimal_out")]
    pub per_unit_12m_gross: Decimal,
    /// `per_unit_12m × quantity ÷ 12`: líquido.
    #[serde(with = "decimal_out")]
    pub monthly: Decimal,
    #[serde(with = "decimal_out")]
    pub monthly_gross: Decimal,
    /// A média anual do habitual (até 5 anos); `null` com menos de 2 anos de
    /// histórico.
    pub usual: Option<UsualDto>,
    /// Os 12 meses passam de 1,5 × a média do habitual.
    pub above_usual: bool,
    /// O que a posição teria rendido em 12 meses, com as cotas que o livro
    /// tinha na data com de cada provento — não as de hoje. Líquido pela B3 e
    /// nos EUA; bruto numa ação da B3 pelo Yahoo (ele não separa o JCP).
    #[serde(with = "decimal_out::option")]
    pub trailing_12m: Option<Decimal>,
    /// O último pagamento dos mesmos 12 meses, por cota de hoje: o valor de
    /// **um** pagamento, ao lado da soma de `per_unit_12m`. `null` sem
    /// pagamento na janela.
    pub last_payment: Option<LastPaymentDto>,
}

/// Um pagamento por cota de hoje ([`LastPayment`]).
#[derive(Debug, Serialize)]
pub struct LastPaymentDto {
    /// Líquido do IR retido na fonte, pela mesma regra de `per_unit_12m`.
    #[serde(with = "decimal_out")]
    pub per_unit: Decimal,
    #[serde(with = "decimal_out")]
    pub per_unit_gross: Decimal,
    /// `null` quando a fonte não diz (Yahoo, cupom de Treasury).
    #[serde(with = "iso_date::option")]
    pub record_date: Option<Date>,
    #[serde(with = "iso_date")]
    pub ex_date: Date,
    /// `null` quando a fonte não diz (Yahoo) ou o pagamento está "a definir".
    #[serde(with = "iso_date::option")]
    pub pay_date: Option<Date>,
}

impl From<&LastPayment> for LastPaymentDto {
    fn from(last: &LastPayment) -> Self {
        Self {
            per_unit: last.per_unit.net,
            per_unit_gross: last.per_unit.gross,
            record_date: last.record_date,
            ex_date: last.ex_date,
            pay_date: last.pay_date,
        }
    }
}

/// A estimativa de renda mensal da carteira, a partir do que cada cota pagou.
#[derive(Debug, Serialize)]
pub struct EstimateDto {
    /// Líquido do IR retido na fonte (JCP no Brasil, 30% nos EUA).
    #[serde(with = "decimal_out")]
    pub monthly: Decimal,
    #[serde(with = "decimal_out")]
    pub monthly_gross: Decimal,
    /// A parte líquida de `monthly` que vem de ativos acima do habitual.
    #[serde(with = "decimal_out")]
    pub above_usual_monthly: Decimal,
    #[serde(with = "time::serde::rfc3339::option")]
    pub updated_at: Option<OffsetDateTime>,
    pub assets: Vec<EstimateAssetDto>,
    /// Papéis sem histórico em nenhuma fonte (ou sem câmbio): ficam fora da conta.
    pub missing: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct GoalDto {
    pub id: Uuid,
    #[serde(with = "decimal_out")]
    pub target: Decimal,
    /// `average` (a média por mês) ou `floor` (o menor mês de 12).
    pub mode: IncomeMode,
    #[serde(with = "time::serde::rfc3339::option")]
    pub achieved_at: Option<OffsetDateTime>,
    /// A renda mensal contra a meta, no modo dela: do recebido ou, sem nada
    /// recebido, da estimativa (`basis` diz qual).
    #[serde(with = "decimal_out")]
    pub current_monthly: Decimal,
    pub basis: ProgressBasis,
    #[serde(with = "decimal_out")]
    pub percent: Decimal,
    pub reached: bool,
}

/// Um degrau de renda: cada meta de renda mensal do alcance, da menor para a
/// maior (decisão do dono, 2026-12-04: várias metas do mesmo tipo são degraus).
#[derive(Debug, Serialize)]
pub struct GoalStepDto {
    pub id: Uuid,
    #[serde(with = "decimal_out")]
    pub target: Decimal,
    pub mode: IncomeMode,
    #[serde(with = "time::serde::rfc3339::option")]
    pub achieved_at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize)]
pub struct IncomeSummaryDto {
    /// O dia de hoje no Brasil, que separa recebido de a receber.
    #[serde(with = "iso_date")]
    pub today: Date,
    /// Líquido recebido nos 12 meses que terminam no mês de hoje.
    #[serde(with = "decimal_out")]
    pub total_12m: Decimal,
    /// Líquido recebido nos 12 meses civis antes desses; `null` quando o livro
    /// não chega ao primeiro deles (`domain::income::previous_12m`).
    #[serde(with = "decimal_out::option")]
    pub total_prev_12m: Option<Decimal>,
    #[serde(with = "decimal_out")]
    pub monthly_average: Decimal,
    /// Líquido que ainda vai cair (pagamento depois de hoje).
    #[serde(with = "decimal_out")]
    pub upcoming_total: Decimal,
    pub months: Vec<MonthDto>,
    pub by_payer: Vec<PayerDto>,
    pub years: Vec<YearDto>,
    pub upcoming: Vec<IncomeEventDto>,
    pub estimate: EstimateDto,
    /// Yield on cost da carteira: renda de 12 meses ÷ custo.
    pub yield_on_cost: PortfolioYieldDto,
    /// A meta que a Renda mostra: com vários degraus, o próximo (a menor
    /// ainda não conquistada; com todos conquistados, a maior).
    pub goal: Option<GoalDto>,
    /// Todas as metas de renda do alcance, da menor para a maior.
    pub goal_steps: Vec<GoalStepDto>,
}

#[derive(Debug, Serialize)]
pub struct EntitlementDto {
    /// As cotas do livro na data com (`1` em renda fixa por valor).
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    /// A data com usada: o dia anterior à data ex, ou, sem ela, o pagamento
    /// (no máximo hoje).
    #[serde(with = "iso_date")]
    pub record_date: Date,
}

/// A renda estimada que o aporte soma, no `POST /plans`.
#[derive(Debug, Serialize)]
pub struct PlanIncomeDto {
    /// `false` quando nenhum ativo tem histórico em cache ainda: os três valores
    /// vêm zerados e a tela diz "estimativa indisponível". O plano nunca espera
    /// o provedor.
    pub available: bool,
    /// Ativos que pagam provento e ficaram sem estimativa (histórico ainda não
    /// buscado ou provedor fora do ar).
    pub missing: Vec<String>,
    /// O que os itens do plano rendem por mês, estimado e líquido do IR do JCP.
    #[serde(with = "decimal_out")]
    pub added_monthly: Decimal,
    /// A renda mensal estimada da carteira hoje (líquida, a mesma da Renda).
    #[serde(with = "decimal_out")]
    pub before_monthly: Decimal,
    #[serde(with = "decimal_out")]
    pub after_monthly: Decimal,
}

impl PlanDto {
    /// Junta a renda estimada (do banco) ao plano: a de cada item e a do topo,
    /// líquidas do IR do JCP como a estimativa da Renda e a meta.
    /// Sem ativo que pague provento não há o que estimar e o plano segue como
    /// estava; com ativo e sem cache, `income.available` é `false`.
    pub fn with_income(mut self, income: &PortfolioIncome) -> Self {
        if income.payers == 0 {
            return self;
        }
        let mut added = Decimal::ZERO;
        for item in &mut self.items {
            // Líquida, como a renda da carteira: a mesma conta da Renda.
            let monthly = income
                .asset(item.asset_id)
                .map(|asset| monthly_estimate(asset.estimate.per_unit_12m.net, item.quantity));
            item.estimated_monthly_income = monthly;
            added += monthly.unwrap_or(Decimal::ZERO);
        }
        self.income = Some(PlanIncomeDto {
            available: !income.assets.is_empty(),
            missing: income.missing.clone(),
            added_monthly: added,
            before_monthly: income.monthly_total,
            after_monthly: income.monthly_total + added,
        });
        self
    }
}

// ---------------------------------------------------------------- helpers --

fn today_and_now() -> (Date, OffsetDateTime) {
    let now = OffsetDateTime::now_utc();
    (today_in_brazil(now), now)
}

fn max_money() -> Decimal {
    Decimal::new(1_000_000_000_000_000, 0)
}

fn positive(name: &str, value: Decimal) -> ApiResult<Decimal> {
    if value <= Decimal::ZERO || value > max_money() {
        return Err(ApiError::validation(format!(
            "{name} precisa ser maior que zero."
        )));
    }
    Ok(value)
}

fn pay_date_in_range(date: Date) -> ApiResult<Date> {
    if !(MIN_YEAR..=MAX_YEAR).contains(&date.year()) {
        return Err(ApiError::validation(format!(
            "A data de pagamento precisa estar entre {MIN_YEAR} e {MAX_YEAR}."
        )));
    }
    Ok(date)
}

/// Valida e calcula os campos de um provento (criação ou edição).
fn build_fields(
    origin: Origin,
    kind: IncomeKind,
    ex_date: Option<Date>,
    pay_date: Date,
    amount_per_unit: Decimal,
    quantity: Decimal,
    withholding: Option<Decimal>,
) -> ApiResult<IncomeFields> {
    let pay_date = pay_date_in_range(pay_date)?;
    if ex_date.is_some_and(|ex| ex > pay_date) {
        return Err(ApiError::validation(
            "A data ex nao pode ser depois da data de pagamento.",
        ));
    }
    let amount_per_unit = positive("O valor por cota", amount_per_unit)?;
    let quantity = positive("A quantidade", quantity)?;
    let amounts = amounts(
        origin,
        kind,
        pay_date,
        amount_per_unit,
        quantity,
        withholding,
    )
    .map_err(|error| match error {
        AmountsError::WithholdingAboveGross => {
            ApiError::validation("O imposto retido precisa ficar entre 0 e o valor bruto.")
        }
    })?;
    if amounts.gross <= Decimal::ZERO {
        return Err(ApiError::validation(
            "O valor bruto do provento precisa ser de ao menos um centavo.",
        ));
    }
    Ok(IncomeFields {
        kind,
        ex_date,
        pay_date,
        amount_per_unit,
        quantity,
        amounts,
    })
}

fn goal_dto(objective: &Objective, progress: &GoalProgress) -> GoalDto {
    GoalDto {
        id: objective.id,
        target: objective.target,
        mode: objective.income_mode.unwrap_or_default(),
        achieved_at: objective.achieved_at,
        current_monthly: progress.current_monthly,
        basis: progress.basis,
        percent: progress.percent,
        reached: progress.reached,
    }
}

/// O progresso da meta, no modo dela. Quando o recebido já alcança a meta pela
/// primeira vez, a data fica registrada.
async fn goal_with_progress(
    store: &Store,
    user: Uuid,
    objective: Objective,
    received: Received,
    estimated: Estimated,
    now: OffsetDateTime,
) -> ApiResult<GoalDto> {
    let progress = income_progress(&objective, received, estimated);
    let mut objective = objective;
    if progress.reached && objective.achieved_at.is_none() {
        objective.achieved_at = store
            .mark_objective_achieved(user, objective.id, now)
            .await?;
    }
    Ok(goal_dto(&objective, &progress))
}

async fn summary_of(
    store: &Store,
    scope: &Scope,
    today: Date,
) -> ApiResult<(IncomeSummary, Vec<IncomeEvent>)> {
    let ledger = store.income_ledger(scope).await?;
    let entries: Vec<Entry> = ledger.iter().filter_map(IncomeEvent::entry).collect();
    Ok((summarize(&entries, today), ledger))
}

/// A meta com o progresso, para as rotas que não calculam o resumo inteiro: a
/// estimativa só é buscada quando o livro ainda não tem nada recebido na
/// janela do modo da meta.
async fn goal_for(
    state: &AppState,
    user: Uuid,
    scope: &Scope,
    objective: Objective,
) -> ApiResult<GoalDto> {
    let (today, now) = today_and_now();
    let ledger = state.store.income_ledger(scope).await?;
    let entries: Vec<Entry> = ledger.iter().filter_map(IncomeEvent::entry).collect();
    let received = received_income(&entries, today);
    let estimated = if needs_estimate(&objective, received) {
        let view = service::portfolio(&state.store, user, scope).await?;
        estimated_income(&state.income.estimate(&view, today).await)
    } else {
        Estimated::default()
    };
    goal_with_progress(&state.store, user, objective, received, estimated, now).await
}

/// As cotas que davam direito ao provento: a posição do livro na data com. Em
/// renda fixa por valor não há cota, e o valor recebido é "1 × valor".
async fn entitled_quantity(
    store: &Store,
    portfolio: PortfolioId,
    asset: &Asset,
    ex_date: Option<Date>,
    pay_date: Option<Date>,
) -> ApiResult<EntitlementDto> {
    let (today, _) = today_and_now();
    let on = record_date(ex_date, pay_date.unwrap_or(today), today);
    let quantity = match asset.market().unit_kind() {
        UnitKind::Value => Decimal::ONE,
        UnitKind::Whole | UnitKind::Fractional | UnitKind::Hundredth => {
            let entries = store
                .asset_entries(&Scope::One(portfolio), asset.id)
                .await?;
            quantity_on(&entries, on).map_err(StoreError::Ledger)?
        }
    };
    Ok(EntitlementDto {
        quantity,
        record_date: on,
    })
}

// --------------------------------------------------------------- handlers --

pub async fn list(
    State(state): State<AppState>,
    scope: Scope,
    ApiQuery(query): ApiQuery<IncomeQuery>,
) -> ApiResult<Json<Vec<IncomeEventDto>>> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::validation(format!(
            "O limite precisa estar entre 1 e {MAX_LIMIT}."
        )));
    }
    if query.from.zip(query.to).is_some_and(|(from, to)| from > to) {
        return Err(ApiError::validation(
            "A data inicial nao pode ser depois da final.",
        ));
    }
    let upcoming = query.status == Some(IncomeStatus::Upcoming);
    let order =
        super::sorting::requested(query.sort.as_deref(), query.direction.as_deref(), |key| {
            income_key(key, upcoming)
        })?;
    let (today, _) = today_and_now();
    // Com outra ordem, o conjunto inteiro do filtro vem na ordem do empate (a
    // de hoje; no "A receber", do mais próximo) e o corte é depois da ordem.
    let (oldest_first, reading) = reading(order, upcoming, limit);
    let filter = IncomeFilter {
        from: query.from,
        to: query.to,
        asset: query.asset,
        symbol: None,
        status: query.status,
        today,
        limit: reading.limit,
        oldest_first,
    };
    let mut events = state.store.income_events(&scope, &filter).await?;
    if let Some(order) = reading.order {
        events = sorted_events(events, order, today);
        events.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    }
    Ok(Json(
        events
            .iter()
            .map(|event| IncomeEventDto::new(event, today))
            .collect(),
    ))
}

pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<CreateIncomeRequest>,
) -> ApiResult<impl IntoResponse> {
    let event = create_in(&state.store, user.id, portfolio, &body, None).await?;
    let (today, _) = today_and_now();
    Ok((
        StatusCode::CREATED,
        Json(IncomeEventDto::new(&event, today)),
    ))
}

pub async fn update(
    State(state): State<AppState>,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateIncomeRequest>,
) -> ApiResult<Json<IncomeEventDto>> {
    let event = update_in(&state.store, portfolio, id, &body, None).await?;
    let (today, _) = today_and_now();
    Ok(Json(IncomeEventDto::new(&event, today)))
}

pub async fn delete(
    State(state): State<AppState>,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    delete_in(&state.store, portfolio, id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------- escritas (e o assistente) --
//
// A mesma regra da tela e do assistente pelo MCP (`manage_income`): a rota
// passa `change: None`; o assistente passa a ação, que entra no histórico na
// mesma transação, com o antes e o depois como a tela mostra.

/// Um provento como o histórico mostra: o papel, o nome, o tipo, as datas e
/// os valores em texto exato.
fn income_value(
    symbol: Option<&str>,
    name: &str,
    kind: IncomeKind,
    ex_date: Option<Date>,
    pay_date: Date,
    amounts: IncomeAmounts,
) -> Value {
    json!({
        "symbol": symbol,
        "name": name,
        "kind": kind,
        "ex_date": ex_date.map(|d| d.to_string()),
        "pay_date": pay_date.to_string(),
        "gross": decimal_text(amounts.gross),
        "withholding": decimal_text(amounts.withholding),
        "net": decimal_text(amounts.net),
    })
}

fn event_value(event: &IncomeEvent) -> Value {
    let amounts = IncomeAmounts {
        gross: event.gross,
        withholding: event.withholding,
        net: event.net,
    };
    income_value(
        event.symbol.as_deref(),
        &event.display_name,
        event.kind,
        event.ex_date,
        event.pay_date,
        amounts,
    )
}

/// A origem do ativo para a regra do IR retido.
fn origin_of(asset: &Asset) -> Origin {
    Origin::of(
        asset.asset_class,
        asset
            .asset_class
            .market_of(asset.listed_on_b3, asset.treasury),
    )
}

/// A origem de um provento para a regra do IR retido: a do ativo. Evento sem
/// ativo (o ativo foi apagado) não tem mercado: vale o da B3.
async fn event_origin(store: &Store, scope: &Scope, event: &IncomeEvent) -> ApiResult<Origin> {
    Ok(match event.asset_id {
        Some(asset_id) => store
            .asset(scope, asset_id)
            .await?
            .map_or(Origin::Brazil, |asset| origin_of(&asset)),
        None => Origin::Brazil,
    })
}

/// O provento está pela regra: o IR retido gravado é o que a regra do tipo
/// (`default_withholding`, a mesma do lançar e do editar) dá para o bruto, o
/// tipo e a data dele. O provento guarda só o valor; diferente da regra, foi
/// informado. O assistente usa para manter o modo quando o editar não traz o
/// IR retido.
pub(crate) async fn withholding_by_rule(
    store: &Store,
    portfolio: PortfolioId,
    event: &IncomeEvent,
) -> ApiResult<bool> {
    let origin = event_origin(store, &Scope::One(portfolio), event).await?;
    Ok(default_withholding(origin, event.kind, event.gross, event.pay_date) == event.withholding)
}

/// Sem quantidade, vale a do livro na data com; sem cotas nela, a pessoa
/// informa a quantidade.
async fn quantity_or_entitled(
    store: &Store,
    portfolio: PortfolioId,
    asset: &Asset,
    body: &CreateIncomeRequest,
) -> ApiResult<Decimal> {
    if let Some(quantity) = body.quantity {
        return Ok(quantity);
    }
    let entitled =
        entitled_quantity(store, portfolio, asset, body.ex_date, Some(body.pay_date)).await?;
    if entitled.quantity <= Decimal::ZERO {
        return Err(ApiError::validation(format!(
            "Voce nao tinha cotas desse ativo na data com ({}). Informe a quantidade se mesmo assim recebeu.",
            entitled.record_date
        )));
    }
    Ok(entitled.quantity)
}

/// Lançar um provento à mão, a mesma regra da tela e do assistente: um ativo
/// da carteira, sem quantidade a do livro na data com, as datas e os valores
/// conferidos e o IR retido pela regra quando não informado.
pub(crate) async fn create_in(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    body: &CreateIncomeRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<IncomeEvent> {
    let asset = store
        .asset(&Scope::One(portfolio), body.asset_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let quantity = quantity_or_entitled(store, portfolio, &asset, body).await?;
    let fields = build_fields(
        origin_of(&asset),
        body.kind,
        body.ex_date,
        body.pay_date,
        body.amount_per_unit,
        quantity,
        body.withholding,
    )?;
    let new = NewIncomeEvent {
        asset_id: Some(asset.id),
        symbol: asset.symbol,
        display_name: asset.display_name,
        kind: fields.kind,
        ex_date: fields.ex_date,
        pay_date: fields.pay_date,
        amount_per_unit: fields.amount_per_unit,
        quantity: fields.quantity,
        amounts: fields.amounts,
        source: IncomeSource::Manual,
        external_ref: None,
    };
    let change = change.map(|change| NewChange {
        before: None,
        after: Some(income_value(
            new.symbol.as_deref(),
            &new.display_name,
            new.kind,
            new.ex_date,
            new.pay_date,
            new.amounts,
        )),
        ..change.clone()
    });
    Ok(store
        .insert_manual_income_event(user, portfolio, &new, change.as_ref())
        .await?)
}

/// Editar um provento lançado à mão, a mesma regra da tela e do assistente:
/// o que veio de extrato não muda; o campo ausente fica como está, menos o IR
/// retido, que sem valor volta à regra.
pub(crate) async fn update_in(
    store: &Store,
    portfolio: PortfolioId,
    id: Uuid,
    body: &UpdateIncomeRequest,
    change: Option<&NewChange<'_>>,
) -> ApiResult<IncomeEvent> {
    let scope = Scope::One(portfolio);
    let current = store
        .income_event(&scope, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if current.source != IncomeSource::Manual {
        return Err(ApiError::validation(
            "So se edita provento lancado a mao. O que veio de extrato fica como o extrato diz.",
        ));
    }
    let origin = event_origin(store, &scope, &current).await?;
    let fields = build_fields(
        origin,
        body.kind.unwrap_or(current.kind),
        body.ex_date.unwrap_or(current.ex_date),
        body.pay_date.unwrap_or(current.pay_date),
        body.amount_per_unit.unwrap_or(current.amount_per_unit),
        body.quantity.unwrap_or(current.quantity),
        body.withholding,
    )?;
    let change = change.map(|change| NewChange {
        before: Some(event_value(&current)),
        after: Some(income_value(
            current.symbol.as_deref(),
            &current.display_name,
            fields.kind,
            fields.ex_date,
            fields.pay_date,
            fields.amounts,
        )),
        ..change.clone()
    });
    store
        .update_manual_income_event(portfolio, id, &fields, change.as_ref())
        .await?
        .ok_or_else(ApiError::not_found)
}

/// Apagar um provento. A tela apaga qualquer um (o automático apagado fica
/// lembrado para a rodada seguinte não o recriar); o assistente (`change`),
/// só o lançado à mão, com o antes no histórico: o automático e o importado
/// se apagam pelo app. Sem o provento: 404.
pub(crate) async fn delete_in(
    store: &Store,
    portfolio: PortfolioId,
    id: Uuid,
    change: Option<&NewChange<'_>>,
) -> ApiResult<()> {
    let deleted = match change {
        None => store.delete_income_event(portfolio, id).await?,
        Some(change) => {
            let current = store
                .income_event(&Scope::One(portfolio), id)
                .await?
                .filter(|event| event.source == IncomeSource::Manual)
                .ok_or_else(ApiError::not_found)?;
            let change = NewChange {
                before: Some(event_value(&current)),
                after: None,
                ..change.clone()
            };
            store
                .delete_manual_income_event(portfolio, id, Some(&change))
                .await?
        }
    };
    if deleted {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

pub async fn summary(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
) -> ApiResult<Json<IncomeSummaryDto>> {
    Ok(Json(
        summary_dto(&state.store, &state.income, user.id, &scope).await?,
    ))
}

/// O resumo da Renda do alcance (`GET /income/summary`): o recebido, o a
/// receber, os pagadores, a estimativa e a meta. Também é o que o assistente
/// lê pelo MCP (`get_income`).
pub(crate) async fn summary_dto(
    store: &Store,
    income: &IncomeService,
    user: Uuid,
    scope: &Scope,
) -> ApiResult<IncomeSummaryDto> {
    let view = service::portfolio(store, user, scope).await?;
    summary_with_view(store, income, user, scope, &view).await
}

/// O resumo sobre a carteira já lida (o MCP lê a carteira uma vez por chamada).
pub(crate) async fn summary_with_view(
    store: &Store,
    income: &IncomeService,
    user: Uuid,
    scope: &Scope,
    view: &PortfolioView,
) -> ApiResult<IncomeSummaryDto> {
    let (today, now) = today_and_now();
    let (summary, ledger) = summary_of(store, scope, today).await?;
    let estimate = income.estimate_with_ledger(scope, view, today).await;
    let yields = YieldReport::build(view, &summary, &estimate);

    let goal = match store.income_goal(scope).await? {
        Some(objective) => {
            let entries: Vec<Entry> = ledger.iter().filter_map(IncomeEvent::entry).collect();
            Some(
                goal_with_progress(
                    store,
                    user,
                    objective,
                    received_income(&entries, today),
                    estimated_income(&estimate),
                    now,
                )
                .await?,
            )
        }
        None => None,
    };

    let mut goal_steps: Vec<GoalStepDto> = store
        .objectives(scope)
        .await?
        .into_iter()
        .filter(|o| o.kind == ObjectiveKind::MonthlyIncome)
        .map(|o| GoalStepDto {
            id: o.id,
            target: o.target,
            mode: o.income_mode.unwrap_or_default(),
            // O próximo degrau acabou de ser medido: a conquista dele vale.
            achieved_at: match &goal {
                Some(g) if g.id == o.id => g.achieved_at,
                _ => o.achieved_at,
            },
        })
        .collect();
    goal_steps.sort_by(|a, b| a.target.cmp(&b.target).then(a.id.cmp(&b.id)));

    let mut estimated_assets: Vec<EstimateAssetDto> = view
        .assets
        .iter()
        .filter_map(|a| {
            estimate.asset(a.asset.id).map(|e| EstimateAssetDto {
                asset_id: a.asset.id,
                symbol: a.asset.symbol.clone(),
                display_name: a.asset.display_name.clone(),
                quantity: a.asset.quantity,
                source: e.estimate.source,
                per_unit_12m: e.estimate.per_unit_12m.net,
                per_unit_12m_gross: e.estimate.per_unit_12m.gross,
                monthly: e.estimate.monthly.net,
                monthly_gross: e.estimate.monthly.gross,
                usual: e.estimate.usual.as_ref().map(UsualDto::from),
                above_usual: e.estimate.above_usual,
                trailing_12m: e.trailing_12m,
                last_payment: e.estimate.last_payment.as_ref().map(LastPaymentDto::from),
            })
        })
        .collect();
    estimated_assets.sort_by(|a, b| {
        b.monthly
            .cmp(&a.monthly)
            .then_with(|| a.display_name.cmp(&b.display_name))
    });

    let upcoming: Vec<IncomeEventDto> = ledger
        .iter()
        .filter(|e| e.status(today) == IncomeStatus::Upcoming)
        .take(UPCOMING_SHOWN)
        .map(|e| IncomeEventDto::new(e, today))
        .collect();

    Ok(IncomeSummaryDto {
        today,
        total_12m: summary.total_12m,
        total_prev_12m: summary.total_prev_12m,
        monthly_average: summary.monthly_average,
        upcoming_total: summary.upcoming_total,
        months: summary
            .months
            .iter()
            .map(|m| MonthDto {
                month: m.month.label(),
                received: m.received,
                upcoming: m.upcoming,
            })
            .collect(),
        by_payer: summary
            .by_payer
            .iter()
            .map(|p| {
                let asset_id: Option<Uuid> = p.key.parse().ok();
                // Pagador sem ativo na carteira (removido): sem posição, sem custo.
                let fallback = asset_yield(p.total, None, Decimal::ZERO, None);
                let y = asset_id.and_then(|id| yields.of(id)).unwrap_or(&fallback);
                PayerDto {
                    asset_id,
                    label: p.label.clone(),
                    total: p.total,
                    percent: p.percent,
                    yield_on_cost: YieldDto::from(y),
                }
            })
            .collect(),
        years: summary
            .years
            .iter()
            .map(|y| YearDto {
                year: y.year,
                months: y.months,
                total: y.total,
            })
            .collect(),
        upcoming,
        estimate: EstimateDto {
            monthly: estimate.monthly_total,
            monthly_gross: estimate.monthly_total_gross,
            above_usual_monthly: estimate.above_usual_monthly,
            updated_at: estimate.updated_at,
            assets: estimated_assets,
            missing: estimate.missing,
        },
        yield_on_cost: PortfolioYieldDto::from(&yields.portfolio),
        goal,
        goal_steps,
    })
}

/// Quantas cotas davam direito a um provento: a posição do livro na data com.
/// A tela usa para mostrar, antes de lançar, a quantidade que o servidor vai usar.
pub async fn entitlement(
    State(state): State<AppState>,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiQuery(query): ApiQuery<EntitlementQuery>,
) -> ApiResult<Json<EntitlementDto>> {
    let asset = state
        .store
        .asset(&Scope::One(portfolio), query.asset)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(
        entitled_quantity(
            &state.store,
            portfolio,
            &asset,
            query.ex_date,
            query.pay_date,
        )
        .await?,
    ))
}

/// A meta de renda do alcance: a da carteira, ou a de "Todas" (medida sobre a
/// soma das carteiras).
pub async fn get_goal(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
) -> ApiResult<Json<Option<GoalDto>>> {
    match state.store.income_goal(&scope).await? {
        Some(objective) => Ok(Json(Some(
            goal_for(&state, user.id, &scope, objective).await?,
        ))),
        None => Ok(Json(None)),
    }
}

pub async fn set_goal(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiJson(body): ApiJson<IncomeGoalRequest>,
) -> ApiResult<Json<GoalDto>> {
    let target = positive("A meta de renda", body.target)?;
    let owner = ObjectiveOwner {
        user: user.id,
        portfolio: scope.one(),
    };
    let objective = state.store.set_income_goal(owner, target).await?;
    Ok(Json(goal_for(&state, user.id, &scope, objective).await?))
}

pub async fn delete_goal(State(state): State<AppState>, scope: Scope) -> ApiResult<StatusCode> {
    if state.store.delete_income_goal(&scope).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn event(
        n: u128,
        symbol: Option<&str>,
        kind: IncomeKind,
        pay_date: Date,
        net: Decimal,
    ) -> IncomeEvent {
        IncomeEvent {
            id: Uuid::from_u128(n),
            portfolio_id: PortfolioId(Uuid::from_u128(99)),
            asset_id: None,
            symbol: symbol.map(str::to_owned),
            display_name: "Pagador Ficticio".to_owned(),
            kind,
            ex_date: None,
            pay_date,
            amount_per_unit: dec!(1),
            quantity: dec!(1),
            gross: net,
            withholding: dec!(0),
            net,
            source: IncomeSource::Manual,
            external_ref: None,
        }
    }

    fn ids(events: &[IncomeEvent]) -> Vec<u128> {
        events.iter().map(|e| e.id.as_u128()).collect()
    }

    #[test]
    fn the_date_opens_by_the_list_it_is_in() {
        assert_eq!(
            income_key("pay_date", false),
            Some((IncomeSort::PayDate, Direction::Desc))
        );
        assert_eq!(
            income_key("pay_date", true),
            Some((IncomeSort::PayDate, Direction::Asc))
        );
        assert_eq!(
            income_key("value", true),
            Some((IncomeSort::Value, Direction::Desc))
        );
        assert_eq!(income_key("name", false).map(|k| k.1), Some(Direction::Asc));
        assert_eq!(income_key("net", false), None);
    }

    #[test]
    fn the_default_order_of_each_list_keeps_the_limit_in_sql() {
        let at = |direction| {
            Some(Order {
                key: IncomeSort::PayDate,
                direction,
            })
        };
        let cut_in_sql = |limit| Reading {
            limit: Some(limit),
            order: None,
        };
        // Sem `sort`: do mais novo, com o `limit` no SQL (em qualquer lista).
        assert_eq!(reading(None, false, 30), (false, cut_in_sql(30)));
        assert_eq!(reading(None, true, 20), (false, cut_in_sql(20)));
        // "Proventos lançados" na ordem padrão (data, do mais novo): a mesma
        // lista, com o `limit` no SQL.
        assert_eq!(
            reading(at(Direction::Desc), false, 30),
            (false, cut_in_sql(30))
        );
        // "Próximos pagamentos" na ordem padrão (data, do mais próximo): o
        // banco já devolve assim.
        assert_eq!(
            reading(at(Direction::Asc), true, 20),
            (true, cut_in_sql(20))
        );
        // Outra ordem lê o filtro inteiro, na ordem do empate da lista.
        assert_eq!(
            reading(at(Direction::Asc), false, 30),
            (
                false,
                Reading {
                    limit: None,
                    order: at(Direction::Asc)
                }
            )
        );
        assert_eq!(
            reading(at(Direction::Desc), true, 20),
            (
                true,
                Reading {
                    limit: None,
                    order: at(Direction::Desc)
                }
            )
        );
        let value = Some(Order {
            key: IncomeSort::Value,
            direction: Direction::Desc,
        });
        assert_eq!(reading(value, false, 30).1.limit, None);
        assert_eq!(
            reading(value, true, 20),
            (
                true,
                Reading {
                    limit: None,
                    order: value
                }
            )
        );
    }

    #[test]
    fn kind_and_status_follow_the_fixed_order() {
        let today = date!(2026 - 06 - 15);
        let list = vec![
            event(
                1,
                Some("AAAA11"),
                IncomeKind::ReitIncome,
                date!(2026 - 06 - 01),
                dec!(5),
            ),
            event(
                2,
                Some("BBBB3"),
                IncomeKind::Jcp,
                date!(2026 - 07 - 01),
                dec!(3),
            ),
            event(
                3,
                Some("CCCC3"),
                IncomeKind::Dividend,
                date!(2026 - 05 - 01),
                dec!(9),
            ),
            event(
                4,
                None,
                IncomeKind::Amortization,
                date!(2026 - 06 - 20),
                dec!(1),
            ),
        ];
        let by = |key: IncomeSort, direction: Direction| {
            ids(&sorted_events(
                list.clone(),
                Order { key, direction },
                today,
            ))
        };
        // Amortização, Dividendo, JCP, Rendimento: de A a Z dos rótulos.
        assert_eq!(by(IncomeSort::Kind, Direction::Asc), [4, 3, 2, 1]);
        assert_eq!(by(IncomeSort::Kind, Direction::Desc), [1, 2, 3, 4]);
        // A receber antes; o empate fica na ordem em que vieram.
        assert_eq!(by(IncomeSort::Status, Direction::Asc), [2, 4, 1, 3]);
        assert_eq!(by(IncomeSort::Status, Direction::Desc), [1, 3, 2, 4]);
        assert_eq!(by(IncomeSort::Value, Direction::Desc), [3, 1, 2, 4]);
        // Sem símbolo, o nome.
        assert_eq!(by(IncomeSort::Name, Direction::Asc), [1, 2, 3, 4]);
        assert_eq!(by(IncomeSort::Name, Direction::Desc), [4, 3, 2, 1]);
        assert_eq!(by(IncomeSort::PayDate, Direction::Asc), [3, 1, 4, 2]);
    }
}
