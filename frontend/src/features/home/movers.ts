import type { Follow } from "../../api/marketTypes";
import type { MarketMover, MarketMovers } from "../../api/movementTypes";
import type { Asset, AssetClass } from "../../api/types";
import { assetHref, assetPath, sameTicker } from "../../lib/assetPage";
import { hasChange, rankedMovers, topMovers, type DayMover } from "../../lib/panel";
import { followsDay } from "../market/followDay";
import { DAY_DIGITS } from "./homeStory";

/** Uma linha das altas e baixas: quem é, para onde leva e quanto andou. */
export type MoverRow = {
  key: string;
  symbol: string;
  name: string | null;
  assetClass: AssetClass | null;
  treasury: boolean;
  href: string;
  changePercent: number | null;
  /** "na carteira" ou "você segue", no bloco da bolsa. */
  mark: string | null;
};

export type RankedRow = MoverRow & { changePercent: number };

/** As duas pontas que a tela mostra e, em `rows`, todos os que podiam estar nelas. */
export type Ranking = { up: readonly RankedRow[]; down: readonly RankedRow[]; rows: readonly MoverRow[] };

function rankingOf(rows: readonly MoverRow[], limit: number): Ranking {
  const { gainers, losers } = topMovers(rows, limit, DAY_DIGITS);
  return { up: gainers, down: losers, rows };
}

/** Quantas de cada lado: o que é da pessoa pesa mais. */
export const OWN_SHOWN = 5;
export const FOLLOWS_SHOWN = 3;

/** Os ativos da carteira com preço do dia mostrado, com o dia medido pela tela (`dayMovers`). */
export function ownRanking(assets: readonly Asset[], movers: readonly DayMover[]): Ranking {
  const byId = new Map(assets.map((asset) => [asset.id, asset]));
  const rows = rankedMovers(movers).flatMap((mover): MoverRow[] => {
    const asset = byId.get(mover.id);
    if (!asset) return [];
    return [
      {
        key: asset.id,
        symbol: mover.label,
        name: asset.display_name,
        assetClass: asset.asset_class,
        treasury: asset.treasury,
        href: assetHref(asset),
        changePercent: mover.changePercent,
        mark: null,
      },
    ];
  });
  return rankingOf(rows, OWN_SHOWN);
}

export type FollowsReading = {
  ranking: Ranking;
  /** Quantos papéis a pessoa segue e não tem. */
  count: number;
  /** O dia mostrado: o mais novo entre os preços deles. `null` sem preço nenhum. */
  day: string | null;
  /** Os que não têm preço desse dia: fora do ranking, pelo nome. */
  stale: string[];
  /** Os que têm e não têm fechamento anterior, também pelo nome. Vazio sem variação de ninguém: ali a frase fala de todos. */
  unmeasured: string[];
};

/** Os seguidos que a pessoa não tem na carteira, em qualquer grafia: os que têm lugar próprio no Início. */
export const followedOnly = (follows: readonly Follow[], assets: readonly Asset[]) =>
  follows.filter(({ symbol }) => !assets.some((asset) => sameTicker(asset.symbol, symbol)));

/**
 * As altas e baixas dos seguidos que a pessoa não tem na carteira. O dia é o do preço mais novo
 * entre eles (`followsDay`), com o pregão aberto ou fechado; o papel cujo preço é
 * de um dia anterior sai do ranking, porque a variação dele é a de outro dia.
 */
export function followsReading(follows: readonly Follow[], assets: readonly Asset[]): FollowsReading {
  const others = followedOnly(follows, assets);
  const { day, dated, stale } = followsDay(others);
  const rows = dated.map(({ symbol, asset }): MoverRow => {
    const change = asset?.now.day_change ?? null;
    return {
      key: symbol,
      symbol,
      name: asset?.name ?? null,
      assetClass: asset?.kind === "fund" ? "br_reits" : "br_stocks",
      treasury: false,
      href: `#/${assetPath(symbol)}`,
      changePercent: change === null ? null : change * 100,
      mark: null,
    };
  });
  const unmeasured = hasChange(rows) ? rows.filter((row) => row.changePercent === null).map((row) => row.symbol) : [];
  return { ranking: rankingOf(rows, FOLLOWS_SHOWN), count: others.length, day, stale, unmeasured };
}

function markOf({ in_portfolio, followed }: MarketMover): string | null {
  if (in_portfolio) return "na carteira";
  return followed ? "você segue" : null;
}

const marketRow = (mover: MarketMover): RankedRow => ({
  key: mover.symbol,
  symbol: mover.symbol,
  name: mover.name,
  assetClass: mover.kind === "fund" ? "br_reits" : "br_stocks",
  treasury: false,
  href: `#/${assetPath(mover.symbol)}`,
  changePercent: mover.change_percent,
  mark: markOf(mover),
});

/** As pontas da bolsa: o servidor já cortou por volume e ordenou. */
export function marketRanking({ up, down }: Pick<MarketMovers, "up" | "down">): Ranking {
  const rise = up.map(marketRow);
  const fall = down.map(marketRow);
  return { up: rise, down: fall, rows: [...rise, ...fall] };
}
