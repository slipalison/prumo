//! Ganhar de um índice: lê a série da carteira (a mesma cota da tela
//! Desempenho), os índices guardados (desde 2011), o caminho do Focus e a
//! fatia em renda fixa, e monta o placar por janela, a carteira-sombra, o
//! retorno para empatar, a conta de empate e a frequência histórica. A regra
//! pura está em [`crate::domain::benchmark`]; o método, em
//! `docs/estrategias.md` § "Ganhar de um índice".
//!
//! A conquista (o primeiro fim de mês fechado em que a janela principal,
//! inteira e de pelo menos 12 meses, ficou acima do alvo, com o índice
//! publicado até lá) é gravada só pela tarefa diária ([`record_achieved`]),
//! com o `update` condicional que nunca grava duas datas. A leitura da tela
//! mostra o placar do dia e não grava nada.

use std::collections::HashMap;

use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use time::macros::date;
use time::{Date, OffsetDateTime};

use crate::domain::asset_class::AssetClass;
use crate::domain::benchmark::{
    self as rules, month_marks, Rolling, SeriesKind, ShadowStep, Target, Verdict,
};
use crate::domain::performance::{self as performance_rules, months_before, Accrued};
use crate::domain::portfolio::Scope;
use crate::domain::projection::rates::PathSource;
use crate::history::{IndexCode, Series};
use crate::performance::{self, local_date, SeriesPoint};
use crate::projection::Outlook;
use crate::service;
use crate::store::{
    BenchmarkAchievement, BenchmarkFields, BenchmarkObjective, BenchmarkRule, BenchmarkWindow,
    ObjectiveOwner, Store, StoreError, BENCHMARK_INDEXES,
};

/// Desde quando os índices são guardados para o objetivo de índice: o IFIX
/// começa em 30/12/2010, e janeiro de 2011 é o primeiro mês que todos cobrem.
pub const HISTORY_START: Date = date!(2011 - 01 - 01);
/// A leitura começa um mês antes, para haver base no primeiro dia.
const LOAD_FROM: Date = date!(2010 - 12 - 01);
/// As janelas móveis da frequência histórica, em meses.
pub const ROLLING_MONTHS: [u32; 3] = [12, 36, 60];
/// A conquista pede uma janela de pelo menos um ano.
const MIN_ACHIEVEMENT_DAYS: i64 = 365;
const HUNDRED: Decimal = Decimal::ONE_HUNDRED;

/// O caminho dos próximos 12 meses (Focus), para o retorno de empate e a conta
/// por composição. Só CDI e IPCA têm caminho.
#[derive(Debug, Clone, PartialEq)]
pub struct Forward {
    /// O CDI ao ano de cada um dos 12 meses (fração); `None` sem CDI nenhum.
    pub cdi_months: Option<Vec<Decimal>>,
    /// O CDI acumulado dos 12 meses (fração).
    pub cdi_12m: Option<Decimal>,
    /// O IPCA acumulado dos 12 meses (fração).
    pub ipca_12m: Decimal,
    pub cdi_source: PathSource,
    pub ipca_source: PathSource,
    /// A data da pesquisa do Focus usada; `None` sem Focus.
    pub survey_date: Option<Date>,
}

impl Forward {
    pub fn of(outlook: &Outlook, today: Date) -> Self {
        let path = outlook.path(today, 12, None, None);
        let cdi_months: Option<Vec<Decimal>> = path
            .months
            .iter()
            .map(|m| m.cdi.and_then(Decimal::from_f64))
            .collect();
        let cdi_12m = cdi_months
            .as_deref()
            .map(|months| rules::forward_percent_of(months, Decimal::ONE));
        let ipca_12m = Decimal::from_f64(path.ipca_factor(path.months.len()) - 1.0)
            .unwrap_or(Decimal::ZERO)
            .round_dp(8);
        Self {
            cdi_months,
            cdi_12m,
            ipca_12m,
            cdi_source: path.cdi_source,
            ipca_source: path.ipca_source,
            survey_date: outlook.focus.survey_date(),
        }
    }
}

/// O que a conta lê, uma vez por alcance: vale para todos os objetivos dele.
#[derive(Debug, Clone)]
pub struct Context {
    pub today: Date,
    pub points: Vec<SeriesPoint>,
    pub indexes: HashMap<IndexCode, Series>,
    pub forward: Forward,
    /// O valor na classe Renda Fixa (em reais; Treasuries ficam de fora, no
    /// "resto" da conta de empate) e o patrimônio de agora.
    pub fixed_value: Decimal,
    pub total_value: Decimal,
}

impl Context {
    /// A fatia em renda fixa, fração.
    pub fn fixed_share(&self) -> Decimal {
        share(self.fixed_value, self.total_value)
    }

    fn values(&self, code: IndexCode) -> &[(Date, Decimal)] {
        self.indexes.get(&code).map_or(&[], Vec::as_slice)
    }

    /// A primeira e a última data guardadas de um índice.
    pub fn bounds(&self, code: IndexCode) -> Option<(Date, Date)> {
        let values = self.values(code);
        Some((values.first()?.0, values.last()?.0))
    }
}

fn share(part: Decimal, whole: Decimal) -> Decimal {
    if whole > Decimal::ZERO {
        (part / whole).clamp(Decimal::ZERO, Decimal::ONE)
    } else {
        Decimal::ZERO
    }
}

/// O valor da classe Renda Fixa numa carteira de agora. Só ela entra em `w_f`
/// da conta de empate: a premissa `r_f` é em CDI, que não serve para um título
/// em dólar, então Treasuries ficam no resto que precisa render x%.
pub fn fixed_income_value(view: &service::PortfolioView) -> Decimal {
    crate::objectives::class_value(view, AssetClass::FixedIncome)
}

/// Lê a série, os índices desde 2011, o Focus e a carteira do alcance.
pub async fn context(
    store: &Store,
    user: uuid::Uuid,
    scope: &Scope,
    now: OffsetDateTime,
) -> Result<Context, StoreError> {
    let today = local_date(now);
    let points = performance::series(store, scope, now).await?;
    let mut indexes = HashMap::new();
    for code in BENCHMARK_INDEXES {
        indexes.insert(code, store.index_series(code, LOAD_FROM, today).await?);
    }
    let outlook = Outlook::load(store, today).await?;
    let view = service::portfolio(store, user, scope).await?;
    Ok(Context {
        today,
        points,
        indexes,
        forward: Forward::of(&outlook, today),
        fixed_value: fixed_income_value(&view),
        total_value: view.total_value,
    })
}

/// A regra do objetivo para a conta.
pub fn target_of(objective: &BenchmarkObjective) -> Target {
    let fraction = objective.value / HUNDRED;
    match objective.rule {
        BenchmarkRule::PercentOf => Target::PercentOfCdi(fraction),
        BenchmarkRule::Spread => Target::Spread(fraction),
    }
}

/// Como cada índice anda.
pub fn series_kind(code: IndexCode) -> SeriesKind {
    match code {
        IndexCode::Cdi | IndexCode::Selic => SeriesKind::DailyRate,
        IndexCode::Ipca => SeriesKind::MonthlyRate,
        IndexCode::Ibov
        | IndexCode::Ifix
        | IndexCode::Sp500Brl
        | IndexCode::BtcBrl
        | IndexCode::Smll
        | IndexCode::Idiv
        | IndexCode::Ibxx => SeriesKind::Level,
    }
}

/// O estado de uma janela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    /// Tem placar.
    Scored,
    /// A série da carteira começa depois do começo da janela.
    Short,
    /// O índice não cobre a janela (sem dado no período).
    NoIndex,
    /// A carteira ainda não tem série.
    NoSeries,
}

impl WindowState {
    pub fn as_str(self) -> &'static str {
        match self {
            WindowState::Scored => "scored",
            WindowState::Short => "short",
            WindowState::NoIndex => "no_index",
            WindowState::NoSeries => "no_series",
        }
    }
}

/// A carteira-sombra de uma janela, em reais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShadowReport {
    /// O patrimônio na base da janela (`S_0`).
    pub start_value: Decimal,
    pub value: Decimal,
    /// O patrimônio no fim da janela.
    pub market_value: Decimal,
    /// Patrimônio − sombra: "o que você tem a mais (ou a menos) do que se cada
    /// real tivesse rendido o alvo". `None` com a sombra esgotada.
    pub difference: Option<Decimal>,
    pub exhausted_on: Option<Date>,
}

/// O placar de uma janela. Frações.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowReport {
    pub window: BenchmarkWindow,
    pub state: WindowState,
    /// O começo pedido (12 meses antes de hoje, a primeira cota, a criação).
    pub asked_from: Option<Date>,
    /// A base e o fim de fato (as datas da cota).
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub days: i64,
    pub portfolio: Option<Decimal>,
    pub index: Option<Decimal>,
    pub index_as_of: Option<Date>,
    /// A janela para no último dia com índice publicado (o IPCA sai um mês
    /// depois): carteira, índice e alvo param na mesma data, antes de hoje.
    pub cut_to_index: bool,
    pub target: Option<Decimal>,
    pub excess: Option<Decimal>,
    pub excess_annual: Option<Decimal>,
    pub percent_of_index: Option<Decimal>,
    pub verdict: Option<Verdict>,
    pub shadow: Option<ShadowReport>,
    pub catch_up: Option<Decimal>,
}

impl WindowReport {
    fn empty(window: BenchmarkWindow, state: WindowState, asked_from: Option<Date>) -> Self {
        Self {
            window,
            state,
            asked_from,
            from: None,
            to: None,
            days: 0,
            portfolio: None,
            index: None,
            index_as_of: None,
            cut_to_index: false,
            target: None,
            excess: None,
            excess_annual: None,
            percent_of_index: None,
            verdict: None,
            shadow: None,
            catch_up: None,
        }
    }
}

/// Por que a conta de empate não sai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakEvenGap {
    /// Ibovespa, IFIX e S&P 500 não têm caminho para os próximos 12 meses.
    NoForwardPath,
    /// Sem CDI nenhum (nem do Focus, nem guardado) para a renda fixa.
    NoForwardCdi,
}

impl BreakEvenGap {
    pub fn as_str(self) -> &'static str {
        match self {
            BreakEvenGap::NoForwardPath => "no_forward_path",
            BreakEvenGap::NoForwardCdi => "no_forward_cdi",
        }
    }
}

/// A conta de empate por composição. Frações.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreakEvenReport {
    /// O alvo dos próximos 12 meses pelo caminho do Focus.
    pub target_12m: Option<Decimal>,
    /// A fatia da classe Renda Fixa (`w_f`); o resto é todo o mais.
    pub fixed_share: Decimal,
    /// O que a renda fixa rende por premissa (padrão: 100% do CDI do Focus).
    pub fixed_rate: Option<Decimal>,
    pub fixed_rate_informed: bool,
    /// Quanto o resto precisa render nos 12 meses.
    pub rest_needed: Option<Decimal>,
    /// Tudo em renda fixa: a carteira é a premissa.
    pub all_fixed: bool,
    pub gap: Option<BreakEvenGap>,
}

/// O objetivo inteiro, sem a frequência histórica (que é da folha).
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub series_start: Option<Date>,
    pub windows: Vec<WindowReport>,
    pub break_even: BreakEvenReport,
}

impl Report {
    pub fn main(&self, objective: &BenchmarkObjective) -> Option<&WindowReport> {
        self.windows
            .iter()
            .find(|w| w.window == objective.main_window)
    }
}

/// O alvo dos próximos 12 meses; `None` sem caminho.
pub fn forward_target(objective: &BenchmarkObjective, forward: &Forward) -> Option<Decimal> {
    match (target_of(objective), objective.index) {
        (Target::PercentOfCdi(k), _) => forward
            .cdi_months
            .as_deref()
            .map(|months| rules::forward_percent_of(months, k)),
        (Target::Spread(s), IndexCode::Cdi) => {
            forward.cdi_12m.map(|cdi| rules::forward_spread(cdi, s))
        }
        (Target::Spread(s), IndexCode::Ipca) => Some(rules::forward_spread(forward.ipca_12m, s)),
        _ => None,
    }
}

/// O índice e o alvo de `from` a `to`, e até quando havia índice publicado.
struct Accrual {
    index: Accrued,
    target: Decimal,
}

fn accrual(objective: &BenchmarkObjective, ctx: &Context, from: Date, to: Date) -> Accrual {
    let values = around(ctx.values(objective.index), from, to);
    let index = performance::accrue(objective.index, values, from, to);
    let target = match target_of(objective) {
        Target::PercentOfCdi(k) => rules::percent_of_daily(values, k, from, to).ret,
        Target::Spread(s) => rules::with_spread(index.ret, s, (to - from).whole_days()),
    };
    Accrual { index, target }
}

/// O pedaço da série que a conta de `from` a `to` lê: um mês e meio antes de
/// `from` (a base do nível e o mês do IPCA) até `to`. As contas de acúmulo
/// filtram por data; cortar antes só evita varrer anos de série a cada dia.
fn around(values: &[(Date, Decimal)], from: Date, to: Date) -> &[(Date, Decimal)] {
    let start = from - time::Duration::days(45);
    let lo = values.partition_point(|(d, _)| *d < start);
    let hi = values.partition_point(|(d, _)| *d <= to);
    &values[lo..hi.max(lo)]
}

/// Os passos da sombra entre fotos seguidas: o alvo de uma foto à outra e o
/// fluxo da cota (aporte menos provento recebido).
fn shadow_steps(objective: &BenchmarkObjective, ctx: &Context) -> Vec<ShadowStep> {
    ctx.points
        .windows(2)
        .map(|pair| ShadowStep {
            date: pair[1].date,
            growth: accrual(objective, ctx, pair[0].date, pair[1].date).target,
            flow: pair[1].net_flow - pair[1].income,
        })
        .collect()
}

/// O começo pedido de cada janela que termina em `end`.
fn asked_from(
    window: BenchmarkWindow,
    objective: &BenchmarkObjective,
    first: Date,
    end: Date,
) -> Date {
    match window.months() {
        Some(months) => months_before(end, months),
        None if window == BenchmarkWindow::SinceCreated => {
            local_date(objective.created_at).max(first)
        }
        None => first,
    }
}

/// Até onde o placar vai: hoje, ou o último dia com índice publicado quando o
/// índice é mensal (o IPCA de um mês sai por volta do dia 10 do seguinte).
/// Comparar a carteira até hoje com o IPCA até o mês passado deixaria o alvo
/// menor do que é, sempre a favor da carteira.
pub fn score_end(objective: &BenchmarkObjective, ctx: &Context) -> Date {
    if series_kind(objective.index) != SeriesKind::MonthlyRate {
        return ctx.today;
    }
    match ctx.values(objective.index).last() {
        Some((month, _)) => {
            let days = time::util::days_in_month(month.month(), month.year());
            month.replace_day(days).unwrap_or(*month).min(ctx.today)
        }
        None => ctx.today,
    }
}

/// O placar de uma janela que termina em `until`.
fn window_report(
    window: BenchmarkWindow,
    objective: &BenchmarkObjective,
    ctx: &Context,
    steps: &[ShadowStep],
    forward: Option<Decimal>,
    until: Date,
) -> WindowReport {
    let Some(first) = ctx.points.first().map(|p| p.date) else {
        return WindowReport::empty(window, WindowState::NoSeries, None);
    };
    let asked = asked_from(window, objective, first, until);
    if asked >= until {
        return WindowReport::empty(window, WindowState::Short, Some(asked));
    }
    let quotas = performance::quota_points(&ctx.points);
    let Some(span) = performance_rules::period_return(&quotas, asked, until) else {
        return WindowReport::empty(window, WindowState::NoSeries, Some(asked));
    };
    if span.from > asked || span.from >= span.to {
        return WindowReport {
            from: Some(span.from),
            to: Some(span.to),
            ..WindowReport::empty(window, WindowState::Short, Some(asked))
        };
    }
    let index_first = ctx.values(objective.index).first().map(|(d, _)| *d);
    let accrued = accrual(objective, ctx, span.from, span.to);
    if !rules::covers_start(index_first, span.from) || accrued.index.as_of.is_none() {
        return WindowReport {
            from: Some(span.from),
            to: Some(span.to),
            ..WindowReport::empty(window, WindowState::NoIndex, Some(asked))
        };
    }
    let days = (span.to - span.from).whole_days();
    let excess = rules::excess(span.ret, accrued.target);
    let base = ctx.points.iter().position(|p| p.date == span.from);
    let end = ctx.points.iter().rposition(|p| p.date == span.to);
    let shadow = base.zip(end).map(|(b, e)| {
        let start_value = ctx.points[b].market_value;
        // `steps[i]` vai da foto `i` para a `i + 1`.
        let result = rules::shadow(start_value, &steps[b..e]);
        let market_value = ctx.points[e].market_value;
        ShadowReport {
            start_value,
            value: result.value,
            market_value,
            difference: result
                .exhausted_on
                .is_none()
                .then(|| market_value - result.value),
            exhausted_on: result.exhausted_on,
        }
    });
    WindowReport {
        window,
        state: WindowState::Scored,
        asked_from: Some(asked),
        from: Some(span.from),
        to: Some(span.to),
        days,
        portfolio: Some(span.ret),
        index: Some(accrued.index.ret),
        index_as_of: accrued.index.as_of,
        cut_to_index: until < ctx.today,
        target: Some(accrued.target),
        excess: Some(excess),
        excess_annual: rules::annualized(excess, days),
        percent_of_index: (objective.index == IndexCode::Cdi)
            .then(|| rules::percent_of_index(span.ret, accrued.index.ret))
            .flatten(),
        verdict: Some(rules::verdict(excess)),
        shadow,
        catch_up: forward.and_then(|f| rules::catch_up(accrued.target, span.ret, f)),
    }
}

/// A conta de empate com a fatia em renda fixa `fixed_share`. `fixed_rate`
/// (fração) troca a premissa da renda fixa; sem ela, 100% do CDI do Focus.
pub fn break_even_report(
    objective: &BenchmarkObjective,
    forward: &Forward,
    fixed_share: Decimal,
    fixed_rate: Option<Decimal>,
) -> BreakEvenReport {
    let target_12m = forward_target(objective, forward);
    let rate = fixed_rate.or(forward.cdi_12m);
    // Contra o CDI, alvo sem número é CDI que falta, não índice sem caminho.
    let gap = match (target_12m, rate) {
        (None, _) if objective.index == IndexCode::Cdi => Some(BreakEvenGap::NoForwardCdi),
        (None, _) => Some(BreakEvenGap::NoForwardPath),
        (_, None) => Some(BreakEvenGap::NoForwardCdi),
        _ => None,
    };
    let rest_needed = target_12m
        .zip(rate)
        .and_then(|(t, r)| rules::break_even(t, fixed_share, r));
    BreakEvenReport {
        target_12m,
        fixed_share,
        fixed_rate: rate,
        fixed_rate_informed: fixed_rate.is_some(),
        rest_needed,
        all_fixed: fixed_share >= Decimal::ONE,
        gap,
    }
}

/// O placar de todas as janelas e a conta de empate. É a leitura do dia: não
/// grava conquista (só a tarefa diária grava, em fim de mês fechado).
pub fn report(
    objective: &BenchmarkObjective,
    ctx: &Context,
    fixed_rate: Option<Decimal>,
) -> Report {
    let steps = shadow_steps(objective, ctx);
    let forward = forward_target(objective, &ctx.forward);
    let end = score_end(objective, ctx);
    let windows: Vec<WindowReport> = BenchmarkWindow::ALL
        .into_iter()
        .map(|w| window_report(w, objective, ctx, &steps, forward, end))
        .collect();
    Report {
        series_start: ctx.points.first().map(|p| p.date),
        windows,
        break_even: break_even_report(objective, &ctx.forward, ctx.fixed_share(), fixed_rate),
    }
}

/// O último fim de mês fechado antes de hoje.
pub fn last_month_end(today: Date) -> Date {
    let first = today.replace_day(1).unwrap_or(today);
    first.previous_day().unwrap_or(first)
}

/// O índice já publicou o fim da janela: o mês de `to` (índice mensal) ou um
/// dado em `to` ou depois (diário e de nível), então nada até `to` muda mais.
fn index_covers(objective: &BenchmarkObjective, ctx: &Context, to: Date) -> bool {
    let Some((last, _)) = ctx.values(objective.index).last() else {
        return false;
    };
    match series_kind(objective.index) {
        SeriesKind::MonthlyRate => *last >= to.replace_day(1).unwrap_or(to),
        SeriesKind::DailyRate | SeriesKind::Level => *last >= to,
    }
}

/// A conquista do último fim de mês fechado (`docs/estrategias.md`, regra dos
/// meses fechados de 2026-12-06): a janela principal termina nele, tem placar,
/// um ano ou mais, ficou acima do alvo (empate não conta), a foto do fim é
/// fechada e o índice já publicou até lá. O placar do dia não grava nada.
pub fn month_end_achievement(
    objective: &BenchmarkObjective,
    ctx: &Context,
    now: OffsetDateTime,
) -> Option<BenchmarkAchievement> {
    let close = last_month_end(ctx.today);
    let steps = shadow_steps(objective, ctx);
    let window = window_report(objective.main_window, objective, ctx, &steps, None, close);
    let to = window.to?;
    let closed = ctx.points.iter().any(|p| p.date == to && !p.partial);
    if window.state != WindowState::Scored
        || window.days < MIN_ACHIEVEMENT_DAYS
        || window.verdict != Some(Verdict::Above)
        || !closed
        || !index_covers(objective, ctx, to)
    {
        return None;
    }
    Some(BenchmarkAchievement {
        at: now,
        goal: BenchmarkFields {
            index: objective.index,
            rule: objective.rule,
            value: objective.value,
            main_window: objective.main_window,
        },
        from: window.from?,
        to,
        portfolio_return: window.portfolio?,
        target_return: window.target?,
    })
}

/// Uma linha da frequência histórica: outro índice contra o alvo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryRow {
    pub other: IndexCode,
    pub months: u32,
    /// `None`: nenhuma janela desse tamanho cabe nas duas séries.
    pub rolling: Option<Rolling>,
    /// Desde quando há dado do outro índice e do alvo (o mais tarde dos dois).
    pub since: Option<Date>,
}

/// As marcas de fim de mês do alvo do objetivo.
fn target_marks(objective: &BenchmarkObjective, ctx: &Context) -> Vec<(Date, Decimal)> {
    let values = ctx.values(objective.index);
    match target_of(objective) {
        Target::PercentOfCdi(k) => month_marks(SeriesKind::DailyRate, values, k),
        Target::Spread(s) => rules::with_spread_marks(
            &month_marks(series_kind(objective.index), values, Decimal::ONE),
            s,
        ),
    }
}

/// Em janelas móveis de 12, 36 e 60 meses desde 2011: em quantas cada outro
/// índice ficou acima do alvo, e o excesso ao ano (mínimo, mediana, máximo).
/// Fato sobre índices, não sobre ativos.
pub fn history(objective: &BenchmarkObjective, ctx: &Context) -> Vec<HistoryRow> {
    let target = target_marks(objective, ctx);
    let target_since = target.first().map(|(d, _)| *d);
    let mut rows = Vec::new();
    for other in BENCHMARK_INDEXES
        .into_iter()
        .filter(|code| *code != objective.index)
    {
        let marks = month_marks(series_kind(other), ctx.values(other), Decimal::ONE);
        let since = marks
            .first()
            .map(|(d, _)| *d)
            .zip(target_since)
            .map(|(other, target)| other.max(target));
        for months in ROLLING_MONTHS {
            rows.push(HistoryRow {
                other,
                months,
                rolling: rules::rolling(&target, &marks, months),
                since,
            });
        }
    }
    rows
}

/// Grava a conquista dos objetivos de índice abertos de um dono que o último
/// fim de mês fechado dá. Devolve quantas gravou.
pub async fn record_achieved_for(
    store: &Store,
    owner: ObjectiveOwner,
    now: OffsetDateTime,
) -> Result<usize, StoreError> {
    let scope = crate::objectives::objective_scope(store, owner).await?;
    let open: Vec<BenchmarkObjective> = store
        .benchmark_objectives(&scope)
        .await?
        .into_iter()
        .filter(|o| o.achievement.is_none())
        .collect();
    if open.is_empty() {
        return Ok(0);
    }
    let ctx = context(store, owner.user, &scope, now).await?;
    let mut recorded = 0;
    for objective in &open {
        if let Some(achievement) = month_end_achievement(objective, &ctx, now) {
            if store
                .achieve_benchmark_objective(objective.id, achievement)
                .await?
            {
                recorded += 1;
            }
        }
    }
    Ok(recorded)
}

/// A apuração de cada dono com objetivo de índice aberto. Falha num não
/// impede os outros.
pub async fn record_achieved(store: &Store, now: OffsetDateTime) -> Result<usize, StoreError> {
    let mut total = 0;
    for owner in store.owners_with_open_benchmarks().await? {
        match record_achieved_for(store, owner, now).await {
            Ok(count) => total += count,
            Err(error) => {
                tracing::error!(error = %error, "objetivos de indice nao apurados");
            }
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests;
