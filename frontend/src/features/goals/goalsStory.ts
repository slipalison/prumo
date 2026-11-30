/*
 * As frases das Metas (docs/design.md, "Gráficos e números"): onde cada
 * classe está hoje e a que distância da meta, e o título da rosca da
 * composição. Fato, nunca conselho: estar acima ou abaixo da meta não é bom
 * nem ruim, é a distância (o `Delta` vai com `better="none"`).
 */

import { ASSET_CLASSES, type AssetClass, type GoalTargets } from "../../api/types";
import { CLASS_META } from "../../lib/assetClasses";
import { formatPercent, formatSignedPoints, joinNames } from "../../lib/format";
import { IDEAL_TOLERANCE } from "../../lib/ideal";

/**
 * A distância da classe até a meta, em pontos percentuais (hoje − meta).
 * Dentro da folga do selo "abaixo do ideal" (`IDEAL_TOLERANCE`, 0,5 p.p.) é
 * zero, "na meta": a mesma folga em todo o Prumo, para a frase nunca
 * contradizer o selo.
 */
export function goalGap(current: number, target: number): number {
  if (!Number.isFinite(current) || !Number.isFinite(target)) return 0;
  const gap = current - target;
  return Math.abs(gap) <= IDEAL_TOLERANCE ? 0 : gap;
}

/** O módulo de uma diferença em pontos percentuais: `34,8 p.p.` (o sentido vai na palavra ao lado). */
export function pointsMagnitude(value: number): string {
  return formatSignedPoints(Math.abs(value)).replace(/^\+/, "");
}

/** Onde fica o traço de hoje no trilho do controle, de 0 a 100. */
export function trackPosition(percent: number): number {
  if (!Number.isFinite(percent)) return 0;
  return Math.min(Math.max(percent, 0), 100);
}

/** Uma classe na composição das metas. */
export type CompositionRow = { key: AssetClass; label: string; value: number };

/** A composição das metas: as classes com meta, da maior para a menor, e a frase que a resume. */
export type Composition = {
  rows: CompositionRow[];
  /**
   * O título-conclusão da rosca: a maior meta ("Renda Fixa tem a maior meta:
   * 35%"). Uma classe só é o caso degenerado: a frase basta e a rosca sai.
   * Sem meta nenhuma: `null` (não há o que mostrar).
   */
  title: string | null;
  /** Uma classe só (ou nenhuma): sem rosca, só a frase. */
  single: boolean;
};

/**
 * A rosca é a visão alternativa dos controles (docs/design.md § 3): mesma
 * informação, outra forma, recolhida no resumo. Os valores são os da tela (o
 * rascunho, que pode ainda não fechar 100%).
 */
export function composition(targets: GoalTargets): Composition {
  const rows = ASSET_CLASSES.map((key) => ({ key, label: CLASS_META[key].label, value: targets[key] }))
    .filter((row) => row.value > 0)
    .sort((a, b) => b.value - a.value);
  const [first] = rows;
  if (!first) return { rows, title: null, single: true };
  if (rows.length === 1) return { rows, title: `Todas as metas em ${first.label}.`, single: true };
  const top = rows.filter((row) => Math.abs(row.value - first.value) < 0.005);
  const title =
    top.length === 1
      ? `${first.label} tem a maior meta: ${formatPercent(first.value, 0)}`
      : `${joinNames(top.map((row) => row.label))} têm a maior meta: ${formatPercent(first.value, 0)} cada`;
  return { rows, title, single: false };
}
