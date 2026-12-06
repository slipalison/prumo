import { markOf } from "../../api/strategyAdapter";
import type { StudyAdded, StudyAnswers, StudyClass, StudyIncome, StudyItem, StudyKind, StudyList, StudyStatus } from "../../api/studyListTypes";
import { formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { markText } from "../strategy/strategyStory";

/*
 * A lista de estudo dos EUA (proposta de Metas § 4.3.6): até 100 papéis dos
 * EUA que ganham a régua (as respostas automáticas das perguntas da pessoa) e
 * a renda por cota sem estar na carteira. Fatos com número, nunca conselho:
 * estar na lista não é recomendação.
 */

/** O aviso fixo da lista: aparece sempre, com a lista vazia ou cheia. */
export const STUDY_NOTICE =
  "Estar na lista não é recomendação. A régua mostra só o que o dado público responde das suas perguntas: antes de um papel daqui entrar num aporte, estude-o, cadastre-o e responda o questionário inteiro.";

export const STUDY_KIND_LABEL: Record<StudyKind, string> = {
  stock: "Ação dos EUA",
  reit: "REIT",
  etf: "ETF dos EUA",
};

export const STUDY_CLASS_LABEL: Record<StudyClass, string> = {
  intl_stocks: "Ações Internacionais",
  us_reits: "REITs",
};

const STATUS_TEXT: Record<StudyStatus, string> = {
  ready: "lido",
  pending: "lendo: a SEC e o Yahoo leem na próxima volta (em até um dia)",
  sec_disabled: "fora da régua: a leitura da SEC está desligada no servidor",
  no_sec_data: "fora da régua: a SEC não tem balanço deste papel",
};

/** O estado da leitura, em uma frase. */
export function statusText(status: StudyStatus): string {
  return STATUS_TEXT[status];
}

/** Fora da régua: a SEC desligada ou sem o papel. */
export function outOfScale(status: StudyStatus): boolean {
  return status === "sec_disabled" || status === "no_sec_data";
}

/** "3 de 100 papéis"; cheia, "100 de 100: a lista está cheia". */
export function countText(list: Pick<StudyList, "count" | "limit">): string {
  if (list.count >= list.limit) return `${list.count} de ${list.limit}: a lista está cheia`;
  return `${list.count} de ${list.limit} ${plural(list.limit, ["papel", "papéis"])}`;
}

/** O título do painel: quantos papéis estão na lista. */
export function studyTitle(count: number): string {
  if (count === 0) return "Lista de estudo dos EUA";
  return `${count} ${plural(count, ["papel", "papéis"])} dos EUA na lista de estudo`;
}

/** "6 sim · 1 não · 2 sem dado". */
export function answersLine(answers: StudyAnswers): string {
  return `${answers.yes} sim · ${answers.no} não · ${answers.no_data} sem dado`;
}

/** Embaixo da linha: de quantos critérios calculáveis, ou por que não há. */
export function answersDetail(item: Pick<StudyItem, "answers" | "status">): string {
  if (item.answers) {
    const rules = item.answers.rules;
    return `de ${rules} ${plural(rules, ["critério calculável seu", "critérios calculáveis seus"])}`;
  }
  if (outOfScale(item.status)) return "fora da régua";
  return "ainda sem resposta: calcula depois da leitura";
}

/** "0,47% pela média de 5 anos" (ou de n anos); sem preço, sem rendimento. */
export function yieldLine(income: StudyIncome): string {
  if (withoutHistory(income)) return "sem histórico de proventos na fonte";
  if (income.yield_percent === null) return "sem preço em reais para o rendimento";
  const years = income.years;
  const base = years >= 2 ? `pela média de ${years} anos` : "pelos 12 meses";
  return `${formatPercent(income.yield_percent, 2)} ${base}`;
}

/** "0,52% nos 12 meses", sempre ao lado da média. */
export function yield12mLine(income: StudyIncome): string | null {
  if (income.yield_12m_percent === null) return null;
  return `${formatPercent(income.yield_12m_percent, 2)} nos 12 meses`;
}

/** As marcas da renda por cota, cada uma com o nome escrito (as mesmas de Estratégias). */
export function incomeMarks(income: StudyIncome, money: Money): string[] {
  return income.marks.filter((mark) => mark.code !== NO_SOURCE).map((mark) => markText(markOf(mark), money));
}

const NO_SOURCE = "no_source_history";

/** O Yahoo não tem o papel: a linha de rendimento já diz isso. */
function withoutHistory(income: StudyIncome): boolean {
  return income.marks.some((mark) => mark.code === NO_SOURCE);
}

/** O fato que importa da lista (a contagem já vai no título e embaixo do formulário). */
export function studySummary(list: StudyList): string {
  if (list.count === 0) return "Nenhum papel dos EUA na lista de estudo.";
  const outside = list.items.filter((i) => outOfScale(i.status)).length;
  const reading = list.items.filter((i) => i.status === "pending").length;
  const parts: string[] = [];
  if (list.count >= list.limit) parts.push("A lista está cheia.");
  if (list.sec_disabled) parts.push("A leitura da SEC está desligada: os papéis ficam fora da régua até ela voltar.");
  else if (outside > 0) parts.push(`${outside} ${plural(outside, ["fica", "ficam"])} fora da régua, com o motivo.`);
  if (reading > 0) parts.push(`${reading} ainda em leitura.`);
  return parts.length > 0 ? parts.join(" ") : "Todos lidos: a régua e o rendimento de cada papel estão na tabela.";
}

/** A frase depois de pôr: entrou agora, ou já estava (e a classe ficou a escolhida). */
export function addedText(added: StudyAdded): string {
  const label = STUDY_CLASS_LABEL[added.asset_class];
  if (added.created) return `${added.symbol} entrou na lista de estudo como ${label}. A leitura vem na próxima volta das tarefas.`;
  return `${added.symbol} já estava na lista de estudo; a classe ficou ${label}.`;
}
