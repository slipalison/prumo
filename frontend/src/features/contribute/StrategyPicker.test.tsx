import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { StrategyChoice } from "../../api/strategyTypes";
import type { Contribution } from "../../api/types";
import { samplePlan } from "../../test/fixtures";
import { planAssetsOf } from "../../test/handlers";
import { fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { getDb, resetDb, server } from "../../test/server";
import { planWithStrategy } from "../../test/strategyPlan";

const plansBodies = () => getDb().requests.filter((r) => r.path === "/api/v1/plans").map((r) => r.body);

async function openCalculator() {
  const rendered = renderApp("aportar");
  const input = await screen.findByRole("textbox", { name: "Quanto você vai aportar?" });
  return { ...rendered, input };
}

const kinds = () => screen.getByRole("group", { name: "Como este aporte entra?" });

/** Fora de "O mesmo valor em cada caminho": o painel repete números e nomes do plano de propósito. */
const outsidePaths = (elements: HTMLElement[]) => elements.filter((el) => !el.closest(".same-paths"));

describe("Aportar: como este aporte entra?", () => {
  it("o balanceado sem objetivo manda o corpo de sempre; o direcionado manda o caminho", async () => {
    const { user, input } = await openCalculator();
    expect(within(kinds()).getByRole("button", { name: "Pela meta da carteira" })).toHaveAttribute("aria-pressed", "true");
    await user.type(input, "600000");
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    await screen.findByRole("region", { name: "Resultado do aporte" });
    expect(plansBodies().at(-1)).toEqual({ amount: 6000 });

    // Trocar o caminho com o plano na tela refaz a conta na hora.
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    const calculate = screen.getByRole("button", { name: /Calcular|Refazer/ });
    expect(calculate).toBeDisabled();
    expect(screen.getByText("Escolha ao menos uma classe para calcular.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await waitFor(() =>
      expect(plansBodies().at(-1)).toEqual({ amount: 6000, strategy: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] } }),
    );
    const result = await screen.findByRole("region", { name: "Resultado do aporte" });
    // O cabeçalho do plano diz o caminho; o painel, a distância e como a classe se move.
    expect(outsidePaths(await within(result).findAllByText("Direcionado a FIIs"))).toHaveLength(1);
    const balance = within(result).getByRole("region", { name: /a carteira da meta: de \d+,\d{2} para \d+,\d{2} p\.p\.$/ });
    expect(balance).toHaveTextContent(/FIIs passam de [\d,]+% para [\d,]+% \(meta [\d,]+%\)/);
    expect(within(balance).getByText("Aporte de volta à meta")).toBeInTheDocument();
  });

  it("duas classes: a parte de cada uma precisa somar 100% antes de calcular", async () => {
    const { user, input } = await openCalculator();
    await user.type(input, "600000");
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await user.click(screen.getByRole("button", { name: /^Ações Nacionais/ }));
    const reits = screen.getByRole("textbox", { name: "Parte de FIIs, em %" });
    await user.clear(reits);
    await user.type(reits, "10");
    await user.tab();
    expect(await screen.findByText(/^As partes somam [\d,]+%: ajuste para 100%\.$/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Calcular/ })).toBeDisabled();
  });

  it("trocar o caminho limpa as marcas de Comprei e avisa", async () => {
    const { user, input } = await openCalculator();
    await user.type(input, "600000");
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    await user.click(await screen.findByRole("button", { name: "Comprei todos como sugerido" }));
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    expect(await screen.findByText("As marcas de Comprei foram limpas: valem para o plano em que foram feitas.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Comprei todos como sugerido" })).toBeInTheDocument();
  });

  it("o objetivo traz o caminho escolhido em Estratégias, e o plano diz o efeito em todos os objetivos", async () => {
    const goal = sampleIncomeObjective({ id: "g-1", strategy: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }], objective_id: "g-1" } });
    const others = [sampleObjective({ id: "o-1" })];
    const objectives = [goal, ...others];
    server.use(
      ...fakeObjectives(objectives).handlers,
      http.post("/api/v1/plans", async ({ request }) => {
        const { amount, strategy } = (await request.json()) as { amount: number; strategy?: StrategyChoice };
        getDb().requests.push({ method: "POST", path: "/api/v1/plans", body: strategy ? { amount, strategy } : { amount } });
        return HttpResponse.json(planWithStrategy(samplePlan(amount), strategy, planAssetsOf(getDb()), objectives));
      }),
    );
    const { user, input } = await openCalculator();
    await user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), "g-1");
    expect(within(kinds()).getByRole("button", { name: "Direcionado" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: /^FIIs/ })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText(/Vem da estratégia escolhida em Estratégias\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver" })).toHaveAttribute("href", "#/planejar/estrategias?objetivo=g-1");

    await user.type(input, "600000");
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const result = await screen.findByRole("region", { name: "Resultado do aporte" });
    expect(plansBodies().at(-1)).toEqual({
      amount: 6000,
      strategy: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }], objective_id: "g-1" },
    });
    expect(await within(result).findByText("Direcionado a FIIs · para Renda mensal (média)")).toBeInTheDocument();
    const goals = within(result).getByRole("region", { name: "Seus objetivos" });
    const items = within(goals).getAllByRole("listitem");
    // O objetivo do aporte vem primeiro, com o rótulo; a renda entra (saiu a regra de antes).
    expect(items[0]).toHaveTextContent("Objetivo deste aporte");
    expect(items[0]).toHaveTextContent(/Pela média de até 5 anos, a renda vai de/);
    // Na renda, a primeira frase é a do recebido, que marca o objetivo (decisão do dono, 2026-12-04).
    expect(items[0]?.querySelector(".plan-objectives__lines p")).toHaveTextContent(/^Pelo recebido nos 12 meses fechados, R\$\s1\.402,00 de .+: faltam R\$\s1\.598,00;/);
    expect(items).toHaveLength(2);
    // Lembrado para o próximo aporte.
    expect(window.localStorage.getItem("prumo.aportar.objetivo")).toBe("g-1");
  });

  it("o registro grava o caminho e a folha diz qual foi", async () => {
    const { user, input } = await openCalculator();
    await user.type(input, "600000");
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    await user.click(await screen.findByRole("button", { name: "Comprei todos como sugerido" }));
    // A distância que o plano mostrou é a que o histórico vai dizer.
    const shown = (await screen.findByText(/a carteira da meta: de [\d,]+ para [\d,]+ p\.p\./)).textContent ?? "";
    const [, before, after] = /de ([\d,]+) para ([\d,]+) p\.p\./.exec(shown) ?? [];
    await user.click(screen.getByRole("button", { name: /^Registrar \d+ comprados?$/ }));
    const dialog = await screen.findByRole("dialog", { name: "Registrar aporte" });
    expect(within(dialog).getByText("Caminho registrado: Direcionado a FIIs · sem objetivo")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Registrar aporte" }));
    expect(await screen.findByRole("heading", { name: "Aporte registrado!" })).toBeInTheDocument();
    const body = getDb().requests.find((r) => r.path === "/api/v1/contributions" && r.method === "POST")?.body as { strategy?: unknown };
    expect(body.strategy).toEqual({ kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] });
    const recorded = getDb().contributions[0]?.strategy;
    const comma = (v: number | null | undefined) => v?.toFixed(2).replace(".", ",");
    expect([comma(recorded?.goal_distance_before), comma(recorded?.goal_distance_after)]).toEqual([before, after]);
  });
});

describe("Carteira › Posições: o caminho no histórico", () => {
  it("cada aporte diz o caminho, a distância e o objetivo; os de antes dizem que não têm", async () => {
    const base = { portfolio_id: "p-1", amount: 1500, invested: 1490, change: 10, items: [] };
    const old = { ...base, id: "c-old", created_at: "2026-10-01T12:00:00Z" } as unknown as Contribution;
    const directed = {
      ...base,
      id: "c-new",
      created_at: "2026-12-01T12:00:00Z",
      strategy: {
        kind: "directed",
        classes: [{ asset_class: "br_reits", share: 100 }],
        objective_id: "g-1",
        goal_distance_before: 5,
        goal_distance_after: 4.41,
        objective_before: 390.83,
        objective_after: 402.83,
      },
    } as unknown as Contribution;
    resetDb({ contributions: [directed, old] });
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers);
    renderApp("carteira");
    const history = await screen.findByRole("region", { name: "Histórico de aportes" });
    expect(await within(history).findByText(/^Direcionado a FIIs · Renda mensal \(média\) · distância 5,00 → 4,41 p\.p\. · renda R\$\s390,83 → R\$\s402,83$/)).toBeInTheDocument();
    expect(within(history).getByText("Sem caminho registrado")).toBeInTheDocument();
  });
});
