import type { StudyItem } from "../../api/studyListTypes";
import type { SortSpec } from "../../lib/sort";
import { answeredShare, listScoreValue } from "../answers/answersStory";

/*
 * A ordem da lista de estudo dos EUA (docs/design.md, "Ordenar tabelas e
 * listas"; item 15 da spec de ordenar): abre pelo papel, como o servidor
 * manda. Preço em reais, para não comparar moedas; "Rendimento, 12 meses" é o
 * número de baixo da célula e só aparece no "Ordenar por".
 */
export const STUDY_SORT: SortSpec<StudyItem> = {
  id: "mercado.estudo",
  defaultIs: { by: "symbol", dir: "asc" },
  fields: [
    { key: "symbol", label: "Papel", kind: "text", value: (item) => item.symbol },
    { key: "status", label: "Leitura", kind: "status", rank: ["pending", "no_sec_data", "sec_disabled", "ready"], value: (item) => item.status },
    { key: "answers_yes", label: "Seus critérios", kind: "number", value: (item) => item.answers?.yes ?? null },
    { key: "yield", label: "Rendimento", kind: "number", value: (item) => item.income?.yield_percent ?? null },
    { key: "yield_12m", label: "Rendimento, 12 meses", kind: "number", value: (item) => item.income?.yield_12m_percent ?? null },
    { key: "price", label: "Preço", kind: "number", value: (item) => item.price?.price_brl ?? null },
    { key: "questionnaire", label: "Questionário", kind: "number", value: (item) => answeredShare(item.questionnaire) },
    { key: "score", label: "Nota", kind: "number", value: (item) => listScoreValue(item.questionnaire) },
  ],
};
