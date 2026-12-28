import { describe, expect, it } from "vitest";
import type { Follow } from "../../api/marketTypes";
import type { MarketMover } from "../../api/movementTypes";
import type { Asset } from "../../api/types";
import { defaultAssets, defaultChecklists, defaultGoals, toPortfolio } from "../../test/fixtures";
import { followsReading, marketRanking, ownRanking, OWN_SHOWN } from "./movers";
import type { DayMover } from "../../lib/panel";

const { assets } = toPortfolio(defaultAssets(), defaultGoals(), defaultChecklists());
const mover = (asset: Asset, changePercent: number | null): DayMover =>
  ({ id: asset.id, label: asset.symbol ?? asset.display_name, assetClass: asset.asset_class, timing: "day", changePercent, delta: 0, base: 1 }) as unknown as DayMover;

/** As 14h30 de quarta, 23/12. */
const TODAY = "2026-12-23T17:30:00Z";
type FollowSeed = { at?: string; source?: "live" | "close"; kind?: "stock" | "fund" };

/** Um papel seguido, com a variação e a hora do preço dele. */
const follow = (symbol: string, dayChange: number | null, { at = TODAY, source = "live", kind = "stock" }: FollowSeed = {}): Follow =>
  ({ symbol, followed_at: "2026-11-30T12:00:00Z", asset: { name: `${symbol} S.A.`, kind, now: { day_change: dayChange, source, as_of: at } }, questionnaire: null }) as unknown as Follow;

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

  it("quem tem preço de outro dia não se compara com os do dia mostrado", () => {
    const listed = assets.filter((asset) => asset.symbol !== null).slice(0, 3);
    const movers = listed.map((asset, index): DayMover => ({ ...mover(asset, 9 - index), timing: (["after", "late", "day"] as const)[index] ?? "day" }));
    expect(ownRanking(listed, movers).up.map((row) => row.changePercent)).toEqual([7]);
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
    const reading = followsReading([follow("itsa4", 0.03), follow("FORT3", 0.05), follow("GAMA11", -0.02, { kind: "fund" })], assets);
    expect(reading.count).toBe(2);
    expect(reading.ranking.up.map((row) => [row.symbol, row.changePercent])).toEqual([["FORT3", 5]]);
    expect(reading.ranking.down.map((row) => [row.symbol, row.assetClass])).toEqual([["GAMA11", "br_reits"]]);
  });

  it("quem está num preço de outro dia sai do ranking e fica pelo nome, ainda que o servidor o chame de ao vivo", () => {
    const friday = "2026-12-18T20:55:00Z";
    const follows = [follow("FORT3", 0.05), follow("HOLD4", 0.09, { at: friday }), { ...follow("NOVA3", null), asset: null } as Follow];
    const reading = followsReading(follows, assets);
    expect(reading.day).toBe("2026-12-23");
    expect(reading.ranking.up.map((row) => row.symbol)).toEqual(["FORT3"]);
    expect(reading.stale).toEqual(["HOLD4", "NOVA3"]);
  });

  it("sem fechamento anterior, sai do ranking pelo nome; sem a variação de ninguém, não há quem nomear", () => {
    const some = followsReading([follow("FORT3", 0.05), follow("NOVA3", null)], assets);
    expect([some.unmeasured, some.stale]).toEqual([["NOVA3"], []]);
    const none = followsReading([follow("FORT3", null), follow("NOVA3", null)], assets);
    expect([none.unmeasured, none.day, none.count]).toEqual([[], "2026-12-23", 2]);
  });

  it("com todos no mesmo dia, o dia é esse, ao vivo ou no fechamento", () => {
    const friday = "2026-12-18T20:00:00Z";
    const reading = followsReading([follow("FORT3", 0.05, { at: friday }), follow("HOLD4", 0.09, { at: friday, source: "close" })], assets);
    expect(reading.day).toBe("2026-12-18");
    expect(reading.ranking.up.map((row) => row.symbol)).toEqual(["HOLD4", "FORT3"]);
    expect(reading.stale).toEqual([]);
  });

  it("o dia é o de Brasília: 23h UTC de segunda e 02h UTC de terça são os dois de segunda", () => {
    const reading = followsReading([follow("FORT3", 0.05, { at: "2026-12-21T23:00:00Z" }), follow("HOLD4", 0.09, { at: "2026-12-22T02:00:00Z" })], assets);
    expect(reading.day).toBe("2026-12-21");
    expect(reading.stale).toEqual([]);
  });

  it("nenhum com preço: não há dia, e todos ficam pelo nome", () => {
    const reading = followsReading([{ ...follow("NOVA3", null), asset: null }], assets);
    expect([reading.day, reading.stale, reading.ranking.rows]).toEqual([null, ["NOVA3"], []]);
  });

  it("todos já na carteira: nenhum para mostrar", () => {
    expect(followsReading([follow("ITSA4", 0.03)], assets).count).toBe(0);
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
