import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { marketApi } from "../api/market";
import { movementApi } from "../api/movement";
import { newsApi } from "../api/news";
import { objectivesApi } from "../api/objectives";
import { panelApi } from "../api/panel";
import { api } from "../api/client";
import { getDb } from "../test/handlers";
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

  it("sem pedido, tudo responde, e o fechamento anterior é o do pregão que a tela mede", async () => {
    open("");
    const dates = new Set((await panelApi.dayReference()).assets.map((reference) => reference.date));
    expect([...dates]).toEqual(["2026-12-21"]);
    open("", "andamento");
    const today = new Set((await panelApi.dayReference()).assets.map((reference) => reference.date));
    expect([...today]).toEqual(["2026-12-22"]);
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
