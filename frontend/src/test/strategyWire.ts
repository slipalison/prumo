import type {
  ServerCapital,
  ServerCapitalReason,
  ServerEntryNotice,
  ServerEta,
  ServerGoalEffect,
  ServerHeadline,
  ServerMark,
  ServerRequired,
  ServerStrategies,
  ServerStrategyEntry,
} from "../api/strategyServer";
import type {
  EtaPair,
  EtaRange,
  RequiredNote,
  GoalEffect,
  StoredStrategy,
  StrategiesResponse,
  StrategyClassEffect,
  StrategyEntry,
  StrategyGap,
  StrategyHeadline,
  StrategyParams,
  YieldMark,
} from "../api/strategyTypes";
import type { AssetClass } from "../api/types";
import { wireBasketFromCounts } from "./basketWire";

/*
 * O banco falso monta a forma da tela (`buildStrategies`) e manda pela rede a
 * forma do servidor (docs/api.md, "Estratégias de aporte"): este é o caminho
 * de volta do adaptador. O teste do adaptador confere que
 * `fromServer(toServer(x)) = x`, então a tela, nos testes e na demonstração,
 * lê exatamente o que leria do servidor de verdade.
 */

function stored(params: StrategyParams, objectiveId: string | null): StoredStrategy {
  return { kind: params.kind, classes: params.kind === "balanced" ? [] : params.classes, objective_id: objectiveId };
}

function reasonOf(gap: StrategyGap | null): ServerCapitalReason | null {
  if (!gap) return null;
  if (gap.code === "no_targets" || gap.code === "no_assets" || gap.code === "no_members") return "nothing_to_buy";
  if (gap.code === "class_excluded") return "no_yield";
  return gap.code;
}

function capitalOf(capital: number | null, capital12: number | null, gap: StrategyGap | null): ServerCapital {
  // Capital zero é a meta já alcançada nessa base (o servidor diz `already_there`).
  const reasonFor = (value: number | null) => (value === null ? reasonOf(gap) : value === 0 ? "already_there" : null);
  return {
    capital,
    reason: reasonFor(capital),
    capital_12m: capital12,
    reason_12m: reasonFor(capital12),
    binding_months: [],
    uncovered_months: gap?.code === "uncovered_months" ? gap.months : [],
    unallocated: 0,
  };
}

function etaOf(pair: EtaPair | null, range: EtaRange | null): ServerEta | null {
  if (!pair) return null;
  return { pessimistic: range?.pessimistic ?? pair, base: pair, optimistic: range?.optimistic ?? pair };
}

function requiredOf(amount: number | null, note: RequiredNote | null, months: number | null): ServerRequired | null {
  if (months === null) return null;
  const entry = { amount, already_enough: note?.already_enough ?? false, reason: note?.reason ?? (amount === null ? ("no_yield" as const) : null) };
  return { today: entry, nominal: entry };
}

type PathExtras = Pick<StrategyEntry, "income_after" | "income_after_12m" | "largest_asset_after" | "top3_income_percent_after" | "months_after">;

function effectOf(effect: GoalEffect | null, classes: readonly StrategyClassEffect[], extras: PathExtras | null): ServerGoalEffect {
  const added = classes.reduce((sum, c) => sum + c.allocated, 0);
  return {
    invested: added,
    unallocated: 0,
    distance_before: effect?.distance_before ?? null,
    distance_after: effect?.distance_after ?? null,
    verdict: effect?.verdict ?? null,
    turning_point: effect?.turning_point ?? null,
    moves_away_from_start: false,
    back_to_target_before: effect?.back_to_target_before ?? 0,
    back_to_target_after: effect?.back_to_target_after ?? 0,
    needs_selling_after: effect?.needs_selling_after ?? [],
    largest_asset_after: extras?.largest_asset_after
      ? { asset_id: extras.largest_asset_after.symbol, symbol: extras.largest_asset_after.symbol, percent: extras.largest_asset_after.percent }
      : null,
    max_asset_percent: extras?.largest_asset_after?.limit_percent ?? null,
    top_payers_percent_after: extras?.top3_income_percent_after ?? null,
    income_added: 0,
    income_added_12m: 0,
    income_after: extras?.income_after ?? 0,
    income_after_12m: extras?.income_after_12m ?? 0,
    floor_after: 0,
    floor_after_12m: 0,
    months_after: extras?.months_after ?? [],
    classes: classes.map((c) => ({
      asset_class: c.asset_class,
      target_percent: c.target_percent,
      percent_before: c.percent_before,
      percent_after: c.percent_after,
      added: c.allocated,
    })),
  };
}

/** O caminho inteiro existe no servidor sempre que há o que dizer dele, mesmo sem distância (sem metas). */
function hasPath(e: StrategyEntry): boolean {
  return (
    e.goal_effect_path !== null ||
    e.classes_path.length > 0 ||
    e.income_after !== null ||
    e.largest_asset_after !== null ||
    e.top3_income_percent_after !== null ||
    e.months_after !== null
  );
}

function entryOf(e: StrategyEntry, data: StrategiesResponse, months: number | null): ServerStrategyEntry {
  const income = data.kind === "monthly_income";
  const diverge = !!e.capital && !!e.capital_12m && Math.abs(e.capital_12m - e.capital) / e.capital > 0.1;
  return {
    ...stored(e.params, null),
    custom: e.custom,
    chosen: data.chosen !== null && JSON.stringify(data.chosen) === JSON.stringify(e.params),
    net_yield_percent: e.net_yield_percent,
    net_yield_12m_percent: e.net_yield_12m_percent,
    capital: capitalOf(e.capital, e.capital_12m, e.gap),
    capital_other_mode: income ? capitalOf(e.capital_other_mode, e.capital_other_mode_12m, e.gap_other_mode) : null,
    bases_diverge: income && diverge,
    eta: etaOf(e.eta, e.eta_range),
    eta_12m: etaOf(e.eta_12m, null),
    required_contribution: e.required_note ? requiredOf(e.required_contribution, e.required_note, months) : null,
    required_contribution_12m: e.required_note ? requiredOf(e.required_contribution_12m, null, months) : null,
    goal_effect_once: effectOf(e.goal_effect_once, e.classes_once, null),
    goal_effect_path: hasPath(e) ? effectOf(e.goal_effect_path, e.classes_path, e) : null,
    buys: data.buys
      .filter((b) => b.paths.includes(e.id))
      .map((b) => ({ asset_id: b.symbol, symbol: b.symbol, asset_class: b.asset_class, value_once: 0, value_path: 0 })),
    curve: e.curve,
    notices: noticesOf(e),
    basket: e.basket ? wireBasketFromCounts(e.basket.map((b) => ({ ...b, share: shareIn(e.params, b.asset_class) }))) : null,
    headline: headlineOf(e.headline),
  };
}

/** O aviso do plano do caminho: a classe que não paga, no objetivo de renda (`class_blocked`/`excluded`). */
function noticesOf(e: StrategyEntry): ServerEntryNotice[] {
  const excluded = e.gap?.code === "class_excluded" || e.gap_other_mode?.code === "class_excluded";
  if (!excluded || e.params.kind === "balanced") return [];
  return e.params.classes.map((c) => ({ code: "class_blocked", asset_class: c.asset_class, amount: 0, reason: "excluded" }));
}

/** `headline` na forma do fio: o dinheiro em número, como o servidor (`decimal_out`). */
function headlineOf(h: StrategyHeadline | null): ServerHeadline | null {
  if (!h) return null;
  // Sem `basket`: o servidor não manda; o adaptador monta a partir do `basket` da entrada.
  const { basis, capital, monthly, time, received, contributed, deadline_monthly } = h;
  return { basis, capital, monthly, time, received, contributed, deadline_monthly };
}

/** Como o servidor manda: o corte negativo (−47), o crescimento positivo. */
function wirePercent(code: YieldMark["code"], value: number | null): number | null {
  if (value === null) return null;
  if (code === "cut") return -value;
  return code === "grew" ? value : null;
}

function markOf(mark: YieldMark): ServerMark {
  const value = mark.value ?? null;
  return {
    code: mark.code,
    percent: wirePercent(mark.code, value),
    years: mark.code === "short_history" ? value : null,
    window: null,
    amount: mark.code === "amortization_excluded" ? value : null,
    yahoo: null,
    b3: null,
  };
}

function monthsBetween(from: string, to: string): number {
  const [fy, fm] = from.split("-").map(Number) as [number, number];
  const [ty, tm] = to.split("-").map(Number) as [number, number];
  return (ty - fy) * 12 + (tm - fm);
}

function symbolsWith(data: StrategiesResponse, code: YieldMark["code"]): string[] {
  return data.buys.filter((b) => b.marks.some((m) => m.code === code)).map((b) => b.symbol);
}

/** A forma da tela na forma do servidor (o inverso de `fromServer`). */
/** A cesta no fim, como o servidor manda. */
function serverOrder(entries: readonly StrategyEntry[]): StrategyEntry[] {
  return [...entries.filter((e) => e.params.kind !== "basket"), ...entries.filter((e) => e.params.kind === "basket")];
}

function shareIn(params: StrategyEntry["params"], assetClass: AssetClass): number {
  return params.kind === "balanced" ? 0 : (params.classes.find((c) => c.asset_class === assetClass)?.share ?? 0);
}

export function toServer(data: StrategiesResponse): ServerStrategies {
  const income = data.kind === "monthly_income";
  const floor = data.income_mode === "floor";
  // A ordem do servidor: a cesta vem depois do sob medida (a tela a põe antes).
  const order = serverOrder(data.strategies);
  const ids = order.map((e) => e.id);
  // O valor de hoje que dá o "quanto falta" (e a folga) que a tela mostra.
  const measure = data.reached ? data.target + (data.surplus ?? 0) : data.target - data.missing;
  const months = data.months_today ?? [];
  const weakest = months.length > 0 ? Math.min(...months) : 0;
  const noEstimate = data.notices.some((n) => n.code === "no_estimate");
  const deadlineMonths = data.deadline && !data.deadline_passed ? monthsBetween(data.sources.windows_to, data.deadline) : null;
  return {
    objective: {
      id: data.objective_id,
      kind: data.kind,
      asset_class: data.asset_class,
      income_mode: data.income_mode,
      target: data.target,
      achieved: data.reached_received,
    },
    today: data.sources.as_of,
    amount: data.monthly_contribution,
    deadline: data.deadline,
    deadline_source: data.deadline_source,
    saved_deadline: data.saved_deadline,
    deadline_passed: data.deadline_passed,
    deadline_months: deadlineMonths,
    assumptions: { monthly_contribution: data.monthly_contribution, starting_value: income ? 0 : measure },
    capacity:
      income && !noEstimate
        ? {
            monthly: floor ? months.reduce((s, v) => s + v, 0) / 12 : measure,
            monthly_12m: floor ? 0 : data.target - (data.missing_12m ?? 0),
            floor: floor ? measure : weakest,
            floor_12m: 0,
            floor_month: months.indexOf(weakest) + 1,
            months,
            months_12m: [],
            covered_months: months.filter((m) => m >= data.target).length,
            missing: data.missing,
            missing_12m: data.missing_12m ?? 0,
            bases_diverge: false,
            stopped: symbolsWith(data, "stopped"),
            history_pending: symbolsWith(data, "history_pending"),
            insufficient_history: symbolsWith(data, "insufficient_history"),
            never_paid: symbolsWith(data, "never_paid"),
            no_data: [],
          }
        : null,
    received: data.received,
    received_eta: data.received_eta,
    distance_now: data.goal_distance,
    back_to_target_now: {
      amount: data.strategies[0]?.goal_effect_once?.back_to_target_before ?? 0,
      needs_selling: [],
    },
    classes: (data.strategies[0]?.classes_once ?? []).map((c) => ({
      asset_class: c.asset_class,
      value: 0,
      percent: c.percent_before,
      target_percent: c.target_percent,
    })),
    strategies: order.map((e) => entryOf(e, data, deadlineMonths)),
    assets: data.buys.map((b) => ({
      asset_id: b.symbol,
      symbol: b.symbol,
      asset_class: b.asset_class,
      price: null,
      windows: b.windows,
      years: b.average_years,
      average_gross: b.average,
      recent_gross: b.windows[0] ?? null,
      net_factor: null,
      unit_income: null,
      unit_income_12m: null,
      yield_percent: b.yield_percent,
      yield_12m_percent: b.yield_12m_percent,
      marks: b.marks.map(markOf),
      in_strategies: b.paths.map((id) => ids.indexOf(id)).filter((i) => i >= 0),
      payer: b.payer,
    })),
    chosen: data.chosen ? stored(data.chosen, data.objective_id) : null,
    sensitivity: data.sensitivity.map(({ path_id, eta, ...row }) => ({
      ...row,
      path: path_id === null ? null : ids.indexOf(path_id),
      eta: eta ?? { state: "unreachable", months: null, month: null, ceiling: null },
    })),
    sources: { income_updated_at: `${data.sources.as_of}T12:00:00Z`, quotes_updated_at: `${data.sources.as_of}T12:00:00Z`, tax_rule_year: data.sources.tax_year },
  };
}

/** O que o `PUT /objectives/{id}/strategy` devolve: a estratégia normalizada. */
export function storedOf(params: StrategyParams, objectiveId: string): StoredStrategy {
  return stored(params, objectiveId);
}
