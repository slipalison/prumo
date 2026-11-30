import { QueryClientProvider, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useCallback, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ApiError } from "../api/client";
import { portfoliosApi, portfoliosKeys } from "../api/portfolios";
import { setScope } from "../api/scope";
import { AuroraBackground } from "../components/AuroraBackground";
import { ErrorState } from "../components/ErrorState";
import { ScreenSkeleton } from "../components/Skeleton";
import {
  activePortfolios,
  choosePortfolio,
  PortfolioScopeContext,
  readStoredPortfolio,
  selectionOf,
  storePortfolio,
  type PortfolioScopeValue,
} from "./portfolioScope";
import { createQueryClient } from "./queryClient";

type PortfolioScopeRootProps = {
  children: ReactNode;
  /** O `QueryClient` de cada carteira (os testes passam o deles, sem nova tentativa). */
  createClient?: () => QueryClient;
};

/** A casca enquanto a lista de carteiras chega: o mesmo esqueleto da tela. */
function ShellPlaceholder({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <>
      <AuroraBackground />
      <div className="layout">
        <main className="main">{children}</main>
      </div>
    </>
  );
}

/**
 * Escolhe a carteira e monta o app nela (docs/api.md § Carteiras).
 *
 * - A lista (`GET /portfolios`) é da pessoa: mora no `QueryClient` de fora.
 * - Cada carteira (e "Todas") tem o próprio `QueryClient`, guardado num mapa, e
 *   a árvore do app monta com `key={pid}`: nenhuma `queryKey` muda, nada do
 *   cache de uma carteira aparece na outra, e voltar a uma carteira já vista é
 *   instantâneo (o que estiver velho é relido por baixo).
 * - `setScope(pid)` roda antes dos efeitos da árvore nova, que são os que
 *   disparam os pedidos — e o stream reabre com o `pid` novo.
 * - Servidor de antes das carteiras (`GET /portfolios` 404): sem prefixo, que é
 *   a carteira 1, e sem seletor.
 */
export function PortfolioScopeRoot({ children, createClient = createQueryClient }: Readonly<PortfolioScopeRootProps>) {
  const personClient = useQueryClient();
  const list = useQuery({ queryKey: portfoliosKeys.all, queryFn: portfoliosApi.list, staleTime: 5 * 60_000 });
  const [stored, setStored] = useState(readStoredPortfolio);
  const clients = useRef(new Map<string, QueryClient>());

  const everything = useMemo(() => list.data?.portfolios ?? [], [list.data]);
  const legacy = list.error instanceof ApiError && list.error.status === 404;
  const pid = list.data ? choosePortfolio(everything, stored) : null;

  useLayoutEffect(() => {
    setScope(pid);
  }, [pid]);

  const select = useCallback((id: string) => {
    storePortfolio(id);
    setStored(id);
    // A carteira de volta abre na hora com o cache dela, e o que mudou desde
    // então (uma transferência, um lançamento em outra) é relido por baixo.
    void clients.current.get(id)?.invalidateQueries();
  }, []);

  const value = useMemo<PortfolioScopeValue>(
    () => ({
      portfolios: activePortfolios(everything),
      everything,
      selection: selectionOf(everything, pid),
      select,
      canCreate: list.data?.can_create === true,
      personClient,
    }),
    [everything, pid, select, list.data, personClient],
  );

  if (list.isPending) {
    return (
      <ShellPlaceholder>
        <ScreenSkeleton />
      </ShellPlaceholder>
    );
  }
  if (list.isError && !legacy) {
    return (
      <ShellPlaceholder>
        <ErrorState error={list.error} onRetry={() => void list.refetch()} />
      </ShellPlaceholder>
    );
  }

  const key = pid ?? "legacy";
  let client = clients.current.get(key);
  if (!client) {
    client = createClient();
    clients.current.set(key, client);
  }

  return (
    <PortfolioScopeContext.Provider value={value}>
      <QueryClientProvider key={key} client={client}>
        {children}
      </QueryClientProvider>
    </PortfolioScopeContext.Provider>
  );
}
