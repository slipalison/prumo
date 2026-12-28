import type { SessionState } from "../../api/movementTypes";
import { isoDay } from "../../lib/dates";
import { capitalize, formatSignedPercent, joinNames } from "../../lib/format";
import { newestDay, OWN_CALENDARS, type DayMover, type OwnCalendar, type PricedMover, type ShownDay } from "../../lib/panel";
import { sessionDay } from "../movement/movementText";

/*
 * De quando é a variação do dia, em palavras (docs/design.md, "Início › De
 * quando são os números"). O dia sai das cotações (`shownDay`); do relógio do
 * servidor saem só se esse dia é hoje, se o pregão está aberto e se é feriado.
 * Embaixo de uma data, só o que é daquela data: quem tem preço de outro dia sai
 * das listas e aparece embaixo delas, com o número e o dia dele, e a frase e o
 * cartão dizem quando a soma leva um preço de depois.
 */

export type DayMoment =
  /** As cotações são de hoje. `live`: o pregão está aberto; `closed`: já fechou; `quote`: sem pregão a citar. */
  | { kind: "today"; pace: "live" | "closed" | "quote"; today: string }
  /** As cotações são de um dia anterior: a tela diz qual, e nunca "hoje". */
  | { kind: "past"; day: string; ownHours: boolean; today: string; holiday: boolean };

function paceOf({ state, last_session, today }: SessionState, ownHours: boolean): "live" | "closed" | "quote" {
  if (ownHours) return "quote";
  if (state === "open") return "live";
  return state === "awaiting_file" || last_session === today ? "closed" : "quote";
}

/**
 * O que a tela pode chamar de "hoje": só as cotações do dia de hoje no relógio
 * do servidor. Às 10h05, com o pregão aberto e os preços ainda de sexta, o dia é
 * sexta. Sem resposta do relógio, a data das cotações continua certa.
 */
export function dayMoment(state: SessionState | undefined, shown: ShownDay | null): DayMoment | null {
  if (shown === null) return null;
  const { day, ownHours } = shown;
  if (!state) return { kind: "past", day, ownHours, today: "", holiday: false };
  if (day === state.today) return { kind: "today", pace: paceOf(state, ownHours), today: state.today };
  const holiday = !ownHours && state.closure !== null && state.closure !== "weekend";
  return { kind: "past", day, ownHours, today: state.today, holiday };
}

/** O pregão está aberto e os preços são dele: o verbo é no presente. */
export const isLive = (moment: DayMoment) => moment.kind === "today" && moment.pace === "live";

const TODAY_TEXT = { live: "Hoje, ao vivo", closed: "Hoje, no fechamento", quote: "Hoje, na última cotação" } as const;

/** A segunda linha dos blocos ao vivo: de quando são as altas e baixas. */
export function momentText(moment: DayMoment): string {
  if (moment.kind === "today") return TODAY_TEXT[moment.pace];
  const day = `${moment.ownHours ? "Cotação" : "Pregão"} de ${sessionDay(moment.day, moment.today)}`;
  return moment.holiday ? `Bolsa fechada hoje, feriado. ${day}` : day;
}

/** O dia no meio da frase: "hoje" ou "no pregão de quarta, 23/12". */
export function onMoment(moment: DayMoment): string {
  if (moment.kind === "today") return "hoje";
  return `${moment.ownHours ? "na cotação" : "no pregão"} de ${sessionDay(moment.day, moment.today)}`;
}

/** O começo da frase: "Hoje" ou "No pregão de quarta, 23/12,"; a vírgula só depois da data. */
export const whenText = (moment: DayMoment) => (moment.kind === "today" ? "Hoje" : `${capitalize(onMoment(moment))},`);

/** "hoje" ou "quinta, 17/12": o dia de um preço, contra o relógio do servidor. */
const priceDay = (day: string, { today }: DayMoment) => (day === today ? "hoje" : sessionDay(day, today));

/** "de hoje" ou "de sexta, 18/12": o dia que a tela mostra, depois de "Sem preço". */
export const ofShownDay = (moment: DayMoment) => `de ${moment.kind === "today" ? "hoje" : sessionDay(moment.day, moment.today)}`;

/** Os papéis sem negócio no dia mostrado: fora do ranking, pelo nome. Sem dia a mostrar (`null`), só o nome. */
export function staleText(names: readonly string[], moment: DayMoment | null): string | null {
  if (names.length === 0) return null;
  const lead = moment === null ? "Sem preço" : `Sem preço ${ofShownDay(moment)}`;
  return `${lead}: ${joinNames(names)}.`;
}

/** Os que têm preço e nenhum fechamento anterior para medir quanto ele andou: pelo nome, nas palavras de Mercado › Seguidos. */
export function unmeasuredText(names: readonly string[]): string | null {
  return names.length === 0 ? null : `Sem fechamento anterior: ${joinNames(names)}.`;
}

/** No lugar das duas colunas quando não se sabe a variação de ninguém. */
export const NO_CHANGE_TEXT = "Ainda não há variação do dia para estes papéis.";

/** Cada tipo, como a oração o cita: o tamanho dela não depende de quantos ativos são. */
const CALENDAR_NAME: Record<OwnCalendar, string> = { crypto: "a cripto", us: "os papéis dos EUA", treasury: "os títulos do Tesouro" };

/**
 * A oração que qualifica a soma quando ela leva preço de depois do dia mostrado:
 * ", contando a cripto de hoje e os papéis dos EUA de quinta, 24/12". Fala do
 * tipo, e não dos nomes; o tipo com mais de um dia vale pelo mais novo. `""` sem
 * ninguém de depois. O título do Tesouro com preço de antes não entra aqui: o
 * preço dele chega sempre um dia depois, e o aviso diário deixaria de ser lido.
 */
function countingWith(movers: readonly DayMover[], dayText: (day: string) => string): string {
  const after = movers.filter((mover) => mover.timing === "after");
  const namesByDay = new Map<string, string[]>();
  for (const calendar of OWN_CALENDARS) {
    const day = newestDay(after.filter((mover) => mover.calendar === calendar).map((mover) => mover.day));
    if (day !== null) namesByDay.set(day, [...(namesByDay.get(day) ?? []), CALENDAR_NAME[calendar]]);
  }
  if (namesByDay.size === 0) return "";
  const parts = [...namesByDay].map(([day, names]) => `${joinNames(names)} de ${dayText(day)}`);
  return `, contando ${joinNames(parts)}`;
}

/** A soma leva preço de depois do dia mostrado: a frase e o cartão ganham a oração. */
export const isCounting = (movers: readonly DayMover[]) => movers.some((mover) => mover.timing === "after" && mover.calendar !== null);

/** A oração da frase: "contando a cripto de hoje". */
export const countingText = (movers: readonly DayMover[], moment: DayMoment) => countingWith(movers, (day) => priceDay(day, moment));

/** A oração do cartão, com a data: ele também vive na Carteira, onde não há frase. */
export const countingDates = (movers: readonly DayMover[]) => countingWith(movers, isoDay);

/** Quantos nomes a linha de um dia escreve: do sexto em diante, a lista da Carteira diz. */
const NAMED = 5;

/** "BTC, −1,94%; ACME, +0,80%": os que mais andaram, para cima ou para baixo. */
function changesText(movers: readonly PricedMover[], digits: number): string {
  const ordered = [...movers].sort((a, b) => Math.abs(b.changePercent) - Math.abs(a.changePercent));
  const named = ordered.slice(0, NAMED).map((mover) => `${mover.label}, ${formatSignedPercent(mover.changePercent, digits)}`);
  const rest = ordered.length - named.length;
  return [...named, ...(rest > 0 ? [`e mais ${rest}, na lista da Carteira`] : [])].join("; ");
}

/** Quem conta na soma do dia sem ser do dia mostrado, por dia da cotação, do mais novo para o mais antigo. */
function countedByDay(movers: readonly DayMover[]): Array<{ day: string; counted: PricedMover[] }> {
  const counted = movers.filter((mover): mover is PricedMover => (mover.timing === "after" || mover.timing === "late") && mover.changePercent !== null);
  const days = [...new Set(counted.map((mover) => mover.day))].sort((a, b) => b.localeCompare(a));
  return days.map((day) => ({ day, counted: counted.filter((mover) => mover.day === day) }));
}

/** Quem fica fora das altas e baixas, com o motivo em cada lista. */
type OutOfLists = { movers: readonly DayMover[]; stale: readonly string[]; unmeasured: readonly string[] };

/** O que a tela diz embaixo das altas e baixas: quem conta no dia com preço de outro, quem não tem preço dele e quem não tem com o que comparar. */
export function dayNotes({ movers, stale, unmeasured }: OutOfLists, moment: DayMoment, digits: number): string[] {
  const counted = countedByDay(movers).map(({ day, counted: ofDay }) => `Também no resultado do dia, com o preço de ${priceDay(day, moment)}: ${changesText(ofDay, digits)}.`);
  return [...counted, staleText(stale, moment), unmeasuredText(unmeasured)].filter((note) => note !== null);
}

/** Quantas linhas `dayNotes` vai ter: o lugar delas existe antes do número. */
export const dayNoteCount = (movers: readonly DayMover[]) => countedByDay(movers).length + (movers.some((mover) => mover.timing === "stale") ? 1 : 0);

const AFTER_HOURS_TEXT =
  "Cripto e papéis dos EUA seguem o próprio horário: quando o preço já é de depois do pregão, eles saem das listas e aparecem embaixo delas, com o dia.";
const TREASURY_TEXT =
  "O preço dos títulos do Tesouro sai um dia depois. Enquanto o do dia não sai, eles ficam fora das listas e aparecem embaixo delas, com o dia do último preço.";

/** Por que alguém fica fora das listas, para o ⓘ de quem tem: cripto, papéis dos EUA e títulos do Tesouro. */
export function ownHoursText(moment: DayMoment, movers: ReadonlyArray<Pick<DayMover, "calendar">>): string | null {
  const calendars = new Set(movers.map((mover) => mover.calendar));
  const isAbroad = calendars.has("crypto") || calendars.has("us");
  const texts: string[] = [];
  if (isAbroad && calendars.has(null) && !isLive(moment)) texts.push(AFTER_HOURS_TEXT);
  if (calendars.has("treasury")) texts.push(TREASURY_TEXT);
  return texts.length === 0 ? null : texts.join(" ");
}
