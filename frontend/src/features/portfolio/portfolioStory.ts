import type { AssetClass, ClassSummary } from "../../api/types";
import { CLASS_META } from "../../lib/assetClasses";
import { formatPercent, plural } from "../../lib/format";
import { IDEAL_TOLERANCE } from "../../lib/ideal";
import type { CompositionNode } from "../../lib/composition";
import type { SectorSlice } from "../../lib/sectors";

/*
 * Os títulos-conclusão da Carteira e do Aportar (docs/design.md, "Gráficos e
 * números"). Cada um é uma regra pura sobre o dado da tela: fato, nunca
 * conselho. Nenhum leva R$ (só percentuais e p.p.), então o olho fechado não
 * muda nada aqui.
 */

/**
 * Até quantos p.p. de distância uma classe está "na meta": a mesma folga do
 * selo "abaixo do ideal" (`IDEAL_TOLERANCE`), para o título nunca contradizer o
 * selo.
 */
export const ON_TARGET = IDEAL_TOLERANCE;

/** A partir de quantos p.p. a segunda classe, no sentido oposto, entra no título. */
export const SECOND_CLASS_FROM = 5;

/** A fatia de hoje e a meta de uma classe, em % da carteira (0–100). */
export type ClassShare = { assetClass: AssetClass; current: number; target: number };

/** A classe com a distância até a meta: `gap` = atual − meta, em p.p. (positivo: acima). */
export type ClassGap = ClassShare & { gap: number };

/** As classes da carteira na forma das regras de título. */
export function classShares(classes: readonly ClassSummary[]): ClassShare[] {
  return classes.map((c) => ({ assetClass: c.asset_class, current: c.current_percent, target: c.target_percent }));
}

/** A distância de uma classe até a meta, para ordenar os painéis: a mais longe primeiro. */
const distanceOf = (c: ClassSummary) => Math.abs(c.current_percent - c.target_percent);

/**
 * Os painéis de classe na ordem da distância até a meta (a mais longe em
 * cima); classe com meta e sem ativo vai para o fim, onde fica o convite para
 * cadastrar. Classe sem meta e sem ativo não tem painel (vira chip).
 */
export function classOrder(classes: readonly ClassSummary[]): ClassSummary[] {
  const shown = classes.filter((c) => c.asset_count > 0 || c.target_percent > 0);
  const byDistance = (list: ClassSummary[]) => [...list].sort((a, b) => distanceOf(b) - distanceOf(a));
  return [...byDistance(shown.filter((c) => c.asset_count > 0)), ...byDistance(shown.filter((c) => c.asset_count === 0))];
}

/** Alguma classe tem meta: sem nenhuma, não há distância para contar. */
export function hasTargets(classes: readonly ClassShare[]): boolean {
  return classes.some((c) => c.target > 0);
}

/** Na meta: a até `ON_TARGET` p.p. dela, para cima ou para baixo. */
export function isOnTarget(gap: number): boolean {
  return Math.abs(gap) <= ON_TARGET;
}

/**
 * A distância de cada classe que tem meta ou valor, da mais longe para a mais
 * perto (no empate, a ordem de entrada). Classe sem meta e sem valor fica de
 * fora: não há o que medir.
 */
export function classGaps(classes: readonly ClassShare[]): ClassGap[] {
  return classes
    .filter((c) => c.target > 0 || c.current > 0)
    .map((c) => ({ ...c, gap: c.current - c.target }))
    .sort((a, b) => Math.abs(b.gap) - Math.abs(a.gap));
}

/**
 * A distância da carteira até a meta, em p.p.: a metade da soma das distâncias
 * das classes, porque o que sobra numa é o que falta nas outras (a mesma conta
 * do Aportar e da "distância da meta" no tempo).
 */
export function summedGap(classes: readonly ClassShare[]): number {
  return classGaps(classes).reduce((sum, c) => sum + Math.abs(c.gap), 0) / 2;
}

/** `34,8 p.p.`: o módulo de uma diferença entre percentuais, com uma casa. */
export function points(magnitude: number): string {
  return `${formatPercent(Math.abs(magnitude), 1).replace("%", "")} p.p.`;
}

/** "34,8 p.p. acima", "7,0 p.p. abaixo" ou "na meta" (até `ON_TARGET`). */
export function gapPhrase(gap: number): string {
  if (isOnTarget(gap)) return "na meta";
  return `${points(gap)} ${gap > 0 ? "acima" : "abaixo"}`;
}

const label = (assetClass: AssetClass) => CLASS_META[assetClass].label;

/**
 * A resposta de "a carteira está na meta?": a classe mais longe e o sentido
 * ("Renda Fixa está 34,8 p.p. acima da meta"); com outra classe a
 * `SECOND_CLASS_FROM` p.p. ou mais no sentido oposto, ela entra junto (";
 * Ações Internacionais, 20,0 p.p. abaixo"). Todas a até `ON_TARGET`: "Todas as
 * classes estão na meta". Sem meta nenhuma, ou sem classe para medir, `null`:
 * a tela diz só o que o gráfico é.
 */
export function goalTitle(classes: readonly ClassShare[]): string | null {
  if (!hasTargets(classes)) return null;
  const [first, second] = goalLeads(classes);
  if (!first) return "Todas as classes estão na meta";
  const lead = `${label(first.assetClass)} está ${gapPhrase(first.gap)} da meta`;
  return second ? `${lead}; ${label(second.assetClass)}, ${gapPhrase(second.gap)}` : lead;
}

/**
 * As classes de que o título fala: a mais longe da meta e, se houver, a mais
 * longe do outro lado (a `SECOND_CLASS_FROM` p.p. ou mais). Tudo na meta:
 * nenhuma. É a mesma lista que o desenho põe em destaque.
 */
export function goalLeads(classes: readonly ClassShare[]): ClassGap[] {
  const gaps = classGaps(classes);
  const first = gaps[0];
  if (!first || isOnTarget(first.gap)) return [];
  const second = gaps.find((g) => Math.sign(g.gap) === -Math.sign(first.gap) && Math.abs(g.gap) >= SECOND_CLASS_FROM);
  return second ? [first, second] : [first];
}

/** O que as barras do Aportar medem, sem valor digitado. */
export const GOAL_SUBTITLE = "Fatia de hoje menos a meta, em p.p.; até 0,5 p.p. é na meta";

/** A classe no plano: a meta, a fatia antes e a fatia depois do aporte (0–100). */
export type PlanShare = { assetClass: AssetClass; target: number; before: number; after: number };

/**
 * O que o aporte fez com a distância até a meta: quantas classes ficam mais
 * perto dela ("O aporte aproxima 4 classes da meta") e, depois, a que segue
 * mais longe ("; Renda Fixa segue 32,4 p.p. acima"), se passar de `ON_TARGET`.
 * Todas na meta depois: "Com este aporte, todas as classes ficam na meta".
 * Nenhuma mais perto: "Este aporte não aproxima nenhuma classe da meta".
 */
export function planTitle(classes: readonly PlanShare[]): string | null {
  const shown = classes.filter((c) => c.target > 0 || c.before > 0 || c.after > 0);
  if (shown.length === 0 || !shown.some((c) => c.target > 0)) return null;
  const distance = (c: PlanShare, share: number) => Math.abs(share - c.target);
  const closer = shown.filter((c) => distance(c, c.after) < distance(c, c.before) - 0.005).length;
  const worst = [...shown].sort((a, b) => distance(b, b.after) - distance(a, a.after))[0];
  if (!worst || isOnTarget(worst.after - worst.target)) return "Com este aporte, todas as classes ficam na meta";
  const rest = `${label(worst.assetClass)} segue ${gapPhrase(worst.after - worst.target)}`;
  if (closer === 0) return `Este aporte não aproxima nenhuma classe da meta; ${rest}`;
  return `O aporte aproxima ${closer} ${plural(closer, ["classe", "classes"])} da meta; ${rest}`;
}

/** O que as barras do plano medem, sob o título. */
export const PLAN_SUBTITLE = "Fatia de cada classe depois do aporte, com a meta e a distância em p.p.; o trecho dourado é o que ele soma";

/**
 * A rosca por classe conta a maior parte: "Renda Fixa é 69,8% da carteira"
 * (com "hoje" ou "depois do aporte" quando a tela compara os dois). Sem
 * classe com valor, `null`.
 */
export function shareTitle(shares: ReadonlyArray<{ assetClass: AssetClass; share: number }>, when = ""): string | null {
  const largest = [...shares].sort((a, b) => b.share - a.share)[0];
  if (!largest || largest.share <= 0) return null;
  const moment = when ? ` ${when}` : "";
  return `${label(largest.assetClass)} é ${formatPercent(largest.share)} da carteira${moment}`;
}

/** O que a rosca por classe mede, sob o título. */
export const SHARE_SUBTITLE = "Parte de cada classe no patrimônio";

/** "das Ações Nacionais", "dos Fundos Imobiliários": a classe com o artigo, para a frase do setor. */
const OF_CLASS: Partial<Record<AssetClass, string>> = {
  br_stocks: "das Ações Nacionais",
  br_reits: "dos Fundos Imobiliários",
};

/** A classe com o artigo ("das Ações Nacionais"); as outras levam só "de" e o nome. */
function ofClass(assetClass: AssetClass): string {
  return OF_CLASS[assetClass] ?? `de ${label(assetClass)}`;
}

/**
 * O maior setor da classe e a parte dele: "Financeiro é 100,0% das Ações
 * Nacionais", "Tijolo é 55,4% dos Fundos Imobiliários". "Outros setores" e
 * "Sem setor" não entram na frase (não são um setor). Sem setor conhecido,
 * `null`.
 */
export function sectorTitle(slices: readonly SectorSlice[], assetClass: AssetClass): string | null {
  const largest = slices.find((s) => s.kind === "sector");
  if (!largest) return null;
  return `${largest.label} é ${formatPercent(largest.percent)} ${ofClass(assetClass)}`;
}

/** O que as barras de setor medem, sob o título. */
export function sectorSubtitle(assetClass: AssetClass): string {
  return assetClass === "br_reits"
    ? "Parte de cada tipo de fundo no valor dos Fundos Imobiliários"
    : `Parte de cada setor no valor ${ofClass(assetClass)}`;
}

/**
 * A composição conta o maior item do último nível: "Tesouro IPCA+ 2035 é 69,8%
 * da carteira". "Outros" e "Sem setor/segmento" não entram (não são um item).
 * Sem item, `null`.
 */
export function compositionTitle(nodes: readonly CompositionNode[]): string | null {
  const last = Math.max(0, ...nodes.map((n) => n.column));
  if (last === 0) return null;
  const largest = nodes
    .filter((n) => n.column === last && n.kind !== "others" && !n.label.startsWith("Sem "))
    .sort((a, b) => b.value - a.value)[0];
  return largest ? `${largest.label} é ${formatPercent(largest.percent)} da carteira` : null;
}

/** O que a resposta da Composição lê de cada ativo. */
export type HeldAsset = { assetClass: AssetClass; value: number };

/**
 * A resposta de Carteira › Composição ("Do que a carteira é feita?"), no nível
 * das classes, para não repetir o título do diagrama (que conta o maior item do
 * último nível): "10 ativos em 4 classes; Renda Fixa é a maior, com 70,8% da
 * carteira". Só ativo com valor conta. Sem nenhum, `null`.
 */
export function compositionAnswer(assets: readonly HeldAsset[]): string | null {
  const held = assets.filter((a) => a.value > 0);
  const total = held.reduce((sum, a) => sum + a.value, 0);
  if (held.length === 0 || total <= 0) return null;
  const byClass = new Map<AssetClass, number>();
  for (const asset of held) byClass.set(asset.assetClass, (byClass.get(asset.assetClass) ?? 0) + asset.value);
  const [largest, value] = [...byClass.entries()].sort((a, b) => b[1] - a[1])[0] as [AssetClass, number];
  const label = CLASS_META[largest].label;
  const count = `${held.length} ${plural(held.length, ["ativo", "ativos"])}`;
  if (byClass.size === 1) return held.length === 1 ? `1 ativo, em ${label}` : `${count}, todos em ${label}`;
  return `${count} em ${byClass.size} classes; ${label} é a maior, com ${formatPercent((value / total) * 100)} da carteira`;
}
