import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { request } from "./client";
import { movementKeys } from "./movement";
import { newsKeys } from "./news";
import type { AssetClass } from "./types";
import { rowCriteriaOf } from "./basketAdapter";
import type { WireCriteria } from "./basketWire";
import type { Criteria, Follows, MarketAsset, MarketRow, SavedScreen, ScreenPage, SymbolFundamentals } from "./marketTypes";

/** A página do rastreador como o servidor a manda: a régua de cada linha na forma do contrato. */
type ServerScreenPage = Omit<ScreenPage, "rows"> & { rows: Array<Omit<MarketRow, "criteria"> & { criteria?: WireCriteria | null }> };

const enc = encodeURIComponent;

/** Linhas por página: a tabela inteira de um tipo cabe numa (o universo tem ~400 de cada). */
export const SCREEN_PAGE_SIZE = 500;

/** A linha na forma da tela (sem o campo, a coluna Seus critérios não aparece). */
function rowOf({ criteria, ...row }: ServerScreenPage["rows"][number]): MarketRow {
  return criteria === undefined ? row : { ...row, criteria: rowCriteriaOf(criteria) };
}

export const marketApi = {
  screen: async (criteria: Criteria, page = 1): Promise<ScreenPage> => {
    const data = await request<ServerScreenPage>("POST", "/market/screen", { criteria, page, page_size: SCREEN_PAGE_SIZE });
    // `criteria` de cada linha vem na forma do contrato da H-back; servidor de antes da coluna não manda o campo.
    return { ...data, rows: data.rows.map(rowOf) };
  },
  asset: (symbol: string) => request<MarketAsset>("GET", `/market/assets/${enc(symbol)}`),
  fundamentals: (symbol: string, assetClass: AssetClass) =>
    request<SymbolFundamentals>("GET", `/market/assets/${enc(symbol)}/fundamentals?class=${assetClass}`),
  follows: () => request<Follows>("GET", "/market/follows"),
  follow: (symbol: string) => request<undefined>("PUT", `/market/follows/${enc(symbol)}`),
  unfollow: (symbol: string) => request<undefined>("DELETE", `/market/follows/${enc(symbol)}`),
  screens: () => request<{ screens: SavedScreen[] }>("GET", "/market/screens"),
  saveScreen: (name: string, criteria: Criteria) => request<SavedScreen>("POST", "/market/screens", { name, criteria }),
  deleteScreen: (id: string) => request<undefined>("DELETE", `/market/screens/${enc(id)}`),
};

export const marketKeys = {
  all: ["market"] as const,
  /** Toda tabela do rastreador, com qualquer filtro (o selo das linhas muda com a nota da pessoa). */
  screenAll: ["market", "screen"] as const,
  screen: (criteria: Criteria) => ["market", "screen", JSON.stringify(criteria)] as const,
  asset: (symbol: string) => ["market", "asset", symbol] as const,
  fundamentals: (symbol: string, assetClass: AssetClass) => ["market", "fundamentals", symbol, assetClass] as const,
  follows: ["market", "follows"] as const,
  screens: ["market", "screens"] as const,
};

/**
 * A tabela do rastreador com os critérios da pessoa, inteira: as páginas
 * seguintes (se o filtro passar de uma) vêm na mesma consulta. A tabela muda
 * no máximo algumas vezes por dia.
 */
export function useScreen(criteria: Criteria) {
  return useQuery({
    queryKey: marketKeys.screen(criteria),
    queryFn: async () => {
      const first = await marketApi.screen(criteria);
      const pages = Math.ceil(first.total / first.page_size);
      const rest = await Promise.all(Array.from({ length: Math.max(0, pages - 1) }, (_, i) => marketApi.screen(criteria, i + 2)));
      return { ...first, rows: [...first.rows, ...rest.flatMap((page) => page.rows)] };
    },
    staleTime: 5 * 60_000,
    retry: false,
    placeholderData: keepPreviousData,
  });
}

/** A página de um ativo: o preço de agora acompanha o ao vivo do servidor. */
export function useMarketAsset(symbol: string) {
  return useQuery({
    queryKey: marketKeys.asset(symbol),
    queryFn: () => marketApi.asset(symbol),
    enabled: symbol.length > 0,
    staleTime: 15_000,
    refetchInterval: 30_000,
    retry: false,
  });
}

/** Os fundamentos de um papel pelo símbolo (da carteira ou não). */
export function useSymbolFundamentals(symbol: string | null, assetClass: AssetClass, enabled = true) {
  return useQuery({
    queryKey: marketKeys.fundamentals(symbol ?? "", assetClass),
    queryFn: () => marketApi.fundamentals(symbol ?? "", assetClass),
    enabled: enabled && Boolean(symbol),
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** Os seguidos, com o preço de agora (o servidor cota e assina o ao vivo deles). */
export function useFollows() {
  return useQuery({
    queryKey: marketKeys.follows,
    queryFn: marketApi.follows,
    staleTime: 15_000,
    refetchInterval: 30_000,
    retry: false,
  });
}

/**
 * Seguir ou deixar de seguir: a lista, a página do ativo e a tabela se refazem,
 * e as mudanças do assistente (seguir de novo o que ele deixou de seguir tira o
 * Desfazer dele da faixa).
 */
export function useFollowToggle() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ symbol, follow }: { symbol: string; follow: boolean }) =>
      follow ? marketApi.follow(symbol) : marketApi.unfollow(symbol),
    onSuccess: () =>
      Promise.all([
        client.invalidateQueries({ queryKey: marketKeys.all }),
        client.invalidateQueries({ queryKey: ["assistants"] }),
        // A marca "você segue" nas altas e baixas da bolsa e as notícias do que se segue mudam com a lista.
        client.invalidateQueries({ queryKey: movementKeys.movers }),
        client.invalidateQueries({ queryKey: newsKeys.front("follows") }),
        client.invalidateQueries({ queryKey: newsKeys.list("follows") }),
      ]),
  });
}

export function useSavedScreens() {
  return useQuery({ queryKey: marketKeys.screens, queryFn: marketApi.screens, staleTime: 60_000, retry: false });
}

export function useSaveScreen() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ name, criteria }: { name: string; criteria: Criteria }) => marketApi.saveScreen(name, criteria),
    onSuccess: () => client.invalidateQueries({ queryKey: marketKeys.screens }),
  });
}

export function useDeleteScreen() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => marketApi.deleteScreen(id),
    onSuccess: () => client.invalidateQueries({ queryKey: marketKeys.screens }),
  });
}
