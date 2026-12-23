import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LAST_SESSION, liveOf, movementOf } from "../test/movementFake";
import { testClient } from "../test/render";
import { assetPoll, countWait, LIVE_REFRESH_MS, movementApi, movementKeys, SEARCH_POLL_LIMIT, SEARCH_POLL_MS, useAssetMovement } from "./movement";
import type { AssetMovement, MovementLive, SessionState } from "./movementTypes";

/*
 * O papel que ninguém segue: rápido enquanto o preço de hoje está a caminho, a
 * cada minuto depois de 16 perguntas seguidas, e do começo quando volta a ficar
 * sem preço.
 */

const OPEN: SessionState = { state: "open", today: "2026-12-23", closure: null, last_session: LAST_SESSION, computing: null };
const AT = "2026-12-23T14:32:00-03:00";

function movement(status: MovementLive["status"], state: SessionState = OPEN, symbol = "BETA3"): AssetMovement {
  return movementOf(symbol, state, liveOf(symbol, state, { status, as_of: AT }));
}

describe("a conta das perguntas seguidas sem o preço de hoje", () => {
  const NONE = { symbol: "BETA3", answers: 0, asked: 0 };
  const untracked = movement("not_tracked");

  it("cada resposta soma uma, e a falha também", () => {
    const first = countWait(NONE, "BETA3", 1, untracked);
    expect(first.asked).toBe(1);
    // Falhou: o dado é o de antes, e a consulta tem mais uma resposta.
    expect(countWait(first, "BETA3", 2, untracked).asked).toBe(2);
  });

  it("qualquer outro estado zera, e a espera seguinte começa do um, não da vida inteira da consulta", () => {
    for (const status of ["live", "no_trade", "offline"] as const) {
      const settled = countWait({ symbol: "BETA3", answers: 40, asked: 20 }, "BETA3", 41, movement(status));
      expect(settled.asked, status).toBe(0);
      expect(countWait(settled, "BETA3", 42, untracked).asked, status).toBe(1);
    }
  });

  it("outro papel recomeça", () => {
    expect(countWait({ symbol: "BETA3", answers: 40, asked: 20 }, "GAMA11", 3, untracked).asked).toBe(1);
  });

  it("vale com o pregão aberto e fechado à espera do arquivo; sem conexão e sem negócio seguem a cada minuto", () => {
    for (const state of [OPEN, { ...OPEN, state: "awaiting_file" as const }]) {
      expect(assetPoll(movement("not_tracked", state), 1)).toBe(SEARCH_POLL_MS);
      expect(assetPoll(movement("not_tracked", state), SEARCH_POLL_LIMIT)).toBe(LIVE_REFRESH_MS);
    }
    for (const status of ["live", "no_trade", "offline"] as const) expect(assetPoll(movement(status), 0), status).toBe(LIVE_REFRESH_MS);
    expect(assetPoll(undefined, 0)).toBeGreaterThan(LIVE_REFRESH_MS);
  });
});

describe("a página do papel que ninguém segue", () => {
  const asset = vi.spyOn(movementApi, "asset");
  let client: QueryClient;
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  // O 1 ms a mais entrega à tela a resposta que chegou na ponta do prazo.
  const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms + 1));

  beforeEach(() => {
    vi.useFakeTimers();
    client = testClient();
    asset.mockReset();
    asset.mockResolvedValue(movement("not_tracked"));
  });
  afterEach(() => vi.useRealTimers());

  it("16 perguntas rápidas, e daí uma por minuto; a conta não volta a ser rápida sozinha", async () => {
    const { result } = renderHook(() => useAssetMovement("BETA3"), { wrapper });
    await pass(0);
    for (let asked = 1; asked < SEARCH_POLL_LIMIT; asked += 1) {
      expect(asset).toHaveBeenCalledTimes(asked);
      expect(result.current.overdue).toBe(false);
      await pass(SEARCH_POLL_MS);
    }
    expect(asset).toHaveBeenCalledTimes(SEARCH_POLL_LIMIT);
    expect(result.current.overdue).toBe(true);
    await pass(LIVE_REFRESH_MS - 100);
    expect(asset).toHaveBeenCalledTimes(SEARCH_POLL_LIMIT);
    await pass(200);
    expect(asset).toHaveBeenCalledTimes(SEARCH_POLL_LIMIT + 1);
    expect(result.current.overdue).toBe(true);
  });

  it("com o servidor fora do ar no meio, a pergunta também passa a ser a cada minuto", async () => {
    const { result } = renderHook(() => useAssetMovement("BETA3"), { wrapper });
    await pass(0);
    asset.mockRejectedValue(new Error("fora do ar"));
    await pass(SEARCH_POLL_MS * (SEARCH_POLL_LIMIT - 1) + 100);
    expect(asset).toHaveBeenCalledTimes(SEARCH_POLL_LIMIT);
    expect(result.current.overdue).toBe(true);
    await pass(SEARCH_POLL_MS * 4);
    expect(asset).toHaveBeenCalledTimes(SEARCH_POLL_LIMIT);
  });

  it("o preço chegou e, muito depois, a marca do servidor venceu: a espera começa de novo", async () => {
    const { result } = renderHook(() => useAssetMovement("BETA3"), { wrapper });
    await pass(0);
    await pass(SEARCH_POLL_MS);
    asset.mockResolvedValue(movement("live"));
    await pass(SEARCH_POLL_MS);
    expect(result.current.query.data?.live?.status).toBe("live");
    await pass(LIVE_REFRESH_MS * 20);
    asset.mockResolvedValue(movement("not_tracked"));
    await pass(LIVE_REFRESH_MS);
    const before = asset.mock.calls.length;
    expect(result.current.query.data?.live?.status).toBe("not_tracked");
    expect(result.current.overdue).toBe(false);
    await pass(SEARCH_POLL_MS * 3);
    expect(asset).toHaveBeenCalledTimes(before + 3);
  });

  it("a página aberta de novo e outro papel começam a conta do zero", async () => {
    const first = renderHook(({ symbol }) => useAssetMovement(symbol), { wrapper, initialProps: { symbol: "BETA3" } });
    await pass(0);
    await pass(SEARCH_POLL_MS * SEARCH_POLL_LIMIT);
    expect(first.result.current.overdue).toBe(true);
    asset.mockResolvedValue(movement("not_tracked", OPEN, "GAMA11"));
    first.rerender({ symbol: "GAMA11" });
    await pass(0);
    expect(first.result.current.overdue).toBe(false);
    first.unmount();
    expect(client.getQueryState(movementKeys.asset("BETA3"))?.dataUpdateCount).toBeGreaterThanOrEqual(SEARCH_POLL_LIMIT);
    const again = renderHook(() => useAssetMovement("BETA3"), { wrapper });
    await pass(0);
    expect(again.result.current.overdue).toBe(false);
  });
});
