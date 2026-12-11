import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { StrategyChoice } from "../../api/strategyTypes";
import { samplePlan } from "../../test/fixtures";
import { planAssetsOf } from "../../test/handlers";
import { fakeObjectives, sampleAssumptions, sampleImpact, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { planWithStrategy } from "../../test/strategyPlan";

async function calculate(user: ReturnType<typeof renderApp>["user"]) {
  const input = await screen.findByRole("textbox", { name: "Quanto você vai aportar?" });
  await user.type(input, "600000");
  await user.click(screen.getByRole("button", { name: /Calcular/ }));
  return screen.findByRole("region", { name: "Resultado do aporte" });
}

describe("Objetivos no Aportar", () => {
  it("diz quanto do objetivo o aporte entrega e quando a meta chega", async () => {
    const fake = fakeObjectives([sampleObjective()], [sampleImpact()]);
    server.use(...fake.handlers);
    const { user } = renderApp("aportar");
    await calculate(user);

    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    expect(within(card).getByText("Patrimônio total")).toBeInTheDocument();
    expect(within(card).getByText(/Com este aporte, você chega a/)).toHaveTextContent(
      /chega a 25,6% da meta de R\$\s1\.000\.000,00 \(hoje, 25,0%\)/,
    );
    // O título é a leitura em reais de hoje; a da época vem ao lado (decisão 5).
    expect(within(card).getByText(/Com aportes assim, a meta chega em/)).toHaveTextContent(
      "Com aportes assim, a meta chega em mar/2032 em reais de hoje (fev/2031 em reais da época).",
    );
    // A conta não é prometida sem as premissas: elas vêm junto, no ⓘ do objetivo.
    await user.click(within(card).getByRole("button", { name: "Premissas da conta: Patrimônio total" }));
    const premises = card;
    expect(within(premises).getByText(/Aporte de R\$\s2\.400,00 por mês/)).toBeInTheDocument();
    expect(within(premises).getByText(/Rentabilidade de 5,10% ao ano acima da inflação/)).toBeInTheDocument();
    expect(within(card).getByRole("link", { name: "Trocar premissas" })).toHaveAttribute(
      "href",
      "#/planejar/objetivos",
    );

    // O plano manda o que ele compra, por classe: é a conta do servidor.
    const sent = fake.requests.find((r) => r.path === "/api/v1/objectives/impact")?.body as {
      items: Array<{ asset_class: string; value: number }>;
    };
    expect(sent.items).toHaveLength(4);
    expect(sent.items.map((i) => i.asset_class)).toContain("br_reits");
    expect(sent.items.reduce((sum, i) => sum + i.value, 0)).toBeCloseTo(5947.92, 2);
  });

  it("o card fica abaixo do resultado do plano", async () => {
    server.use(...fakeObjectives([sampleObjective()], [sampleImpact()]).handlers);
    const { user } = renderApp("aportar");
    const result = await calculate(user);
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    expect(result.compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("com aporte informado, a frase diz o valor em vez de 'assim'", async () => {
    const informed = sampleImpact({
      assumptions: { ...sampleAssumptions, monthly_contribution: 1500, contribution_source: "informed", real_return_percent: 8, return_source: "informed" },
    });
    server.use(...fakeObjectives([sampleObjective()], [informed]).handlers);
    const { user } = renderApp("aportar");
    await calculate(user);
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    expect(within(card).getByText(/Com aportes de R\$\s1\.500,00 por mês, a meta chega em/)).toBeInTheDocument();
    await user.click(within(card).getByRole("button", { name: "Premissas da conta: Patrimônio total" }));
    expect(within(card).getByText(/Aporte de R\$\s1\.500,00 por mês, em reais de hoje: informado por você/)).toBeInTheDocument();
  });

  it("um aporte que fecha a meta diz que completa", async () => {
    const closes = sampleImpact({
      kind: "class_value",
      asset_class: "br_reits",
      target: 50_000,
      current: 48_000,
      after: 54_000,
      percent_before: 96,
      percent_after: 100,
      projection: { state: "reached", months: null, month: null, ceiling: null },
      projection_today: { state: "reached", months: null, month: null, ceiling: null },
    });
    server.use(...fakeObjectives([sampleObjective()], [closes]).handlers);
    const { user } = renderApp("aportar");
    await calculate(user);
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    expect(within(card).getByText("Valor em Fundos Imobiliários")).toBeInTheDocument();
    expect(within(card).getByText(/Com este aporte, você/)).toHaveTextContent(/completa a meta de R\$\s50\.000,00/);
    expect(within(card).queryByText(/a meta chega em/)).not.toBeInTheDocument();
  });

  it("sem aporte e sem rentabilidade, explica em vez de inventar uma data", async () => {
    const stuck = sampleImpact({
      assumptions: { ...sampleAssumptions, monthly_contribution: 0, contribution_source: "ledger", real_return_percent: 0, return_source: "informed" },
      projection: { state: "unreachable", months: null, month: null, ceiling: null },
      projection_today: { state: "unreachable", months: null, month: null, ceiling: null },
    });
    server.use(...fakeObjectives([sampleObjective()], [stuck]).handlers);
    const { user } = renderApp("aportar");
    await calculate(user);
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    expect(within(card).getByText(/nada leva a conta até a meta\. Informe um aporte mensal/)).toBeInTheDocument();
  });

  it("sem objetivo ativo, o plano segue sem o card", async () => {
    const { user } = renderApp("aportar");
    await calculate(user);
    expect(screen.queryByRole("region", { name: "Seus objetivos" })).not.toBeInTheDocument();
  });

  it("se a consulta falha, o plano continua e o card some", async () => {
    server.use(http.post("/api/v1/objectives/impact", () => new HttpResponse(null, { status: 500 })));
    const { user } = renderApp("aportar");
    const result = await calculate(user);
    expect(within(result).getByRole("heading", { name: /O plano: 4 ativos/ })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Seus objetivos" })).not.toBeInTheDocument();
  });
});

describe("Objetivos no Aportar: a renda pelo recebido (revisão do designer, C1 e I10)", () => {
  it("a fração do recebido é a do próprio número, e a data da previsão vem no condicional, com o nome", async () => {
    // FICTÍCIO: R$ 402,00 recebidos de R$ 500,00; a faixa diz 82,1% pela estimativa.
    const goal = sampleIncomeObjective({
      id: "g-1",
      income_mode: "floor",
      target: 500,
      current: 410.5,
      percent: 82.1,
      basis: "estimate",
      missing: 98,
      income_received_closed: 402,
      assumptions: { ...sampleAssumptions, starting_income: 410.5 },
    });
    const objectives = [goal];
    server.use(
      ...fakeObjectives(objectives).handlers,
      http.post("/api/v1/plans", async ({ request }) => {
        const { amount, strategy } = (await request.json()) as { amount: number; strategy?: StrategyChoice };
        return HttpResponse.json(planWithStrategy(samplePlan(amount), strategy, planAssetsOf(getDb()), objectives));
      }),
    );
    const { user } = renderApp("aportar");
    await calculate(user);
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    const item = within(card).getAllByRole("listitem")[0] as HTMLElement;
    const lines = [...item.querySelectorAll(".plan-objectives__lines p")].map((p) => (p.textContent ?? "").replaceAll("\u00a0", " "));
    expect(lines[0]).toBe("Pelo recebido, o menor dos 12 meses fechados foi R$ 402,00 de R$ 500,00 (80,4%): faltam R$ 98,00; este aporte entra no recebido quando os ativos comprados pagarem.");
    // A barra é a mesma fração da frase, nunca a da estimativa.
    expect(item.querySelector<HTMLElement>(".plan-objectives__before")?.style.width).toBe("80.4%");
    expect(lines.at(-1)).toMatch(/^Pela previsão dos ativos, a renda chegaria à meta em \w{3}\/\d{4}(?: \(sem este aporte, \w{3}\/\d{4}\))?, em reais de hoje; em reais da época, \w{3}\/\d{4}\. O objetivo é marcado quando o recebido nos 12 meses fechados chegar lá\.$/);
    expect(item.textContent).not.toMatch(/a meta chega|82,1%/);
  });
});

describe("Objetivos no Aportar: a ordem do placar (§ 7.4)", () => {
  const stocks = () =>
    sampleObjective({ id: "o-2", kind: "class_value", asset_class: "br_stocks", target: 300_000, current: 270_000, percent: 90, missing: 30_000 });
  const stocksImpact = () => sampleImpact({ id: "o-2", kind: "class_value", asset_class: "br_stocks", target: 300_000, current: 270_000, percent_before: 90, percent_after: 91 });

  it("sem ordem escolhida no placar, vem na ordem das faixas, e a conta do prazo não é pedida", async () => {
    const fake = fakeObjectives([sampleObjective(), stocks()], [stocksImpact(), sampleImpact()]);
    server.use(...fake.handlers);
    const { user } = renderApp("aportar");
    await calculate(user);
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    await waitFor(() =>
      expect(within(card).getAllByRole("listitem").map((item) => item.querySelector(".plan-objectives__name")?.textContent)).toEqual([
        "Patrimônio total",
        "Valor em Ações Nacionais",
      ]),
    );
    expect(fake.needs).toEqual([]);
  });

  it("com o placar ordenado por Andamento, segue a mesma ordem, sem controle próprio", async () => {
    window.localStorage.setItem("prumo.sort.v1.objetivos.placar", '{"by":"progress","dir":"desc"}');
    server.use(...fakeObjectives([sampleObjective(), stocks()], [sampleImpact(), stocksImpact()]).handlers);
    const { user } = renderApp("aportar");
    await calculate(user);
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    await waitFor(() =>
      expect(within(card).getAllByRole("listitem").map((item) => item.querySelector(".plan-objectives__name")?.textContent)).toEqual([
        "Valor em Ações Nacionais",
        "Patrimônio total",
      ]),
    );
    expect(within(card).queryByRole("combobox", { name: "Ordenar por" })).toBeNull();
  });
});
