import type { Dimension } from "../../api/analysisTypes";
import { DIMENSION_TEXT } from "../../lib/analysisText";
import { joinNames, plural } from "../../lib/format";

/*
 * O veredito da Análise (docs/design.md, "Gráficos e números"): quantos
 * pontos passaram do limite da pessoa e onde eles estão. Fato, nunca conselho.
 */

/** Quantos pontos a ver uma dimensão tem: as regras medidas que não estão ok. */
export function warningsOf(dimension: Dimension): number {
  return Math.max(dimension.score.measured - dimension.score.ok, 0);
}

/**
 * Onde estão os pontos a ver: a dimensão com mais ("6 em Diversificação");
 * empatadas, todas ("3 em Dividendos e 3 em Rentabilidade"); todos numa
 * dimensão só, "todos em Diversificação". `null` sem ponto a ver.
 */
export function attentionWhere(dimensions: readonly Dimension[]): string | null {
  const counts = dimensions.map((dimension) => ({ title: DIMENSION_TEXT[dimension.id].title, count: warningsOf(dimension) }));
  const total = counts.reduce((sum, item) => sum + item.count, 0);
  const most = Math.max(0, ...counts.map((item) => item.count));
  if (most === 0) return null;
  const top = counts.filter((item) => item.count === most);
  if (top.length === 1 && most === total) return most === 1 ? `em ${top[0]?.title}` : `todos em ${top[0]?.title}`;
  return joinNames(top.map((item) => `${item.count} em ${item.title}`));
}

/**
 * A linha de baixo do veredito quando há ponto a ver: onde eles estão e de
 * quantas regras medidas saíram ("6 em Diversificação; 13 das 26 regras
 * medidas passaram do limite."). Curta de propósito: cabe numa linha no
 * cartão do veredito em 1920.
 */
export function verdictHint(dimensions: readonly Dimension[], attention: number, measured: number): string {
  const passed = `${attention} das ${measured} regras medidas ${plural(attention, ["passou", "passaram"])} do limite.`;
  const where = attentionWhere(dimensions);
  if (!where) return `${passed.charAt(0).toUpperCase()}${passed.slice(1)}`;
  return `${where.charAt(0).toUpperCase()}${where.slice(1)}${attention === 1 ? ":" : ";"} ${passed}`;
}
