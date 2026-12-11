import type { CriteriaItem } from "../../api/basketTypes";
import type { SortSpec } from "../../lib/sort";

/*
 * A ordem de "De onde vem" (docs/design.md, "Ordenar tabelas e listas"; item
 * 57 da spec de ordenar): abre na ordem do questionário. "Fora da régua" é
 * marcação e fica fora, no fim. O sentido diz a resposta, sem juízo: "Não
 * primeiro" em vez de "pede atenção", como a régua, que não tem cor de juízo.
 */
export const CRITERIA_SORT: SortSpec<CriteriaItem> = {
  id: "ativo.de-onde-vem",
  defaultLabel: "na ordem do questionário",
  fields: [
    { key: "prompt", label: "Pergunta", kind: "text", value: (item) => item.prompt },
    {
      key: "answer",
      label: "Resposta pelo dado",
      kind: "status",
      rank: ["no", "nodata", "yes"],
      phrases: ["Não primeiro", "Sim primeiro"],
      value: (item) => {
        if (item.answer === null) return "nodata";
        return item.answer ? "yes" : "no";
      },
    },
  ],
};
