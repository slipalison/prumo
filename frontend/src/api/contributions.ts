import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { request } from "./client";
import type {
  ContributionDaysPage,
  ContributionEntriesPage,
  ContributionFilters,
  ContributionListQuery,
  ContributionsOverview,
} from "./contributionsTypes";
import { keys } from "./queries";
import { scoped } from "./scope";

/** Os filtros da página como o servidor lê (docs/api.md § Aportes do livro). Campo vazio não vai. */
export function filterParams(filters: ContributionFilters): URLSearchParams {
  const params = new URLSearchParams({ period: filters.period });
  if (filters.period === "custom") {
    if (filters.from) params.set("from", filters.from);
    if (filters.to) params.set("to", filters.to);
  }
  if (filters.asset_class) params.set("asset_class", filters.asset_class);
  if (filters.symbol) params.set("symbol", filters.symbol);
  if (filters.asset_id) params.set("asset_id", filters.asset_id);
  if (filters.origin && filters.origin.length > 0) params.set("origin", filters.origin.join(","));
  if (filters.min !== undefined) params.set("min", String(filters.min));
  if (filters.max !== undefined) params.set("max", String(filters.max));
  return params;
}

/** Os filtros mais o recorte da lista: tipo, o que também mostrar, ordem e página. */
function listParams(filters: ContributionFilters, list: ContributionListQuery): URLSearchParams {
  const params = filterParams(filters);
  params.set("kinds", list.kinds.join(","));
  if (list.include.length > 0) params.set("include", list.include.join(","));
  params.set("sort", list.sort);
  params.set("direction", list.direction);
  params.set("page", String(list.page));
  return params;
}

export const contributionsApi = {
  overview: (filters: ContributionFilters) =>
    request<ContributionsOverview>("GET", `${scoped("/contributions/overview")}?${filterParams(filters).toString()}`),
  days: (filters: ContributionFilters, list: ContributionListQuery) =>
    request<ContributionDaysPage>("GET", `${scoped("/contributions/days")}?${listParams(filters, list).toString()}`),
  entries: (filters: ContributionFilters, list: ContributionListQuery) =>
    request<ContributionEntriesPage>("GET", `${scoped("/contributions/entries")}?${listParams(filters, list).toString()}`),
  /** O aporte mais recente do livro: o primeiro bloco de compras de "Tudo" (docs/api.md). */
  last: () => request<ContributionDaysPage>("GET", `${scoped("/contributions/days")}?period=all&kinds=buy&page_size=1`),
};

/**
 * Debaixo de `["contributions"]`: registrar um aporte no Aportar e lançar,
 * editar ou apagar no livro (`api/ledger.ts`) relê a página inteira.
 */
export const contributionsKeys = {
  overview: (filters: ContributionFilters) => [...keys.contributions, "overview", filters] as const,
  days: (filters: ContributionFilters, list: ContributionListQuery) => [...keys.contributions, "days", filters, list] as const,
  entries: (filters: ContributionFilters, list: ContributionListQuery) => [...keys.contributions, "entries", filters, list] as const,
  last: () => [...keys.contributions, "last"] as const,
};

/**
 * Os números, as séries e o explorador. Trocar de período ou de filtro deixa o
 * dado anterior na tela (um tom abaixo) até o novo chegar: nunca pisca para
 * vazio. `enabled` é falso enquanto as datas escolhidas estão erradas.
 */
export function useContributionsOverview(filters: ContributionFilters, enabled = true) {
  return useQuery({
    queryKey: contributionsKeys.overview(filters),
    queryFn: () => contributionsApi.overview(filters),
    placeholderData: keepPreviousData,
    enabled,
  });
}

/** "Todos os aportes", por aporte: o servidor ordena antes de cortar a página. */
export function useContributionDays(filters: ContributionFilters, list: ContributionListQuery, enabled = true) {
  return useQuery({
    queryKey: contributionsKeys.days(filters, list),
    queryFn: () => contributionsApi.days(filters, list),
    placeholderData: keepPreviousData,
    enabled,
  });
}

/** "Todos os aportes", por lançamento. */
export function useContributionEntries(filters: ContributionFilters, list: ContributionListQuery, enabled = true) {
  return useQuery({
    queryKey: contributionsKeys.entries(filters, list),
    queryFn: () => contributionsApi.entries(filters, list),
    placeholderData: keepPreviousData,
    enabled,
  });
}

/** O último aporte do livro (o atalho "Último" do Aportar): o dia e o aportado; `null` sem aporte ainda. */
export function useLastContribution() {
  return useQuery({
    queryKey: contributionsKeys.last(),
    queryFn: contributionsApi.last,
    select: (page): { date: string; value: number } | null => {
      const day = page.days[0];
      return day && day.bought !== null ? { date: day.date, value: day.bought } : null;
    },
  });
}
