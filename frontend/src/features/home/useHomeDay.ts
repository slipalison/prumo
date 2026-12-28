import { useMemo } from "react";
import { useMarketMovers, usePortfolioMovement } from "../../api/movement";
import { useDayReferences } from "../../api/panel";
import type { Asset } from "../../api/types";
import { dayMovers, dayTotal, type DayTotal } from "../../lib/panel";
import { dayMoment, type DayMoment } from "./homeStory";
import { ownRanking, type Ranking } from "./movers";

export type HomeDay = {
  /** De quando são as variações; `null` até o servidor dizer que dia de pregão é. */
  moment: DayMoment | null;
  ranking: Ranking;
  total: DayTotal | null;
  /** Quantos ativos têm cotação: os que podem ter variação. */
  quoted: number;
  isPending: boolean;
  isError: boolean;
  retry: () => void;
};

/**
 * O relógio do pregão, do servidor. Vem com as altas e baixas da bolsa, que a
 * tela já pede; com elas fora do ar, do movimento da carteira.
 */
function useMoment(): DayMoment | null {
  const movers = useMarketMovers();
  const fallback = usePortfolioMovement(movers.isError);
  const state = movers.data?.session_state ?? fallback.data?.session_state;
  const waiting = movers.isPending || (movers.isError && fallback.isPending);
  return useMemo(() => (state === undefined && waiting ? null : dayMoment(state)), [state, waiting]);
}

/** O dia da carteira: a frase do alto, o cartão e o bloco "Na sua carteira" leem daqui e dizem a mesma coisa. */
export function useHomeDay(assets: Asset[]): HomeDay {
  const references = useDayReferences();
  const moment = useMoment();
  const known = references.data?.assets;
  const movers = useMemo(() => dayMovers(assets, known ?? []), [assets, known]);
  return {
    moment,
    ranking: useMemo(() => ownRanking(assets, movers), [assets, movers]),
    total: useMemo(() => dayTotal(movers), [movers]),
    quoted: assets.filter((asset) => asset.price_source === "quote").length,
    isPending: references.isPending || moment === null,
    isError: references.isError && known === undefined,
    retry: () => void references.refetch(),
  };
}
