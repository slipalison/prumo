import type { AnswerEvent } from "../../api/answersTypes";
import type { SortSpec } from "../../lib/sort";

/**
 * A ordem de "Mudanças nas suas respostas" (`ativo.respostas-historico`): só
 * a data, da mais nova primeiro, ordenada no servidor antes do teto de 200
 * (`…/answers/events?direction=`). Os lotes seguidos continuam juntos; o
 * sentido inverte a ordem deles.
 */
export const HISTORY_SORT: SortSpec<AnswerEvent> = {
  id: "ativo.respostas-historico",
  defaultIs: { by: "at", dir: "desc" },
  fields: [{ key: "at", label: "Data", kind: "date", value: (event) => event.at }],
};
