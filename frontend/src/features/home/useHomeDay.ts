import { useMemo } from "react";
import { useMarketMovers, usePortfolioMovement } from "../../api/movement";
import type { SessionState } from "../../api/movementTypes";
import type { Asset } from "../../api/types";
import type { DayMover, DayTotal } from "../../lib/panel";
import { dayMoment, type DayMoment } from "../portfolio/dayMoment";
import { usePortfolioDay } from "../portfolio/usePortfolioDay";
import { ownRanking, type Ranking } from "./movers";

/** O relógio do pregão no servidor; `state` é `undefined` a caminho ou fora do ar. */
export type SessionClock = { state: SessionState | undefined; isPending: boolean };

export type HomeDay = {
  /** De quando são as variações, pelas cotações; `null` até o relógio chegar, ou sem cotação nenhuma. */
  moment: DayMoment | null;
  ranking: Ranking;
  /** Cada ativo medido, inclusive quem conta na soma com preço de outro dia. */
  movers: readonly DayMover[];
  /** Quem vai estar em `movers`, sem número, enquanto ele não chega. */
  expected: readonly DayMover[];
  total: DayTotal | null;
  /** Os ativos sem preço do dia mostrado, pelo nome. */
  stale: string[];
  /** Os que têm preço e nenhum fechamento anterior, pelo nome. */
  unmeasured: string[];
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

/**
 * O dia da carteira: a frase do alto e o bloco "Na sua carteira" leem daqui; o
 * cartão, da mesma conta (`usePortfolioDay`). Cada um chama por si, em vez de
 * receber da tela: um dado que não se lê derruba só a parte (`HomePart`).
 */
export function useHomeDay(assets: Asset[]): HomeDay {
  const clock = useSessionClock();
  const { shown, movers, expected, total, stale, unmeasured, isPending, isError, retry } = usePortfolioDay(assets);
  return {
    moment: clock.isPending ? null : dayMoment(clock.state, shown),
    ranking: useMemo(() => ownRanking(assets, movers), [assets, movers]),
    movers,
    expected,
    total,
    stale,
    unmeasured,
    quoted: assets.filter((asset) => asset.price_source === "quote").length,
    isPending: isPending || clock.isPending,
    isError,
    retry,
  };
}
