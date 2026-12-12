//! As respostas de Carteira › Aportes (`docs/api.md`, "Aportes do livro").
//! Dinheiro em reais com até duas casas; datas `AAAA-MM-DD`; meses `AAAA-MM`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rust_decimal::Decimal;
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{day_text, Summary};
use crate::domain::allocation::round_cents;
use crate::domain::asset_class::{AssetClass, UnitKind};
use crate::domain::contribution_days::{
    AssetKey, Block, BlockCounts, BlockKind, Group, Item, KindCounts, MonthRow, OpeningSummary,
    Origin, OutsideFlows, Point, Rolling, Totals,
};
use crate::domain::income::{ObjectiveKind, YearMonth};
use crate::domain::objectives::objective_label;
use crate::domain::portfolio::PortfolioId;
use crate::domain::projection::need::{NoContribution, Required};
use crate::http::dto::decimal_out;
use crate::http::strategy::ContributionStrategyDto;
use crate::store::{Contribution, Objective};

/// A unidade do ativo no vocabulário da tela (`unitOf` de `lib/assetClasses`):
/// `unit` (cota, ação, título inteiro), `fraction` (cripto, Tesouro) ou
/// `value` (renda fixa por valor).
fn unit_name(unit: UnitKind) -> &'static str {
    match unit {
        UnitKind::Whole => "unit",
        UnitKind::Fractional | UnitKind::Hundredth => "fraction",
        UnitKind::Value => "value",
    }
}

fn origins(list: &[Origin]) -> Vec<&'static str> {
    list.iter().map(|o| o.as_str()).collect()
}

// --------------------------------------------------------- visão geral --

#[derive(Debug, Serialize)]
pub struct PeriodDto {
    key: &'static str,
    from: String,
    to: String,
    months: u32,
}

#[derive(Debug, Serialize)]
pub struct PreviousDto {
    from: String,
    to: String,
    /// O livro chega ao começo do trecho: só então há `previous_totals`.
    covered: bool,
}

#[derive(Debug, Serialize)]
pub struct PointDto {
    date: String,
    portfolio_id: PortfolioId,
    #[serde(with = "decimal_out")]
    value: Decimal,
}

impl From<&Point> for PointDto {
    fn from(p: &Point) -> Self {
        Self {
            date: day_text(p.date),
            portfolio_id: p.portfolio_id,
            value: p.value,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct StreakDto {
    months: u32,
    /// `AAAA-MM`; `null` sem sequência.
    until: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TotalsDto {
    contributions: usize,
    contributions_unfiltered: usize,
    buys: usize,
    assets: usize,
    #[serde(with = "decimal_out")]
    bought: Decimal,
    #[serde(with = "decimal_out")]
    fees: Decimal,
    #[serde(with = "decimal_out")]
    withdrawn: Decimal,
    #[serde(with = "decimal_out")]
    net: Decimal,
    #[serde(with = "decimal_out::option")]
    mean: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    median: Option<Decimal>,
    #[serde(with = "decimal_out")]
    monthly_mean: Decimal,
    largest: Option<PointDto>,
    months_with: u32,
    months_total: u32,
    streak: StreakDto,
    last: Option<PointDto>,
}

#[derive(Debug, Serialize)]
pub struct PreviousTotalsDto {
    contributions: usize,
    #[serde(with = "decimal_out")]
    bought: Decimal,
    #[serde(with = "decimal_out")]
    withdrawn: Decimal,
    #[serde(with = "decimal_out")]
    net: Decimal,
    #[serde(with = "decimal_out::option")]
    mean: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    median: Option<Decimal>,
    #[serde(with = "decimal_out")]
    monthly_mean: Decimal,
    months_with: u32,
    months_total: u32,
}

impl From<&Totals> for PreviousTotalsDto {
    fn from(t: &Totals) -> Self {
        Self {
            contributions: t.contributions,
            bought: t.bought,
            withdrawn: t.withdrawn,
            net: t.net,
            mean: t.mean,
            median: t.median,
            monthly_mean: t.monthly_mean,
            months_with: t.months_with,
            months_total: t.months_total,
        }
    }
}

fn money_map<K>(map: &BTreeMap<K, Decimal>, name: impl Fn(&K) -> String) -> BTreeMap<String, f64> {
    use rust_decimal::prelude::ToPrimitive;
    map.iter()
        .map(|(k, v)| (name(k), v.to_f64().unwrap_or(0.0)))
        .collect()
}

#[derive(Debug, Serialize)]
pub struct MonthDto {
    month: String,
    #[serde(with = "decimal_out")]
    bought: Decimal,
    #[serde(with = "decimal_out")]
    withdrawn: Decimal,
    #[serde(with = "decimal_out")]
    net: Decimal,
    contributions: usize,
    /// O último dia contado no mês que não terminou; `null` no mês inteiro.
    until: Option<String>,
    /// O aportado de cada classe (só as que tiveram compra).
    by_class: BTreeMap<String, f64>,
    /// O aportado de cada carteira; só em "Todas".
    by_portfolio: Option<BTreeMap<String, f64>>,
}

impl MonthDto {
    fn new(row: &MonthRow, all: bool) -> Self {
        Self {
            month: row.month.label(),
            bought: row.bought,
            withdrawn: row.withdrawn,
            net: row.net,
            contributions: row.contributions,
            until: row.until.map(day_text),
            by_class: money_map(&row.by_class, |c| c.as_str().to_owned()),
            by_portfolio: all.then(|| money_map(&row.by_portfolio, |p| p.0.to_string())),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HistoryDto {
    month: String,
    #[serde(with = "decimal_out")]
    bought: Decimal,
    #[serde(with = "decimal_out")]
    withdrawn: Decimal,
    #[serde(with = "decimal_out")]
    net: Decimal,
    contributions: usize,
    until: Option<String>,
}

impl From<&MonthRow> for HistoryDto {
    fn from(row: &MonthRow) -> Self {
        Self {
            month: row.month.label(),
            bought: row.bought,
            withdrawn: row.withdrawn,
            net: row.net,
            contributions: row.contributions,
            until: row.until.map(day_text),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RollingDto {
    month: String,
    #[serde(with = "decimal_out")]
    bought: Decimal,
    #[serde(with = "decimal_out")]
    net: Decimal,
}

impl From<&Rolling> for RollingDto {
    fn from(r: &Rolling) -> Self {
        Self {
            month: r.month.label(),
            bought: r.bought,
            net: r.net,
        }
    }
}

/// O que todo grupo do explorador tem.
#[derive(Debug, Serialize)]
pub struct GroupNumbersDto {
    #[serde(with = "decimal_out")]
    bought: Decimal,
    /// Parte do aportado do explorador, de 0 a 100.
    #[serde(with = "decimal_out")]
    share: Decimal,
    /// Em quantos aportes entrou com compra.
    contributions: usize,
    #[serde(with = "decimal_out::option")]
    mean: Option<Decimal>,
    #[serde(with = "decimal_out")]
    withdrawn: Decimal,
    /// A última compra.
    last: Option<String>,
}

impl GroupNumbersDto {
    fn new(group: &Group, total: Decimal) -> Self {
        Self {
            bought: group.bought,
            share: group.share(total),
            contributions: group.contributions,
            mean: group.mean(),
            withdrawn: group.withdrawn,
            last: group.last.map(day_text),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ClassGroupDto {
    asset_class: AssetClass,
    #[serde(flatten)]
    numbers: GroupNumbersDto,
}

#[derive(Debug, Serialize)]
pub struct AssetGroupDto {
    /// `null` na renda fixa sem símbolo.
    symbol: Option<String>,
    /// O id do ativo sem símbolo (é por ele que a linha filtra, com
    /// `asset_id`); `null` com símbolo (o filtro é `symbol`, que em "Todas"
    /// junta as carteiras).
    asset_id: Option<Uuid>,
    asset_class: AssetClass,
    display_name: String,
    unit: &'static str,
    listed_on_b3: bool,
    treasury: bool,
    #[serde(flatten)]
    numbers: GroupNumbersDto,
    /// A quantidade comprada no período; `null` na renda fixa por valor.
    #[serde(with = "decimal_out::option")]
    quantity: Option<Decimal>,
    /// As compras (com taxas, em reais) ÷ a quantidade; `null` na renda fixa
    /// por valor.
    #[serde(with = "decimal_out::option")]
    purchase_average_price: Option<Decimal>,
}

impl AssetGroupDto {
    fn new(key: &AssetKey, group: &Group, total: Decimal) -> Self {
        Self {
            symbol: group.symbol.clone(),
            asset_id: match key {
                AssetKey::Id(id) => Some(*id),
                AssetKey::Symbol(..) => None,
            },
            asset_class: group.asset_class,
            display_name: group.display_name.clone(),
            unit: unit_name(group.unit),
            listed_on_b3: group.listed_on_b3,
            treasury: group.treasury,
            numbers: GroupNumbersDto::new(group, total),
            quantity: (group.unit != UnitKind::Value).then_some(group.quantity),
            purchase_average_price: group.purchase_average_price(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PortfolioGroupDto {
    portfolio_id: PortfolioId,
    #[serde(flatten)]
    numbers: GroupNumbersDto,
}

#[derive(Debug, Serialize)]
pub struct OriginsDto {
    b3: usize,
    manual: usize,
    aportar: usize,
}

/// O que um objetivo pede por mês: o "Para chegar no prazo" do cenário base
/// (`objective_need`) ou o aporte que a pessoa informou
/// (`objective_informed`).
#[derive(Debug, Serialize)]
pub struct ReferenceDto {
    kind: &'static str,
    objective_id: Uuid,
    /// O nome do objetivo, o mesmo da tela de Objetivos ("Patrimônio
    /// total", "Renda mensal (todo mês)", "Valor em Renda Fixa"); dois do
    /// mesmo tipo têm o mesmo nome, e a tela junta a meta.
    label: String,
    objective_kind: ObjectiveKind,
    asset_class: Option<AssetClass>,
    #[serde(with = "decimal_out")]
    target: Decimal,
    /// Reais de hoje por mês; `null` quando não há aporte que chegue
    /// (`reason`).
    #[serde(with = "decimal_out::option")]
    monthly: Option<Decimal>,
    /// `AAAA-MM`, só no `objective_need`.
    deadline: Option<String>,
    /// O aporte das premissas já basta (só no `objective_need`).
    already_enough: bool,
    /// `no_yield`, `uncovered_month` ou `out_of_reach`; `null` com valor.
    reason: Option<NoContribution>,
}

fn label_of(objective: &Objective) -> String {
    objective_label(objective.kind, objective.asset_class, objective.income_mode)
}

impl ReferenceDto {
    pub(super) fn informed(objective: &Objective, monthly: Decimal) -> Self {
        Self {
            kind: "objective_informed",
            objective_id: objective.id,
            label: label_of(objective),
            objective_kind: objective.kind,
            asset_class: objective.asset_class,
            target: objective.target,
            monthly: Some(monthly),
            deadline: None,
            already_enough: false,
            reason: None,
        }
    }

    pub(super) fn need(
        objective: &Objective,
        deadline: YearMonth,
        required: Result<Required, NoContribution>,
    ) -> Self {
        let (monthly, already_enough, reason) = match required {
            Ok(r) => (Some(r.amount), r.already_enough, None),
            Err(reason) => (None, false, Some(reason)),
        };
        Self {
            kind: "objective_need",
            objective_id: objective.id,
            label: label_of(objective),
            objective_kind: objective.kind,
            asset_class: objective.asset_class,
            target: objective.target,
            monthly,
            deadline: Some(deadline.label()),
            already_enough,
            reason,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct OpeningDto {
    entries: usize,
    assets: usize,
    first: String,
    last: String,
    /// Pelo preço do dia em que entraram (o que o Desempenho usa), só dos
    /// que têm esse preço.
    #[serde(with = "decimal_out")]
    value_at_day_price: Decimal,
    /// Ativos sem preço naquele dia (fora de `value_at_day_price`).
    unpriced_assets: usize,
    /// Ativos com saldo inicial sem preço médio.
    unknown_cost_assets: usize,
}

impl OpeningDto {
    pub(super) fn new(summary: &OpeningSummary, value: Decimal, unpriced: usize) -> Self {
        Self {
            entries: summary.entries,
            assets: summary.assets,
            first: day_text(summary.first),
            last: day_text(summary.last),
            value_at_day_price: value,
            unpriced_assets: unpriced,
            unknown_cost_assets: summary.unknown_cost_assets,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ExcludedDto {
    corporate_events: usize,
    adjustments: usize,
    transfers: usize,
    removed_assets: usize,
}

/// O "Aportes" do Desempenho no mesmo trecho, em partes que fecham no
/// centavo: `contributions = net + opening + adjustments + transfers + other`.
#[derive(Debug, Serialize)]
pub struct PerformanceBridgeDto {
    #[serde(with = "decimal_out")]
    contributions: Decimal,
    #[serde(with = "decimal_out")]
    net: Decimal,
    #[serde(with = "decimal_out")]
    opening: Decimal,
    #[serde(with = "decimal_out")]
    adjustments: Decimal,
    #[serde(with = "decimal_out")]
    transfers: Decimal,
    /// O resto: ativo que ganhou ou perdeu a cotação, lançamento sem preço do
    /// dia e o arredondamento por dia do Desempenho. Zero no caso comum.
    #[serde(with = "decimal_out")]
    other: Decimal,
}

impl PerformanceBridgeDto {
    pub(super) fn new(contributions: Decimal, net: Decimal, flows: &OutsideFlows) -> Self {
        let contributions = round_cents(contributions);
        Self {
            contributions,
            net,
            opening: flows.opening,
            adjustments: flows.adjustments,
            transfers: flows.transfers,
            other: contributions - net - flows.opening - flows.adjustments - flows.transfers,
        }
    }
}

/// O aporte médio que os Objetivos usam (`average_new_money`).
#[derive(Debug, Serialize)]
pub struct ObjectivesMonthlyDto {
    #[serde(with = "decimal_out")]
    pub value: Decimal,
    pub months: u32,
    pub reinvest_income: bool,
}

#[derive(Debug, Serialize)]
pub struct BridgesDto {
    /// `null` enquanto o Desempenho refaz a série, ou sem série.
    pub performance: Option<PerformanceBridgeDto>,
    pub objectives_monthly: ObjectivesMonthlyDto,
}

#[derive(Debug, Serialize)]
pub struct OverviewDto {
    today: String,
    period: PeriodDto,
    /// `null` em "Tudo".
    previous: Option<PreviousDto>,
    /// A primeira compra com os filtros (de sempre).
    first_buy: Option<String>,
    filtered: bool,
    totals: TotalsDto,
    /// `null` sem comparação (`previous.covered` falso, ou "Tudo").
    previous_totals: Option<PreviousTotalsDto>,
    months: Vec<MonthDto>,
    history: Vec<HistoryDto>,
    rolling_12m: Vec<RollingDto>,
    points: Vec<PointDto>,
    by_class: Vec<ClassGroupDto>,
    by_asset: Vec<AssetGroupDto>,
    by_portfolio: Option<Vec<PortfolioGroupDto>>,
    origins: OriginsDto,
    references: Vec<ReferenceDto>,
    opening: Option<OpeningDto>,
    excluded: ExcludedDto,
    /// `null` com qualquer filtro.
    bridges: Option<BridgesDto>,
}

impl OverviewDto {
    pub(super) fn new(
        s: &Summary,
        references: Vec<ReferenceDto>,
        opening: Option<OpeningDto>,
        bridges: Option<BridgesDto>,
    ) -> Self {
        let all = s.by_portfolio.is_some();
        let t = &s.totals;
        let origin = |o: Origin| s.origins.get(&o).copied().unwrap_or(0);
        Self {
            today: day_text(s.today),
            period: PeriodDto {
                key: s.period.as_str(),
                from: day_text(s.window.from),
                to: day_text(s.window.to),
                months: s.window.months(),
            },
            previous: s.previous.map(|p| PreviousDto {
                from: day_text(p.from),
                to: day_text(p.to),
                covered: s.covered,
            }),
            first_buy: s.first_buy.map(day_text),
            filtered: s.filtered,
            totals: TotalsDto {
                contributions: t.contributions,
                contributions_unfiltered: s.contributions_unfiltered,
                buys: t.buys,
                assets: t.assets,
                bought: t.bought,
                fees: t.fees,
                withdrawn: t.withdrawn,
                net: t.net,
                mean: t.mean,
                median: t.median,
                monthly_mean: t.monthly_mean,
                largest: t.largest.as_ref().map(PointDto::from),
                months_with: t.months_with,
                months_total: t.months_total,
                streak: StreakDto {
                    months: s.streak.months,
                    until: s.streak.until.map(YearMonth::label),
                },
                last: s.last.as_ref().map(PointDto::from),
            },
            previous_totals: s.previous_totals.as_ref().map(PreviousTotalsDto::from),
            months: s.months.iter().map(|m| MonthDto::new(m, all)).collect(),
            history: s.history.iter().map(HistoryDto::from).collect(),
            rolling_12m: s.rolling.iter().map(RollingDto::from).collect(),
            points: s.points.iter().map(PointDto::from).collect(),
            by_class: s
                .by_class
                .iter()
                .map(|(class, g)| ClassGroupDto {
                    asset_class: *class,
                    numbers: GroupNumbersDto::new(g, s.explorer_total),
                })
                .collect(),
            by_asset: s
                .by_asset
                .iter()
                .map(|(key, g)| AssetGroupDto::new(key, g, s.explorer_total))
                .collect(),
            by_portfolio: s.by_portfolio.as_ref().map(|list| {
                list.iter()
                    .map(|(id, g)| PortfolioGroupDto {
                        portfolio_id: *id,
                        numbers: GroupNumbersDto::new(g, s.explorer_total),
                    })
                    .collect()
            }),
            origins: OriginsDto {
                b3: origin(Origin::B3),
                manual: origin(Origin::Manual),
                aportar: origin(Origin::Aportar),
            },
            references,
            opening,
            excluded: ExcludedDto {
                corporate_events: s.excluded.corporate_events,
                adjustments: s.excluded.adjustments,
                transfers: s.excluded.transfers,
                removed_assets: s.excluded.removed_assets,
            },
            bridges,
        }
    }
}

// --------------------------------------------------------------- listas --

/// As contagens dos chips de tipo no recorte.
#[derive(Debug, Serialize)]
pub struct KindsDto {
    buy: usize,
    withdrawal: usize,
    amortization: usize,
    opening: usize,
    transfers: usize,
}

impl From<KindCounts> for KindsDto {
    fn from(c: KindCounts) -> Self {
        Self {
            buy: c.buy,
            withdrawal: c.withdrawal,
            amortization: c.amortization,
            opening: c.opening,
            transfers: c.transfers,
        }
    }
}

/// Quantos blocos de cada `kind` a lista inteira tem (antes da página).
#[derive(Debug, Serialize)]
pub struct BlockCountsDto {
    contribution: usize,
    withdrawal: usize,
    opening: usize,
    transfer: usize,
}

impl From<BlockCounts> for BlockCountsDto {
    fn from(c: BlockCounts) -> Self {
        Self {
            contribution: c.contribution,
            withdrawal: c.withdrawal,
            opening: c.opening,
            transfer: c.transfer,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TransferDto {
    from_portfolio_id: Option<PortfolioId>,
    to_portfolio_id: Option<PortfolioId>,
}

/// Um lançamento da lista.
#[derive(Debug, Serialize)]
pub struct ItemDto {
    transaction_id: Uuid,
    asset_id: Option<Uuid>,
    symbol: Option<String>,
    display_name: String,
    asset_class: AssetClass,
    unit: &'static str,
    listed_on_b3: bool,
    treasury: bool,
    /// O tipo do livro (`buy`, `sell`, `redemption`, `amortization`,
    /// `opening`, `transfer_in`, `transfer_out`); `transfer` na
    /// transferência de "Todas" com as duas pernas juntas.
    kind: &'static str,
    #[serde(with = "decimal_out")]
    quantity: Decimal,
    /// Na moeda do lançamento.
    #[serde(with = "decimal_out::option")]
    unit_price: Option<Decimal>,
    currency: String,
    /// Reais por unidade da moeda; `null` em reais.
    #[serde(with = "decimal_out::option")]
    fx_rate: Option<Decimal>,
    /// Na moeda do lançamento.
    #[serde(with = "decimal_out")]
    fees: Decimal,
    /// Em reais, com o sinal do caminho (retirada negativa); `null` sem
    /// preço (saldo inicial ou transferência de custo desconhecido).
    #[serde(with = "decimal_out::option")]
    value: Option<Decimal>,
    origin: &'static str,
    matched_b3: bool,
    contribution_id: Option<Uuid>,
    transfer: Option<TransferDto>,
}

impl ItemDto {
    fn new(item: &Item<'_>) -> Self {
        let e = item.entry;
        Self {
            transaction_id: e.id,
            asset_id: e.asset_id,
            symbol: e.symbol.clone(),
            display_name: e.display_name.clone(),
            asset_class: e.asset_class,
            unit: unit_name(e.unit()),
            listed_on_b3: e.listed_on_b3,
            treasury: e.treasury,
            kind: if item.merged() {
                "transfer"
            } else {
                e.kind.as_str()
            },
            quantity: e.quantity,
            unit_price: e.unit_price,
            currency: e.currency.clone(),
            fx_rate: e.fx_rate,
            fees: e.fees,
            value: item.value().map(round_cents),
            origin: e.origin.as_str(),
            matched_b3: e.matched_b3,
            contribution_id: e.contribution_id,
            transfer: item.transfer().map(|(from, to)| TransferDto {
                from_portfolio_id: from,
                to_portfolio_id: to,
            }),
        }
    }
}

/// O registro do Aportar de um aporte: o caixa usado e a estratégia.
#[derive(Debug, Serialize)]
pub struct RegistrationDto {
    id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "decimal_out")]
    amount: Decimal,
    #[serde(with = "decimal_out")]
    cash_used: Decimal,
    strategy: Option<ContributionStrategyDto>,
}

impl From<&Contribution> for RegistrationDto {
    fn from(c: &Contribution) -> Self {
        Self {
            id: c.id,
            created_at: c.created_at,
            amount: c.amount,
            cash_used: c.cash_used,
            strategy: c.strategy.as_ref().map(ContributionStrategyDto::from),
        }
    }
}

/// Um bloco da lista "Por aporte".
#[derive(Debug, Serialize)]
pub struct DayDto {
    key: String,
    date: String,
    /// `null` nas transferências do dia em "Todas" (um bloco só).
    portfolio_id: Option<PortfolioId>,
    /// `contribution`, `withdrawal`, `opening` ou `transfer`.
    kind: &'static str,
    /// O dia inteiro (com os filtros); `null` no saldo inicial e na
    /// transferência.
    #[serde(with = "decimal_out::option")]
    bought: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    withdrawn: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    net: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    fees: Option<Decimal>,
    origins: Vec<&'static str>,
    sold_same_day: bool,
    registrations: Vec<RegistrationDto>,
    items: Vec<ItemDto>,
}

impl DayDto {
    pub(super) fn new(block: &Block<'_>, registrations: &HashMap<Uuid, Contribution>) -> Self {
        let owner = block
            .portfolio_id
            .map_or_else(|| "all".to_owned(), |p| p.0.to_string());
        let date = day_text(block.date);
        let key = match block.kind {
            BlockKind::Contribution | BlockKind::Withdrawal => format!("{date}:{owner}"),
            other => format!("{date}:{owner}:{}", other.as_str()),
        };
        let ids: BTreeSet<Uuid> = block
            .items
            .iter()
            .filter_map(|i| i.entry.contribution_id)
            .collect();
        let money = block.money;
        Self {
            key,
            date,
            portfolio_id: block.portfolio_id,
            kind: block.kind.as_str(),
            bought: money.map(|m| m.bought),
            withdrawn: money.map(|m| m.withdrawn),
            net: money.map(|m| m.net),
            fees: money.map(|m| m.fees),
            origins: origins(&block.origins()),
            sold_same_day: money.is_some_and(|m| m.sold_same_day),
            registrations: ids
                .iter()
                .filter_map(|id| registrations.get(id))
                .map(RegistrationDto::from)
                .collect(),
            items: block.items.iter().map(ItemDto::new).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct DaysDto {
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub sort: &'static str,
    pub direction: &'static str,
    pub kinds: KindsDto,
    /// Os blocos de cada tipo da lista inteira ("25 aportes e 1 retirada").
    pub counts: BlockCountsDto,
    pub days: Vec<DayDto>,
}

/// Uma linha da lista "Por lançamento": o item, o dia e a carteira.
#[derive(Debug, Serialize)]
pub struct EntryDto {
    date: String,
    /// `null` na transferência de "Todas" com as duas pernas juntas.
    portfolio_id: Option<PortfolioId>,
    #[serde(flatten)]
    item: ItemDto,
}

impl EntryDto {
    pub(super) fn new(
        date: time::Date,
        portfolio_id: Option<PortfolioId>,
        item: &Item<'_>,
    ) -> Self {
        Self {
            date: day_text(date),
            portfolio_id,
            item: ItemDto::new(item),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct EntriesDto {
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub sort: &'static str,
    pub direction: &'static str,
    pub kinds: KindsDto,
    pub entries: Vec<EntryDto>,
}
