import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { assetPageRequests } from "../test/assetPageHandlers";
import { testClient } from "../test/render";
import { PROFILE_POLL_MS, PROFILE_POLLS, useMarketProfile, useUsProfile } from "./assetProfile";

/*
 * A espera da primeira leitura do cadastro, consulta a consulta. A tela
 * (`AssetPage.test.tsx`) confere o que aparece em cada momento; aqui, sem
 * montar a página, só quantas vezes ela pergunta e quando para.
 */

const WAITS = [
  { name: "B3", useProfile: useMarketProfile, symbol: "NOVA3", request: "profile NOVA3" },
  { name: "EUA", useProfile: useUsProfile, symbol: "XPEND", request: "us-profile XPEND" },
];

describe("a espera da primeira leitura do cadastro", () => {
  // Só os temporizadores são falsos, e andam junto com o relógio: a rede falsa responde no tempo dela.
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true, toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  const asked = (request: string) => assetPageRequests().filter((one) => one === request).length;

  it("soma três minutos", () => {
    expect(PROFILE_POLLS * PROFILE_POLL_MS).toBe(3 * 60_000);
  });

  it.each(WAITS)("$name: pergunta $request até o fim da espera, para, e Tentar de novo recomeça a conta", async ({ useProfile, symbol, request }) => {
    const client = testClient();
    const wrapper = ({ children }: Readonly<{ children: ReactNode }>) => <QueryClientProvider client={client}>{children}</QueryClientProvider>;
    const { result } = renderHook(() => useProfile(symbol), { wrapper });
    const answers = (total: number) => waitFor(() => expect([asked(request), result.current.query.isFetching]).toEqual([total, false]), { interval: 1 });
    const poll = async (total: number) => {
      await act(() => vi.advanceTimersByTimeAsync(PROFILE_POLL_MS));
      await answers(total);
    };

    await answers(1);
    for (let polls = 1; polls <= PROFILE_POLLS; polls += 1) {
      expect(result.current.gaveUp).toBe(false);
      await poll(1 + polls);
    }
    await waitFor(() => expect(result.current.gaveUp).toBe(true));
    const spent = PROFILE_POLLS + 1;
    await act(() => vi.advanceTimersByTimeAsync(3 * PROFILE_POLL_MS));
    expect(asked(request)).toBe(spent);

    act(() => result.current.retry());
    await answers(spent + 1);
    expect(result.current.gaveUp).toBe(false);
    // Com a conta no fim, ela não perguntaria mais: a próxima consulta prova o recomeço.
    await poll(spent + 2);
    expect(result.current.gaveUp).toBe(false);
  });
});
