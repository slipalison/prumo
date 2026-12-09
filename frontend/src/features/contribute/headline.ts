import type { Objective } from "../../api/objectivesTypes";
import type { StrategyParams } from "../../api/strategyTypes";
import type { Money } from "../../lib/money";
import { formatDuration, formatMonth, objectiveName } from "../../lib/objectives";
import { sameParams } from "../strategy/strategyStory";

/*
 * Valor e Tempo do caminho escolhido no Aportar (decisões do dono, 2026-12-09):
 * Valor é quanto falta investir à vista naquele caminho, pela previsão; Tempo é
 * quando chega com o aporte de hoje. Na renda, o objetivo conta pelo recebido:
 * o Tempo principal é "chega pelo recebido em …" e a data da previsão vem com o
 * nome, menor. Com prazo, o aporte por mês até ele vem ao lado, menor. No
 * patrimônio, o valor é o mesmo em todo caminho, e a linha diz por quê.
 *
 * O número vem do servidor (`headline` de cada caminho no `GET /strategies`);
 * aqui só se escreve. Sem ele, a linha não aparece.
 */

/** Uma data do Tempo (cenário base) e a faixa do pessimista ao otimista, `AAAA-MM`. */
export type HeadlineTime = { months: number; date: string; from: string; to: string };

/** O destaque de Valor e Tempo de um caminho, como o contrato do `GET /strategies` (números já em número). */
export type StrategyHeadline = {
  /** A base do objetivo: renda pela média, renda pelo menor mês, ou valor (patrimônio e classe). */
  basis: "average" | "floor" | "value";
  /** Quanto falta investir à vista neste caminho, pela previsão; `null` quando o caminho não fecha a conta. */
  capital: number | null;
  /** O aporte por mês da premissa. */
  monthly: number;
  /** Pela previsão, no cenário base; `null` quando não chega no horizonte da conta. */
  time: { today: HeadlineTime; nominal: HeadlineTime } | null;
  /** Só na renda: quando os 12 meses fechados chegam à meta por este caminho. */
  received: { months: number; date: string } | null;
  /** O aporte da premissa vezes os meses até a data de hoje. */
  contributed: number | null;
  /** O aporte por mês até o prazo, só com prazo. */
  deadline_monthly: number | null;
};

/** Um dos dois números da linha: o rótulo, o número e as linhas menores embaixo. */
export type HeadlineFigure = { label: string; figure: string; notes: string[] };

export type HeadlineStory = {
  /** "Para Renda mensal (média), por este caminho:" */
  lead: string;
  value: HeadlineFigure;
  time: HeadlineFigure;
  /** O aporte por mês até o prazo, menor, ao lado; `null` sem prazo. */
  deadline: string | null;
  /** Só no patrimônio: por que o valor é o mesmo em todo caminho. */
  same: string | null;
};

/** No patrimônio, o capital e a data não mudam de um caminho para outro (a conta usa a rentabilidade das premissas). */
export const SAME_IN_EVERY_PATH = "Igual em todos os caminhos: a conta usa a rentabilidade das suas premissas, não a dos ativos.";

function valueFigure(headline: StrategyHeadline, income: boolean, money: Money): HeadlineFigure {
  const label = "Falta investir";
  if (headline.capital === null) return { label, figure: "Sem conta", notes: ["este caminho não fecha a conta deste objetivo"] };
  if (headline.capital <= 0) {
    return { label, figure: "Nada a mais", notes: [income ? "a previsão dos ativos de hoje já cobre a meta" : "o valor de hoje já cobre a meta"] };
  }
  return { label, figure: money.brl(headline.capital), notes: [income ? "à vista, pela previsão dos ativos" : "à vista, em reais de hoje"] };
}

/** "daqui a 3 anos e 8 meses, aportando R$ 1.000,00 por mês (R$ 44.000,00 até lá)". */
function pace(months: number, headline: StrategyHeadline, money: Money): string {
  const until = headline.contributed === null ? "" : ` (${money.brl(headline.contributed)} até lá)`;
  return `daqui a ${formatDuration(months)}, aportando ${money.brl(headline.monthly)} por mês${until}`;
}

/** "ago/2030 (de mar/2030 a fev/2031)": a data do base e a faixa. */
function forecastDate(time: HeadlineTime): string {
  return time.from === time.to ? formatMonth(time.date) : `${formatMonth(time.date)} (de ${formatMonth(time.from)} a ${formatMonth(time.to)})`;
}

/** Na renda: o recebido manda; a previsão vem com o nome, menor. */
function incomeTime(headline: StrategyHeadline, money: Money): HeadlineFigure {
  const label = "Chega pelo recebido";
  const forecast = headline.time ? `previsão pelos ativos: ${forecastDate(headline.time.today)}` : "a previsão pelos ativos não chega no horizonte da conta";
  if (!headline.received) {
    return { label, figure: "Fora do horizonte", notes: [`os 12 meses fechados não chegam à meta no horizonte da conta, aportando ${money.brl(headline.monthly)} por mês`, forecast] };
  }
  return { label, figure: formatMonth(headline.received.date), notes: [pace(headline.received.months, headline, money), forecast] };
}

/** No patrimônio e na classe: a data do base em reais de hoje; a faixa e a da época embaixo. */
function valueTime(headline: StrategyHeadline, money: Money): HeadlineFigure {
  const label = "Quando chega";
  if (!headline.time) return { label, figure: "Não chega", notes: [`no horizonte da conta, aportando ${money.brl(headline.monthly)} por mês`] };
  const { today, nominal } = headline.time;
  const range = today.from === today.to ? "" : `de ${formatMonth(today.from)} a ${formatMonth(today.to)} · `;
  return { label, figure: formatMonth(today.date), notes: [pace(today.months, headline, money), `${range}em reais da época: ${formatMonth(nominal.date)}`] };
}

function deadlineLine(headline: StrategyHeadline, deadline: string | null, money: Money): string | null {
  if (headline.deadline_monthly === null || !deadline) return null;
  const when = formatMonth(deadline);
  if (headline.deadline_monthly <= 0) return `Para chegar no prazo (${when}): sem aporte novo.`;
  return `Para chegar no prazo (${when}): ${money.brl(headline.deadline_monthly)} por mês.`;
}

/** As frases da linha de Valor e Tempo do caminho escolhido. */
export function headlineStory(headline: StrategyHeadline, objective: Objective, money: Money): HeadlineStory {
  const income = headline.basis !== "value";
  return {
    lead: `Para ${objectiveName(objective)}, por este caminho:`,
    value: valueFigure(headline, income, money),
    time: income ? incomeTime(headline, money) : valueTime(headline, money),
    deadline: deadlineLine(headline, objective.target_date, money),
    same: objective.kind === "net_worth" ? SAME_IN_EVERY_PATH : null,
  };
}

/** Uma entrada do quadro de Estratégias, com ou sem o destaque (o campo chega na integração). */
type EntryWithHeadline = { params: StrategyParams; headline?: StrategyHeadline | null };

/** O destaque do caminho do seletor, entre as entradas de Estratégias; `null` quando o quadro não tem este caminho. */
export function headlineOf(entries: readonly EntryWithHeadline[] | undefined, params: StrategyParams): StrategyHeadline | null {
  return entries?.find((entry) => sameParams(entry.params, params))?.headline ?? null;
}
