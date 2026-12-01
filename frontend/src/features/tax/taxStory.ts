import type { DarfCode, Exemption, TaxMonths } from "../../api/taxTypes";
import type { Status } from "../../components/DataTable";
import { isoDay } from "../../lib/dates";
import type { Money } from "../../lib/money";
import { monthName, periodName } from "./taxText";

/*
 * As frases que contam o imposto (docs/design.md, "Título-conclusão"): a
 * resposta do topo de Impostos (há DARF em atraso? a pagar?) e o título do
 * isentômetro (quanto ainda cabe). Fato, nunca conselho; o R$ passa pela
 * máscara do olho fechado. Os valores de imposto vão com centavos: são o que
 * se paga, e o compacto arredondaria para cima o que ainda cabe.
 */

/** Um DARF que se paga (R$ 10 ou mais) e ainda não foi marcado como pago. */
export type OpenDarf = { year: number; month: number; code: DarfCode; amount: number; due: string; overdue: boolean };

/**
 * Os DARF em aberto de todos os anos lidos, do vencimento mais antigo ao mais
 * novo. Em atraso é o que venceu antes de hoje (o "hoje" de Brasília, que vem
 * do servidor); vencer hoje ainda é a pagar.
 */
export function openDarfs(years: TaxMonths[]): OpenDarf[] {
  const open: OpenDarf[] = [];
  for (const data of years) {
    for (const month of data.months) {
      for (const darf of month.darfs) {
        if (!darf.payable || darf.paid !== null) continue;
        open.push({
          year: month.year,
          month: month.month,
          code: darf.code,
          amount: darf.amount,
          due: darf.due_date,
          overdue: darf.due_date < data.today,
        });
      }
    }
  }
  return open.sort((a, b) => a.due.localeCompare(b.due) || a.code.localeCompare(b.code));
}

export type YearMonthRef = { year: number; month: number };

/**
 * A resposta do topo de Impostos, em peças: o selo (o mesmo `StatusPill` da
 * tabela), a frase até os meses, os meses (que a tela transforma em links para
 * a linha da tabela) e o que vem depois.
 */
export type DarfAnswer = {
  status: Status;
  pill: string;
  lead: string;
  months: YearMonthRef[];
  tail: string;
};

/** Quantos meses a frase lista antes de citar só o mais antigo. */
const MAX_MONTHS = 3;

const sum = (list: OpenDarf[]) => list.reduce((total, darf) => total + darf.amount, 0);

/** Os meses dos DARF, um por mês (o 6015 e o 4600 do mesmo mês são um link só), na ordem do vencimento. */
function distinctMonths(list: OpenDarf[]): YearMonthRef[] {
  const seen = new Set<string>();
  const months: YearMonthRef[] = [];
  for (const darf of list) {
    const key = `${darf.year}-${darf.month}`;
    if (seen.has(key)) continue;
    seen.add(key);
    months.push({ year: darf.year, month: darf.month });
  }
  return months;
}

/** `1 DARF de R$ 448,80` / `3 DARFs somam R$ 1.498,80`. */
const amountText = (list: OpenDarf[], money: Money) =>
  list.length === 1 ? `1 DARF de ${money.brl(sum(list))}` : `${list.length} DARFs somam ${money.brl(sum(list))}`;

/**
 * A resposta do topo. Em atraso vence tudo: `Em atraso: 3 DARFs somam R$
 * 1.498,80: junho de 2025, maio de 2026 e setembro de 2026.`, e os a pagar vão
 * no fim (`Mais 1 a pagar até 30/12/2026.`). Sem atraso, os a pagar com o
 * vencimento. Sem nada: `Em dia: Nenhum DARF em aberto.`
 */
export function darfAnswer(open: OpenDarf[], money: Money): DarfAnswer {
  const overdue = open.filter((darf) => darf.overdue);
  const upcoming = open.filter((darf) => !darf.overdue);
  const firstDue = upcoming[0] ? isoDay(upcoming[0].due, true) : "";
  if (overdue.length > 0) {
    const months = distinctMonths(overdue);
    const many = months.length > MAX_MONTHS;
    let tail = "";
    if (upcoming.length === 1) tail = ` Mais 1 a pagar até ${firstDue}.`;
    else if (upcoming.length > 1) tail = ` Mais ${upcoming.length} a pagar; o primeiro vence em ${firstDue}.`;
    return {
      status: "bad",
      pill: "Em atraso",
      lead: `${amountText(overdue, money)}${many ? "; o mais antigo é de " : ": "}`,
      months: many ? months.slice(0, 1) : months,
      tail,
    };
  }
  if (upcoming.length > 0) {
    const when = upcoming.length === 1 ? ` até ${firstDue}` : `; o primeiro vence em ${firstDue}`;
    return { status: "attention", pill: "A pagar", lead: `${amountText(upcoming, money)}${when}: `, months: distinctMonths(upcoming), tail: "" };
  }
  return { status: "ok", pill: "Em dia", lead: "Nenhum DARF em aberto", months: [], tail: "" };
}

/** `a, b e c`. */
export function listJoin(items: string[]): string {
  if (items.length <= 1) return items.join("");
  return `${items.slice(0, -1).join(", ")} e ${items.at(-1)}`;
}

/** A resposta inteira em texto (o que o leitor de tela ouve, e o que o teste confere). */
export function darfAnswerText(answer: DarfAnswer): string {
  const months = listJoin(answer.months.map((m) => periodName(m.year, m.month)));
  return `${answer.pill}: ${answer.lead}${months}.${answer.tail}`;
}

/** O mês do isentômetro: o de hoje no ano de hoje, dezembro num ano que passou. */
export type MeterMonth = { year: number; month: number; past: boolean };

/**
 * O título do isentômetro, pelo limite de vendas de ações do mês. No mês de
 * hoje: `Ainda cabem R$ 8.000,00 em vendas de ações isentas em novembro` ou
 * `As vendas de ações de novembro passaram R$ 5.000,00 do limite de isenção`
 * (`sales > limit` é o que tira a isenção; no limite exato ainda é isento).
 * Num mês que passou, no passado (`… ficaram R$ X abaixo do limite …`).
 */
export function exemptionTitle(exemption: Pick<Exemption, "sales" | "limit" | "remaining" | "exempt">, at: MeterMonth, money: Money): string {
  const name = at.past ? periodName(at.year, at.month) : monthName(at.month);
  if (!exemption.exempt) {
    return `As vendas de ações de ${name} passaram ${money.brl(exemption.sales - exemption.limit)} do limite de isenção`;
  }
  if (at.past) {
    if (exemption.sales === 0) return `Nenhuma venda de ações em ${name}`;
    return `As vendas de ações de ${name} ficaram ${money.brl(exemption.remaining)} abaixo do limite de isenção`;
  }
  if (exemption.remaining <= 0) return `As vendas de ações de ${name} chegaram ao limite de isenção`;
  return `Ainda cabem ${money.brl(exemption.remaining)} em vendas de ações isentas em ${name}`;
}

/** O que a declaração do ano tem para preencher: itens de Bens e Direitos, linhas de rendimento e meses de renda variável (`null` sem as fichas ainda). */
export type DeclarationCounts = { year: number; assets: number; incomes: number; months: number | null };

function counted(count: number, [one, many]: [string, string]): string {
  return `${count} ${count === 1 ? one : many}`;
}

/**
 * O título da declaração: quanto há para preencher no programa, ficha a
 * ficha. `Declaração de 2025: 7 bens, 4 linhas de rendimento e 3 meses de
 * renda variável`. Sem nada, diz isso; sem as fichas carregadas, fica nos
 * bens e rendimentos. Contagem, não valor: nada a mascarar.
 */
export function declarationTitle({ year, assets, incomes, months }: DeclarationCounts): string {
  const parts: string[] = [];
  if (assets > 0) parts.push(counted(assets, ["bem", "bens"]));
  if (incomes > 0) parts.push(counted(incomes, ["linha de rendimento", "linhas de rendimento"]));
  if (months !== null && months > 0) parts.push(counted(months, ["mês de renda variável", "meses de renda variável"]));
  if (parts.length === 0) return `Declaração de ${year}: nada da carteira para preencher`;
  return `Declaração de ${year}: ${listJoin(parts)}`;
}

/** Até que mês a declaração do ano que passou está na temporada de entrega (a Receita recebe até o fim de maio). */
const DECLARATION_SEASON_END = 5;

/**
 * O ano que a página da declaração abre: de janeiro a maio, o ano que passou
 * (é ele que se entrega agora, se tem regra); no resto do ano, o de hoje, para
 * ir conferindo; sem regra para ele, o último com regra. `null` sem ano com
 * regra. É só o ano que abre: os chips trocam.
 */
export function declarationYear(covered: readonly number[], today: Date): number | null {
  if (covered.length === 0) return null;
  const year = today.getFullYear();
  if (today.getMonth() + 1 <= DECLARATION_SEASON_END && covered.includes(year - 1)) return year - 1;
  if (covered.includes(year)) return year;
  const before = covered.filter((y) => y <= year);
  return before.length > 0 ? Math.max(...before) : Math.min(...covered);
}

/**
 * A linha sob "Como cada mês foi apurado": quantos meses têm conta para ver e
 * o que cada um mostra ao abrir. O painel fica aberto, com os meses à vista;
 * cada mês é uma linha que abre.
 */
export function detailsSubtitle(count: number): string {
  const months = count === 1 ? "1 mês com movimento" : `${count} meses com movimento`;
  return `${months}; abra um mês para ver as vendas, a compensação do prejuízo e o IR retido na fonte`;
}

/**
 * O título do que ficou fora da conta: quantos itens, ou que nada ficou. A
 * lista vem embaixo, aberta, com o motivo de cada um.
 */
export function skippedTitle(count: number): string {
  if (count === 0) return "Nada do seu livro ficou fora da conta";
  return count === 1 ? "1 item ficou fora da conta" : `${count} itens ficaram fora da conta`;
}
