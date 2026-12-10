import type { QueryClient } from "@tanstack/react-query";
import { createContext, useContext } from "react";
import type { PortfolioSummary } from "../api/portfoliosTypes";
import { ALL_PORTFOLIOS, getScope } from "../api/scope";

/** Onde a escolha da carteira fica guardada entre visitas. */
export const PORTFOLIO_STORAGE_KEY = "prumo.portfolio";

/** O que a tela está mostrando: uma carteira ou a soma delas ("Todas"). */
export type ScopeSelection = { kind: "one"; portfolio: PortfolioSummary } | { kind: "all" };

export type PortfolioScopeValue = {
  /** As carteiras ativas (não arquivadas), na ordem da pessoa. */
  portfolios: PortfolioSummary[];
  /** Todas, arquivadas inclusive (Carteira › Gerenciar carteiras). */
  everything: PortfolioSummary[];
  /** `null` sem carteira conhecida: servidor de antes das carteiras, ou tela montada fora da raiz (testes). */
  selection: ScopeSelection | null;
  /** Troca a carteira (um id ou `ALL_PORTFOLIOS`); a árvore da carteira nova monta com o cache dela. */
  select: (id: string) => void;
  /** Cabe mais uma carteira (`PortfoliosResponse.can_create`; o limite é 20). */
  canCreate: boolean;
  /** O `QueryClient` da pessoa: a lista de carteiras mora nele, fora do cache de cada carteira. */
  personClient: QueryClient | undefined;
};

export const PortfolioScopeContext = createContext<PortfolioScopeValue>({
  portfolios: [],
  everything: [],
  selection: null,
  select: () => undefined,
  canCreate: false,
  personClient: undefined,
});

export function usePortfolioScope(): PortfolioScopeValue {
  return useContext(PortfolioScopeContext);
}

/** Em "Todas", que é só leitura. */
export function useIsAllScope(): boolean {
  return usePortfolioScope().selection?.kind === "all";
}

/**
 * O id da carteira de agora; `null` em "Todas". Sem seleção (tela montada fora
 * da raiz), a carteira das chamadas, a mesma que o prefixo dos pedidos leva.
 */
export function useCurrentPortfolioId(): string | null {
  const { selection } = usePortfolioScope();
  if (selection?.kind === "one") return selection.portfolio.id;
  if (selection?.kind === "all") return null;
  const scope = getScope();
  return scope === ALL_PORTFOLIOS ? null : scope;
}

/** As carteiras para onde se pode mandar algo desta (transferir): as ativas menos a de agora. */
export function useOtherPortfolios(): PortfolioSummary[] {
  const { portfolios, selection } = usePortfolioScope();
  if (selection?.kind !== "one") return [];
  return portfolios.filter((p) => p.id !== selection.portfolio.id);
}

/** O nome de uma carteira pelo id (arquivadas inclusive); id desconhecido, `null`. */
export function usePortfolioName(): (id: string | undefined) => string | null {
  const { everything } = usePortfolioScope();
  return (id) => everything.find((p) => p.id === id)?.name ?? null;
}

/** Em "Todas", com duas carteiras ou mais: a resposta é a soma, e cada item diz a carteira dele. */
export function useShowsPortfolioOfItems(): boolean {
  const { selection, portfolios } = usePortfolioScope();
  return selection?.kind === "all" && portfolios.length > 1;
}

/** As carteiras ativas, na ordem da pessoa; sem nenhuma ativa (não deveria haver), todas. */
export function activePortfolios(list: readonly PortfolioSummary[]): PortfolioSummary[] {
  const sorted = [...list].sort((a, b) => a.position - b.position);
  const active = sorted.filter((p) => !p.archived);
  return active.length > 0 ? active : sorted;
}

/**
 * A carteira a abrir: a guardada, se ainda existe e está ativa; "Todas", se foi
 * a escolha e há duas ou mais (com uma só, "Todas" seria a mesma carteira, só
 * de leitura, e sem o seletor não haveria como sair dela); senão, a primeira
 * pela ordem. `null` sem carteira nenhuma.
 */
export function choosePortfolio(list: readonly PortfolioSummary[], stored: string | null): string | null {
  const active = activePortfolios(list);
  if (stored === ALL_PORTFOLIOS && active.length >= 2) return ALL_PORTFOLIOS;
  return active.find((p) => p.id === stored)?.id ?? active[0]?.id ?? null;
}

/** A escolha da carteira para a tela, a partir do `pid`. */
export function selectionOf(list: readonly PortfolioSummary[], pid: string | null): ScopeSelection | null {
  if (pid === ALL_PORTFOLIOS) return { kind: "all" };
  const portfolio = list.find((p) => p.id === pid);
  return portfolio ? { kind: "one", portfolio } : null;
}

/** O nome da escolha, como o seletor mostra. */
export function selectionLabel(selection: ScopeSelection | null): string {
  if (selection === null) return "";
  return selection.kind === "all" ? "Todas" : selection.portfolio.name;
}

export function readStoredPortfolio(): string | null {
  try {
    return window.localStorage.getItem(PORTFOLIO_STORAGE_KEY);
  } catch {
    return null;
  }
}

export function storePortfolio(id: string): void {
  try {
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, id);
  } catch {
    // Sem armazenamento (aba anônima, bloqueio): a escolha vale até recarregar.
  }
}
