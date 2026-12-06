import type { Objective } from "../api/objectivesTypes";
import type { PathPlans } from "../api/strategy";
import type { ObjectiveEffect, PlanGoalEffect, StrategyChoice, StrategyClassShare } from "../api/strategyTypes";
import { ASSET_CLASSES, type Asset, type AssetClass, type Contribution, type Plan, type PlanNotice, type PlanClass, type PlanItem } from "../api/types";
import { candidatesPage, studyOf } from "./basketFake";
import { basketSeeds, basketSettings } from "./basketHandlers";
import { BASKET_CLASSES } from "../features/strategy/basketStory";
import { defaultShares } from "../features/strategy/strategyStory";
import { addMonths } from "./strategyFake";

/*
 * O `POST /plans` com `strategy` no banco falso (testes e demonstração): o
 * direcionado põe o valor só nas classes escolhidas, dividido entre os ativos
 * delas em cotas inteiras; a distância da meta e o efeito nos objetivos saem
 * das fórmulas da proposta (§§ 4.4, 5.3), sobre o plano. FICTÍCIO.
 */

/** Um ativo que pode receber no direcionado: o que o plano precisa dele. */
export type PlanAsset = Pick<PlanItem, "asset_id" | "asset_class" | "symbol" | "display_name" | "listed_on_b3" | "treasury" | "divisible"> & {
  unit_price: number;
};

const cents = (v: number) => Math.round(v * 100) / 100;
const pp = (v: number) => Math.round(v * 100) / 100;

function distanceOf(classes: readonly PlanClass[], key: "percent_before" | "percent_after"): number {
  return pp(classes.reduce((sum, c) => sum + Math.abs(c[key] - c.target_percent), 0) / 2);
}

function backOf(classes: readonly PlanClass[], key: "percent_before" | "percent_after", total: number): { amount: number; sale: AssetClass[] } {
  let amount = 0;
  const sale: AssetClass[] = [];
  for (const c of classes) {
    const value = (c[key] / 100) * total;
    if (c.target_percent <= 0) {
      if (value > 0.005) sale.push(c.asset_class);
      continue;
    }
    amount = Math.max(amount, value / (c.target_percent / 100) - total);
  }
  return { amount: cents(Math.max(0, amount)), sale };
}

/** A distância antes e depois de um plano, com a virada e o aporte de volta (§ 4.4), na forma do servidor. */
export function planGoalEffect(plan: Plan, strategy: StrategyChoice | null): PlanGoalEffect {
  const before = distanceOf(plan.classes, "percent_before");
  const after = distanceOf(plan.classes, "percent_after");
  const diff = after - before;
  let turning: number | null = null;
  if (strategy?.kind === "directed" && strategy.classes.length === 1) {
    const cls = plan.classes.find((c) => c.asset_class === strategy.classes[0]?.asset_class);
    const t = (cls?.target_percent ?? 0) / 100;
    const v = ((cls?.percent_before ?? 0) / 100) * plan.total_before;
    if (cls && t > 0 && t < 1 && v < t * plan.total_before) turning = cents((t * plan.total_before - v) / (1 - t));
  }
  const backBefore = backOf(plan.classes, "percent_before", plan.total_before);
  const backAfter = backOf(plan.classes, "percent_after", plan.total_after);
  return {
    distance_before: before,
    distance_after: after,
    verdict: Math.abs(diff) < 0.05 ? "unchanged" : diff < 0 ? "closer" : "farther",
    turning_point: turning,
    back_to_target_before: backBefore.amount,
    back_to_target_after: backAfter.amount,
    needs_selling_after: backAfter.sale,
    invested: plan.invested,
    unallocated: 0,
    moves_away_from_start: false,
    largest_asset_after: null,
    max_asset_percent: null,
    top_payers_percent_after: null,
    income_added: 0,
    income_added_12m: 0,
    income_after: 0,
    income_after_12m: 0,
    floor_after: 0,
    floor_after_12m: 0,
    months_after: [],
    classes: plan.classes.map((c) => ({
      asset_class: c.asset_class,
      target_percent: c.target_percent,
      percent_before: c.percent_before,
      percent_after: c.percent_after,
      added: 0,
    })),
  };
}

/** O plano direcionado: o valor de cada classe escolhida dividido entre os ativos dela. */
function directedPlan(base: Plan, strategy: Extract<StrategyChoice, { kind: "directed" }>, assets: readonly PlanAsset[]): Plan {
  const items: PlanItem[] = [];
  let invested = 0;
  let unallocated = 0;
  const allocated = new Map<AssetClass, number>();
  // O ativo que o plano de sempre deixou fora pelo aviso (acima do teto, sem preço) fica fora aqui também.
  const left = new Set(
    base.notices.flatMap((notice) => ("asset_id" in notice ? [notice.asset_id] : "symbols" in notice ? notice.symbols : [])),
  );
  for (const part of strategy.classes) {
    const amount = (base.amount * part.share) / 100;
    const members = assets.filter((a) => a.asset_class === part.asset_class && a.unit_price > 0 && !left.has(a.asset_id) && !left.has(a.symbol ?? ""));
    if (members.length === 0) {
      unallocated += amount;
      continue;
    }
    const each = amount / members.length;
    for (const a of members) {
      const quantity = a.divisible ? Math.floor((each / a.unit_price) * 1e6) / 1e6 : Math.floor(each / a.unit_price);
      if (quantity <= 0) continue;
      const value = cents(quantity * a.unit_price);
      invested += value;
      allocated.set(a.asset_class, (allocated.get(a.asset_class) ?? 0) + value);
      items.push({ ...a, quantity, value, class_percent_after: 0, estimated_monthly_income: cents((value * 0.08) / 12), price_references: null });
    }
  }
  invested = cents(invested);
  const totalAfter = cents(base.total_before + invested);
  const classes = base.classes.map((c) => {
    const valueBefore = (c.percent_before / 100) * base.total_before;
    const add = allocated.get(c.asset_class) ?? 0;
    return {
      ...c,
      allocated: cents(add),
      percent_after: totalAfter > 0 ? pp(((valueBefore + add) / totalAfter) * 100) : 0,
      status: add > 0 ? ("receiving" as const) : c.status === "receiving" ? ("below_target" as const) : c.status,
    };
  });
  return {
    ...base,
    invested,
    unallocated: cents(unallocated),
    change: cents(base.amount - invested - unallocated),
    total_after: totalAfter,
    items,
    classes,
    notices: base.notices.filter((n) => !("asset_class" in n) || strategy.classes.some((c) => c.asset_class === n.asset_class)),
    income: base.income ? { ...base.income, added_monthly: cents((invested * 0.08) / 12), after_monthly: cents(base.income.before_monthly + (invested * 0.08) / 12) } : null,
  };
}

/** O efeito do plano em cada objetivo ativo (o do aporte primeiro, na ordem da lista). */
export function objectiveEffects(plan: Plan, objectives: readonly Objective[], month = "2026-12"): ObjectiveEffect[] {
  return objectives
    .filter((o) => o.status === "active")
    .map((o) => {
      const income = o.kind === "monthly_income";
      const classPart = o.kind === "class_value" ? plan.items.filter((i) => i.asset_class === o.asset_class).reduce((s, i) => s + i.value, 0) : plan.invested;
      const added = income ? cents((plan.invested * 0.096) / 12) : classPart;
      const before = income ? (o.assumptions?.starting_income ?? o.current) : o.current;
      const after = cents(before + added);
      const months = o.scenarios?.base.today.months ?? 60;
      const shift = added > 0 ? 1 : 0;
      const reached = { state: "reached" as const, months: null, month: null, ceiling: null };
      const pair = (m: number, there: boolean) =>
        there
          ? { today: reached, nominal: reached }
          : {
              today: { state: "eta" as const, months: m, month: addMonths(month, m), ceiling: null },
              nominal: { state: "eta" as const, months: Math.max(1, m - 2), month: addMonths(month, Math.max(1, m - 2)), ceiling: null },
            };
      return {
        objective_id: o.id,
        kind: o.kind,
        income_mode: o.income_mode,
        asset_class: o.asset_class,
        target: o.target,
        before: cents(before),
        after,
        missing_after: cents(Math.max(0, o.target - after)),
        percent_before: pp(Math.min(100, (before / o.target) * 100)),
        percent_after: pp(Math.min(100, (after / o.target) * 100)),
        before_12m: income ? cents(before * 1.084) : null,
        after_12m: income ? cents(after * 1.084) : null,
        floor_month: income && o.income_mode === "floor" ? 2 : null,
        months_reaching_after: income && o.income_mode === "floor" ? 4 : null,
        projection_before: pair(months, before >= o.target),
        projection_after: pair(Math.max(1, months - shift), after >= o.target),
      };
    });
}

type PartMoved = Extract<PlanNotice, { code: "basket_part_moved" }>;

/** Por que a parte da classe não compra nenhum membro da carteira; `null` quando compra. */
function stuckPart(part: number, members: readonly PlanAsset[]): Pick<PartMoved, "reason" | "symbols" | "unit_price"> | null {
  if (part < 0.01) return null;
  if (members.length === 0) return { reason: "no_member_in_portfolio", symbols: [], unit_price: null };
  const cheapest = [...members].sort((a, b) => a.unit_price - b.unit_price)[0];
  if (cheapest && members.every((a) => !a.divisible) && cheapest.unit_price > part) {
    return { reason: "price_above_part", symbols: [cheapest.symbol ?? ""], unit_price: cheapest.unit_price };
  }
  return null;
}

/** As partes de `classes` em `amount`, na proporção entre elas. */
function sharesOf(classes: readonly StrategyClassShare[]): StrategyClassShare[] {
  const sum = classes.reduce((s, c) => s + c.share, 0);
  return classes.map((c) => ({ ...c, share: sum > 0 ? (c.share / sum) * 100 : 0 }));
}

/**
 * A cesta no plano (proposta § 4.3.4, passo 6): só os membros que já estão na
 * carteira recebem, divididos como no direcionado; os de fora vão para
 * `study`, sem valor. A classe cuja parte não compra nenhum membro passa a
 * parte para as outras, na proporção delas, com o aviso `basket_part_moved`
 * (docs/estrategias.md, "A parte que não compra"). A cesta é a da régua falsa
 * (test/basketFake.ts).
 */
function basketPlan(base: Plan, strategy: Extract<StrategyChoice, { kind: "basket" }>, assets: readonly PlanAsset[]): Plan {
  const rows = strategy.classes.flatMap((part) => candidatesPage(part.asset_class, basketSeeds(part.asset_class), basketSettings(), null, false).rows);
  const inside = new Set(rows.filter((r) => r.selected && r.in_portfolio).map((r) => r.symbol));
  const members = assets.filter((a) => inside.has(a.symbol ?? "") && a.unit_price > 0);
  let active = sharesOf(strategy.classes);
  const moved: PartMoved[] = [];
  for (;;) {
    const failing = active.flatMap((c) => {
      const amount = cents((base.amount * c.share) / 100);
      const stuck = stuckPart(amount, members.filter((a) => a.asset_class === c.asset_class));
      return stuck ? [{ code: "basket_part_moved" as const, asset_class: c.asset_class, amount, ...stuck, to: [] }] : [];
    });
    if (failing.length === 0) break;
    moved.push(...failing);
    active = sharesOf(active.filter((c) => !failing.some((f) => f.asset_class === c.asset_class)));
  }
  const to = active.map((c) => c.asset_class);
  const plan = directedPlan(base, { kind: "directed", classes: active.length > 0 ? active : strategy.classes }, members);
  return { ...plan, notices: [...moved.map((m) => ({ ...m, to })), ...plan.notices], study: studyOf(rows) };
}

function strategyPlan(base: Plan, strategy: StrategyChoice | undefined, assets: readonly PlanAsset[]): Plan {
  if (strategy?.kind === "directed") return directedPlan(base, strategy, assets);
  if (strategy?.kind === "basket") return basketPlan(base, strategy, assets);
  return base;
}

/** O plano do banco falso com o caminho pedido, a distância e o efeito nos objetivos. */
export function planWithStrategy(base: Plan, strategy: StrategyChoice | undefined, assets: readonly PlanAsset[], objectives: readonly Objective[]): Plan {
  const plan = strategyPlan(base, strategy, assets);
  const effects = objectiveEffects(plan, objectives);
  const chosen = strategy?.objective_id;
  return {
    ...plan,
    // O eco do servidor: a estratégia normalizada, com `classes` vazio no balanceado.
    strategy: strategy
      ? { kind: strategy.kind, classes: strategy.kind === "balanced" ? [] : strategy.classes, objective_id: strategy.objective_id ?? null }
      : null,
    goal_effect: planGoalEffect(plan, strategy ?? null),
    objective_effects: chosen ? [...effects.filter((e) => e.objective_id === chosen), ...effects.filter((e) => e.objective_id !== chosen)] : effects,
  };
}

/**
 * O `POST /plans/paths` do banco falso: o mesmo valor em cada caminho, na
 * ordem do servidor (o balanceado, um direcionado por classe com meta ou
 * valor, na ordem de `ASSET_CLASSES`, a cesta e o sob medida no fim). A cesta
 * sem classes pedidas usa as que servem à cesta e têm meta ou valor, pela
 * meta. A renda a mais sai de um rendimento fixo de brinquedo sobre o
 * investido (8% e 8,5% ao ano).
 */
export function pathPlans(
  base: Plan,
  mix: StrategyClassShare[] | null,
  assets: readonly PlanAsset[],
  basket: StrategyClassShare[] | null = null,
): PathPlans {
  const listed = base.classes.filter((c) => c.target_percent > 0 || c.percent_before > 0);
  const classes = ASSET_CLASSES.filter((cls) => listed.some((c) => c.asset_class === cls));
  const basketClasses = basket && basket.length > 0 ? basket : defaultShares(listed.filter((c) => BASKET_CLASSES.includes(c.asset_class)));
  const strategies: Array<{ choice: StrategyChoice; custom: boolean }> = [
    { choice: { kind: "balanced" }, custom: false },
    ...classes.map((cls) => ({ choice: { kind: "directed" as const, classes: [{ asset_class: cls, share: 100 }] }, custom: false })),
    ...(basketClasses.length > 0 ? [{ choice: { kind: "basket" as const, classes: basketClasses }, custom: false }] : []),
    ...(mix && mix.length > 0 ? [{ choice: { kind: "directed" as const, classes: mix }, custom: true }] : []),
  ];
  return {
    amount: base.amount,
    paths: strategies.map(({ choice, custom }) => {
      const plan = planWithStrategy(base, choice, assets, []);
      const effect = planGoalEffect(plan, choice);
      return {
        strategy: { kind: choice.kind, classes: choice.kind === "balanced" ? [] : choice.classes, objective_id: null },
        custom,
        goal_effect: { ...effect, income_added: cents((plan.invested * 0.08) / 12), income_added_12m: cents((plan.invested * 0.085) / 12) },
      };
    }),
  };
}

/** O ativo da carteira como o plano direcionado precisa dele (cripto e Tesouro em fração). */
export function planAssetOf(asset: Asset): PlanAsset {
  return {
    asset_id: asset.id,
    asset_class: asset.asset_class,
    symbol: asset.symbol,
    display_name: asset.display_name,
    listed_on_b3: asset.listed_on_b3,
    treasury: asset.treasury,
    divisible: asset.asset_class === "crypto" || asset.asset_class === "fixed_income" || asset.treasury,
    unit_price: asset.unit_price ?? 0,
  };
}

/**
 * O que o `POST /contributions` grava com o caminho (proposta § 5.4): como o
 * servidor, a distância antes e depois do que foi de fato comprado (as classes
 * de antes do plano mais as compras) e a medida do objetivo pelo plano do
 * valor investido. FICTÍCIO.
 */
export function contributionStrategyOf(
  strategy: StrategyChoice | undefined,
  plan: Plan,
  bought: ReadonlyArray<{ asset_class: AssetClass; value: number }>,
): Partial<Contribution> {
  if (!strategy) return {};
  const invested = bought.reduce((sum, b) => sum + b.value, 0);
  const totalAfter = plan.total_before + invested;
  const after = plan.classes.map((c) => {
    const added = bought.filter((b) => b.asset_class === c.asset_class).reduce((sum, b) => sum + b.value, 0);
    const value = (c.percent_before / 100) * plan.total_before + added;
    return { ...c, percent_after: totalAfter > 0 ? (value * 100) / totalAfter : 0 };
  });
  const objective = plan.objective_effects?.find((e) => e.objective_id === strategy.objective_id);
  return {
    strategy: {
      kind: strategy.kind,
      classes: strategy.kind === "balanced" ? [] : strategy.classes,
      objective_id: strategy.objective_id ?? null,
      goal_distance_before: distanceOf(plan.classes, "percent_before"),
      goal_distance_after: distanceOf(after, "percent_after"),
      objective_before: objective?.before ?? null,
      objective_after: objective?.after ?? null,
    },
  };
}
