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
 * empatadas, todas ("3 em Proventos e 3 em Rentabilidade"); todos numa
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
 * A resposta da tela à pergunta do título ("A carteira está dentro das suas
 * regras?"), no `summary` do cabeçalho: quantas regras medidas passaram do
 * limite da pessoa e onde está a maior parte. Fato contra as regras dela,
 * nunca juízo da carteira.
 */
export function analysisAnswer(dimensions: readonly Dimension[], attention: number, measured: number): string {
  if (measured === 0) return "Ainda não há o que medir: as regras precisam de ativos, metas e proventos.";
  if (attention === 0) {
    return measured === 1
      ? "Está: a regra medida está dentro do seu limite."
      : `Está: as ${measured} regras medidas estão dentro dos seus limites.`;
  }
  const passed = `${attention} das ${measured} regras medidas ${plural(attention, ["passou", "passaram"])} do seu limite`;
  const where = attentionWhere(dimensions);
  if (!where) return `${passed}.`;
  // "em Diversificação" e "todos em …" seguem com vírgula; a lista ("6 em …") com dois-pontos.
  return /^(em|todos) /.test(where) ? `${passed}, ${where}.` : `${passed}: ${where}.`;
}

/**
 * "O seu número" das pontuações: a dimensão com a menor pontuação, com a
 * conta ("Diversificação tem a menor pontuação: 3 de 9 regras medidas dentro
 * do limite"). Todas em 100%, diz isso; sem regra medida, nada (`undefined`).
 */
export function scoresReading(dimensions: readonly Dimension[]): string | undefined {
  const measured = dimensions.filter((dimension) => dimension.score.measured > 0);
  if (measured.length === 0) return undefined;
  const share = (dimension: Dimension) => dimension.score.ok / dimension.score.measured;
  const lowest = Math.min(...measured.map(share));
  if (lowest >= 1) {
    const [only] = measured;
    return measured.length === 1 && only
      ? `${DIMENSION_TEXT[only.id].title} tem todas as regras medidas dentro do limite.`
      : `As ${measured.length} dimensões medidas têm todas as regras dentro do limite.`;
  }
  const bottom = measured.filter((dimension) => share(dimension) === lowest);
  const names = joinNames(bottom.map((dimension) => DIMENSION_TEXT[dimension.id].title));
  const counts = bottom.map(
    (dimension) => `${dimension.score.ok} de ${dimension.score.measured} ${plural(dimension.score.measured, ["regra medida", "regras medidas"])}`,
  );
  const verb = bottom.length === 1 ? "tem" : "têm";
  return `${names} ${verb} a menor pontuação: ${joinNames(counts)} dentro do limite.`;
}
