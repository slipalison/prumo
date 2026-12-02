import type { AgendaEvent, AgendaEventType } from "../../api/agendaTypes";
import type { Money } from "../../lib/money";

/*
 * A resposta do topo da Agenda (docs/design.md, "Pergunta e resposta no topo
 * da tela"): o que vem no período, contado por tipo, com quanto entra em
 * pagamentos. É fato, nunca conselho: diz o que está marcado, não o que fazer.
 */

/** Quantos tipos a frase cita antes de juntar o resto em "mais N eventos". */
const MAX_PARTS = 4;

/** A ordem da frase: o dinheiro primeiro, depois o que mexe no provento, os documentos e o calendário. */
const SENTENCE_ORDER: AgendaEventType[] = [
  "income_payment",
  "income_record",
  "unusual_income",
  "results",
  "material_fact",
  "notice",
  "maturity",
  "market_closed",
];

const NOUN: Record<AgendaEventType, [singular: string, plural: string]> = {
  income_payment: ["pagamento", "pagamentos"],
  income_record: ["data com", "datas com"],
  unusual_income: ["provento fora do padrão", "proventos fora do padrão"],
  results: ["resultado", "resultados"],
  material_fact: ["fato relevante", "fatos relevantes"],
  notice: ["comunicado ou aviso", "comunicados e avisos"],
  maturity: ["vencimento de título", "vencimentos de títulos"],
  market_closed: ["dia sem pregão", "dias sem pregão"],
};

const counted = (count: number, [singular, plural]: [string, string]) => `${count} ${count === 1 ? singular : plural}`;

/** `a, b e c`. */
function joinParts(parts: string[]): string {
  if (parts.length <= 1) return parts.join("");
  return `${parts.slice(0, -1).join(", ")} e ${parts.at(-1)}`;
}

/**
 * Os eventos do período em uma frase: `3 pagamentos (R$ 145,00), 2 datas com e
 * 1 resultado`. O pagamento leva a soma do líquido (com `~` quando algum valor
 * ainda é estimado); a soma passa pela máscara do olho fechado. Mais de quatro
 * tipos: os três primeiros (o dinheiro antes) e "mais N eventos".
 */
export function eventsSentence(events: AgendaEvent[], money: Money): string {
  const byType = new Map<AgendaEventType, AgendaEvent[]>();
  for (const event of events) byType.set(event.type, [...(byType.get(event.type) ?? []), event]);
  const present = SENTENCE_ORDER.filter((type) => byType.has(type));
  const parts = present.map((type) => {
    const list = byType.get(type) ?? [];
    const text = counted(list.length, NOUN[type]);
    if (type !== "income_payment") return text;
    const total = list.reduce((sum, event) => sum + (event.income?.net ?? 0), 0);
    const estimated = list.some((event) => event.income?.state === "undated");
    return `${text} (${estimated ? "~" : ""}${money.compact(total)})`;
  });
  if (parts.length <= MAX_PARTS) return joinParts(parts);
  const shown = parts.slice(0, MAX_PARTS - 1);
  const rest = present.slice(MAX_PARTS - 1).reduce((sum, type) => sum + (byType.get(type)?.length ?? 0), 0);
  return joinParts([...shown, `mais ${counted(rest, ["evento", "eventos"])}`]);
}

/**
 * A resposta do topo para um período: `Nos próximos 30 dias: 2 pagamentos (R$
 * 18,50), 1 data com e 1 resultado.` Sem evento, diz que não há nada (e que é
 * com os filtros, quando eles estreitam a lista).
 */
export function agendaAnswer(events: AgendaEvent[], period: string, money: Money, narrowed: boolean): string {
  const filters = narrowed ? " com esses filtros" : "";
  if (events.length === 0) return `Nada na agenda ${period.charAt(0).toLowerCase()}${period.slice(1)}${filters}.`;
  return `${period}${filters}: ${eventsSentence(events, money)}.`;
}
