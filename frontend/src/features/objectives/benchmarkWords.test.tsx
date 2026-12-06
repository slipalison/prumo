import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { BenchmarkObjective } from "../../api/benchmarkTypes";
import { createMoney } from "../../lib/money";
import { emptyWindow, fakeBenchmarks, sampleBenchmark, sampleBreakEven, sampleHistory, sampleWindow } from "../../test/benchmarkHandlers";
import { fakeObjectives } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import * as story from "./benchmarkStory";

/*
 * O Prumo informa, nunca recomenda (proposta § 1.4): nenhum texto do objetivo
 * "ganhar de um índice" manda comprar, vender ou trocar de ativo, promete
 * retorno ou ranqueia índices. A frequência histórica é fato sobre índices.
 */
const BANNED = new RegExp(
  [
    "compre",
    "comprar",
    "venda",
    "vender",
    "segure",
    "troque",
    String.raw`recomend\w*`,
    "melhor(es)?",
    "pior(es)?",
    "oportunidades?",
    "vale a pena",
    "deveria",
    "você deve",
    "evite",
    "garantid[oa]s?",
    "vai render",
    String.raw`vencedor\w*`,
    String.raw`perdedor\w*`,
    "ranking",
  ]
    .map((word) => String.raw`\b${word}\b`)
    .join("|"),
  "i",
);

const ALLOWED = /não é recomendação|não garante futuro/gi;

function offending(texts: readonly string[]): string[] {
  return texts.map((t) => t.replace(ALLOWED, "")).filter((t) => BANNED.test(t));
}

const TODAY = "2026-12-06";
const money = createMoney(false);

function everyStoryText(objective: BenchmarkObjective): string[] {
  const rows = sampleHistory(objective.index_code);
  const texts = [story.BASE_TEXT, story.INDEX_STUDY_LABEL, story.BENCHMARK_SHEET_DESCRIPTION, story.benchmarkName(objective)];
  for (const w of [...objective.windows, emptyWindow("12m", "no_index"), emptyWindow("12m", "no_series"), emptyWindow("since_created", "short")]) {
    texts.push(story.windowTitle(objective, w, TODAY), story.rowStateText(objective, w), story.shadowStory(objective, w, money).sentence, story.catchUpText(objective, w) ?? "");
  }
  for (const b of [sampleBreakEven(), sampleBreakEven({ reason: "no_forward_path" }), sampleBreakEven({ reason: "no_forward_cdi" }), sampleBreakEven({ all_fixed: true })]) {
    texts.push(story.breakEvenText(objective, b, 12.6), story.breakEvenTitle(objective, b, 12.6), story.breakEvenEquation(objective, b) ?? "");
  }
  texts.push(story.scoreboardTitle(objective), story.shadowTitle(objective, money), story.scoreYours(objective, money) ?? "");
  texts.push(story.historyTitle(objective, rows), story.historyYours(objective, rows) ?? "", ...rows.map((r) => story.historyGap(r) ?? ""));
  texts.push(story.windowWarning("60m", "2026-01-10", TODAY) ?? "", story.checkValue("percent_of", "").error ?? "", story.checkValue("spread", "99").error ?? "");
  return texts;
}

describe("palavras banidas no objetivo de índice", () => {
  it("a lista pega o que tem de pegar", () => {
    for (const text of ["Troque para o IFIX", "o melhor índice", "venda as ações", "vai render mais"]) expect(offending([text])).toEqual([text]);
    expect(offending(["Passado não garante futuro. Não é recomendação."])).toEqual([]);
  });

  it("nenhuma frase da história, em nenhum estado", () => {
    const ibov = sampleBenchmark({ index_code: "ibov", rule: "spread", value: 0, windows: [sampleWindow({ portfolio_return_percent: -3, index_return_percent: -8, verdict: "above", excess_percent: 5.4 })] });
    expect(offending([...everyStoryText(sampleBenchmark()), ...everyStoryText(ibov)])).toEqual([]);
  });

  it("nenhum texto da faixa e da visão 8", async () => {
    server.use(...fakeObjectives([]).handlers, ...fakeBenchmarks([sampleBenchmark()]).handlers);
    renderApp("planejar/objetivos");
    await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    expect(offending([document.querySelector("main")?.textContent ?? ""])).toEqual([]);
  });

  it("nenhum texto da visão 8", async () => {
    server.use(...fakeObjectives([]).handlers, ...fakeBenchmarks([sampleBenchmark()]).handlers);
    renderApp("planejar/estrategias?objetivo=b-1");
    await screen.findByRole("heading", { name: /os outros índices ficaram acima/ });
    expect(offending([document.querySelector("main")?.textContent ?? ""])).toEqual([]);
  });
});
