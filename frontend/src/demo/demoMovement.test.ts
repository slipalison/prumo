import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { marketApi } from "../api/market";
import { movementApi } from "../api/movement";
import { MOVEMENT_SCENARIOS } from "../test/movementHandlers";
import { marketRowOf } from "../test/marketHandlers";
import { server } from "../test/server";
import { demoMovementHandlers, movementScenarioOf, syncMovementScenario } from "./demoMovement";

beforeEach(() => server.use(...demoMovementHandlers));

afterEach(() => {
  syncMovementScenario("#/mercado/movimentos?movimento=calmo");
  window.location.hash = "";
});

describe("os movimentos na demonstração", () => {
  it("o endereço pede o momento; sem pedido ou com um que não existe, o de agora fica", () => {
    expect(movementScenarioOf("#/mercado/movimentos?movimento=extremo")).toBe("extremo");
    expect(movementScenarioOf("#/mercado/ativo/BETA3?secao=movimento&movimento=erro")).toBe("erro");
    expect(movementScenarioOf("#/mercado/movimentos?movimento=outro")).toBeNull();
    expect(movementScenarioOf("#/mercado/movimentos")).toBeNull();
    expect(syncMovementScenario("#/mercado/movimentos?movimento=extremo")).toBe(true);
    expect(syncMovementScenario("#/mercado/movimentos?movimento=extremo")).toBe(false);
    expect(syncMovementScenario("#/carteira")).toBe(false);
  });

  it("cada momento responde nas quatro leituras", async () => {
    for (const [name, scenario] of Object.entries(MOVEMENT_SCENARIOS)) {
      window.location.hash = `#/mercado/movimentos?movimento=${name}`;
      const market = await movementApi.market(null);
      expect(market.session, name).toBe(scenario.session_state.last_session);
      const asset = await movementApi.asset("BETA3");
      expect(asset.session_state, name).toEqual(scenario.session_state);
      await expect(movementApi.portfolio(), name).resolves.toMatchObject({ session: scenario.session_state.last_session });
    }
  });

  it("erro falha em todas, e outro momento conserta", async () => {
    window.location.hash = "#/mercado/movimentos?movimento=erro";
    await expect(movementApi.market(null)).rejects.toThrow();
    await expect(movementApi.asset("BETA3")).rejects.toThrow();
    window.location.hash = "#/mercado/movimentos?movimento=andamento";
    await expect(movementApi.market(null)).resolves.toMatchObject({ session_state: { state: "open" } });
  });

  it("qualquer papel do pregão tem página, mesmo fora do Rastreador; ticker inventado, não", async () => {
    window.location.hash = "#/mercado/movimentos?movimento=calmo";
    const { rows } = await movementApi.market(null);
    const outside = rows.filter((row) => !marketRowOf(row.symbol));
    expect(outside.length).toBeGreaterThan(100);
    const [first] = outside;
    if (!first) throw new Error("Todos os papéis estão no Rastreador");
    await expect(marketApi.asset(first.symbol)).resolves.toMatchObject({ symbol: first.symbol, movement: { session: "2026-12-22", reading: first.reading } });
    server.use(http.get("/api/v1/market/assets/:symbol", () => HttpResponse.json({}, { status: 404 })));
    await expect(marketApi.asset("XPTO99")).rejects.toThrow();
  });
});
