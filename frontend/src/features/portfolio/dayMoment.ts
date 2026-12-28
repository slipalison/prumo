import type { SessionState } from "../../api/movementTypes";
import type { Asset, AssetClass } from "../../api/types";
import { joinNames } from "../../lib/format";
import type { ShownDay } from "../../lib/panel";
import { onSessionDay, sessionDay } from "../movement/movementText";

/*
 * De quando é a variação do dia, em palavras (docs/design.md, "Início › De
 * quando são os números"). O dia sai das cotações (`shownDay`); do relógio do
 * servidor saem só se esse dia é hoje, se o pregão está aberto e se é feriado.
 */

export type DayMoment =
  /** As cotações são de hoje. `live`: o pregão está aberto; `closed`: já fechou; `quote`: sem pregão a citar. */
  | { kind: "today"; pace: "live" | "closed" | "quote" }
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
  if (day === state.today) return { kind: "today", pace: paceOf(state, ownHours) };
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

/** O começo da frase: "Hoje" ou "No pregão de quarta, 23/12,"; a vírgula só depois da data. */
export function whenText(moment: DayMoment): string {
  if (moment.kind === "today") return "Hoje";
  const lead = moment.ownHours ? "Na cotação de " : "No pregão de ";
  return `${onSessionDay(moment.day, moment.today).replace(/^n[ao] /, lead)},`;
}

function priceDay(moment: DayMoment | null): string {
  if (moment === null) return "";
  return moment.kind === "today" ? " de hoje" : ` de ${sessionDay(moment.day, moment.today)}`;
}

/** Os papéis sem negócio no dia mostrado: fora do ranking, pelo nome. Sem dia a mostrar (`null`), só o nome. */
export function staleText(names: readonly string[], moment: DayMoment | null): string | null {
  return names.length === 0 ? null : `Sem preço${priceDay(moment)}: ${joinNames(names)}.`;
}

const OWN_HOURS: readonly AssetClass[] = ["crypto", "intl_stocks", "us_reits"];

type Traded = Pick<Asset, "asset_class" | "listed_on_b3" | "treasury">;

/** O que não segue o pregão da B3, para o ⓘ de quem tem: cripto, papéis dos EUA e títulos do Tesouro. */
export function ownHoursText(moment: DayMoment, assets: readonly Traded[]): string | null {
  const texts: string[] = [];
  const abroad = assets.some((asset) => !asset.listed_on_b3 && OWN_HOURS.includes(asset.asset_class));
  const onB3 = assets.some((asset) => asset.listed_on_b3);
  if (abroad && onB3 && !isLive(moment)) texts.push("Cripto e papéis dos EUA seguem o próprio horário e podem ter andado depois disso.");
  if (assets.some((asset) => asset.treasury)) texts.push("O preço dos títulos do Tesouro sai um dia depois: a variação deles é a do último dia publicado.");
  return texts.length === 0 ? null : texts.join(" ");
}
