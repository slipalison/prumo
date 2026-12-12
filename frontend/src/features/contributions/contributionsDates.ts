import { isoDay } from "../../lib/dates";

const WEEKDAYS = ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."] as const;

/** `2026-12-04` → `04/12/2026, sex.`: a data do aporte com o dia da semana. */
export function dayLabel(iso: string): string {
  const at = new Date(`${iso}T12:00:00Z`);
  if (Number.isNaN(at.getTime())) return iso;
  return `${isoDay(iso, true)}, ${WEEKDAYS[at.getUTCDay()] ?? ""}`;
}
