import { describe, expect, it } from "vitest";
import type { Follow } from "../../api/marketTypes";
import type { MarketMover } from "../../api/movementTypes";
import type { Asset } from "../../api/types";
import { defaultAssets, defaultChecklists, defaultGoals, toPortfolio } from "../../test/fixtures";
import { followsReading, marketRanking, ownRanking, OWN_SHOWN } from "./movers";
import type { DayMover } from "../../lib/panel";

const { assets } = toPortfolio(defaultAssets(), defaultGoals(), defaultChecklists());
const mover = (asset: Asset, changePercent: number | null): DayMover =>
  ({ id: asset.id, label: asset.symbol ?? asset.display_name, assetClass: asset.asset_class, changePercent, delta: 0, base: 1 }) as unknown as DayMover;

/** Um papel seguido, com o preço ao vivo ou o do fechamento. */
const follow = (symbol: string, dayChange: number | null, source: "live" | "close" = "live", kind: "stock" | "fund" = "stock"): Follow =>
  ({ symbol, followed_at: "2026-11-30T12:00:00Z", asset: { name: `${symbol} S.A.`, kind, now: { day_change: dayChange, source } }, questionnaire: null }) as unknown as Follow;

describe("As altas e baixas da carteira", () => {
  it("até cinco de cada lado, da maior para a menor; sem variação não entra em nenhum", () => {
    const listed = assets.filter((asset) => asset.symbol !== null).slice(0, 7);
    const ranking = ownRanking(listed, listed.map((asset, index) => mover(asset, 7 - index)));
    expect(ranking.up).toHaveLength(OWN_SHOWN);
    expect(ranking.up.map((row) => row.changePercent)).toEqual([7, 6, 5, 4, 3]);
    expect(ranking.down).toEqual([]);
    expect(ownRanking(listed, listed.map((asset) => mover(asset, 0.004))).up).toEqual([]);
    expect(ownRanking(listed, listed.map((asset) => mover(asset, null))).down).toEqual([]);
  });

  it("cada linha leva à página do ativo ou, para quem não tem, à folha dele", () => {
    const own = ownRanking(assets, assets.map((asset, index) => mover(asset, index + 1)));
    const href = (symbol: string) => own.rows.find((row) => row.symbol === symbol)?.href;
    expect(href("ITSA4")).toBe("#/mercado/ativo/ITSA4");
    expect(href("BTC")).toBe("#/carteira?ativo=BTC");
  });
});

describe("As altas e baixas dos seguidos", () => {
  it("tira os que a pessoa já tem, em qualquer grafia", () => {
    const reading = followsReading([follow("itsa4", 0.03), follow("FORT3", 0.05), follow("GAMA11", -0.02, "live", "fund")], assets, true);
    expect(reading.count).toBe(2);
    expect(reading.ranking.up.map((row) => [row.symbol, row.changePercent])).toEqual([["FORT3", 5]]);
    expect(reading.ranking.down.map((row) => [row.symbol, row.assetClass])).toEqual([["GAMA11", "br_reits"]]);
  });

  it("com o pregão aberto, quem ainda está no preço de ontem sai do ranking e fica pelo nome", () => {
    const follows = [follow("FORT3", 0.05), follow("HOLD4", 0.09, "close"), { ...follow("NOVA3", null), asset: null } as Follow];
    const open = followsReading(follows, assets, true);
    expect(open.ranking.up.map((row) => row.symbol)).toEqual(["FORT3"]);
    expect(open.stale).toEqual(["HOLD4", "NOVA3"]);
    // Com ele fechado, a variação de todos é a do mesmo pregão.
    const closed = followsReading(follows, assets, false);
    expect(closed.ranking.up.map((row) => row.symbol)).toEqual(["HOLD4", "FORT3"]);
    expect(closed.stale).toEqual([]);
  });

  it("todos já na carteira: nenhum para mostrar", () => {
    expect(followsReading([follow("ITSA4", 0.03)], assets, true).count).toBe(0);
  });
});

describe("As altas e baixas da bolsa", () => {
  const paper = (symbol: string, change: number, over: Partial<MarketMover> = {}): MarketMover => ({
    symbol,
    name: symbol,
    kind: "stock",
    change_percent: change,
    normal_volume: 2_000_000,
    in_portfolio: false,
    followed: false,
    ...over,
  });

  it("mantém a ordem do servidor e marca o que é da pessoa; a carteira vence os seguidos", () => {
    const ranking = marketRanking({
      up: [paper("QXBD3", 13.8), paper("FORT3", 9.1, { in_portfolio: true, followed: true })],
      down: [paper("DELT3", -11.3, { followed: true })],
    });
    expect(ranking.up.map((row) => [row.symbol, row.mark])).toEqual([["QXBD3", null], ["FORT3", "na carteira"]]);
    expect(ranking.down.map((row) => [row.symbol, row.mark])).toEqual([["DELT3", "você segue"]]);
    expect(ranking.up[0]?.href).toBe("#/mercado/ativo/QXBD3");
  });
});
