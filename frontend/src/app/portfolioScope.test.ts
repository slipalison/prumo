import { afterEach, describe, expect, it, vi } from "vitest";
import type { PortfolioSummary } from "../api/portfoliosTypes";
import { ALL_PORTFOLIOS, getScope, scoped, setScope } from "../api/scope";
import {
  activePortfolios,
  choosePortfolio,
  PORTFOLIO_STORAGE_KEY,
  readStoredPortfolio,
  selectionLabel,
  selectionOf,
  storePortfolio,
} from "./portfolioScope";

const portfolio = (id: string, position: number, archived = false): PortfolioSummary => ({
  id,
  name: `Carteira ${id}`,
  position,
  first: position === 1,
  taxpayer_id: null,
  archived,
});

afterEach(() => vi.restoreAllMocks());

describe("prefixo de carteira", () => {
  it("sem carteira, o caminho vai sem prefixo (a carteira 1); com ela, sob /portfolios/{pid}", () => {
    setScope(null);
    expect(getScope()).toBeNull();
    expect(scoped("/assets")).toBe("/assets");
    setScope("abc");
    expect(scoped("/transactions?from=2026-01-01")).toBe("/portfolios/abc/transactions?from=2026-01-01");
    setScope(ALL_PORTFOLIOS);
    expect(scoped("/portfolio")).toBe("/portfolios/all/portfolio");
  });
});

describe("escolha da carteira", () => {
  const list = [portfolio("b", 2), portfolio("a", 1), portfolio("c", 3, true)];

  it("as ativas na ordem; sem nenhuma ativa, todas", () => {
    expect(activePortfolios(list).map((p) => p.id)).toEqual(["a", "b"]);
    expect(activePortfolios([portfolio("x", 1, true)]).map((p) => p.id)).toEqual(["x"]);
  });

  it("a guardada, \"Todas\" com duas ou mais, ou a primeira pela ordem", () => {
    expect(choosePortfolio(list, "b")).toBe("b");
    expect(choosePortfolio(list, "c")).toBe("a");
    expect(choosePortfolio(list, "sumiu")).toBe("a");
    expect(choosePortfolio(list, null)).toBe("a");
    expect(choosePortfolio(list, ALL_PORTFOLIOS)).toBe(ALL_PORTFOLIOS);
    expect(choosePortfolio([portfolio("a", 1)], ALL_PORTFOLIOS)).toBe("a");
    expect(choosePortfolio([], null)).toBeNull();
  });

  it("a escolha e o nome dela", () => {
    expect(selectionOf(list, ALL_PORTFOLIOS)).toEqual({ kind: "all" });
    expect(selectionOf(list, "a")).toEqual({ kind: "one", portfolio: list[1] });
    expect(selectionOf(list, null)).toBeNull();
    expect(selectionLabel(null)).toBe("");
    expect(selectionLabel({ kind: "all" })).toBe("Todas");
    expect(selectionLabel({ kind: "one", portfolio: portfolio("a", 1) })).toBe("Carteira a");
  });

  it("guarda a escolha e sobrevive sem armazenamento", () => {
    storePortfolio("b");
    expect(window.localStorage.getItem(PORTFOLIO_STORAGE_KEY)).toBe("b");
    expect(readStoredPortfolio()).toBe("b");
    vi.spyOn(window.localStorage, "getItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    vi.spyOn(window.localStorage, "setItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    expect(readStoredPortfolio()).toBeNull();
    expect(() => storePortfolio("a")).not.toThrow();
  });
});
