/*
 * As frases e as marcas da curva dos Objetivos (docs/design.md, "Gráficos e
 * números"). O título do gráfico é a frase do cenário base, que já existe
 * (`baseText`); aqui ficam o ponto onde a linha do base cruza a meta (a data
 * que o cartão cita, marcada no desenho), as outras datas do cartão numa lista
 * de definição e o resumo para o leitor de tela, que começa pela conclusão.
 * É sempre cenário com premissas à vista, nunca promessa.
 */

import type { Assumptions, CurvePoint, Objective, Projection, Scenarios } from "../../api/objectivesTypes";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { formatMonth, shortDate } from "../../lib/objectives";

/** Onde a linha do base cruza a meta: a posição no eixo do tempo (de 0 a 1) e o mês. */
export type Crossing = { fraction: number; month: string };

/**
 * O cruzamento da linha do cenário base com a meta, na leitura que a curva
 * mostra. A data é a do servidor (`projection`, a mesma conta da curva:
 * docs/projecao.md, "A curva"); aqui ela só é posta na escala dos pontos, que
 * vêm de `step` em `step` meses, interpolando entre os dois vizinhos. Sem data
 * (já chegou, mais de 100 anos, não chega) ou fora da curva: sem ponto.
 */
export function crossingPoint(points: readonly CurvePoint[], projection: Projection | null): Crossing | null {
  if (projection?.state !== "eta" || projection.months === null || !projection.month) return null;
  const count = points.length;
  const first = points[0];
  const last = points[count - 1];
  if (count < 2 || !first || !last) return null;
  const months = projection.months;
  if (months < first.months || months > last.months) return null;
  const after = points.findIndex((point) => point.months >= months);
  const right = points[after];
  const left = points[Math.max(after - 1, 0)];
  if (!right || !left) return null;
  const span = right.months - left.months;
  const index = span > 0 ? after - 1 + (months - left.months) / span : after;
  return { fraction: index / (count - 1), month: formatMonth(projection.month) };
}

/** De que lado de cada marca fica o texto, para nada cobrir a linha do base. */
export type LabelLayout = {
  /**
   * A data do cruzamento: acima e à esquerda do ponto na metade direita do
   * gráfico (ali a linha do base ainda está abaixo da meta), abaixo e à direita
   * na metade esquerda (ali ela já passou para cima). Os dois lados só cruzam a
   * faixa transparente dos cenários.
   */
  crossing: "above-left" | "below-right";
  /**
   * O rótulo "Meta": no começo da linha, acima dela (a curva parte de baixo);
   * abaixo dela quando a curva já parte da meta; no fim quando o ponto do
   * cruzamento está colado no começo.
   */
  target: "start-above" | "start-below" | "end-above";
};

export function labelLayout(crossing: Crossing | null, startsAtTarget: boolean): LabelLayout {
  const side = crossing && crossing.fraction < 0.5 ? "below-right" : "above-left";
  if (startsAtTarget) return { crossing: side, target: "start-below" };
  if (crossing && crossing.fraction < 0.15) return { crossing: side, target: "end-above" };
  return { crossing: side, target: "start-above" };
}

/** Uma linha da lista de datas do cartão. */
export type DateRow = { id: "optimistic" | "pessimistic" | "range" | "other"; label: string; value: string };

/** A data do base na outra leitura: "ago/2035 no base", "mais de 100 anos", "não chega". */
export function otherValue(projection: Projection): string {
  return projection.state === "eta" ? `${shortDate(projection)} no base` : shortDate(projection);
}

/**
 * As outras datas do objetivo, depois do título (o base na leitura escolhida),
 * numa lista de definição como a das premissas: a faixa, do otimista ao
 * pessimista na mesma leitura (uma linha só quando os dois caem no mesmo mês),
 * e o base na outra leitura, com o nome dela (decisão 5: reais de hoje no
 * título, reais da época ao lado).
 */
export function dateRows(scenarios: Scenarios, basis: "nominal" | "today" = "today"): DateRow[] {
  const early = shortDate(scenarios.optimistic[basis]);
  const late = shortDate(scenarios.pessimistic[basis]);
  const range: DateRow[] =
    early === late
      ? [{ id: "range", label: "Otimista e pessimista", value: early }]
      : [
          { id: "optimistic", label: "Otimista", value: early },
          { id: "pessimistic", label: "Pessimista", value: late },
        ];
  const other =
    basis === "today"
      ? { label: "Em reais da época", value: otherValue(scenarios.base.nominal) }
      : { label: "Em reais de hoje", value: otherValue(scenarios.base.today) };
  return [...range, { id: "other", ...other }];
}

type SummaryInput = {
  name: string;
  /** "em reais da época" / "em reais de hoje". */
  reading: string;
  projection: Projection | null;
  crossing: Crossing | null;
  /** A meta já escrita pela tela (passa pelo "ocultar valores"). */
  target: string;
  /** Os valores da curva já escritos: o de hoje, o do fim e os outros cenários no fim. */
  start: string;
  end: string;
  endMonth: string;
  low: string;
  high: string;
};

/** A frase da conclusão do desenho: quando o base chega à meta, ou por que não há ponto. */
function conclusion({ projection, crossing, target }: Pick<SummaryInput, "projection" | "crossing" | "target">): string {
  if (crossing) return `no cenário base, a meta de ${target} chega em ${crossing.month}`;
  if (projection?.state === "reached") return `no cenário base, a curva já parte da meta de ${target}`;
  return `no cenário base, a curva não chega à meta de ${target} no período do gráfico`;
}

/**
 * O resumo do desenho para o leitor de tela: começa pela conclusão (o ponto
 * marcado) e depois traz os números da curva.
 */
export function curveSummary(input: SummaryInput): string {
  return `${input.name}, ${input.reading}: ${conclusion(input)}. A curva vai de ${input.start} hoje a ${input.end} em ${input.endMonth}, entre ${input.low} e ${input.high} nos outros cenários.`;
}

/**
 * As premissas de um objetivo em uma linha, à vista no cartão: o aporte, o que
 * faz o dinheiro crescer (a rentabilidade acima da inflação; na renda, o
 * crescimento dos proventos), o destino dos proventos e a inflação. "R$ 2.400,00
 * por mês · 5,10% ao ano acima da inflação · proventos reinvestidos · inflação de
 * 4,25% ao ano". Todas as premissas,
 * com o valor e de onde vem cada uma, ficam no ⓘ ao lado; todas se trocam em
 * "Editar". O R$ passa pela máscara do olho fechado.
 */
export function premiseSummary(objective: Pick<Objective, "kind">, assumptions: Assumptions, money: Money): string {
  const contribution = `${money.brl(assumptions.monthly_contribution)} por mês`;
  const income = assumptions.reinvest_income ? "proventos reinvestidos" : "proventos retirados todo mês";
  const inflation = `inflação de ${formatPercent(assumptions.inflation_percent, 2)} ao ano`;
  if (objective.kind === "monthly_income") {
    return `${contribution} · ${income}, crescendo ${formatPercent(assumptions.income_growth_percent, 2)} ao ano acima da inflação · ${inflation}`;
  }
  return `${contribution} · ${formatPercent(assumptions.real_return_percent, 2)} ao ano acima da inflação · ${income} · ${inflation}`;
}
