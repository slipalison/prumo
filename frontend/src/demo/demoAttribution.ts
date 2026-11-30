import type {
  AssetAttribution,
  Attribution,
  ClassesPerformance,
  Performance,
  PerformancePeriod,
} from "../api/performanceTypes";
import type { AssetClass } from "../api/types";

/*
 * "De onde veio o retorno" na demonstração: uma carteira FICTÍCIA de 19
 * ativos (tickers reais como nome, posições e números inventados), com um
 * ativo vendido no meio do período e uma classe que entrou nele. As
 * contribuições somam a rentabilidade da carteira do mesmo período, como na
 * API (`GET /performance/attribution`).
 */

type DemoAsset = {
  id: string;
  label: string;
  asset_class: AssetClass;
  /** Parte da rentabilidade da carteira (pode ser negativa); as partes são normalizadas. */
  part: number;
  /** Peso médio relativo; os pesos são normalizados para 100%. */
  weight: number;
  /** `start`: entrou a um terço do período; `sold`: vendido aos dois terços. */
  held?: "start" | "sold";
};

const ASSETS: DemoAsset[] = [
  { id: "a-itsa", label: "ITSA4", asset_class: "br_stocks", part: 0.12, weight: 11 },
  { id: "a-wege", label: "WEGE3", asset_class: "br_stocks", part: 0.09, weight: 8 },
  { id: "a-bbas", label: "BBAS3", asset_class: "br_stocks", part: 0.05, weight: 6 },
  { id: "a-egie", label: "EGIE3", asset_class: "br_stocks", part: 0.03, weight: 5 },
  { id: "a-taee", label: "TAEE11", asset_class: "br_stocks", part: -0.02, weight: 5 },
  { id: "a-petr", label: "PETR4", asset_class: "br_stocks", part: 0.015, weight: 3, held: "sold" },
  { id: "a-knri", label: "KNRI11", asset_class: "br_reits", part: 0.08, weight: 7 },
  { id: "a-hglg", label: "HGLG11", asset_class: "br_reits", part: 0.06, weight: 6 },
  { id: "a-btlg", label: "BTLG11", asset_class: "br_reits", part: -0.03, weight: 5 },
  { id: "a-mxrf", label: "MXRF11", asset_class: "br_reits", part: 0.04, weight: 4 },
  { id: "a-trxf", label: "TRXF11", asset_class: "br_reits", part: 0.025, weight: 3 },
  { id: "a-hibr", label: "HIBR11", asset_class: "br_reits", part: 0.01, weight: 1.5 },
  { id: "a-foff", label: "FOFF11", asset_class: "br_reits", part: -0.005, weight: 1.5 },
  { id: "a-ivvb", label: "IVVB11", asset_class: "intl_stocks", part: 0.11, weight: 7 },
  { id: "a-voo", label: "VOO", asset_class: "intl_stocks", part: 0.06, weight: 5 },
  { id: "a-btc", label: "BTC", asset_class: "crypto", part: -0.04, weight: 4, held: "start" },
  { id: "a-ipca35", label: "Tesouro IPCA+ 2035", asset_class: "fixed_income", part: 0.2, weight: 10 },
  { id: "a-selic29", label: "Tesouro Selic 2029", asset_class: "fixed_income", part: 0.12, weight: 6 },
  { id: "a-cdb", label: "CDB Fictício", asset_class: "fixed_income", part: 0.08, weight: 2 },
];

/** Arredonda a 2 casas mantendo a soma em `total` (maiores restos), como o servidor. */
function roundToTotal(values: readonly number[], total: number): number[] {
  const floors = values.map((v) => Math.floor(v * 100 + 1e-9));
  const missing = Math.round(total * 100) - floors.reduce((a, b) => a + b, 0);
  const order = values
    .map((v, i) => ({ i, rest: v * 100 - (floors[i] ?? 0) }))
    .sort((a, b) => b.rest - a.rest || a.i - b.i);
  for (const { i } of order.slice(0, Math.max(0, missing))) floors[i] = (floors[i] ?? 0) + 1;
  return floors.map((f) => f / 100);
}

/** O dia a uma fração do período (para quem entrou ou saiu no meio). */
function dayAt(from: string, to: string, fraction: number): string {
  const start = Date.parse(`${from}T12:00:00Z`);
  const end = Date.parse(`${to}T12:00:00Z`);
  return new Date(start + (end - start) * fraction).toISOString().slice(0, 10);
}

export function demoAttribution(period: PerformancePeriod, perf: Performance, classes: ClassesPerformance): Attribution {
  const window = perf.window;
  const total = perf.return_percent;
  if (!window || total === null) {
    return { period, rebuilding_since: null, window: null, return_percent: null, total_pp: null, classes: [], assets: [] };
  }
  const totalPp = Math.round(total * 100) / 100;
  const parts = ASSETS.reduce((acc, a) => acc + a.part, 0);
  const weights = ASSETS.reduce((acc, a) => acc + a.weight, 0);
  const raw = ASSETS.map((a) => (total * a.part) / parts);
  const rounded = roundToTotal(raw, totalPp);
  const assets: AssetAttribution[] = ASSETS.map((a, i) => {
    const weight = Math.round((a.weight / weights) * 1_000_000) / 10_000;
    const contribution = rounded[i] ?? 0;
    return {
      asset_id: a.id,
      label: a.label,
      asset_class: a.asset_class,
      contribution_pp: contribution,
      average_weight_percent: weight,
      return_percent: Math.round(((raw[i] ?? 0) / (weight / 100)) * 100) / 100,
      from: a.held === "start" ? dayAt(window.from, window.to, 1 / 3) : window.from,
      to: a.held === "sold" ? dayAt(window.from, window.to, 2 / 3) : window.to,
    };
  });
  const order = [...new Set(ASSETS.map((a) => a.asset_class))];
  const classRaw = order.map((c) => ASSETS.reduce((acc, a, i) => acc + (a.asset_class === c ? (raw[i] ?? 0) : 0), 0));
  const classRounded = roundToTotal(classRaw, totalPp);
  const byClass = order.map((c, i) => {
    const members = assets.filter((a) => a.asset_class === c);
    const panel = classes.classes.find((row) => row.asset_class === c);
    return {
      asset_class: c,
      contribution_pp: classRounded[i] ?? 0,
      average_weight_percent: Math.round(members.reduce((acc, a) => acc + a.average_weight_percent, 0) * 10_000) / 10_000,
      return_percent: panel?.return_percent ?? null,
      from: panel?.from ?? window.from,
      to: panel?.to ?? window.to,
    };
  });
  return {
    period,
    rebuilding_since: null,
    window,
    return_percent: total,
    total_pp: totalPp,
    classes: byClass.toSorted((a, b) => b.contribution_pp - a.contribution_pp),
    assets: assets.toSorted((a, b) => b.contribution_pp - a.contribution_pp),
  };
}
