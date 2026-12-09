import type { Objective } from "../../api/objectivesTypes";
import type { RequiredNote, StrategyEntry, StrategyGap, StrategyHeadline, StrategyParams } from "../../api/strategyTypes";
import type { Money } from "../../lib/money";
import { objectiveName } from "../../lib/objectives";
import { deadlineLabel, deadlineText, headlineMonths, timeDetail, timeLabel, timeMain, valueLabel } from "../strategy/headlineStory";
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
    return { label, figure: "Nada a mais", notes: [income ? "a previsão dos ativos de hoje já cobre a meta" : "o valor de hoje já cobre a meta"] };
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

function timeFigure(headline: StrategyHeadline, objective: Objective, money: Money): HeadlineFigure {
  return {
    label: timeLabel(objective),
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
    time: timeFigure(source.headline, objective, money),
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
