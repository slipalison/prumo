import { basketMembersOf } from "./basketAdapter";
import type { AssetClass } from "./types";
import type {
  ServerAssetYield,
  ServerCapital,
  ServerCapitalReason,
  ServerGoalEffect,
  ServerEta,
  ServerEntryNotice,
  ServerHeadline,
  ServerHeadlineTime,
  ServerMark,
  ServerRequired,
  ServerSensitivityRow,
  ServerStrategies,
  ServerStrategyEntry,
} from "./strategyServer";
import {
  paramsOf,
  type BasketClassMembers,
  type GoalEffect,
  type HeadlineTime,
  type StrategyHeadline,
  type StrategiesResponse,
  type StrategyBuy,
  type StrategyClassEffect,
  type StrategyEntry,
  type StrategyGap,
  type StrategyNotice,
  type EtaRange,
  type RequiredNote,
  type StrategyParams,
  type StrategySensitivityRow,
  type YieldMark,
  type YieldMarkCode,
} from "./strategyTypes";

/*
 * Da resposta do servidor (`ServerStrategies`, docs/api.md) para a forma que
 * as visões de Planejar › Estratégias leem (`StrategiesResponse`). Nada aqui
 * calcula número novo: só reorganiza o que o servidor mandou.
 */

/** A chave estável de um caminho na tela: `balanced`, `directed:br_reits`, `mix:br_reits:60,br_stocks:40`. */
export function strategyId(entry: { kind: string; classes: readonly { asset_class: AssetClass; share: number }[]; custom: boolean }): string {
  if (entry.kind === "balanced") return "balanced";
  if (entry.kind === "basket") return "basket";
  const only = entry.classes.length === 1 ? entry.classes[0] : undefined;
  if (only && !entry.custom) return `directed:${only.asset_class}`;
  const part = (c: { asset_class: string; share: number }) => `${c.asset_class}:${c.share}`;
  return `mix:${entry.classes.map(part).join(",")}`;
}

function paramsOfEntry(entry: ServerStrategyEntry): StrategyParams {
  return paramsOf(entry) ?? { kind: "balanced" };
}

const isClassExcluded = (notice: ServerEntryNotice) => notice.code === "class_blocked" && notice.reason === "excluded";

function gapOf(capital: ServerCapital, entry: ServerStrategyEntry, noTargets: boolean): StrategyGap | null {
  const reason: ServerCapitalReason | null = capital.reason;
  switch (reason) {
    case null:
    case "already_there":
      return null;
    case "nothing_to_buy":
      // Pela meta da carteira sem metas por classe não há como dividir; na cesta sem membro, nenhum
      // papel passa nas regras; no resto, falta ativo avaliado.
      if (entry.kind === "balanced" && noTargets) return { code: "no_targets" };
      return entry.kind === "basket" && (basketMembersOf(entry.basket) ?? []).every((b) => b.members === 0) ? { code: "no_members" } : { code: "no_assets" };
    case "uncovered_months":
      return { code: "uncovered_months", months: capital.uncovered_months };
    case "no_yield":
      // Objetivo de renda: a classe toda fora (Renda Fixa sem renda por cota) vem com o aviso `class_blocked`/`excluded`.
      return entry.notices.some(isClassExcluded) ? { code: "class_excluded" } : { code: "no_yield" };
    default:
      return { code: reason };
  }
}

function goalEffectOf(effect: ServerGoalEffect | null): GoalEffect | null {
  if (!effect) return null;
  const { distance_before: before, distance_after: after, verdict } = effect;
  if (before === null || after === null || verdict === null) return null;
  return {
    distance_before: before,
    distance_after: after,
    verdict,
    turning_point: effect.turning_point,
    back_to_target_before: effect.back_to_target_before,
    back_to_target_after: effect.back_to_target_after,
    needs_selling_after: effect.needs_selling_after,
  };
}

function classesOf(effect: ServerGoalEffect | null): StrategyClassEffect[] {
  return (effect?.classes ?? []).map((c) => ({
    asset_class: c.asset_class,
    target_percent: c.target_percent,
    percent_before: c.percent_before,
    percent_after: c.percent_after,
    allocated: c.added,
  }));
}

/** Pela meta da carteira: as classes em que um aporte de hoje cai; no direcionado, as escolhidas. */
function receivingOf(entry: ServerStrategyEntry): AssetClass[] {
  if (entry.kind !== "balanced") return entry.classes.map((c) => c.asset_class);
  return entry.goal_effect_once.classes.filter((c) => c.added > 0.005).map((c) => c.asset_class);
}

function rangeOf(eta: ServerEta | null): EtaRange | null {
  return eta ? { pessimistic: eta.pessimistic, optimistic: eta.optimistic } : null;
}

function noteOf(required: ServerRequired | null): RequiredNote | null {
  return required ? { already_enough: required.today.already_enough, reason: required.today.reason } : null;
}

/** A renda depois do caminho é linha das metas de valor; na de renda, a conta é o próprio capital. */
function incomeAfter(path: ServerGoalEffect | null, income: boolean): Pick<StrategyEntry, "income_after" | "income_after_12m"> {
  if (income || !path) return { income_after: null, income_after_12m: null };
  return { income_after: path.income_after, income_after_12m: path.income_after_12m };
}

function headlineTimeOf(time: ServerHeadlineTime): HeadlineTime {
  return { months: time.months, date: time.date, from: time.from ?? null, to: time.to ?? null };
}

/** Valor e Tempo do caminho; sem `headline` (servidor antigo ou caminho que não serve ao objetivo), `null`. */
export function headlineOf(headline: ServerHeadline | null | undefined): StrategyHeadline | null {
  if (!headline) return null;
  return {
    basis: headline.basis,
    capital: headline.capital ?? null,
    monthly: headline.monthly,
    time: headline.time ? { today: headlineTimeOf(headline.time.today), nominal: headlineTimeOf(headline.time.nominal) } : null,
    received: headline.received ?? null,
    contributed: headline.contributed ?? null,
    deadline_monthly: headline.deadline_monthly ?? null,
  };
}

/**
 * A manchete da cesta leva junto quem ela supõe comprar (C2 da revisão do
 * designer): o Valor e o Tempo da cesta contam com membros fora da carteira,
 * e a faixa e o Aportar dizem quantos, embaixo dos dois números.
 */
function withBasket(headline: StrategyHeadline | null, params: StrategyParams, basket: BasketClassMembers[] | null): StrategyHeadline | null {
  if (!headline || params.kind !== "basket" || !basket) return headline;
  const members = basket.reduce((sum, b) => sum + b.members, 0);
  const outside = basket.reduce((sum, b) => sum + b.outside, 0);
  return { ...headline, basket: { members, outside, classes: params.classes } };
}

function entryOf(entry: ServerStrategyEntry, data: ServerStrategies, noTargets: boolean): StrategyEntry {
  const income = data.objective.kind === "monthly_income";
  const path = entry.goal_effect_path;
  const params = paramsOfEntry(entry);
  const basket = entry.kind === "basket" ? basketMembersOf(entry.basket) : null;
  return {
    id: strategyId(entry),
    params,
    // Com as classes pedidas na consulta o servidor marca a cesta `custom`; na tela, "sob medida" é só o direcionado montado.
    custom: entry.custom && entry.kind !== "basket",
    receiving_classes: receivingOf(entry),
    gap: gapOf(entry.capital, entry, noTargets),
    net_yield_percent: entry.net_yield_percent,
    net_yield_12m_percent: entry.net_yield_12m_percent,
    capital: entry.capital.capital,
    capital_12m: entry.capital.capital_12m,
    capital_other_mode: entry.capital_other_mode?.capital ?? null,
    capital_other_mode_12m: entry.capital_other_mode?.capital_12m ?? null,
    gap_other_mode: entry.capital_other_mode ? gapOf(entry.capital_other_mode, entry, noTargets) : null,
    eta: entry.eta?.base ?? null,
    eta_12m: entry.eta_12m?.base ?? null,
    eta_range: rangeOf(entry.eta),
    required_contribution: entry.required_contribution?.today.amount ?? null,
    required_contribution_12m: entry.required_contribution_12m?.today.amount ?? null,
    required_note: noteOf(entry.required_contribution),
    goal_effect_once: goalEffectOf(entry.goal_effect_once),
    goal_effect_path: goalEffectOf(path),
    classes_once: classesOf(entry.goal_effect_once),
    classes_path: classesOf(path),
    ...incomeAfter(path, income),
    largest_asset_after: path?.largest_asset_after
      ? { symbol: path.largest_asset_after.symbol, percent: path.largest_asset_after.percent, limit_percent: path.max_asset_percent }
      : null,
    top3_income_percent_after: path?.top_payers_percent_after ?? null,
    months_after: income && path ? path.months_after : null,
    curve: entry.curve,
    basket,
    headline: withBasket(headlineOf(entry.headline), params, basket),
  };
}

/** O número que a frase da marca cita, conforme a marca. */
function markValue(mark: ServerMark): number | null {
  switch (mark.code) {
    // O servidor manda o corte negativo (−47,06); a frase já diz "abaixo".
    case "cut":
      return mark.percent === null ? null : Math.abs(mark.percent);
    case "grew":
      return mark.percent;
    case "short_history":
      return mark.years;
    case "amortization_excluded":
      return mark.amount;
    default:
      return null;
  }
}

export function markOf(mark: ServerMark): YieldMark {
  const value = markValue(mark);
  return value === null ? { code: mark.code as YieldMarkCode } : { code: mark.code as YieldMarkCode, value };
}

function buyOf(asset: ServerAssetYield, ids: readonly string[]): StrategyBuy {
  return {
    symbol: asset.symbol,
    asset_class: asset.asset_class,
    paths: asset.in_strategies.map((i) => ids[i]).filter((id): id is string => id !== undefined),
    windows: asset.windows,
    average: asset.average_gross,
    average_years: asset.years,
    yield_percent: asset.yield_percent,
    yield_12m_percent: asset.yield_12m_percent,
    marks: asset.marks.map(markOf),
    payer: asset.payer ?? null,
  };
}

function symbolsWith(assets: readonly ServerAssetYield[], code: string): string[] {
  return assets.filter((a) => a.marks.some((m) => m.code === code)).map((a) => a.symbol);
}

function addMonths(month: string, count: number): string {
  const [y, m] = month.split("-").map(Number) as [number, number];
  const total = y * 12 + (m - 1) + count;
  return `${Math.floor(total / 12)}-${String((total % 12) + 1).padStart(2, "0")}`;
}

/** A linha do "E se" com a chave do caminho no lugar do índice. */
function sensitivityOf(row: ServerSensitivityRow, ids: readonly string[]): StrategySensitivityRow {
  const { path, ...rest } = row;
  return { ...rest, path_id: path === null ? null : (ids[path] ?? null) };
}

/** A medida de hoje no modo do objetivo: o menor mês ou a média por mês (renda), ou o valor de partida. */
function measureOf(data: ServerStrategies, startValue: number): number {
  const { objective, capacity } = data;
  if (objective.kind !== "monthly_income") return startValue;
  if (!capacity) return 0;
  return objective.income_mode === "floor" ? capacity.floor : capacity.monthly;
}

/** Os avisos de premissa da página, um por condição. */
function noticesOf(data: ServerStrategies, income: boolean): StrategyNotice[] {
  const notices: StrategyNotice[] = [];
  if (income && !data.capacity) notices.push({ code: "no_estimate" });
  if (diverges(data, income)) notices.push({ code: "bases_diverge" });
  const stopped = symbolsWith(data.assets, "stopped");
  if (stopped.length > 0) notices.push({ code: "stopped", symbols: stopped });
  const pending = symbolsWith(data.assets, "history_pending");
  if (pending.length > 0) notices.push({ code: "history_pending", symbols: pending });
  const never = symbolsWith(data.assets, "never_paid");
  if (never.length > 0) notices.push({ code: "never_paid", symbols: never });
  const young = symbolsWith(data.assets, "insufficient_history");
  if (young.length > 0) notices.push({ code: "insufficient_history", symbols: young });
  return notices;
}

function diverges(data: ServerStrategies, income: boolean): boolean {
  return income && ((data.capacity?.bases_diverge ?? false) || data.strategies.some((e) => e.bases_diverge));
}

/**
 * A ordem da tela (telas-f2-h § 1.1): a cesta depois dos direcionados e antes
 * do sob medida; o servidor a manda no fim.
 */
function screenOrder(entries: StrategyEntry[]): StrategyEntry[] {
  const basket = entries.filter((e) => e.params.kind === "basket");
  const rest = entries.filter((e) => e.params.kind !== "basket");
  const firstCustom = rest.findIndex((e) => e.custom);
  const at = firstCustom === -1 ? rest.length : firstCustom;
  return [...rest.slice(0, at), ...basket, ...rest.slice(at)];
}

/** A resposta do servidor na forma da tela. */
export function fromServer(data: ServerStrategies): StrategiesResponse {
  const { objective, capacity } = data;
  const income = objective.kind === "monthly_income";
  const noTargets = data.distance_now === null;
  const strategies = data.strategies.map((entry) => entryOf(entry, data, noTargets));
  const ids = strategies.map((e) => e.id);
  const startValue = typeof data.assumptions.starting_value === "number" ? data.assumptions.starting_value : 0;
  const measure = measureOf(data, startValue);
  const missing = income ? (capacity?.missing ?? objective.target) : Math.max(0, objective.target - startValue);
  // Na meta pela base do título: a média de até 5 anos (renda) ou o valor de hoje. O
  // `achieved` do objetivo é outra coisa: na renda, o recebido nos 12 meses fechados.
  const reached = missing <= 0 && (!income || capacity !== null);

  const month = data.today.slice(0, 7);
  return {
    objective_id: objective.id,
    kind: objective.kind,
    income_mode: objective.income_mode,
    asset_class: objective.asset_class,
    target: objective.target,
    deadline: data.deadline,
    saved_deadline: data.saved_deadline,
    deadline_source: data.deadline_source,
    deadline_passed: data.deadline_passed,
    monthly_contribution: data.amount,
    missing,
    missing_12m: income ? (capacity?.missing_12m ?? null) : null,
    reached,
    surplus: reached ? Math.round((measure - objective.target) * 100) / 100 : null,
    reached_received: objective.achieved,
    received: income ? (data.received ?? null) : null,
    received_eta: income ? (data.received_eta ?? null) : null,
    goal_distance: data.distance_now,
    bases_diverge: diverges(data, income),
    chosen: paramsOf(data.chosen),
    months_today: income ? (capacity?.months ?? null) : null,
    strategies: screenOrder(strategies),
    buys: data.assets.map((asset) => buyOf(asset, ids)),
    sensitivity: data.sensitivity.map((row) => sensitivityOf(row, ids)),
    notices: noticesOf(data, income),
    sources: {
      as_of: (data.sources.quotes_updated_at ?? data.today).slice(0, 10),
      windows_from: addMonths(month, -60),
      windows_to: month,
      tax_year: data.sources.tax_rule_year,
    },
  };
}
