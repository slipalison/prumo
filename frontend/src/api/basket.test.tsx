import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";
import { rulerQueries } from "../test/basketHandlers";
import { testClient } from "../test/render";
import { RULER_PAGE_SIZE, useBasketMembers, useBasketRuler } from "./basket";
import { ApiError, request } from "./client";
import { scoped } from "./scope";
import { OPEN_FILTER, RULE_ORDER, type RulerFilter } from "./basketTypes";

/*
 * A régua da página Cesta: uma consulta paginada por classe com os filtros e
 * a ordem (chave = classe, objetivo, filtros, ordem e página; a busca chega
 * assentada pela tela), e os membros da cesta sem baixar a régua
 * (`status=members`).
 */

function wrapper({ children }: Readonly<{ children: ReactNode }>) {
  return <QueryClientProvider client={testClient()}>{children}</QueryClientProvider>;
}

const DEFAULT: RulerFilter = { ...OPEN_FILTER, answers: "without_no", payer: "paying" };

describe("useBasketRuler", () => {
  it("manda os filtros e a página de 50; as outras classes vêm na primeira página, para a contagem", async () => {
    const { result } = renderHook(() => useBasketRuler(["br_stocks", "br_reits"], "g-1", DEFAULT, RULE_ORDER, { active: "br_stocks", page: 2 }), { wrapper });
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
    // A ordem vai sempre por escrito, inclusive a padrão, e em toda classe (§ 6.5); o `order` de antes saiu.
    expect(stocks?.has("order")).toBe(false);
    for (const query of [stocks, reits]) {
      expect(query?.get("sort")).toBe("rule");
      expect(query?.get("direction")).toBe("asc");
    }
    expect(reits?.get("page")).toBe("1");
    const [first] = result.current;
    expect(first?.data?.facets?.total).toBe(13);
    expect(first?.data?.matched).toBeLessThan(13);
  });

  it("manda a busca como chega (a espera é de quem chama), e cada página volta com o filtro que respondeu", async () => {
    const filter = { ...OPEN_FILTER, q: "  ALF " };
    const { result } = renderHook(() => useBasketRuler(["br_stocks"], null, filter, RULE_ORDER, { active: "br_stocks", page: 1 }), { wrapper });
    await waitFor(() => expect(result.current[0]?.isSuccess).toBe(true));
    expect(result.current[0]?.data?.rows.map((r) => r.symbol)).toEqual(["ALFA4", "ALFA3"]);
    expect(result.current[0]?.data?.filter).toEqual({ ...OPEN_FILTER, q: "ALF" });
    expect(rulerQueries().map((q) => new URLSearchParams(q).get("q"))).toEqual(["ALF"]);
  });
});

describe("useBasketRuler: a ordem no servidor (§ 6.1)", () => {
  it("manda sort e direction; a página 2 continua a ordem de todas as linhas", async () => {
    const order = { sort: "adherence", direction: "desc" as const };
    const { result } = renderHook(
      () => [
        ...useBasketRuler(["br_stocks"], null, OPEN_FILTER, order, { active: "br_stocks", page: 1 }),
        ...useBasketRuler(["br_reits"], null, OPEN_FILTER, order, { active: "br_reits", page: 1 }),
      ],
      { wrapper },
    );
    await waitFor(() => expect(result.current.every((q) => q.isSuccess)).toBe(true));
    const sent = new URLSearchParams(rulerQueries()[0]);
    expect(sent.get("sort")).toBe("adherence");
    expect(sent.get("direction")).toBe("desc");
    const adherence = result.current[0]?.data?.rows.map((r) => r.adherence_percent) ?? [];
    const numbers = adherence.filter((v): v is number => v !== null);
    expect(numbers).toEqual([...numbers].sort((a, b) => b - a));
    // Sem dado vai para o fim.
    expect(adherence.slice(numbers.length).every((v) => v === null)).toBe(true);
  });
});

describe("a rota da régua recusa o que não conhece (422, como o servidor)", () => {
  const refused = async (query: string) => {
    const error = await request("GET", scoped(`/strategies/candidates?class=br_stocks&${query}`)).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    return error as ApiError;
  };

  it("o order de antes, chave ou sentido desconhecidos, e direction sem sort", async () => {
    const old = await refused("order=rule");
    expect(old.status).toBe(422);
    expect(old.code).toBe("validation_failed");
    expect(old.detail).toBe("Parametro desconhecido: order.");
    expect((await refused("sort=preco")).detail).toBe("Valor desconhecido em sort: preco.");
    expect((await refused("sort=symbol&direction=up")).detail).toBe("Valor desconhecido em direction: up.");
    expect((await refused("direction=asc")).detail).toBe("direction vai junto com sort.");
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
