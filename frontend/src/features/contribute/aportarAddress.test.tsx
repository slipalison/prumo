import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { aportarHref } from "./pathChoice";

/*
 * De Estratégias para o Aportar (revisão do designer, I3): o Aportar lê
 * `#/aportar?objetivo=<id>&caminho=<…>&cesta=<…>` e já abre com o objetivo e o
 * caminho escolhidos, antes do último objetivo guardado no navegador. FICTÍCIO.
 */

const LAST_OBJECTIVE_KEY = "prumo.aportar.objetivo";
const kinds = () => screen.getByRole("group", { name: "Como este aporte entra?" });
const objectiveSelect = () => screen.findByRole("combobox", { name: "Para qual objetivo?" });
const plansBodies = () => getDb().requests.filter((r) => r.path === "/api/v1/plans").map((r) => r.body);

function withObjectives() {
  server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" }), sampleObjective({ id: "o-1" })]).handlers);
}

async function calculate(user: ReturnType<typeof renderApp>["user"]) {
  await user.type(screen.getByRole("textbox", { name: "Quanto você vai aportar?" }), "600000");
  await user.click(screen.getByRole("button", { name: /Calcular/ }));
  await screen.findByRole("region", { name: "Resultado do aporte" });
}

describe("Aportar pelo endereço", () => {
  it("abre com o objetivo, a cesta e as partes do link, e o plano sai por esse caminho", async () => {
    withObjectives();
    window.localStorage.setItem(LAST_OBJECTIVE_KEY, "o-1");
    const { user } = renderApp("aportar?objetivo=g-1&caminho=basket&cesta=br_stocks:60,br_reits:40");
    await waitFor(async () => expect(await objectiveSelect()).toHaveValue("g-1"));
    expect(within(kinds()).getByRole("button", { name: "Cesta pelos seus critérios" })).toHaveAttribute("aria-pressed", "true");
    await calculate(user);
    expect(plansBodies().at(-1)).toEqual({
      amount: 6000,
      strategy: { kind: "basket", classes: [{ asset_class: "br_stocks", share: 60 }, { asset_class: "br_reits", share: 40 }], objective_id: "g-1" },
    });
    // O objetivo do link vira o do próximo aporte, como se escolhido no seletor.
    expect(window.localStorage.getItem(LAST_OBJECTIVE_KEY)).toBe("g-1");
  });

  it("o direcionado do link chega com a classe marcada", async () => {
    withObjectives();
    renderApp("aportar?objetivo=o-1&caminho=directed&cesta=br_reits:100");
    await waitFor(async () => expect(await objectiveSelect()).toHaveValue("o-1"));
    expect(within(kinds()).getByRole("button", { name: "Direcionado" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: /^FIIs/ })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: /^Ações Nacionais/ })).toHaveAttribute("aria-pressed", "false");
  });

  it("objetivo que não existe cai no padrão: o último objetivo deste navegador e o caminho dele", async () => {
    withObjectives();
    window.localStorage.setItem(LAST_OBJECTIVE_KEY, "o-1");
    renderApp("aportar?objetivo=sumiu&caminho=directed&cesta=br_reits:100");
    await waitFor(async () => expect(await objectiveSelect()).toHaveValue("o-1"));
    expect(within(kinds()).getByRole("button", { name: "Pela meta da carteira" })).toHaveAttribute("aria-pressed", "true");
  });

  it("o endereço acompanha a troca de caminho, sem entrada nova no histórico: a recarga abre no mesmo lugar", async () => {
    withObjectives();
    const { user } = renderApp("aportar?objetivo=g-1&caminho=balanced");
    await waitFor(async () => expect(await objectiveSelect()).toHaveValue("g-1"));
    const before = window.history.length;
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    expect(window.location.hash).toBe(aportarHref({ objectiveId: "g-1", params: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] } }));
    await user.selectOptions(await objectiveSelect(), "");
    expect(window.location.hash).toBe("#/aportar?caminho=directed&cesta=br_reits%3A100");
    expect(window.history.length).toBe(before);
  });
});
