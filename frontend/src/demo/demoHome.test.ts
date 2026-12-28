import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { marketApi } from "../api/market";
import { movementApi } from "../api/movement";
import { newsApi } from "../api/news";
import { objectivesApi } from "../api/objectives";
import { panelApi } from "../api/panel";
import { api } from "../api/client";
import { dayMovers, quoteDay, shownDay, staleNames } from "../lib/panel";
import { getDb } from "../test/handlers";
import { followSymbols } from "../test/marketHandlers";
import { server } from "../test/server";
import { demoHomeHandlers, homeStatesOf, walkPrices } from "./demoHome";
import { demoMovementHandlers, syncMovementScenario } from "./demoMovement";

beforeEach(() => server.use(...demoHomeHandlers, ...demoMovementHandlers));

afterEach(() => {
  syncMovementScenario("#/inicio?movimento=calmo");
  window.location.hash = "";
});

const open = (states: string, moment = "calmo") => {
  window.location.hash = `#/inicio?movimento=${moment}&inicio=${states}`;
};

describe("os estados do Início na demonstração", () => {
  it("o endereço pede um ou vários; o que não existe é ignorado", () => {
    expect([...homeStatesOf("#/inicio?inicio=sem-metas,erro-bolsa")]).toEqual(["sem-metas", "erro-bolsa"]);
    expect(homeStatesOf("#/inicio?inicio=outro").size).toBe(0);
    expect(homeStatesOf("#/inicio").size).toBe(0);
  });

  /** O dia que a tela mostra, com o fechamento de antes de cada cotação. */
  async function shown(states: string, moment: string) {
    open(states, moment);
    const { assets } = await api.portfolio();
    const { assets: references } = await panelApi.dayReference();
    for (const { asset_id, date } of references) {
      const asset = assets.find((one) => one.id === asset_id);
      if (asset) expect(date < (quoteDay(asset) ?? "")).toBe(true);
    }
    return { day: shownDay(assets)?.day, stale: staleNames(dayMovers(assets, references)) };
  }

  it.each([
    ["calmo", "2026-12-22"],
    ["andamento", "2026-12-23"],
    ["a-caminho", "2026-12-23"],
    ["atrasado", "2026-12-22"],
    ["sabado", "2026-12-18"],
    ["feriado", "2026-12-23"],
    ["primeiro-uso", "2026-12-22"],
  ])("em %s, as cotações são do pregão certo, com o fechamento de antes delas", async (moment, day) => {
    expect(await shown("", moment)).toEqual({ day, stale: [] });
  });

  it("o pregão aberto sem preço novo, o papel parado e a carteira só de cripto", async () => {
    expect(await shown("cotacoes-de-antes", "andamento")).toEqual({ day: "2026-12-22", stale: [] });
    expect(await shown("papel-parado", "andamento")).toEqual({ day: "2026-12-23", stale: ["KNRI11"] });
    open("so-cripto", "sabado");
    expect(shownDay((await api.portfolio()).assets)).toEqual({ day: "2026-12-19", ownHours: true });
  });

  it("os seguidos têm os mesmos dias no Início e em Mercado › Seguidos, com um parado", async () => {
    followSymbols(["FORT3", "HOLD4"]);
    const days = async (hash: string) => {
      window.location.hash = hash;
      return (await marketApi.follows()).follows.map(({ symbol, asset }) => [symbol, asset?.now.as_of.slice(0, 10)]);
    };
    const own = await days("#/mercado/seguidos?movimento=sabado");
    expect(own).toEqual(await days("#/inicio?movimento=sabado"));
    expect(own.filter(([, day]) => day !== "2026-12-18")).toEqual([["HOLD4", "2026-12-16"]]);
  });

  it.each([
    ["erro-dia", () => panelApi.dayReference()],
    ["erro-mes", () => panelApi.month()],
    ["erro-seguidos", () => marketApi.follows()],
    ["erro-bolsa", () => movementApi.movers()],
    ["erro-objetivos", () => objectivesApi.list()],
    ["erro-noticias-market", () => newsApi.list({ list: "market" })],
  ])("%s derruba só a rota dele", async (state, call) => {
    open(state);
    await expect(call()).rejects.toThrow();
    open("");
    await expect(call()).resolves.toBeTruthy();
  });

  it("os vazios esvaziam o que dizem", async () => {
    open("sem-seguidos,sem-objetivos,sem-noticias");
    expect((await marketApi.follows()).follows).toEqual([]);
    expect((await objectivesApi.list()).objectives).toEqual([]);
    const news = await newsApi.list({ list: "market" });
    expect([news.items, news.updated === null]).toEqual([[], false]);
    open("buscando-noticias,segue-so-o-que-tem");
    expect((await newsApi.list({ list: "market" })).updated).toBeNull();
    const held = new Set(getDb().assets.map((asset) => asset.symbol));
    expect((await marketApi.follows()).follows.every((follow) => held.has(follow.symbol))).toBe(true);
    open("sem-metas");
    expect(Object.values((await api.portfolio()).classes).every((one) => one.target_percent === 0)).toBe(true);
    open("carteira-vazia");
    expect((await api.portfolio()).assets).toEqual([]);
  });

  it("os preços só andam no estado que pede", () => {
    const before = getDb().assets.map((asset) => asset.quote_price);
    open("");
    expect(walkPrices(0)).toBe(false);
    expect(getDb().assets.map((asset) => asset.quote_price)).toEqual(before);
    open("precos-andando");
    expect(walkPrices(0)).toBe(true);
    expect(getDb().assets.map((asset) => asset.quote_price)).not.toEqual(before);
  });
});
