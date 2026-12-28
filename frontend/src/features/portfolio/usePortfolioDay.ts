import { useMemo } from "react";
import { useDayReferences } from "../../api/panel";
import type { Asset } from "../../api/types";
import { dayMovers, dayTotal, shownDay, staleNames, type DayMover, type DayTotal, type ShownDay } from "../../lib/panel";

/** O dia da carteira: os números e o dia de que eles são. */
export type PortfolioDay = {
  /** O dia mostrado, pelas cotações; `null` sem cotação nenhuma. */
  shown: ShownDay | null;
  movers: DayMover[];
  total: DayTotal | null;
  /** Os que não tiveram negócio nesse dia: fora das listas, pelo nome. */
  stale: string[];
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
  const { query, references } = useDayReferences(assets);
  const movers = useMemo(() => dayMovers(assets, references), [assets, references]);
  const total = useMemo(() => dayTotal(movers), [movers]);
  return {
    shown: useMemo(() => shownDay(assets), [assets]),
    movers,
    total,
    stale: useMemo(() => staleNames(assets), [assets]),
    hasLoaded: query.data !== undefined,
    // O primeiro preço do dia chegou e o fechamento dele ainda não: é espera, e não falta de fechamento.
    isPending: query.isPending || (query.isPlaceholderData && total === null),
    isError: query.isError && query.data === undefined,
    retry: () => void query.refetch(),
  };
}
