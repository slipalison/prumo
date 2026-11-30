import type { AgendaEvent } from "../api/agendaTypes";
import { sampleMonth } from "./agendaHandlers";

/*
 * A Agenda falsa num período qualquer, como o servidor de verdade responde
 * (`GET /agenda?from=&to=` aceita até 400 dias): o mês fictício de
 * `sampleMonth` em cada mês que o período toca, só o que cai dentro dele. O
 * provento pago depois de hoje ainda é "a receber". Tudo FICTÍCIO.
 */

const nextMonthStart = (iso: string) => {
  const year = Number(iso.slice(0, 4));
  const month = Number(iso.slice(5, 7));
  return month === 12 ? `${year + 1}-01-01` : `${year}-${String(month + 1).padStart(2, "0")}-01`;
};

export function sampleRange(from: string, to: string, today: string): AgendaEvent[] {
  const events: AgendaEvent[] = [];
  for (let start = `${from.slice(0, 7)}-01`; start <= to; start = nextMonthStart(start)) events.push(...sampleMonth(start));
  return events
    .filter((event) => event.date >= from && event.date <= to)
    .map((event) =>
      event.income?.state === "received" && event.date > today ? { ...event, income: { ...event.income, state: "upcoming" } } : event,
    );
}
