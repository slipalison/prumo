import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { objectivesKeys } from "../../api/objectivesQueries";
import type { StrategyChoice } from "../../api/strategyTypes";
import type { Contribution } from "../../api/types";
import { samplePlan } from "../../test/fixtures";
import { planAssetsOf } from "../../test/handlers";
import { fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { getDb, resetDb, server } from "../../test/server";
import { planWithStrategy } from "../../test/strategyPlan";
import { buildStrategies, exampleModel } from "../../test/strategyFake";
import { fakeStrategies } from "../../test/strategyHandlers";
import { createMoney } from "../../lib/money";
import { headlineMonths, timeMain } from "../strategy/headlineStory";
import { requiredText } from "../strategy/strategyStory";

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
    expect(items[0]?.querySelector(".plan-objectives__lines p")).toHaveTextContent(/^Pelo recebido nos 12 meses fechados, R\$\s1\.402,00 de R\$\s3\.000,00 por mês \(46,7%\): faltam R\$\s1\.598,00;/);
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

describe("Aportar: Valor e Tempo do caminho escolhido", () => {
  const money = createMoney(false);
  /** O real usa espaço que não quebra entre "R$" e o número; aqui, espaço comum para comparar. */
  const plain = (text: string | null | undefined) => (text ?? "").replaceAll("\u00a0", " ");
  const headlineBox = () => document.querySelector<HTMLElement>(".path-headline");
  const figures = () => within(headlineBox() as HTMLElement).getAllByRole("definition").map((d) => plain(d.textContent));

  it("com objetivo, o seletor mostra o Valor e o Tempo do caminho na tela, pelo quadro de Estratégias, e acompanha a troca", async () => {
    // FICTÍCIO: a carteira de exemplo do banco falso, com prazo guardado em dez/2028.
    const model = exampleModel({ id: "g-1" });
    const board = buildStrategies(model, { deadline: null, mix: null, basket: null });
    const entry = (id: string) => board.strategies.find((e) => e.id === id);
    const balanced = entry("balanced");
    const reits = entry("directed:br_reits");
    if (!balanced?.headline?.capital || !reits?.headline?.capital) throw new Error("o exemplo precisa fechar a conta nos dois caminhos");
    expect(reits.headline.capital).not.toBe(balanced.headline.capital);
    const strategies = fakeStrategies([model]);
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1", target_date: "2028-12" })]).handlers, ...strategies.handlers);

    const { user } = await openCalculator();
    expect(headlineBox()).toBeNull();
    await user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), "g-1");
    await screen.findByText("Para Renda mensal (média), por este caminho:");
    // Valor = o capital que falta pela previsão; Tempo = pelo recebido, na renda.
    expect(within(headlineBox() as HTMLElement).getAllByRole("term").map((t) => t.textContent)).toEqual(["Capital para a meta", "Chega pelo recebido"]);
    expect(figures()).toContain(plain(money.brl(balanced.headline.capital)));
    expect(figures()).toContain(timeMain(headlineMonths(balanced.headline, { kind: "monthly_income" })));
    // Com prazo, o aporte por mês até ele, menor.
    const deadline = within(headlineBox() as HTMLElement).getByText(/^Aporte por mês até dez\/2028: /);
    expect(plain(deadline.textContent)).toBe(`Aporte por mês até dez/2028: ${plain(requiredText(balanced.headline.deadline_monthly, balanced.required_note, money))}`);

    // Trocar o caminho troca os números.
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await waitFor(() => expect(figures()).toContain(plain(money.brl(reits.headline?.capital ?? 0))));
    expect(figures()).not.toContain(plain(money.brl(balanced.headline.capital)));

    // Sem objetivo, nada de número inventado.
    await user.selectOptions(screen.getByRole("combobox", { name: "Para qual objetivo?" }), "");
    await waitFor(() => expect(headlineBox()).toBeNull());
    expect(strategies.requests.every((r) => r.url.includes("/objectives/g-1/strategies"))).toBe(true);
  });

  it("objetivo de renda: no direcionado, o chip da classe que não paga proventos diz isso, como em Estratégias", async () => {
    // FICTÍCIO: no exemplo do banco falso, a Renda Fixa não tem quem pague proventos.
    const model = exampleModel({ id: "g-1" });
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers, ...fakeStrategies([model]).handlers);
    const { user } = await openCalculator();
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    expect(screen.getByRole("button", { name: /^Renda Fixa/ })).not.toHaveTextContent("não paga proventos");
    await user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), "g-1");
    // O objetivo traz o caminho guardado dele; volta ao direcionado para ver as classes.
    if (!screen.queryByRole("button", { name: /^Renda Fixa/ })) await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await waitFor(() => expect(screen.getByRole("button", { name: /^Renda Fixa/ })).toHaveTextContent("não paga proventos"));
    expect(screen.getByRole("button", { name: /^FIIs/ })).not.toHaveTextContent("não paga proventos");
  });

  it("sem objetivo escolhido, o lugar do Valor e Tempo diz por que está vazio (revisão do designer, P8)", async () => {
    const model = exampleModel({ id: "g-1" });
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers, ...fakeStrategies([model]).handlers);
    const { user } = await openCalculator();
    const hint = "Escolha um objetivo para ver quanto este caminho pede e quando chega.";
    expect(await screen.findByText(hint)).toBeInTheDocument();
    await user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), "g-1");
    await screen.findByText("Para Renda mensal (média), por este caminho:");
    expect(screen.queryByText(hint)).toBeNull();
  });

  it("sem nenhum objetivo em andamento, nem o campo nem o convite aparecem", async () => {
    const { client } = await openCalculator();
    await waitFor(() => expect(client.getQueryState(objectivesKeys.list)?.status).toBe("success"));
    expect(screen.queryByRole("combobox", { name: "Para qual objetivo?" })).toBeNull();
    expect(screen.queryByText(/Escolha um objetivo para ver/)).toBeNull();
  });

  it("objetivo sem prazo: sem a linha do aporte até o prazo", async () => {
    const model = exampleModel({ id: "g-1", saved_deadline: null });
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers, ...fakeStrategies([model]).handlers);
    const { user } = await openCalculator();
    await user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), "g-1");
    await screen.findByText("Para Renda mensal (média), por este caminho:");
    expect(within(headlineBox() as HTMLElement).queryByText(/^Aporte por mês até/)).toBeNull();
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
