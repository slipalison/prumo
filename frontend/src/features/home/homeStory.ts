import type { SessionState } from "../../api/movementTypes";
import type { Objective } from "../../api/objectivesTypes";
import type { AssetClass } from "../../api/types";
import { formatPercent, formatSignedPercent, joinNames } from "../../lib/format";
import type { Money } from "../../lib/money";
import { formatMonth, targetText } from "../../lib/objectives";
import type { DayTotal } from "../../lib/panel";
import { onSessionDay, sessionDay } from "../movement/movementText";
import { scoreProgress } from "../objectives/scoreboardStory";

/*
 * As frases do Início (docs/design.md, "Início"). Funções puras: contam o que
 * aconteceu, sem dizer o que fazer. O que se chama de "hoje" sai de um lugar só
 * (`dayMoment`), pelo relógio do servidor: num sábado, a variação que a tela
 * mostra é a do último pregão, e ela leva a data dele.
 */

/** As casas do percentual do dia; metas e objetivos usam uma. */
export const DAY_DIGITS = 2;

/** De quando é a variação do dia. */
export type DayMoment =
  /** O pregão de hoje: aberto (o preço anda) ou já fechado. */
  | { kind: "today"; open: boolean }
  /** Hoje ainda não teve pregão, ou não tem. `session`: o último; `null` quando o servidor não sabe. */
  | { kind: "past"; session: string | null; today: string; holiday: boolean };

/** O que a tela pode chamar de "hoje". Sem resposta do servidor, nunca "hoje": é o último pregão. */
export function dayMoment(state: SessionState | undefined): DayMoment {
  if (!state) return { kind: "past", session: null, today: "", holiday: false };
  if (state.state === "open") return { kind: "today", open: true };
  if (state.state === "awaiting_file" || state.last_session === state.today) return { kind: "today", open: false };
  const holiday = state.closure !== null && state.closure !== "weekend";
  return { kind: "past", session: state.last_session, today: state.today, holiday };
}

/** A segunda linha dos blocos ao vivo: de quando são as altas e baixas. */
export function momentText(moment: DayMoment): string {
  if (moment.kind === "today") return moment.open ? "Hoje, ao vivo" : "Hoje, no fechamento";
  const day = moment.session === null ? "Último pregão" : `Pregão de ${sessionDay(moment.session, moment.today)}`;
  return moment.holiday ? `Bolsa fechada hoje, feriado. ${day}` : day;
}

/** A segunda linha do bloco da bolsa: sempre a data, porque ela só tem o pregão fechado. */
export function closingText(session: string, today: string): string {
  return `Fechamento de ${sessionDay(session, today)}`;
}

/** Quem a frase do dia conta: uma carteira, ou a soma de todas. */
export type DaySubject = { all: boolean; portfolios: number };

const subjectText = ({ all, portfolios }: DaySubject) => (all ? `a soma das ${portfolios} carteiras` : "a carteira");

/** "Hoje" ou "No pregão de quarta, 23/12,": a vírgula só depois da data. */
function whenText(moment: DayMoment): string {
  if (moment.kind === "today") return "Hoje";
  if (moment.session === null) return "No último pregão,";
  return `${onSessionDay(moment.session, moment.today).replace(/^n[ao] /, "No pregão de ")},`;
}

const isNow = (moment: DayMoment) => moment.kind === "today" && moment.open;

/** O verbo no tempo certo: com o pregão aberto, o presente; depois dele, o passado. */
function verbOf(percent: number, moment: DayMoment): string {
  if (percent > 0) return isNow(moment) ? "sobe" : "subiu";
  return isNow(moment) ? "cai" : "caiu";
}

/** O resultado do dia em palavras: a resposta da tela. */
export function dayAnswer(total: DayTotal, moment: DayMoment, subject: DaySubject, money: Money): string {
  const lead = `${whenText(moment)} ${subjectText(subject)}`;
  const shown = formatPercent(Math.abs(total.percent), DAY_DIGITS);
  if (shown === formatPercent(0, DAY_DIGITS)) return `${lead} ${isNow(moment) ? "está" : "ficou"} estável (${shown}).`;
  const verb = verbOf(total.percent, moment);
  if (money.hidden) return `${lead} ${verb} ${shown}.`;
  return `${lead} ${verb} ${money.brl(Math.abs(total.delta))} (${formatSignedPercent(total.percent, DAY_DIGITS)}).`;
}

/** Uma ponta do dia: quem andou mais, e quanto. */
type Extreme = { symbol: string; percent: number };

/** "Maior alta: FORT3, +3,10%. Maior baixa: GAMA11, −1,94%."; a ponta que não existe sai da frase. */
export function extremesText(up: Extreme | undefined, down: Extreme | undefined): string {
  const parts: string[] = [];
  if (up) parts.push(`Maior alta: ${up.symbol}, ${formatSignedPercent(up.percent, DAY_DIGITS)}.`);
  if (down) parts.push(`Maior baixa: ${down.symbol}, ${formatSignedPercent(down.percent, DAY_DIGITS)}.`);
  return parts.join(" ");
}

export const NO_BASE_TEXT = "Ainda não há fechamento anterior para medir o dia. Ele aparece depois do primeiro fechamento da carteira.";
export const NO_QUOTE_TEXT = "Os ativos desta carteira não têm cotação de bolsa, então não há variação do dia.";

const OWN_HOURS: readonly AssetClass[] = ["crypto", "intl_stocks", "us_reits"];

/** Com a B3 fechada, cripto e papéis de fora podem ter andado depois: o ⓘ diz isso a quem os tem. */
export function ownHoursText(moment: DayMoment, assets: ReadonlyArray<{ asset_class: AssetClass; listed_on_b3: boolean }>): string | null {
  if (isNow(moment)) return null;
  const abroad = assets.some((asset) => !asset.listed_on_b3 && OWN_HOURS.includes(asset.asset_class));
  return abroad ? "Cripto e papéis dos EUA seguem o próprio horário e podem ter andado depois disso." : null;
}

/** A linha de um objetivo de valor: quanto do caminho foi andado, em % e em reais. */
export type ObjectiveLine = { percent: number; percentText: string; amounts: string; notes: string[] };

/**
 * O percentual é o do placar de Planejar (`scoreProgress`); na renda, os dois
 * números são do recebido, e a linha diz isso (decisão de 2026-12-04).
 */
export function objectiveLine(objective: Objective, money: Money): ObjectiveLine {
  const progress = scoreProgress(objective);
  const reached = objective.kind === "monthly_income" ? (objective.income_received_closed ?? 0) : objective.current;
  const notes = progress.note === null ? [] : [progress.note];
  if (objective.target_date) notes.push(`prazo ${formatMonth(objective.target_date)}`);
  return { percent: progress.percent, percentText: progress.text, amounts: `${money.brl(reached)} de ${targetText(objective, money)}`, notes };
}

/** "1 conquista", "2 conquistas". */
export function conquestCount(count: number): string {
  return `${count} ${count === 1 ? "conquista" : "conquistas"}`;
}

/** "R$ 1 milhão": o corte escrito por extenso, para a regra se ler sem fazer conta. */
const millions = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });

/** A regra de quem entra nas pontas da bolsa: sem ela, papel de poucos negócios domina e engana. */
export function marketRule(minVolume: number): string {
  const amount = minVolume / 1_000_000;
  return `Só papéis que costumam negociar R$ ${millions.format(amount)} ${amount < 2 ? "milhão" : "milhões"} ou mais por dia.`;
}

/** Os seguidos sem preço de hoje com o pregão aberto: fora do ranking, pelo nome. */
export function staleText(symbols: readonly string[]): string | null {
  return symbols.length === 0 ? null : `Sem preço de hoje: ${joinNames(symbols)}.`;
}

export const NO_FOLLOWS_MOVERS = "Você não segue nenhum papel. Siga pela página do ativo ou pelo Rastreador, e as altas e baixas aparecem aqui.";
export const NO_FOLLOWS_NEWS = "Você não segue nenhum papel. As notícias do que você seguir aparecem aqui.";
export const FOLLOWS_ALL_HELD = "Tudo o que você segue já está na sua carteira.";
export const MARKET_UNREAD = "A leitura do mercado ainda não saiu. Ela aparece aqui depois do próximo pregão.";
export const NO_GOALS = "Você ainda não definiu metas por classe. Com elas, esta parte mostra o quanto cada classe está perto do que você quer.";
export const GOALS_SUBTITLE = "Fatia de hoje contra a sua meta, em % da carteira; até 0,5 p.p. é na meta.";
export const ALL_GOALS = "A divisão da soma por classe. A meta é de cada carteira; para ver a distância, abra uma:";
export const NO_OBJECTIVES = "Você ainda não tem objetivos. Um objetivo é um valor de patrimônio, de uma classe ou de renda mensal que você quer alcançar.";
export const NEWS_SEARCHING = "Buscando as notícias. Elas aparecem aqui em alguns minutos.";
export const NEWS_REPEATED = "As mais novas desta lista já estão nas outras.";
