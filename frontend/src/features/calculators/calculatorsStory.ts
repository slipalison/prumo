import { durationText, MAX_MONTHS, type IncomeNeed, type MagicNumber, type Reserve } from "../../lib/calculators";
import { formatBRLPerShare, formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";

/*
 * Os títulos e as frases das calculadoras: a conclusão de cada conta em uma
 * frase, em fato ("faltam 37 cotas"), nunca em conselho. Funções puras; todo R$
 * e quantidade da pessoa passa por `Money` (o olho fechado vira máscara).
 */

const SHARES: [string, string] = ["cota", "cotas"];

/**
 * Juros compostos: com meta, o tempo até ela; sem meta, o saldo no horizonte.
 * `months` é o resultado de `monthsToTarget` (`null` = não chega em 100 anos).
 */
export function compoundTitle(
  input: { target: number; months: number | null; horizonYears: number; balance: number },
  money: Money,
): string {
  if (input.target > 0) {
    if (input.months === null) return `Neste cenário, o saldo não chega a ${money.brl(input.target)} em ${MAX_MONTHS / 12} anos`;
    if (input.months === 0) return `Neste cenário, o que você já tem cobre ${money.brl(input.target)}`;
    return `Neste cenário, o saldo chega a ${money.brl(input.target)} em ${durationText(input.months)}`;
  }
  return `Neste cenário, em ${input.horizonYears} ${plural(input.horizonYears, ["ano", "anos"])} o saldo é ${money.brl(input.balance)}`;
}

/** Reserva de emergência: o valor da meta e o que falta. */
export function reserveTitle(months: number, r: Reserve, money: Money): string {
  const span = `${months} ${plural(months, ["mês", "meses"])} de gasto`;
  if (r.target <= 0) return "Informe o gasto mensal para ver o valor da reserva";
  if (r.missing === 0) return `A reserva de ${span} é de ${money.brl(r.target)}, e você já a tem`;
  return `A reserva de ${span} é de ${money.brl(r.target)}; faltam ${money.brl(r.missing)}`;
}

/** Quando a meta da reserva é completada com o que a pessoa separa por mês. */
export function reserveTimeline(r: Reserve, monthlySaving: number, money: Money): string | null {
  if (r.target <= 0) return null;
  if (r.missing === 0) return "Nada a completar.";
  if (r.monthsToComplete === null) return "Informe quanto separa por mês para ver em quanto tempo completa.";
  return `Separando ${money.brl(monthlySaving)} por mês, completa em ${durationText(r.monthsToComplete)}.`;
}

/** Renda com proventos: o patrimônio que paga a renda ao rendimento escolhido. */
export function incomeTitle(monthlyIncome: number, yieldPercent: number, need: IncomeNeed | null, money: Money): string {
  if (!need) return "Informe um rendimento maior que zero para ver o patrimônio";
  return `Para ${money.brl(monthlyIncome)} por mês a ${formatPercent(yieldPercent)} ao ano, o patrimônio é de ${money.brl(need.required)}`;
}

/** O que o patrimônio de hoje já paga e o que falta, no rendimento escolhido. */
export function incomeProgress(need: IncomeNeed, money: Money): string {
  if (need.missing === 0) return `O patrimônio de hoje já paga isso: ${money.brl(need.incomeToday)} por mês.`;
  return `O patrimônio de hoje pagaria ${money.brl(need.incomeToday)} por mês (${formatPercent(need.covered * 100, 0)} da renda); faltam ${money.brl(need.missing)}.`;
}

/** O título do número mágico: a conclusão da conta, sem o que é da pessoa. */
export function magicTitle(symbol: string | null, m: MagicNumber | null): string {
  if (!m) return "Informe o preço e o último rendimento por cota para ver o número mágico";
  const subject = symbol ? `O número mágico de ${symbol}` : "O número mágico";
  return `${subject} é de ${m.needed} ${plural(m.needed, SHARES)}`;
}

/** "10 cotas", "1 cota"; com o olho fechado, a máscara e sempre o plural (a conta não vaza pelo singular). */
function sharesText(count: number, money: Money): string {
  return `${money.quantity(count, false)} ${money.hidden ? SHARES[1] : plural(count, SHARES)}`;
}

/**
 * A frase em fato: com tantas cotas o rendimento de um mês compra uma cota, e
 * quantas a pessoa tem, quantas faltam e quanto custariam ao preço informado.
 * Nunca diz o que fazer.
 */
export function magicFact(m: MagicNumber, money: Money): string {
  const base = `Com ${m.needed} ${plural(m.needed, SHARES)}, o rendimento de um mês compra uma cota nova.`;
  if (m.owned === null || m.missing === null || m.cost === null) return base;
  const has = `Você tem ${sharesText(m.owned, money)}`;
  if (m.missing === 0) return `${base} ${has}: já passa desse número.`;
  const verb = !money.hidden && m.missing === 1 ? "falta" : "faltam";
  return `${base} ${has}; ${verb} ${sharesText(m.missing, money)} para o rendimento do mês comprar uma cota, que ao preço informado custariam ${money.brl(m.cost)}.`;
}

/** O valor por cota com até 4 casas; com o olho fechado, a máscara. */
export function perShareText(value: number, money: Money): string {
  return money.hidden ? money.brl(value) : formatBRLPerShare(value);
}
