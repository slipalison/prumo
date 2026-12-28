import type { AssetClass } from "../../api/types";
import { CLASS_META } from "../../lib/assetClasses";
import { formatPercent } from "../../lib/format";
import { classGaps, goalLeads, hasTargets, type ClassGap, type ClassShare } from "./portfolioStory";

/*
 * O desenho das Faixas do quadro da meta, sem tela nenhuma: a ordem das
 * classes, a posição de cada uma nas duas faixas (a carteira de hoje e a
 * divisão da meta) e a fita que liga uma à outra. Tudo em % da largura, para o
 * desenho acompanhar o painel sem se medir; só o vão e o texto dentro da faixa
 * precisam dos pixels.
 */

/** Um trecho de faixa: onde começa e quanto ocupa, em % da largura. */
export type BandSpan = { start: number; size: number };

export type GoalBand = ClassGap & {
  /** É uma das classes do título (`goalLeads`): vem em destaque. */
  lead: boolean;
  /** O trecho na faixa de hoje; `size` 0 na classe sem dinheiro. */
  today: BandSpan;
  /** O trecho na faixa da meta; `size` 0 na classe com meta zero. */
  goal: BandSpan;
  /** O contorno da fita, num desenho de 100 de largura por `ribbonHeight` de altura. */
  ribbon: string;
};

type BandOptions = {
  /** A largura das faixas em pixels: dela sai o vão entre as classes, que é igual em qualquer tela. */
  width: number;
  /** O vão entre duas classes, em pixels. */
  gap: number;
  /** A altura das fitas, em pixels. */
  ribbonHeight: number;
  /** A ordem a manter (quem está apontando ou lendo não perde o alvo); sem ela, a de `bandOrder`. */
  order?: readonly AssetClass[];
};

/** O menor trecho que ainda se vê, em pixels: a classe de 0,3% continua na faixa. */
const MIN_PIXELS = 2;

/** Quanto da altura a fita desce reta antes de virar: 0 é uma linha, 0,5 é um S fechado, que afina no meio. */
const BEND = 0.34;

/**
 * As classes da mais acima para a mais abaixo da meta. Com esta ordem as fitas
 * nunca se cruzam e as duas classes do título ficam nas pontas: à esquerda o que
 * sobra, à direita o que falta. No empate, a maior primeiro. Sem meta nenhuma, da
 * maior para a menor fatia.
 */
export function bandOrder(classes: readonly ClassShare[]): ClassGap[] {
  const rows = classGaps(classes);
  if (!hasTargets(classes)) return rows.filter((row) => row.current > 0).sort((a, b) => b.current - a.current);
  return rows.sort((a, b) => b.gap - a.gap || b.current - a.current);
}

/** O trecho sem os vãos: a borda de fora da faixa inteira não perde nada, e nenhuma classe com valor some. */
function inset(start: number, size: number, gap: number, min: number): BandSpan {
  if (size <= 0) return { start, size: 0 };
  const left = start > 0.001 ? gap / 2 : 0;
  const right = start + size < 99.999 ? gap / 2 : 0;
  const room = Math.max(size - left - right, Math.min(size, min));
  return { start: start + (size - room) * (left + right > 0 ? left / (left + right) : 0), size: room };
}

const round = (value: number) => Number(value.toFixed(3));

/** A fita: do trecho de hoje, em cima, ao da meta, embaixo. Com um lado de tamanho zero ela nasce (ou fecha) num ponto. */
function ribbonPath(today: BandSpan, goal: BandSpan, height: number): string {
  const [topLeft, topRight] = [round(today.start), round(today.start + today.size)];
  const [bottomLeft, bottomRight] = [round(goal.start), round(goal.start + goal.size)];
  const [near, far] = [round(height * BEND), round(height * (1 - BEND))];
  return `M${topLeft} 0L${topRight} 0C${topRight} ${near} ${bottomRight} ${far} ${bottomRight} ${height}L${bottomLeft} ${height}C${bottomLeft} ${far} ${topLeft} ${near} ${topLeft} 0Z`;
}

/** As linhas na ordem pedida, se ela ainda tem as mesmas classes. */
function arranged(rows: ClassGap[], order: readonly AssetClass[] | undefined): ClassGap[] {
  if (order?.length !== rows.length || !rows.every((row) => order.includes(row.assetClass))) return rows;
  return [...rows].sort((a, b) => order.indexOf(a.assetClass) - order.indexOf(b.assetClass));
}

/** As duas faixas e as fitas, na ordem de `bandOrder`. */
export function goalBands(classes: readonly ClassShare[], { width, gap, ribbonHeight, order }: BandOptions): GoalBand[] {
  const rows = arranged(bandOrder(classes), order);
  const leads = new Set(goalLeads(classes).map((lead) => lead.assetClass));
  // Metas que não somam 100 deixam o fim da faixa vazio; o arredondamento das fatias não passa da borda.
  const sum = (pick: (row: ClassGap) => number) => rows.reduce((total, row) => total + pick(row), 0);
  const scaleToday = 100 / Math.max(sum((row) => row.current), 100);
  const scaleGoal = 100 / Math.max(sum((row) => row.target), 100);
  const space = (gap / Math.max(width, 1)) * 100;
  const min = (MIN_PIXELS / Math.max(width, 1)) * 100;
  let todayAt = 0;
  let goalAt = 0;
  return rows.map((row) => {
    const today = inset(todayAt, row.current * scaleToday, space, min);
    const goal = inset(goalAt, row.target * scaleGoal, space, min);
    todayAt += row.current * scaleToday;
    goalAt += row.target * scaleGoal;
    return { ...row, lead: leads.has(row.assetClass), today, goal, ribbon: ribbonPath(today, goal, ribbonHeight) };
  });
}

/** Largura estimada, em pixels, de um caractere do texto da faixa (13 px, meio negrito); erra para mais. */
const CHAR = 7.1;
/** O recuo do texto nas duas bordas do trecho, em pixels. */
const LABEL_PAD = 18;
/** Só o número, que pode chegar mais perto da borda: a largura de um algarismo na faixa de hoje e na da meta, que tem texto menor. */
const DIGIT = 7.9;
const DIGIT_SMALL = 6.9;
const NUMBER_PAD = 7;

export type BandLabel = { name: string | null; percent: string | null };

/**
 * O texto que cabe dentro de um trecho da faixa: o nome e o número; depois o
 * nome curto e o número; depois só o número; depois nada. O que sai daqui
 * continua escrito na célula da classe, embaixo. Na faixa da meta
 * (`numberOnly`) vai só o número: o nome já está em cima.
 */
export function bandLabel(assetClass: AssetClass, percent: number, pixels: number, numberOnly = false): BandLabel {
  const text = formatPercent(percent);
  const { label, shortLabel } = CLASS_META[assetClass];
  const fits = (content: string) => !numberOnly && content.length * CHAR + LABEL_PAD <= pixels;
  if (fits(`${label} ${text}`)) return { name: label, percent: text };
  if (fits(`${shortLabel} ${text}`)) return { name: shortLabel, percent: text };
  const number = text.length * (numberOnly ? DIGIT_SMALL : DIGIT) + NUMBER_PAD;
  return { name: null, percent: number <= pixels ? text : null };
}
