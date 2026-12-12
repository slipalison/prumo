import type { ContributionListInclude, ContributionListKind } from "../../api/contributionsTypes";

/** O recorte da lista "Todos os aportes" que a página guarda (a ordem mora no `useSort` de cada visão). */
export type ListState = { kinds: readonly ContributionListKind[]; include: readonly ContributionListInclude[]; page: number };

/** Compras, vendas e amortizações ligadas; saldo inicial e transferências desligados; página 1. */
export const DEFAULT_LIST: ListState = { kinds: ["buy", "withdrawal", "amortization"], include: [], page: 1 };
