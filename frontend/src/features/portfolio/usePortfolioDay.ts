import { useMemo } from "react";
import { useDayReferences } from "../../api/panel";
import type { Asset } from "../../api/types";
import { dayMovers, dayTotal, expectedMovers, hasChange, rankedMovers, shownDay, staleNames, unmeasuredNames, type DayMover, type DayTotal, type ShownDay } from "../../lib/panel";

/** O dia da carteira: os números e o dia de que eles são. */
export type PortfolioDay = {
  /** O dia mostrado, pelas cotações; `null` sem cotação nenhuma. */
  shown: ShownDay | null;
  movers: DayMover[];
  /** Quem vai estar em `movers`, sem número, enquanto ele não chega: a tela guarda o lugar do que vai dizer. */
  expected: DayMover[];
  total: DayTotal | null;
  /** Os que não têm preço desse dia: fora das listas, pelo nome. */
  stale: string[];
  /** Os que têm preço e nenhum fechamento anterior: fora das listas, pelo nome. Vazio sem ninguém nas listas: ali a frase fala de todos. */
  unmeasured: string[];
  /** A primeira resposta já chegou: quem está na tela continua nela enquanto o fechamento de um dia novo não vem. */
  hasLoaded: boolean;
  isPending: boolean;
  isError: boolean;
  retry: () => void;
};

/**
 * O dia da carteira, num lugar só: a frase do Início, o cartão "Resultado do
 * dia", as altas e baixas e a coluna "No dia" leem daqui, e por isso dizem o
 * mesmo número e falam do mesmo dia.
 */
export function usePortfolioDay(assets: readonly Asset[]): PortfolioDay {
  const { query, references, isSettled } = useDayReferences(assets);
  const movers = useMemo(() => dayMovers(assets, references, isSettled), [assets, references, isSettled]);
  const total = useMemo(() => dayTotal(movers), [movers]);
  // O primeiro preço do dia chegou e o fechamento dele ainda não: é espera, e não falta de fechamento.
  const isPending = query.isPending || (query.isPlaceholderData && total === null);
  return {
    shown: useMemo(() => shownDay(assets), [assets]),
    movers,
    expected: useMemo(() => (isPending ? expectedMovers(assets) : movers), [isPending, assets, movers]),
    total,
    stale: useMemo(() => staleNames(movers), [movers]),
    unmeasured: useMemo(() => (isSettled && hasChange(rankedMovers(movers)) ? unmeasuredNames(assets, movers) : []), [isSettled, assets, movers]),
    hasLoaded: query.data !== undefined,
    isPending,
    isError: query.isError && query.data === undefined,
    retry: () => void query.refetch(),
  };
}
