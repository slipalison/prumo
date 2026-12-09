import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { rulerQueries } from "../test/basketHandlers";
import { testClient } from "../test/render";
import { RULER_PAGE_SIZE, SEARCH_DEBOUNCE_MS, useBasketMembers, useBasketRuler } from "./basket";
import { OPEN_FILTER, type RulerFilter } from "./basketTypes";

/*
 * A régua da página Cesta: uma consulta paginada por classe com os filtros
 * (chave = classe, objetivo, filtros e página), a busca assentada antes de
 * consultar, e os membros da cesta sem baixar a régua (`status=members`).
 */

function wrapper({ children }: Readonly<{ children: ReactNode }>) {
  return <QueryClientProvider client={testClient()}>{children}</QueryClientProvider>;
}

const DEFAULT: RulerFilter = { ...OPEN_FILTER, answers: "without_no", payer: "paying" };

afterEach(() => {
  vi.useRealTimers();
});

describe("useBasketRuler", () => {
  it("manda os filtros e a página de 50; as outras classes vêm na primeira página, para a contagem", async () => {
    const { result } = renderHook(() => useBasketRuler(["br_stocks", "br_reits"], "g-1", DEFAULT, { active: "br_stocks", page: 2 }), { wrapper });
    await waitFor(() => expect(result.current.every((q) => q.isSuccess)).toBe(true));
    const sent = rulerQueries().map((q) => new URLSearchParams(q));
    const stocks = sent.find((q) => q.get("class") === "br_stocks");
    const reits = sent.find((q) => q.get("class") === "br_reits");
    expect(stocks?.get("page")).toBe("2");
    expect(stocks?.get("page_size")).toBe(String(RULER_PAGE_SIZE));
    expect(stocks?.get("answers")).toBe("without_no");
    expect(stocks?.get("payer")).toBe("paying");
    expect(stocks?.get("objective_id")).toBe("g-1");
    // O padrão não vai na consulta (o servidor de antes recusaria o parâmetro).
    expect(stocks?.has("holding")).toBe(false);
    expect(stocks?.has("order")).toBe(false);
    expect(reits?.get("page")).toBe("1");
    const [first] = result.current;
    expect(first?.data?.facets?.total).toBe(13);
    expect(first?.data?.matched).toBeLessThan(13);
  });

  it("a busca espera a pessoa parar de digitar: uma consulta só, com o texto final", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { result, rerender } = renderHook(({ q }) => useBasketRuler(["br_stocks"], null, { ...OPEN_FILTER, q }, { active: "br_stocks", page: 1 }), {
      wrapper,
      initialProps: { q: "" },
    });
    await waitFor(() => expect(result.current[0]?.isSuccess).toBe(true));
    rerender({ q: "A" });
    rerender({ q: "AL" });
    rerender({ q: "ALF" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS + 50);
    });
    await waitFor(() => expect(result.current[0]?.data?.rows.map((r) => r.symbol)).toEqual(["ALFA4", "ALFA3"]));
    const searches = rulerQueries()
      .map((q) => new URLSearchParams(q).get("q"))
      .filter((q) => q !== null);
    expect(searches).toEqual(["ALF"]);
  });
});

describe("useBasketMembers", () => {
  it("pede só os membros de cada classe (status=members)", async () => {
    const { result } = renderHook(() => useBasketMembers(["br_stocks", "br_reits"], "g-1"), { wrapper });
    await waitFor(() => expect(result.current.every((q) => q.isSuccess)).toBe(true));
    expect(rulerQueries().every((q) => new URLSearchParams(q).get("status") === "members")).toBe(true);
    for (const query of result.current) {
      expect(query.data?.rows.length).toBe(query.data?.members);
      expect(query.data?.rows.every((r) => r.selected)).toBe(true);
    }
  });
});
