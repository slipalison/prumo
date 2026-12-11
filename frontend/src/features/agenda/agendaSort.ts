import type { AgendaEvent } from "../../api/agendaTypes";
import type { SortSpec } from "../../lib/sort";
import { assetNames, FILTER_ORDER } from "./agendaText";

/**
 * A ordem da lista de eventos (`agenda.eventos`): o padrão é a data, do mais
 * próximo ao mais distante, com os dias como cabeçalhos. Por Data os dias
 * ficam (no inverso, do mais distante ao mais próximo); por outro campo os dias
 * se desfazem numa lista com a data em cada linha (grupo de tempo cede).
 */
export const AGENDA_SORT: SortSpec<AgendaEvent> = {
  id: "agenda.eventos",
  defaultIs: { by: "date", dir: "asc" },
  fields: [
    { key: "date", label: "Data", kind: "date", when: "future", value: (event) => event.date },
    // "Sem pregão" não cita ativo: vai para o fim nos dois sentidos.
    { key: "assets", label: "Ativo", kind: "text", value: (event) => assetNames(event) || null },
    {
      key: "type",
      label: "Tipo",
      kind: "ordinal",
      rank: FILTER_ORDER,
      value: (event) => event.type,
      phrases: ["Na ordem dos filtros", "Na ordem inversa dos filtros"],
    },
    // Só provento tem valor; o resto fica no fim. Com o olho fechado a ordem continua, sem mostrar R$.
    { key: "value", label: "Valor", kind: "number", value: (event) => event.income?.net ?? null },
  ],
};

/** A lista está nos dias (ordem por Data) ou numa lista única com a data em cada linha. */
export function groupsByDay(by: string | undefined): boolean {
  return by === undefined || by === "date";
}
