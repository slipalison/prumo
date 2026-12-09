import type { Objective } from "../../api/objectivesTypes";
import type { RequiredNote, StrategiesResponse, StrategyEntry, StrategyGap, StrategyHeadline, StrategyParams } from "../../api/strategyTypes";
import type { Money } from "../../lib/money";
import { formatMonth, objectiveName } from "../../lib/objectives";
import { deadlineLabel, deadlineText, headlineMonths, headlineRows, timeDetail, timeLabel, timeMain, valueLabel } from "../strategy/headlineStory";
import { gapText, sameParams } from "../strategy/strategyStory";

/*
 * Valor e Tempo do caminho escolhido no Aportar (decisões do dono, 2026-12-09):
 * Valor é quanto falta investir à vista naquele caminho, pela previsão; Tempo é
 * quando chega com o aporte de hoje. Na renda, o objetivo conta pelo recebido:
 * o Tempo principal é "chega pelo recebido" e a data da previsão vem com o
 * nome, menor. Com prazo, o aporte por mês até ele vem embaixo, menor. No
 * patrimônio, o valor é o mesmo em todo caminho, e a linha diz por quê.
 *
 * O número vem do servidor (`headline` de cada caminho no `GET /strategies`);
 * aqui só se escreve. Os nomes e os textos são os da faixa de Estratégias
 * (`strategy/headlineStory.ts`): a mesma coisa tem o mesmo nome nas duas telas.
 */

/** O destaque de um caminho e o que a entrada do quadro diz dele: por que não fecha a conta e a nota do aporte até o prazo. */
export type PathHeadlineSource = { headline: StrategyHeadline; gap: StrategyGap | null; required_note: RequiredNote | null };

/** Um dos dois números da linha: o rótulo, o número e as linhas menores embaixo. */
export type HeadlineFigure = { label: string; figure: string; notes: string[] };

export type HeadlineStory = {
  /** "Para Renda mensal (média), por este caminho:" */
  lead: string;
  value: HeadlineFigure;
  time: HeadlineFigure;
  /** O aporte por mês até o prazo, menor, embaixo; `null` sem prazo. */
  deadline: string | null;
  /** Só no patrimônio: por que o valor é o mesmo em todo caminho. */
  same: string | null;
};

/** No patrimônio, o capital e a data não mudam de um caminho para outro (a conta usa a rentabilidade das premissas). */
export const SAME_IN_EVERY_PATH = "Igual em todos os caminhos: a conta usa a rentabilidade das suas premissas, não a dos ativos.";

/** O capital que falta é zero: a previsão (ou o valor de hoje) já cobre a meta. */
export const NO_MORE_CAPITAL = "Nenhum capital a mais";

/** O caminho não fecha a conta: o Valor diz o motivo, e o prazo não o repete. */
const noAccount = (source: PathHeadlineSource) => source.gap !== null || source.headline.capital === null;

/** Sem capital, o motivo é o da entrada do quadro (o mesmo da faixa de Estratégias). */
function noAccountReason(source: PathHeadlineSource): string {
  return source.gap ? gapText(source.gap) : "sem conta para este caminho";
}

function valueFigure(source: PathHeadlineSource, objective: Objective, money: Money): HeadlineFigure {
  const label = valueLabel(objective);
  const income = source.headline.basis !== "value";
  const capital = source.headline.capital;
  if (noAccount(source) || capital === null) return { label, figure: "Sem conta", notes: [noAccountReason(source)] };
  if (capital <= 0) {
    // O mesmo texto da faixa de Estratégias (revisão do designer, P1).
    return { label, figure: NO_MORE_CAPITAL, notes: [income ? "a previsão dos ativos de hoje já cobre a meta" : "o valor de hoje já cobre a meta"] };
  }
  return { label, figure: money.brl(capital), notes: [income ? "à vista, pela previsão dos ativos" : "à vista, em reais de hoje"] };
}

/**
 * "aportando R$ 1.000,00 por mês (R$ 44.000,00 até lá)". O total até lá é o
 * da previsão (`contributed` = aporte × meses da previsão): só acompanha o
 * Tempo quando ele é a previsão, no patrimônio e na classe. Na renda o Tempo é
 * o do recebido, e o total da previsão enganaria.
 */
function paceNote(headline: StrategyHeadline, money: Money): string {
  const until = headline.basis === "value" && headline.contributed !== null && headline.time ? ` (${money.brl(headline.contributed)} até lá)` : "";
  return `aportando ${money.brl(headline.monthly)} por mês${until}`;
}

/**
 * O Tempo do caminho. Sem conta, só "Sem conta": o motivo já está no Valor, e
 * uma data ou um "não chega" aqui pareceria uma conta feita, com outro motivo
 * (revisão do designer, I13).
 */
function timeFigure(source: PathHeadlineSource, objective: Objective, money: Money): HeadlineFigure {
  const label = timeLabel(objective);
  if (noAccount(source)) return { label, figure: "Sem conta", notes: [] };
  const headline = source.headline;
  return {
    label,
    figure: timeMain(headlineMonths(headline, objective)),
    notes: [timeDetail(headline, objective), paceNote(headline, money)],
  };
}

/**
 * "Aporte por mês até dez/2028: R$ 1.500,00": só com prazo e com a conta dele
 * feita pelo servidor. Caminho sem conta não repete o motivo aqui.
 */
function deadlineLine(source: PathHeadlineSource, objective: Objective, money: Money): string | null {
  const label = deadlineLabel({ deadline: objective.target_date, deadline_passed: false });
  if (!label || noAccount(source)) return null;
  if (source.headline.deadline_monthly === null && source.required_note === null) return null;
  return `${label}: ${deadlineText(source, source.headline, money)}`;
}

/** As frases da linha de Valor e Tempo do caminho escolhido. */
export function pathHeadlineStory(source: PathHeadlineSource, objective: Objective, money: Money): HeadlineStory {
  return {
    lead: `Para ${objectiveName(objective)}, por este caminho:`,
    value: valueFigure(source, objective, money),
    time: timeFigure(source, objective, money),
    deadline: deadlineLine(source, objective, money),
    same: objective.kind === "net_worth" ? SAME_IN_EVERY_PATH : null,
  };
}

/** Uma entrada do quadro de Estratégias, só com o que a linha do Aportar lê. */
type BoardEntry = Pick<StrategyEntry, "params" | "headline" | "gap" | "required_note">;

/** O destaque do caminho do seletor, entre as entradas de Estratégias; `null` quando o quadro não tem este caminho ou o destaque. */
export function headlineOf(entries: readonly BoardEntry[] | undefined, params: StrategyParams): PathHeadlineSource | null {
  const entry = entries?.find((e) => sameParams(e.params, params));
  if (!entry?.headline) return null;
  return { headline: entry.headline, gap: entry.gap, required_note: entry.required_note };
}

/*
 * Valor e Tempo na tabela "O mesmo valor em cada caminho" (revisão do
 * designer, I4): o dono pediu os dois em destaque nas opções, e a tabela é
 * onde se escolhe tocando no nome. Os textos são os mesmos da linha do
 * seletor; a base de cada coluna (à vista pela previsão, o aporte por mês)
 * sobe para o cabeçalho, uma vez.
 */

/** Uma célula de Valor ou de Tempo na tabela dos caminhos: o número e, embaixo, a linha menor. */
export type PathCell = { figure: string; note: string | null };

/** O que vai embaixo do nome de cada coluna: a base do Valor e o aporte do Tempo. */
export function pathColumnNotes(objective: Objective, monthly: number, money: Money): { value: string; time: string } {
  return {
    value: objective.kind === "monthly_income" ? "à vista, pela previsão dos ativos" : "à vista, em reais de hoje",
    time: `aportando ${money.brl(monthly)} por mês`,
  };
}

/**
 * Valor e Tempo de um caminho numa linha da tabela. Com capital, a base já
 * está no cabeçalho e a célula só tem o número; sem conta ou sem capital a
 * mais, o motivo fica embaixo. O caminho que o quadro de Estratégias não tem
 * diz isso, em vez de uma célula vazia.
 */
export function pathCells(source: PathHeadlineSource | null, objective: Objective, money: Money): { value: PathCell; time: PathCell } {
  if (!source) return { value: { figure: "Sem conta", note: "fora do quadro de Estratégias" }, time: { figure: "Sem conta", note: null } };
  const value = valueFigure(source, objective, money);
  const time = timeFigure(source, objective, money);
  const capital = source.headline.capital;
  const withCapital = !noAccount(source) && capital !== null && capital > 0;
  return {
    value: { figure: value.figure, note: withCapital ? null : (value.notes[0] ?? null) },
    time: { figure: time.figure, note: time.notes[0] ?? null },
  };
}

/** O Valor de uma frase só: na renda, o capital é previsão e a frase diz. */
function pairValue(headline: StrategyHeadline, income: boolean, money: Money): string {
  const capital = headline.capital ?? 0;
  if (capital <= 0) return "nenhum capital a mais";
  return income ? `o capital pela previsão é ${money.brl(capital)}` : `faltam ${money.brl(capital)}`;
}

/** O Tempo de uma frase só: na renda, pelo recebido. */
function pairTime(headline: StrategyHeadline, income: boolean): string {
  if (income) return headline.received ? `o recebido chega à meta em ${formatMonth(headline.received.date)}` : "o recebido não chega no horizonte";
  return headline.time ? `a meta chega em ${formatMonth(headline.time.today.date)}` : "a meta não chega no horizonte";
}

/**
 * Quando todo caminho que fecha pede o mesmo capital e chega no mesmo mês,
 * as duas colunas repetiriam o mesmo número em cada linha: a tabela fica sem
 * elas, e o subtítulo diz os dois uma vez. É o patrimônio (a conta usa a
 * rentabilidade das premissas) e a renda que a previsão já cobre (nenhum
 * capital a mais, e o recebido chega no mesmo mês em todo caminho). `null`
 * quando os caminhos diferem.
 */
export function samePathsPair(board: StrategiesResponse, money: Money): string | null {
  const closing = headlineRows(board).flatMap((row) => ("headline" in row ? [row] : []));
  const [first] = closing;
  if (!first || closing.some((row) => Math.abs(row.capital - first.capital) >= 0.005 || row.months !== first.months)) return null;
  const income = board.kind === "monthly_income";
  const where = closing.length === board.strategies.length ? "em todos os caminhos" : `nos ${closing.length} caminhos com conta`;
  const { headline } = first;
  return `Valor e Tempo são iguais ${where}: ${pairValue(headline, income, money)} e ${pairTime(headline, income)}, aportando ${money.brl(headline.monthly)} por mês.`;
}
