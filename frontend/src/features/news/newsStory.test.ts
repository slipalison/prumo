import { describe, expect, it } from "vitest";
import type { NewsItem } from "../../api/newsTypes";
import { countBySymbol, newsAnswer } from "./newsStory";

const item = (symbols: string[], title = "Manchete"): NewsItem => ({
  published_at: "2026-11-27T12:00:00Z",
  title,
  outlet: "Veículo",
  url: "https://news.example/a",
  symbols,
});

describe("newsAnswer", () => {
  it("says there is nothing, for the portfolio and for one ticker", () => {
    expect(newsAnswer([], 30, null)).toBe("Nenhuma notícia dos seus ativos nos últimos 30 dias");
    expect(newsAnswer([], 7, "MXRF11")).toBe("Nenhuma notícia de MXRF11 nos últimos 7 dias");
  });

  it("counts and singularizes", () => {
    expect(newsAnswer([item(["MXRF11"])], 30, "MXRF11")).toBe("1 notícia de MXRF11 nos últimos 30 dias");
    expect(newsAnswer([item(["MXRF11"]), item(["MXRF11"])], 30, "MXRF11")).toBe("2 notícias de MXRF11 nos últimos 30 dias");
  });

  it("names the ticker that appears most, only when there is one", () => {
    const list = [item(["MXRF11"]), item(["MXRF11", "KNRI11"]), item(["KNRI11"]), item(["WEGE3"]), item(["MXRF11"])];
    expect(newsAnswer(list, 30, null)).toBe("5 notícias dos seus ativos nos últimos 30 dias; MXRF11 aparece mais (3)");
    // Empate no topo: sem destaque.
    expect(newsAnswer([item(["MXRF11"]), item(["KNRI11"])], 30, null)).toBe("2 notícias dos seus ativos nos últimos 30 dias");
    // Um ativo só: o destaque seria o óbvio.
    expect(newsAnswer([item(["MXRF11"]), item(["MXRF11"])], 30, null)).toBe("2 notícias dos seus ativos nos últimos 30 dias");
  });

  it("counts a headline once for each ticker it cites", () => {
    const counts = countBySymbol([item(["A1", "B1"]), item(["A1"])]);
    expect(counts.get("A1")).toBe(2);
    expect(counts.get("B1")).toBe(1);
  });
});
