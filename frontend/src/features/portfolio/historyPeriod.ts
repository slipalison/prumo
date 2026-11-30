import type { AllocationPeriod } from "../../api/allocationHistoryTypes";
import type { SegmentedOption } from "../../components/Segmented";

/** Os períodos do histórico das fatias (a escolha é lembrada em `carteira.historico-periodo`). */
export const HISTORY_PERIODS: readonly SegmentedOption<AllocationPeriod>[] = [
  { id: "12m", label: "12 meses" },
  { id: "2y", label: "2 anos" },
  { id: "all", label: "Tudo" },
];

export const HISTORY_PERIOD_IDS: readonly AllocationPeriod[] = HISTORY_PERIODS.map((p) => p.id);

/** O que a pessoa lê quando o histórico ainda não tem dois fins de mês. */
export const HISTORY_EMPTY =
  "O histórico aparece quando a carteira tiver fotos de dois meses diferentes (ela tira uma por dia).";
