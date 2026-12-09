import type { AssetClass } from "../api/types";
import { buildStrategies, exampleModel, type FakeClass, type FakeModel, type FakeObjective } from "../test/strategyFake";

/*
 * A carteira das estratégias na demonstração, num módulo só para Objetivos
 * (demoObjectivesDesign) e Estratégias (demoStrategies) lerem a MESMA conta:
 * a do brinquedo dos testes (test/strategyFake.ts) com os valores de
 * Objetivos. Objetivos tira daqui o rendimento do dinheiro novo da meta de
 * renda (o do caminho pela meta, como o servidor, `new_money_yield`), e
 * Estratégias, os caminhos. Assim a data e o aporte de um objetivo são os
 * mesmos nas duas telas e no plano (I11 da revisão do designer). FICTÍCIO.
 */

/** O mês de hoje da demonstração (`AAAA-MM`): o das outras telas, com os preços de 2026-12-04. */
export const DEMO_MONTH = "2026-12";

/** A carteira de Objetivos por classe (o patrimônio de partida é R$ 250 mil; FIIs, R$ 82 mil). FICTÍCIA. */
const DEMO_VALUES: Partial<Record<AssetClass, number>> = { br_stocks: 80_000, br_reits: 82_000, intl_stocks: 40_000, fixed_income: 48_000 };

/** A carteira do exemplo levada aos valores de Objetivos: cada ativo cresce na proporção da classe. */
function demoPortfolio(model: FakeModel): FakeModel {
  const classes = model.classes.map((c) => {
    const value = DEMO_VALUES[c.asset_class] ?? c.value;
    const factor = c.value > 0 ? value / c.value : 1;
    return { ...c, value, assets: c.assets.map((a) => ({ ...a, value: Math.round(a.value * factor * 100) / 100 })) };
  });
  return { ...model, classes, month: DEMO_MONTH };
}

/** O que a carteira paga no menor mês, pela média ou pelos 12 meses (a mesma conta do fake). */
function floorIncome(classes: readonly FakeClass[], twelve: boolean): number {
  const months = Array.from({ length: 12 }, (_, k) =>
    classes.reduce((sum, c) => sum + c.value * (((twelve ? c.yield12 : c.yield) ?? 0) / 100) * (c.calendar[k] ?? 0), 0),
  );
  return Math.min(...months);
}

/** O formato do ano (12 pesos que somam 1) de uma lista de valores por mês. */
function shapeOf(months: readonly number[]): number[] | null {
  const total = months.reduce((sum, v) => sum + v, 0);
  return months.length === 12 && total > 0 ? months.map((v) => v / total) : null;
}

/** A renda de partida de Objetivos: o menor mês pela média e pelos 12 meses, e o formato do ano. */
export type DemoIncomeStart = { start: number; start12: number | null; months: readonly number[] };

/**
 * A renda de partida de Objetivos: o calendário de cada classe que paga toma
 * o formato do ano de Objetivos, e os rendimentos crescem ou encolhem na
 * mesma proporção até o menor mês da conta dar a renda de partida (e a dos
 * 12 meses). Assim os 12 meses de Estratégias são os de Objetivos.
 */
function withStartingIncome(model: FakeModel, income: DemoIncomeStart): FakeModel {
  const shape = shapeOf(income.months);
  if (!shape) return model;
  const shaped = model.classes.map((c) => (c.yield ? { ...c, calendar: shape } : c));
  const base = floorIncome(shaped, false);
  const base12 = floorIncome(shaped, true);
  if (base <= 0 || base12 <= 0) return model;
  const k = income.start / base;
  const k12 = (income.start12 ?? income.start) / base12;
  const scale = (v: number | null, f: number) => (v === null ? null : Math.round(v * f * 10_000) / 10_000);
  return { ...model, classes: shaped.map((c) => ({ ...c, yield: scale(c.yield, k), yield12: scale(c.yield12, k12) })) };
}

/** O modelo das estratégias de um objetivo da demonstração: a carteira de Objetivos e, na renda, a renda de partida dela. */
export function demoStrategyModel(objective: Partial<FakeObjective>, income: DemoIncomeStart | null): FakeModel {
  const model = demoPortfolio(exampleModel(objective));
  return income ? withStartingIncome(model, income) : model;
}

/**
 * O rendimento do dinheiro novo pela meta (% ao ano, pela média e pelos 12
 * meses), o que Objetivos usa na meta de renda: o do caminho pela meta na
 * mesma carteira, como o servidor faz (`new_money_yield`).
 */
export function demoNewMoneyYield(objective: Partial<FakeObjective>, income: DemoIncomeStart): { average: number; recent: number } {
  const data = buildStrategies(demoStrategyModel(objective, income), { deadline: null, mix: null });
  const balanced = data.strategies.find((e) => e.params.kind === "balanced");
  return { average: balanced?.net_yield_percent ?? 0, recent: balanced?.net_yield_12m_percent ?? 0 };
}
