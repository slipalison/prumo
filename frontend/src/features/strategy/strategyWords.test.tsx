import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Objective } from "../../api/objectivesTypes";
import { createMoney } from "../../lib/money";
import { fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { buildStrategies, exampleModel, type FakeModel } from "../../test/strategyFake";
import { fakeStrategies, withDeadlines } from "../../test/strategyHandlers";
import { allCopy } from "./strategyCopy";
import * as story from "./strategyStory";

/*
 * O Prumo informa, nunca recomenda (proposta § 1.4): nenhum texto das
 * Estratégias e do caminho no Aportar pode mandar comprar, vender ou segurar,
 * prometer retorno ou dizer o que é bom. "Não é recomendação" (o rótulo de
 * estudo) é a única menção permitida, e sai antes da busca.
 */
const BANNED = new RegExp(
  [
    "compre",
    "comprar",
    "venda",
    "segure",
    "recomendad[oa]s?",
    "recomendaç(ão|ões)",
    "recomend\\w*",
    "melhor(es)?",
    "pior(es)?",
    "oportunidades?",
    "vale a pena",
    "deveria",
    "você deve",
    "evite",
    "carteira ideal",
    "preço justo",
    "preço-alvo",
    "garantid[oa]s?",
    "vai render",
    "barat[oa]s?",
    "car[oa]s?",
  ]
    .map((word) => `\\b${word}\\b`)
    .join("|"),
  "i",
);

const ALLOWED = /não é recomendação/gi;

function offending(texts: readonly string[]): string[] {
  return texts.map((t) => t.replace(ALLOWED, "")).filter((t) => BANNED.test(t));
}

/** Todo texto visível e o que só o leitor de tela ouve (aria-label, title). */
function pageTexts(): string[] {
  const main = document.querySelector("main") ?? document.body;
  const labels = [...main.querySelectorAll("[aria-label],[title]")].flatMap((el) => [el.getAttribute("aria-label") ?? "", el.getAttribute("title") ?? ""]);
  return [main.textContent ?? "", ...labels];
}

async function render(objectives: Objective[], models: FakeModel[]) {
  server.use(...fakeStrategies(models).handlers, ...fakeObjectives(withDeadlines(objectives, models)).handlers);
  renderApp("planejar/estrategias");
  await screen.findByRole("heading", { name: "Como chegar lá?", level: 1 });
  await screen.findByRole("table", { name: /lado a lado/ });
}

describe("palavras banidas (proposta § 1.4)", () => {
  it("a lista pega o que tem de pegar", () => {
    for (const text of ["Compre ITSA4", "é o melhor ativo", "preço justo", "vai render 10%", "está barato", "venda já"]) {
      expect(offending([text])).toEqual([text]);
    }
    expect(offending(["Cenário para estudo. Não é recomendação."])).toEqual([]);
    expect(offending(["Comprei todos como sugerido"])).toEqual([]);
  });

  it("nenhum texto fixo das Estratégias e do Aportar", () => {
    expect(offending(allCopy())).toEqual([]);
    expect(offending([story.STUDY_LABEL])).toEqual([]);
  });

  it("nenhuma frase montada pelos números, em renda, patrimônio e sem metas", () => {
    const money = createMoney(false);
    const noTargets = exampleModel();
    for (const c of noTargets.classes) c.target_percent = 0;
    const cases = [
      buildStrategies(exampleModel(), { deadline: null, mix: null }),
      buildStrategies(exampleModel({ income_mode: "floor" }), { deadline: "2030-06", mix: [{ asset_class: "br_reits", share: 60 }, { asset_class: "br_stocks", share: 40 }] }),
      buildStrategies(exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000 }), { deadline: null, mix: null }),
      buildStrategies(noTargets, { deadline: null, mix: null }),
    ];
    const texts = cases.flatMap((data) => [
      story.pageSummary(data, money),
      story.boardTitle(data, money),
      story.boardSubtitle(data.kind),
      story.goalTitle(data, "once", money) ?? "",
      story.goalTitle(data, "path", money) ?? "",
      story.boardYours(data, money) ?? "",
      ...data.notices.map((n) => story.noticeText(n, data, money)),
      ...data.strategies.flatMap((e) => [
        story.pathName(e.params),
        e.gap ? story.gapText(e.gap) : "",
        story.turningText(e, e.goal_effect_path, money) ?? "",
        e.goal_effect_path ? story.backText(e, e.goal_effect_path, money) : "",
        story.concentrationText(e) ?? "",
      ]),
      ...data.buys.flatMap((b) => b.marks.map((m) => story.markText(m, money))),
    ]);
    // Todo motivo de linha, mesmo os que estes exemplos não produzem.
    texts.push(
      ...(["no_targets", "no_yield", "no_assets", "not_this_objective", "not_reached"] as const).map((code) => story.gapText({ code })),
      story.gapText({ code: "uncovered_months", months: [2, 5] }),
    );
    expect(offending(texts)).toEqual([]);
  });

  it("nenhum texto na tela renderizada, nem nos rótulos para leitor de tela", async () => {
    await render([sampleIncomeObjective({ id: "g-1" }), sampleObjective({ id: "o-1" })], [
      exampleModel({ id: "g-1" }),
      exampleModel({ id: "o-1", kind: "net_worth", income_mode: null, target: 1_000_000 }),
    ]);
    expect(offending(pageTexts())).toEqual([]);
  });
});
