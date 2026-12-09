import type { CandidatePayer } from "../api/basketTypes";
import type { IncomeMode, ObjectiveKind, Projection, ReceivedEta } from "../api/objectivesTypes";
import type {
  BasketClassMembers,
  EtaPair,
  EtaRange,
  RequiredNote,
  GoalEffect,
  StrategiesResponse,
  StrategyBuy,
  StrategyClassEffect,
  StrategyClassShare,
  StrategyEntry,
  StrategyGap,
  StrategyHeadline,
  StrategyNotice,
  StrategyParams,
  StrategySensitivityRow,
  YieldMark,
} from "../api/strategyTypes";
import type { AssetClass } from "../api/types";
import { ASSET_CLASSES } from "../api/types";
import { strategyId } from "../api/strategyAdapter";

/*
 * Um motor de estratégias de brinquedo para os testes e a demonstração: as
 * fórmulas da proposta (§§ 3.2, 3.3, 4.0–4.4) numa versão curta, sobre uma
 * carteira FICTÍCIA dada na entrada. Não é o oráculo do servidor (que é da
 * frente C-back, com o motor de verdade); serve para a tela ter números
 * coerentes entre si: o capital fecha a meta, a distância sai da mesma
 * fórmula, trocar o prazo ou o sob medida muda a conta.
 */

export type FakeAsset = {
  symbol: string;
  name: string;
  value: number;
  price: number;
  /** As cinco janelas por cota, da mais nova à mais velha (`null` = sem dado). */
  windows: Array<number | null>;
  marks?: YieldMark[];
};

export type FakeClass = {
  asset_class: AssetClass;
  value: number;
  target_percent: number;
  /** Rendimento líquido do dinheiro novo, % ao ano: média de até 5 anos e 12 meses (`null`: não paga). */
  yield: number | null;
  yield12: number | null;
  /** Peso de cada mês do calendário no que a classe paga (12 valores que somam 1). */
  calendar: number[];
  assets: FakeAsset[];
};

export type FakeObjective = {
  id: string;
  kind: ObjectiveKind;
  income_mode: IncomeMode | null;
  asset_class: AssetClass | null;
  target: number;
  monthly_contribution: number;
  /** Rentabilidade real da premissa, % ao ano (patrimônio e classe). */
  real_return: number;
  inflation: number;
  saved_deadline: string | null;
  /**
   * Renda: a média recebida nos 12 meses fechados (o que marca o objetivo como
   * alcançado). Ausente, o recebido acompanha a média de até 5 anos.
   */
  received?: number | null;
  /** Quando o recebido chega à meta só com os ativos de hoje (o servidor calcula; aqui vem pronto). */
  received_eta?: ReceivedEta | null;
};

export type FakeModel = {
  classes: FakeClass[];
  objective: FakeObjective;
  maxAssetPercent: number | null;
  chosen: StrategyParams | null;
  /** O mês de hoje (`AAAA-MM`) e o dia dos preços. */
  month: string;
  asOf: string;
  /**
   * A cesta pelos seus critérios (frente H): os membros por classe. Ausente, o
   * quadro não tem a linha da cesta (os testes da fase 1 seguem como eram).
   */
  basket?: BasketClassMembers[] | null;
};

/** `basket`: as classes da cesta pedidas na consulta; sem elas, as da cesta do modelo, pela proporção das metas. */
export type FakeQuery = { deadline: string | null; mix: StrategyClassShare[] | null; basket?: StrategyClassShare[] | null };

const MAX_MONTHS = 1200;
const MAX_CAPITAL = 1e9;
const cents = (v: number) => Math.round(v * 100) / 100;
const pp = (v: number) => Math.round(v * 100) / 100;

export const MONTHLY = Array.from({ length: 12 }, () => 1 / 12);
export const QUARTERLY = [0, 0, 1 / 4, 0, 0, 1 / 4, 0, 0, 1 / 4, 0, 0, 1 / 4];
export const STOCKS_CALENDAR = [0, 0.05, 0.25, 0.05, 0.15, 0.05, 0.05, 0.2, 0.05, 0, 0.1, 0.05];

/** Meses entre dois `AAAA-MM` (de `from` até `to`). */
export function monthsBetween(from: string, to: string): number {
  const [fy, fm] = from.split("-").map(Number) as [number, number];
  const [ty, tm] = to.split("-").map(Number) as [number, number];
  return (ty - fy) * 12 + (tm - fm);
}

export function addMonths(month: string, count: number): string {
  const [y, m] = month.split("-").map(Number) as [number, number];
  const total = y * 12 + (m - 1) + count;
  return `${Math.floor(total / 12)}-${String((total % 12) + 1).padStart(2, "0")}`;
}

function eta(month: string, months: number | null, state: Projection["state"] = "eta"): Projection {
  if (state !== "eta" || months === null) return { state, months: null, month: null, ceiling: null };
  if (months <= 0) return { state: "reached", months: null, month: null, ceiling: null };
  return { state: "eta", months, month: addMonths(month, months), ceiling: null };
}

type Values = Map<AssetClass, number>;

function weights(classes: readonly FakeClass[]): Map<AssetClass, number> {
  const total = classes.reduce((s, c) => s + c.target_percent, 0);
  return new Map(classes.map((c) => [c.asset_class, total > 0 ? c.target_percent / total : 0]));
}

/** `½·Σ|fatia − meta|`, em p.p. (proposta § 4.4). */
export function distance(values: Values, targets: Map<AssetClass, number>): number {
  const total = [...values.values()].reduce((s, v) => s + v, 0);
  if (total <= 0) return 0;
  let sum = 0;
  for (const [c, t] of targets) sum += Math.abs((values.get(c) ?? 0) / total - t);
  for (const [c, v] of values) if (!targets.has(c)) sum += v / total;
  return pp((sum / 2) * 100);
}

/** O aporte de volta à meta: quanto nas outras classes traz de volta quem está acima. */
function backToTarget(values: Values, targets: Map<AssetClass, number>): { amount: number; sale: AssetClass[] } {
  const total = [...values.values()].reduce((s, v) => s + v, 0);
  let amount = 0;
  const sale: AssetClass[] = [];
  for (const [c, v] of values) {
    const t = targets.get(c) ?? 0;
    if (t <= 0) {
      if (v > 0.005) sale.push(c);
      continue;
    }
    amount = Math.max(amount, v / t - total);
  }
  return { amount: cents(Math.max(0, amount)), sale };
}

/**
 * Quem pode receber pela meta: a classe com ativo e, no objetivo de renda, só
 * a que paga proventos (o servidor tira quem não paga do motor, `paying_only`).
 */
function receives(model: FakeModel, c: FakeClass): boolean {
  return c.assets.length > 0 && (model.objective.kind !== "monthly_income" || Boolean(c.yield));
}

/** Onde o motor poria `x` pela meta: proporcional ao que falta em cada classe que pode receber (§ 4.1). */
function balancedAllocation(model: FakeModel, x: number): Values {
  const targets = weights(model.classes);
  const total = model.classes.reduce((s, c) => s + c.value, 0) + x;
  const deficits = model.classes
    .filter((c) => receives(model, c))
    .map((c) => ({ c: c.asset_class, d: Math.max(0, (targets.get(c.asset_class) ?? 0) * total - c.value) }));
  const sum = deficits.reduce((s, d) => s + d.d, 0);
  return new Map(deficits.map((d) => [d.c, sum > 0 ? (x * d.d) / sum : 0]));
}

function allocation(model: FakeModel, params: StrategyParams, x: number): Values {
  if (params.kind === "balanced") return balancedAllocation(model, x);
  return new Map(params.classes.map((c) => [c.asset_class, (x * c.share) / 100]));
}

const classOf = (model: FakeModel, c: AssetClass) => model.classes.find((k) => k.asset_class === c);

function addedIncome(model: FakeModel, alloc: Values, twelve: boolean): number {
  let sum = 0;
  for (const [c, v] of alloc) {
    const k = classOf(model, c);
    const y = (twelve ? k?.yield12 : k?.yield) ?? 0;
    sum += (v * y) / 100 / 12;
  }
  return sum;
}

function monthsOf(model: FakeModel, alloc: Values | null, twelve: boolean): number[] {
  return Array.from({ length: 12 }, (_, k) =>
    cents(
      model.classes.reduce((sum, c) => {
        const y = (twelve ? c.yield12 : c.yield) ?? 0;
        const value = c.value + (alloc?.get(c.asset_class) ?? 0);
        return sum + value * (y / 100) * (c.calendar[k] ?? 0);
      }, 0),
    ),
  );
}

const startIncome = (model: FakeModel, twelve: boolean) =>
  model.classes.reduce((s, c) => s + (c.value * (((twelve ? c.yield12 : c.yield) ?? 0) / 100)) / 12, 0);

/**
 * O menor centavo `x` em que `reaches(x)` vale (dobra e bissecção em
 * centavos inteiros, como o servidor e o `/need`); `null` acima de R$ 10^9.
 */
function search(reaches: (x: number) => boolean): number | null {
  if (reaches(0)) return 0;
  let hi = 10_000;
  while (!reaches(hi / 100)) {
    hi *= 2;
    if (hi / 100 > MAX_CAPITAL) return null;
  }
  let lo = 0;
  while (hi - lo > 1) {
    const mid = Math.floor((lo + hi) / 2);
    if (reaches(mid / 100)) hi = mid;
    else lo = mid;
  }
  return hi / 100;
}

type Path = { params: StrategyParams; id: string; custom: boolean };

/** As classes da cesta do modelo, pela proporção das metas (iguais sem meta); a última fecha os 100. */
export function defaultBasketShares(model: FakeModel): StrategyClassShare[] {
  const classes = (model.basket ?? []).map((b) => b.asset_class);
  const targets = classes.map((c) => classOf(model, c)?.target_percent ?? 0);
  const sum = targets.reduce((s, t) => s + t, 0);
  const shares = classes.map((c, i) => ({ asset_class: c, share: Math.round((sum > 0 ? (targets[i] ?? 0) / sum : 1 / classes.length) * 10000) / 100 }));
  const last = shares.at(-1);
  if (last) last.share = Math.round((100 - shares.slice(0, -1).reduce((s, x) => s + x.share, 0)) * 100) / 100;
  return shares;
}

function paths(model: FakeModel, mix: StrategyClassShare[] | null, basket: StrategyClassShare[] | null = null): Path[] {
  const order = ASSET_CLASSES.filter((c) => model.classes.some((k) => k.asset_class === c && (k.value > 0 || k.target_percent > 0)));
  const list: Path[] = [{ params: { kind: "balanced" }, id: "balanced", custom: false }];
  for (const c of order) list.push({ params: { kind: "directed", classes: [{ asset_class: c, share: 100 }] }, id: `directed:${c}`, custom: false });
  // A cesta depois dos direcionados e antes do sob medida (telas-f2-h § 1.1).
  if (model.basket) list.push({ params: { kind: "basket", classes: basket && basket.length > 0 ? basket : defaultBasketShares(model) }, id: "basket", custom: false });
  if (mix && mix.length > 1) list.push({ params: { kind: "directed", classes: mix }, id: strategyId({ kind: "directed", classes: mix, custom: true }), custom: true });
  return list;
}

/** A medida de hoje no modo da renda: a média por mês ou o menor mês. */
function startMeasure(model: FakeModel, mode: IncomeMode, twelve: boolean): number {
  return mode === "floor" ? Math.min(...monthsOf(model, null, twelve)) : startIncome(model, twelve);
}

/**
 * Objetivo de renda: o caminho que só compraria quem não paga proventos fica
 * fora, coberta a meta ou não (o servidor responde `no_yield` antes de olhar
 * a meta; o direcionado a uma classe traz o aviso `class_blocked`/`excluded`).
 */
function payerGap(model: FakeModel, params: StrategyParams): StrategyGap | null {
  if (model.objective.kind !== "monthly_income" || params.kind === "balanced") return null;
  if (params.classes.some((c) => classOf(model, c.asset_class)?.yield)) return null;
  return params.kind === "directed" ? { code: "class_excluded" } : { code: "no_yield" };
}

/**
 * O que impede o caminho de fechar num modo (a linha fica, com o motivo). A
 * meta já paga nesse modo fecha em todo caminho de renda; o que só compraria
 * quem não paga continua fora.
 */
function gapIn(model: FakeModel, params: StrategyParams, hasTargets: boolean, mode: IncomeMode): StrategyGap | null {
  const income = model.objective.kind === "monthly_income";
  if (income && startMeasure(model, mode, false) >= model.objective.target - 0.005) return payerGap(model, params);
  const gap = gapOf(model, params, hasTargets);
  if (gap || !income || mode !== "floor") return gap;
  const uncovered = uncoveredMonths(model, params);
  return uncovered.length > 0 ? { code: "uncovered_months", months: uncovered } : null;
}

/** O que impede o caminho de fechar (a linha fica, com o motivo). */
function gapOf(model: FakeModel, params: StrategyParams, hasTargets: boolean): StrategyGap | null {
  if (params.kind === "balanced") return hasTargets ? null : { code: "no_targets" };
  if (model.objective.kind === "class_value" && !params.classes.some((c) => c.asset_class === model.objective.asset_class)) {
    return { code: "not_this_objective" };
  }
  if (params.kind === "basket" && params.classes.every((c) => (model.basket?.find((b) => b.asset_class === c.asset_class)?.members ?? 0) === 0)) {
    return { code: "no_members" };
  }
  const classes = params.classes.map((c) => classOf(model, c.asset_class));
  const unpaid = payerGap(model, params);
  if (unpaid) return unpaid;
  if (classes.every((k) => !k || k.assets.length === 0)) return { code: "no_assets" };
  return null;
}

/** Simula a medida do objetivo mês a mês com o aporte `contribution` e devolve quando chega e a curva. */
function simulate(
  model: FakeModel,
  pathYield: number,
  contribution: number,
  twelve: boolean,
  limit = MAX_MONTHS,
  shift = 0,
  share = 1,
): { today: number | null; nominal: number | null; curve: number[] } {
  const o = model.objective;
  const pi = o.inflation / 100;
  const income = o.kind === "monthly_income";
  const startValue =
    o.kind === "class_value" ? (classOf(model, o.asset_class as AssetClass)?.value ?? 0) : model.classes.reduce((s, c) => s + c.value, 0);
  // Meta todo mês: a conta anda pelo menor mês, na proporção dele para a média de hoje (o brinquedo
  // supõe que o dinheiro novo segue o formato do ano da carteira). Na média, a proporção é 1.
  let average = income ? startIncome(model, twelve) : 0;
  const lowest = income && o.income_mode === "floor" ? Math.min(...monthsOf(model, null, twelve)) : average;
  const ratio = average > 0 ? lowest / average : 1;
  let measure = income ? average * ratio : startValue;
  // O cenário: na renda, o crescimento dos proventos ± a amplitude; no valor, a rentabilidade.
  const r = (1 + (o.real_return + shift) / 100) ** (1 / 12) - 1;
  const growth = (1 + shift / 100) ** (1 / 12) - 1;
  const curve = [measure];
  let today: number | null = measure >= o.target ? 0 : null;
  let nominal: number | null = today;
  for (let m = 1; m <= limit; m += 1) {
    if (income) {
      average = average * (1 + growth) + ((contribution + average) * pathYield) / 100 / 12;
      measure = average * ratio;
    } else measure = measure * (1 + r) + contribution * share;
    curve.push(measure);
    if (today === null && measure >= o.target) today = m;
    if (nominal === null && measure >= o.target / (1 + pi) ** (m / 12)) nominal = m;
    if (today !== null && nominal !== null && m > today + 12) break;
  }
  return { today, nominal, curve };
}

function etaPair(model: FakeModel, run: { today: number | null; nominal: number | null }): EtaPair {
  return {
    today: run.today === null ? eta(model.month, null, "unreachable") : eta(model.month, run.today),
    nominal: run.nominal === null ? eta(model.month, null, "unreachable") : eta(model.month, run.nominal),
  };
}

/** A amplitude dos cenários pessimista e otimista, em pontos ao ano (o padrão do servidor). */
const SPREAD = 2;

function rangeOf(model: FakeModel, pathYield: number, twelve: boolean, share = 1): EtaRange {
  const contribution = model.objective.monthly_contribution;
  return {
    pessimistic: etaPair(model, simulate(model, pathYield, contribution, twelve, MAX_MONTHS, -SPREAD, share)),
    optimistic: etaPair(model, simulate(model, pathYield, contribution, twelve, MAX_MONTHS, SPREAD, share)),
  };
}

/** O que acompanha o aporte para o prazo: se o de hoje já basta, ou o motivo de não haver conta. */
function noteOf(model: FakeModel, required: number | null): RequiredNote {
  if (required === null) return { already_enough: false, reason: "out_of_reach" };
  return { already_enough: required <= model.objective.monthly_contribution, reason: null };
}

/** O aporte por mês que faz a meta chegar até o prazo (reais de hoje, base). */
function requiredContribution(model: FakeModel, pathYield: number, months: number, twelve: boolean, share = 1): number | null {
  if (months <= 0) return null;
  const reaches = (c: number) => {
    const run = simulate(model, pathYield, c, twelve, months, 0, share);
    return run.today !== null && run.today <= months;
  };
  return search(reaches);
}

function classEffects(model: FakeModel, alloc: Values): StrategyClassEffect[] {
  const targets = weights(model.classes);
  const before = model.classes.reduce((s, c) => s + c.value, 0);
  const added = [...alloc.values()].reduce((s, v) => s + v, 0);
  return model.classes
    .filter((c) => c.value > 0 || c.target_percent > 0)
    .map((c) => ({
      asset_class: c.asset_class,
      target_percent: pp((targets.get(c.asset_class) ?? 0) * 100),
      percent_before: before > 0 ? pp((c.value / before) * 100) : 0,
      percent_after: before + added > 0 ? pp(((c.value + (alloc.get(c.asset_class) ?? 0)) / (before + added)) * 100) : 0,
      allocated: cents(alloc.get(c.asset_class) ?? 0),
    }));
}

function goalEffect(model: FakeModel, params: StrategyParams, alloc: Values): GoalEffect {
  const targets = weights(model.classes);
  const values: Values = new Map(model.classes.map((c) => [c.asset_class, c.value]));
  const after: Values = new Map(model.classes.map((c) => [c.asset_class, c.value + (alloc.get(c.asset_class) ?? 0)]));
  const dBefore = distance(values, targets);
  const dAfter = distance(after, targets);
  const diff = dAfter - dBefore;
  let turning: number | null = null;
  const [only] = params.kind === "directed" ? params.classes : [];
  if (params.kind === "directed" && params.classes.length === 1 && only) {
    const total = model.classes.reduce((s, c) => s + c.value, 0);
    const t = targets.get(only.asset_class) ?? 0;
    const v = classOf(model, only.asset_class)?.value ?? 0;
    if (t > 0 && t < 1 && v < t * total) turning = cents((t * total - v) / (1 - t));
  }
  const backBefore = backToTarget(values, targets);
  const backAfter = backToTarget(after, targets);
  return {
    distance_before: dBefore,
    distance_after: dAfter,
    verdict: Math.abs(diff) < 0.05 ? "unchanged" : diff < 0 ? "closer" : "farther",
    turning_point: turning,
    back_to_target_before: backBefore.amount,
    back_to_target_after: backAfter.amount,
    needs_selling_after: backAfter.sale,
  };
}

function largestAsset(model: FakeModel, alloc: Values): { symbol: string; percent: number } | null {
  const total = model.classes.reduce((s, c) => s + c.value, 0) + [...alloc.values()].reduce((s, v) => s + v, 0);
  let best: { symbol: string; percent: number } | null = null;
  for (const c of model.classes) {
    const share = c.assets.length > 0 ? (alloc.get(c.asset_class) ?? 0) / c.assets.length : 0;
    for (const a of c.assets) {
      const percent = total > 0 ? pp(((a.value + share) / total) * 100) : 0;
      if (!best || percent > best.percent) best = { symbol: a.symbol, percent };
    }
  }
  return best;
}

function top3Income(model: FakeModel, alloc: Values): number | null {
  const incomes: number[] = [];
  for (const c of model.classes) {
    if (!c.yield) continue;
    const share = c.assets.length > 0 ? (alloc.get(c.asset_class) ?? 0) / c.assets.length : 0;
    for (const a of c.assets) incomes.push((a.value + share) * c.yield);
  }
  const total = incomes.reduce((s, v) => s + v, 0);
  if (total <= 0) return null;
  const top = [...incomes].sort((a, b) => b - a).slice(0, 3);
  return Math.round((top.reduce((s, v) => s + v, 0) / total) * 100);
}

/**
 * O capital à vista que fecha a meta. Patrimônio: o que falta, igual em todo
 * caminho (a conta usa a rentabilidade da premissa). Valor numa classe: o
 * menor capital cuja divisão pelo caminho leva a classe à meta (o servidor
 * busca igual, `capital_for_value`): pela meta da carteira, só a parte que
 * cai na classe conta.
 */
function capitalFor(model: FakeModel, params: StrategyParams, mode: IncomeMode, twelve: boolean): number | null {
  const o = model.objective;
  if (o.kind === "class_value") {
    const start = startValue(model);
    const target = o.asset_class as AssetClass;
    return search((x) => start + (allocation(model, params, x).get(target) ?? 0) >= o.target - 0.005);
  }
  if (o.kind !== "monthly_income") return cents(Math.max(0, o.target - startValue(model)));
  const start = startIncome(model, twelve);
  if (mode === "average") return search((x) => start + addedIncome(model, allocation(model, params, x), twelve) >= o.target - 0.005);
  return search((x) => Math.min(...monthsOf(model, allocation(model, params, x), twelve)) >= o.target - 0.005);
}

function startValue(model: FakeModel): number {
  const o = model.objective;
  if (o.kind === "class_value") return classOf(model, o.asset_class as AssetClass)?.value ?? 0;
  return model.classes.reduce((s, c) => s + c.value, 0);
}

function uncoveredMonths(model: FakeModel, params: StrategyParams): number[] {
  const today = monthsOf(model, null, false);
  const receiving =
    params.kind === "balanced"
      ? model.classes.filter((c) => receives(model, c))
      : params.classes.map((p) => classOf(model, p.asset_class)).filter((c): c is FakeClass => c !== undefined);
  return today
    .map((v, k) => ({ v, k }))
    .filter(({ v, k }) => v < model.objective.target && receiving.every((c) => !c.yield || (c.calendar[k] ?? 0) === 0))
    .map(({ k }) => k + 1);
}

function entryOf(model: FakeModel, path: Path, months: number | null, hasTargets: boolean): StrategyEntry {
  const o = model.objective;
  const income = o.kind === "monthly_income";
  const mode: IncomeMode = o.income_mode ?? "average";
  const other: IncomeMode = mode === "average" ? "floor" : "average";
  const gap = gapIn(model, path.params, hasTargets, mode);
  const gapOther = income ? gapIn(model, path.params, hasTargets, other) : null;
  const once = allocation(model, path.params, o.monthly_contribution);
  const capital = gap ? null : capitalFor(model, path.params, mode, false);
  const capital12 = gap ? null : capitalFor(model, path.params, mode, true);
  const otherCapital = gapOther || !income ? null : capitalFor(model, path.params, other, false);
  const otherCapital12 = gapOther || !income ? null : capitalFor(model, path.params, other, true);
  // Capital zero (a meta já paga) não tem caminho: o servidor manda o efeito do caminho `null`.
  const pathAlloc = capital ? allocation(model, path.params, capital) : null;
  const yieldOf = (twelve: boolean) => {
    if (gap?.code === "no_targets" || gap?.code === "no_assets") return null;
    const probe = allocation(model, path.params, capital && capital > 0 ? capital : 1000);
    const total = [...probe.values()].reduce((s, v) => s + v, 0);
    return total > 0 ? pp((addedIncome(model, probe, twelve) * 12 * 100) / total) : 0;
  };
  const y = yieldOf(false);
  const y12 = yieldOf(true);
  const share = shareOf(model, path.params);
  const run = gap ? null : simulate(model, y ?? 0, o.monthly_contribution, false, MAX_MONTHS, 0, share);
  const run12 = gap ? null : simulate(model, y12 ?? 0, o.monthly_contribution, true, MAX_MONTHS, 0, share);
  const required = gap || months === null ? null : requiredContribution(model, y ?? 0, months, false, share);
  const range = run ? rangeOf(model, y ?? 0, false, share) : null;
  const curveRun = run ?? simulate(model, 0, o.monthly_contribution, false, 120);
  const basket =
    path.params.kind === "basket"
      ? path.params.classes.map((c) => model.basket?.find((b) => b.asset_class === c.asset_class) ?? { asset_class: c.asset_class, members: 0, outside: 0, total: 0 })
      : null;
  const step = Math.max(1, Math.ceil(curveRun.curve.length / 120));
  const curve = curveRun.curve
    .map((v, m) => ({ months: m, month: addMonths(model.month, m), base_today: cents(v), base: cents(v * (1 + o.inflation / 100) ** (m / 12)) }))
    .filter((_, m) => m % step === 0 || m === curveRun.curve.length - 1);
  return {
    id: path.id,
    params: path.params,
    custom: path.custom,
    receiving_classes:
      path.params.kind === "balanced" ? [...once.entries()].filter(([, v]) => v > 0.005).map(([c]) => c) : path.params.classes.map((c) => c.asset_class),
    gap,
    net_yield_percent: income ? y : null,
    net_yield_12m_percent: income ? y12 : null,
    capital,
    capital_12m: capital12,
    capital_other_mode: otherCapital,
    capital_other_mode_12m: otherCapital12,
    gap_other_mode: gapOther,
    eta: run ? etaPair(model, run) : null,
    eta_12m: run12 ? etaPair(model, run12) : null,
    eta_range: range,
    required_contribution: required,
    required_contribution_12m: gap || months === null ? null : requiredContribution(model, y12 ?? 0, months, true, share),
    required_note: gap || months === null ? null : noteOf(model, required),
    goal_effect_once: hasTargets && gap?.code !== "no_assets" ? goalEffect(model, path.params, once) : null,
    goal_effect_path: hasTargets && pathAlloc ? goalEffect(model, path.params, pathAlloc) : null,
    classes_once: classEffects(model, once),
    classes_path: pathAlloc ? classEffects(model, pathAlloc) : [],
    income_after: !income && pathAlloc ? cents(startIncome(model, false) + addedIncome(model, pathAlloc, false)) : null,
    income_after_12m: !income && pathAlloc ? cents(startIncome(model, true) + addedIncome(model, pathAlloc, true)) : null,
    largest_asset_after: pathAlloc
      ? (() => {
          const found = largestAsset(model, pathAlloc);
          return found ? { ...found, limit_percent: model.maxAssetPercent } : null;
        })()
      : null,
    top3_income_percent_after: pathAlloc ? top3Income(model, pathAlloc) : null,
    months_after: income && pathAlloc ? monthsOf(model, pathAlloc, false) : null,
    curve,
    basket,
    headline: basketHeadline(headlineOf(model, { capital, run, range, required: months === null ? null : required }), path.params, basket),
  };
}

/** A manchete da cesta com quem ela supõe comprar (o adaptador monta igual a partir do `basket`). */
function basketHeadline(headline: StrategyHeadline, params: StrategyParams, basket: BasketClassMembers[] | null): StrategyHeadline {
  if (params.kind !== "basket" || !basket) return headline;
  const members = basket.reduce((sum, b) => sum + b.members, 0);
  const outside = basket.reduce((sum, b) => sum + b.outside, 0);
  return { ...headline, basket: { members, outside, classes: params.classes } };
}

/** Quanto do aporte chega à medida do objetivo: no valor numa classe, só a parte do caminho que cai nela. */
function shareOf(model: FakeModel, params: StrategyParams): number {
  const o = model.objective;
  if (o.kind !== "class_value" || o.monthly_contribution <= 0) return 1;
  return (allocation(model, params, o.monthly_contribution).get(o.asset_class as AssetClass) ?? 0) / o.monthly_contribution;
}

/** Uma leitura de quando chega, com a faixa do otimista ao pessimista. */
function headlineTime(model: FakeModel, months: number | null, optimistic: Projection | undefined, pessimistic: Projection | undefined) {
  if (months === null) return null;
  const at = (p: Projection | undefined) => (p?.state === "eta" ? p.month : null);
  return { months, date: addMonths(model.month, months), from: at(optimistic), to: at(pessimistic) };
}

type HeadlineParts = {
  capital: number | null;
  run: { today: number | null; nominal: number | null } | null;
  range: EtaRange | null;
  required: number | null;
};

/**
 * Valor e Tempo do caminho (`headline`). Na renda, o recebido (12 meses
 * fechados) chega à meta um ano depois da previsão, ou no `received_eta` do
 * modelo quando a previsão de hoje já cobre a meta. Uma aproximação do
 * brinquedo; o servidor anda o recebido pela curva (`received_reaches_along`).
 */
function headlineOf(model: FakeModel, parts: HeadlineParts): StrategyHeadline {
  const o = model.objective;
  const income = o.kind === "monthly_income";
  const today = headlineTime(model, parts.run?.today ?? null, parts.range?.optimistic.today, parts.range?.pessimistic.today);
  const nominal = headlineTime(model, parts.run?.nominal ?? null, parts.range?.optimistic.nominal, parts.range?.pessimistic.nominal);
  const time = today && nominal ? { today, nominal } : null;
  let basis: StrategyHeadline["basis"] = "value";
  if (income) basis = o.income_mode === "floor" ? "floor" : "average";
  return {
    basis,
    capital: parts.capital,
    monthly: o.monthly_contribution,
    time,
    received: income ? receivedOf(model, today?.months ?? null) : null,
    contributed: time ? cents(o.monthly_contribution * time.today.months) : null,
    deadline_monthly: parts.required,
  };
}

function receivedOf(model: FakeModel, forecast: number | null): { months: number; date: string } | null {
  const known = model.objective.received_eta?.month;
  const months = known ? monthsBetween(model.month, known) : null;
  if (months !== null && months > 0 && (forecast === null || forecast <= 0)) return { months, date: addMonths(model.month, months) };
  if (forecast === null) return null;
  const lagged = Math.max(1, forecast + 12);
  return { months: lagged, date: addMonths(model.month, lagged) };
}

const hasMark = (a: FakeAsset, code: YieldMark["code"]) => a.marks?.some((m) => m.code === code) ?? false;
const youngOrNever = (a: FakeAsset) => hasMark(a, "never_paid") || hasMark(a, "insufficient_history");

/** O rendimento de um ativo pela média (zero para quem parou ou nunca pagou; os 12 meses sem janela inteira). */
function averageYield(a: FakeAsset, average: number | null, head: number | null): number | null {
  if (hasMark(a, "stopped") || hasMark(a, "never_paid")) return 0;
  if (hasMark(a, "insufficient_history")) return head === null ? null : pp((head / a.price) * 100);
  return average === null ? null : pp((average / a.price) * 100);
}

/** O `payer` do servidor: parou, nunca pagou, paga há menos de um ano (paga) ou paga. */
function payerOf(a: FakeAsset): CandidatePayer {
  if (hasMark(a, "stopped")) return "stopped";
  if (hasMark(a, "never_paid")) return "never_paid";
  return hasMark(a, "insufficient_history") ? "young" : "pays";
}

function buyOf(a: FakeAsset, assetClass: AssetClass, ids: string[]): StrategyBuy {
  const full = youngOrNever(a) ? [] : a.windows.filter((w): w is number => w !== null);
  const average = full.length > 0 ? full.reduce((s, v) => s + v, 0) / full.length : null;
  const head = a.windows[0] ?? null;
  return {
    symbol: a.symbol,
    asset_class: assetClass,
    paths: ids,
    windows: a.windows,
    average: average === null ? null : cents(average),
    average_years: full.length,
    yield_percent: averageYield(a, average, head),
    yield_12m_percent: head === null ? null : pp((head / a.price) * 100),
    marks: a.marks ?? [],
    payer: payerOf(a),
  };
}

/** Não paga provento (`payer()` do servidor): parou ou nunca pagou. O que paga há menos de um ano paga. */
const notPaying = (a: FakeAsset) => hasMark(a, "stopped") || hasMark(a, "never_paid");

function buysOf(model: FakeModel, entries: StrategyEntry[]): StrategyBuy[] {
  const income = model.objective.kind === "monthly_income";
  const out: StrategyBuy[] = [];
  for (const c of model.classes) {
    const ids = entries.filter((e) => e.gap === null && e.receiving_classes.includes(c.asset_class)).map((e) => e.id);
    for (const a of c.assets) {
      // O servidor lista quem tem rendimento (quem nunca pagou e quem paga há menos de um ano também) e quem algum caminho compra.
      if (!youngOrNever(a) && (!c.yield || ids.length === 0)) continue;
      // Objetivo de renda: quem não paga provento sai dos caminhos (decisão do dono 3); continua listado, com zero.
      out.push(buyOf(a, c.asset_class, income && notPaying(a) ? [] : ids));
    }
  }
  return out;
}

function sensitivityOf(model: FakeModel, entries: StrategyEntry[], months: number | null): StrategySensitivityRow[] {
  const o = model.objective;
  if (o.kind === "monthly_income") {
    // Meta todo mês: o que falta no menor mês, levado à média na proporção de hoje (a mesma conta de `simulate`).
    const average = startIncome(model, false);
    const lowest = o.income_mode === "floor" ? Math.min(...monthsOf(model, null, false)) : average;
    const ratio = average > 0 ? lowest / average : 1;
    const missing = ratio > 0 ? Math.max(0, (o.target - lowest) / ratio) : 0;
    const rows: StrategySensitivityRow[] = [4, 6, 8, 10, 12].map((r) => ({ rate_percent: r, path_id: null, premise: false, capital: null, required_contribution: null, eta: null }));
    for (const e of entries) if (e.net_yield_percent && e.gap === null) rows.push({ rate_percent: e.net_yield_percent, path_id: e.id, premise: false, capital: null, required_contribution: null, eta: null });
    return rows
      .sort((a, b) => a.rate_percent - b.rate_percent)
      .map((row) => ({
        ...row,
        capital: cents((12 * missing) / (row.rate_percent / 100)),
        required_contribution: months === null ? null : requiredContribution(model, row.rate_percent, months, false),
        eta: etaPair(model, simulate(model, row.rate_percent, o.monthly_contribution, false)).today,
      }));
  }
  const rates = [0, 2, 4, 6, 8];
  if (!rates.includes(o.real_return)) rates.push(o.real_return);
  return rates
    .sort((a, b) => a - b)
    .map((rate) => {
      const variant = { ...model, objective: { ...o, real_return: rate } };
      return {
        rate_percent: rate,
        path_id: null,
        premise: rate === o.real_return,
        capital: null,
        required_contribution: months === null ? null : requiredContribution(variant, 0, months, false),
        eta: etaPair(variant, simulate(variant, 0, o.monthly_contribution, false)).today,
      };
    });
}

function sourceOf(asked: string | null, deadline: string | null): StrategiesResponse["deadline_source"] {
  if (asked) return "query";
  return deadline ? "saved" : null;
}

/** O `GET /objectives/{id}/strategies` do banco falso. */
export function buildStrategies(model: FakeModel, query: FakeQuery): StrategiesResponse {
  const o = model.objective;
  const income = o.kind === "monthly_income";
  const hasTargets = model.classes.some((c) => c.target_percent > 0);
  const deadline = query.deadline ?? o.saved_deadline;
  const left = deadline ? monthsBetween(model.month, deadline) : null;
  // O prazo guardado que já passou não tem conta (o servidor diz `deadline_passed`).
  const months = left !== null && left > 0 ? left : null;
  const entries = paths(model, query.mix, query.basket ?? null).map((p) => entryOf(model, p, months, hasTargets));
  const floor = o.income_mode === "floor";
  const today = income ? monthsOf(model, null, false) : null;
  const today12 = income ? monthsOf(model, null, true) : null;
  const measure = (list: number[] | null, twelve: boolean) => (floor && list ? Math.min(...list) : startIncome(model, twelve));
  const missing = income ? cents(Math.max(0, o.target - measure(today, false))) : cents(Math.max(0, o.target - startValue(model)));
  const missing12 = income ? cents(Math.max(0, o.target - measure(today12, true))) : null;
  const reached = missing <= 0;
  const received = o.received ?? null;
  const reachedReceived = income && received !== null ? received >= o.target : reached;
  const diverge = entries.some((e) => e.capital && e.capital_12m && Math.abs(e.capital_12m - e.capital) / e.capital > 0.1);
  const buys = buysOf(model, entries);
  const notices: StrategyNotice[] = [];
  if (income && diverge) notices.push({ code: "bases_diverge" });
  const stopped = buys.filter((b) => b.marks.some((m) => m.code === "stopped")).map((b) => b.symbol);
  if (stopped.length > 0) notices.push({ code: "stopped", symbols: stopped });
  for (const code of ["history_pending", "never_paid", "insufficient_history"] as const) {
    const symbols = buys.filter((b) => b.marks.some((m) => m.code === code)).map((b) => b.symbol);
    if (symbols.length > 0) notices.push({ code, symbols });
  }
  return {
    objective_id: o.id,
    kind: o.kind,
    income_mode: o.income_mode,
    asset_class: o.asset_class,
    target: o.target,
    deadline,
    saved_deadline: o.saved_deadline,
    deadline_source: sourceOf(query.deadline, deadline),
    deadline_passed: deadline !== null && months === null,
    monthly_contribution: o.monthly_contribution,
    missing,
    missing_12m: missing12,
    reached,
    surplus: reached ? cents((income ? measure(today, false) : startValue(model)) - o.target) : null,
    reached_received: reachedReceived,
    received: income ? received : null,
    received_eta: income ? (o.received_eta ?? null) : null,
    goal_distance: hasTargets ? distance(new Map(model.classes.map((c) => [c.asset_class, c.value])), weights(model.classes)) : null,
    bases_diverge: income && diverge,
    chosen: model.chosen,
    months_today: today,
    strategies: entries,
    buys,
    sensitivity: sensitivityOf(model, entries, months),
    notices,
    sources: { as_of: model.asOf, windows_from: addMonths(model.month, -60), windows_to: model.month, tax_year: 2026 },
  };
}

/** A carteira do exemplo do § 4.0 da proposta (FICTÍCIA): R$ 100 mil, meta de R$ 500 por mês. */
export function exampleModel(overrides: Partial<FakeObjective> = {}, chosen: StrategyParams | null = null): FakeModel {
  return {
    month: "2026-12",
    asOf: "2026-12-04",
    maxAssetPercent: 15,
    chosen,
    objective: {
      id: "g-1",
      kind: "monthly_income",
      income_mode: "average",
      asset_class: null,
      target: 500,
      monthly_contribution: 1500,
      real_return: 5.1,
      inflation: 3.5,
      saved_deadline: "2028-12",
      received: 402,
      ...overrides,
    },
    classes: [
      {
        asset_class: "br_stocks",
        value: 40_000,
        target_percent: 35,
        yield: 5.5,
        yield12: 6.0,
        calendar: STOCKS_CALENDAR,
        assets: [
          { symbol: "ITSA4", name: "Itaúsa", value: 16_000, price: 10, windows: [0.62, 0.58, 0.55, 0.52, 0.5], marks: [{ code: "rising" }] },
          { symbol: "BBSE3", name: "BB Seguridade", value: 16_000, price: 30, windows: [1.8, 1.7, 1.7, 1.6, 1.6] },
          { symbol: "XPTO3", name: "Empresa Fictícia", value: 8_000, price: 10, windows: [0, 1, 1, 1, 1], marks: [{ code: "stopped" }] },
        ],
      },
      {
        asset_class: "br_reits",
        value: 22_000,
        target_percent: 25,
        yield: 9.6,
        yield12: 10.4,
        calendar: MONTHLY,
        assets: [
          { symbol: "HGLG11", name: "CSHG Logística", value: 12_000, price: 160, windows: [15.2, 14.8, 14.5, 14.0, 13.6] },
          { symbol: "XPTO11", name: "Fundo Fictício", value: 10_000, price: 10, windows: [0.6, 0.9, 1.1, 1.2, 1.3], marks: [{ code: "cut", value: 47 }, { code: "falling" }] },
        ],
      },
      {
        asset_class: "intl_stocks",
        value: 18_000,
        target_percent: 20,
        yield: 2.1,
        yield12: 2.2,
        calendar: QUARTERLY,
        assets: [{ symbol: "VOO", name: "Vanguard S&P 500 ETF", value: 18_000, price: 2_900, windows: [62, 60, 58, null, null], marks: [{ code: "short_history", value: 3 }] }],
      },
      {
        asset_class: "fixed_income",
        value: 20_000,
        target_percent: 20,
        yield: null,
        yield12: null,
        calendar: Array.from({ length: 12 }, () => 0),
        assets: [{ symbol: "IPCA2035", name: "Tesouro IPCA+ 2035", value: 20_000, price: 1, windows: [null, null, null, null, null] }],
      },
    ],
  };
}

/**
 * Uma carteira grande (R$ 2,4 milhões, FICTÍCIA) que já paga a meta de renda
 * pela média de até 5 anos (R$ 7.600 por mês contra R$ 7.000), mas não pelos
 * 12 meses (R$ 6.750) nem pelo recebido (R$ 6.500): capital zero em todo
 * caminho, um ETF que nunca pagou, um que paga há menos de um ano, cripto sem
 * provento e um aporte de R$ 1.000 que mexe a distância menos de 0,05 p.p.
 */
export function reachedModel(overrides: Partial<FakeObjective> = {}, chosen: StrategyParams | null = null): FakeModel {
  return {
    month: "2026-12",
    asOf: "2026-12-04",
    maxAssetPercent: 15,
    chosen,
    objective: {
      id: "g-1",
      kind: "monthly_income",
      income_mode: "average",
      asset_class: null,
      target: 7000,
      monthly_contribution: 1000,
      real_return: 5.1,
      inflation: 3.5,
      saved_deadline: "2030-12",
      received: 6500,
      received_eta: { month: "2027-05", month_12m: "2027-09" },
      ...overrides,
    },
    classes: [
      {
        asset_class: "br_stocks",
        value: 900_000,
        target_percent: 30,
        yield: 5.0,
        yield12: 4.2,
        calendar: STOCKS_CALENDAR,
        assets: [
          { symbol: "ACME3", name: "Acme Fictícia", value: 500_000, price: 20, windows: [0.84, 1.0, 1.05, 1.06, 1.05], marks: [{ code: "cut", value: 20 }] },
          { symbol: "BETA4", name: "Beta Fictícia", value: 400_000, price: 12, windows: [0.5, 0.62, 0.6, 0.6, 0.58] },
        ],
      },
      {
        asset_class: "br_reits",
        value: 500_000,
        target_percent: 25,
        yield: 9.0,
        yield12: 8.4,
        calendar: MONTHLY,
        assets: [{ symbol: "FICT11", name: "Fundo Fictício", value: 500_000, price: 100, windows: [8.4, 9.2, 9.1, 9.2, 9.1] }],
      },
      {
        asset_class: "intl_stocks",
        value: 300_000,
        target_percent: 20,
        yield: 0.4,
        yield12: 0.4,
        calendar: QUARTERLY,
        assets: [
          { symbol: "ACUM11", name: "ETF Fictício de Acumulação", value: 200_000, price: 100, windows: [0, null, null, null, null], marks: [{ code: "never_paid" }] },
          { symbol: "NOVO11", name: "ETF Fictício Novo", value: 100_000, price: 50, windows: [0.6, null, null, null, null], marks: [{ code: "insufficient_history" }] },
        ],
      },
      {
        asset_class: "fixed_income",
        value: 600_000,
        target_percent: 15,
        yield: null,
        yield12: null,
        calendar: Array.from({ length: 12 }, () => 0),
        assets: [{ symbol: "SELIC2031", name: "Tesouro Selic 2031", value: 600_000, price: 1, windows: [null, null, null, null, null] }],
      },
      {
        asset_class: "crypto",
        value: 100_000,
        target_percent: 10,
        yield: null,
        yield12: null,
        calendar: Array.from({ length: 12 }, () => 0),
        assets: [{ symbol: "HASH11", name: "ETF Fictício de Cripto", value: 100_000, price: 60, windows: [null, null, null, null, null] }],
      },
    ],
  };
}
