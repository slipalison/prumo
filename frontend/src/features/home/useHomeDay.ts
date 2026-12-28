import { useMemo } from "react";
import { useMarketMovers, usePortfolioMovement } from "../../api/movement";
import type { SessionState } from "../../api/movementTypes";
import type { Asset } from "../../api/types";
import type { DayTotal } from "../../lib/panel";
import { dayMoment, type DayMoment } from "../portfolio/dayMoment";
import { usePortfolioDay } from "../portfolio/usePortfolioDay";
import { ownRanking, type Ranking } from "./movers";

/** O relógio do pregão no servidor; `state` é `undefined` a caminho ou fora do ar. */
export type SessionClock = { state: SessionState | undefined; isPending: boolean };

export type HomeDay = {
  /** De quando são as variações, pelas cotações; `null` até o relógio chegar, ou sem cotação nenhuma. */
  moment: DayMoment | null;
  ranking: Ranking;
  total: DayTotal | null;
  /** Os ativos sem negócio no dia mostrado, pelo nome. */
  stale: string[];
  /** Quantos ativos têm cotação: os que podem ter variação. */
  quoted: number;
  isPending: boolean;
  isError: boolean;
  retry: () => void;
};

/**
 * O relógio vem com as altas e baixas da bolsa, que a tela já pede; com elas
 * fora do ar, do movimento da carteira.
 */
export function useSessionClock(): SessionClock {
  const movers = useMarketMovers();
  const fallback = usePortfolioMovement(movers.isError);
  const state = movers.data?.session_state ?? fallback.data?.session_state;
  return { state, isPending: state === undefined && (movers.isPending || (movers.isError && fallback.isPending)) };
}

/** O dia da carteira: a frase do alto e o bloco "Na sua carteira" leem daqui; o cartão, da mesma conta (`usePortfolioDay`). */
export function useHomeDay(assets: Asset[], clock: SessionClock): HomeDay {
  const { shown, movers, total, stale, isPending, isError, retry } = usePortfolioDay(assets);
  return {
    moment: clock.isPending ? null : dayMoment(clock.state, shown),
    ranking: useMemo(() => ownRanking(assets, movers), [assets, movers]),
    total,
    stale,
    quoted: assets.filter((asset) => asset.price_source === "quote").length,
    isPending: isPending || clock.isPending,
    isError,
    retry,
  };
}
