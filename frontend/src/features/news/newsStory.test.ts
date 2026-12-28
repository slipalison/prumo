import { describe, expect, it } from "vitest";
import type { NewsItem } from "../../api/newsTypes";
import { countBySymbol, isWebAddress, newsAge, newsAnswer, newsHeadline, newsListHref, newsListOf, uncoveredText } from "./newsStory";

const item = (symbols: string[], title = "Manchete"): NewsItem => ({
  published_at: "2026-11-27T12:00:00Z",
  title,
  outlet: "Veículo",
  url: "https://news.example/a",
  symbols,
  cover: null,
});

describe("newsHeadline das outras listas", () => {
  it("cada lista diz de quem são as notícias, e o mercado não cita ativo", () => {
    expect(newsHeadline(4, [{ symbol: "FORT3", count: 3 }, { symbol: "NOVA3", count: 1 }], 30, null, "follows")).toBe(
      "4 notícias do que você segue nos últimos 30 dias; FORT3 aparece mais (3)",
    );
    expect(newsHeadline(12, [], 30, null, "market")).toBe("12 notícias do mercado nos últimos 30 dias");
    expect(newsHeadline(0, [], 30, null, "follows")).toBe("Nenhuma notícia do que você segue nos últimos 30 dias");
    expect(newsHeadline(0, [], 30, null, "market")).toBe("Nenhuma notícia do mercado agora");
  });
});

describe("newsAge", () => {
  // 18 h de Brasília do dia 23/12/2026.
  const now = new Date("2026-12-23T21:00:00Z");

  it.each([
    ["2026-12-23T20:59:30Z", "agora há pouco"],
    ["2026-12-23T20:48:00Z", "há 12 min"],
    ["2026-12-23T19:00:00Z", "há 2 h"],
    // Menos de 24 horas ainda se conta em horas, mesmo sendo o dia anterior.
    ["2026-12-22T22:00:00Z", "há 23 h"],
    ["2026-12-22T20:00:00Z", "ontem"],
    ["2026-12-20T12:00:00Z", "há 3 dias"],
    ["2026-12-16T12:00:00Z", "há 7 dias"],
    ["2026-12-15T12:00:00Z", "15/12"],
    // Já é dia 16 em Greenwich, e ainda dia 15 em Brasília.
    ["2026-12-16T01:00:00Z", "15/12"],
    ["2025-12-18T12:00:00Z", "18/12/2025"],
  ])("%s é “%s”", (iso, expected) => {
    expect(newsAge(iso, now)).toBe(expected);
  });

  it("texto que não é data não vira idade", () => {
    expect(newsAge("ontem à noite", now)).toBe("");
  });
});

describe("uncoveredText", () => {
  it("nomeia os papéis sem fonte, no singular e no plural", () => {
    expect(uncoveredText([])).toBeNull();
    expect(uncoveredText(["XYZ"])).toBe("Sem fonte de notícia para XYZ: é um papel de fora da B3.");
    expect(uncoveredText(["XYZ", "ABC"])).toBe("Sem fonte de notícia para XYZ e ABC: são papéis de fora da B3.");
  });
});

describe("a lista no endereço", () => {
  it("vai e volta, e um nome que não existe não abre nada", () => {
    for (const list of ["holdings", "follows", "market"] as const) {
      const query = new URLSearchParams(newsListHref(list).split("?")[1]);
      expect(newsListOf(query)).toBe(list);
    }
    expect(newsListOf(new URLSearchParams("lista=tudo"))).toBeNull();
    expect(newsListOf(new URLSearchParams())).toBeNull();
  });

  it("só endereço https vira link", () => {
    expect(isWebAddress("https://noticias.example/a")).toBe(true);
    expect(isWebAddress("http://noticias.example/a")).toBe(false);
    expect(isWebAddress("javascript:alert(1)")).toBe(false);
  });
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
