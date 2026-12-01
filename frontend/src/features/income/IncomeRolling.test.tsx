import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import type { IncomeGoal } from "../../api/incomeTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { sampleSummary } from "../../test/incomeHandlers";
import { historyHandlers, sampleBase, type FakeIncome } from "../../test/incomeHistoryHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/** O espaço inseparável que o `Intl` põe depois do "R$". */
const NBSP = String.fromCharCode(160);
const plain = (text: string | null | undefined) => (text ?? "").split(NBSP).join(" ");

/** Um FII fictício, de mai/2024 a nov/2026: R$ 100 por mês até nov/2025 e R$ 120 desde dez/2025. */
function twoYears(): FakeIncome[] {
  const list: FakeIncome[] = [];
  for (let n = 0; n < 31; n += 1) {
    const month = 5 + n;
    const year = 2024 + Math.floor((month - 1) / 12);
    const mm = String(((month - 1) % 12) + 1).padStart(2, "0");
    const net = `${year}-${mm}` >= "2025-12" ? 120 : 100;
    list.push({ pay: `${year}-${mm}-10`, record: `${year}-${mm}-01`, gross: net, net, asset: null, label: "FICT11" });
  }
  return list;
}

const goal = (target: number): IncomeGoal => ({
  id: "g-1",
  target,
  mode: "average",
  achieved_at: null,
  current_monthly: 120,
  basis: "received",
  percent: 80,
  reached: false,
});

/** Os endereços pedidos ao histórico, na ordem. */
let asked: string[] = [];

function serve(incomes: FakeIncome[], target: number | null = null) {
  asked = [];
  server.use(
    http.get("/api/v1/income/history", ({ request }) => {
      const url = new URL(request.url);
      asked.push(url.pathname + url.search);
    }),
    http.get("/api/v1/income/summary", () => HttpResponse.json({ ...sampleSummary(), goal: target === null ? null : goal(target) })),
    ...historyHandlers(incomes, sampleBase),
  );
}

async function openRolling() {
  const rendered = renderApp("renda/historico");
  const views = await screen.findByRole("group", { name: "Visão do histórico" });
  const panel = views.closest("section") as HTMLElement;
  await rendered.user.click(within(views).getByRole("button", { name: "12 meses móveis" }));
  return { ...rendered, panel };
}

const titleOf = (panel: HTMLElement) => plain(panel.querySelector(".panel__title")?.textContent ?? "");

beforeEach(() => window.localStorage.clear());

describe("Renda: histórico, 12 meses móveis", () => {
  it("é a quarta visão do seletor e o título diz o crescimento em um ano", async () => {
    serve(twoYears());
    const { panel } = await openRolling();
    const views = within(panel).getByRole("group", { name: "Visão do histórico" });
    expect(within(views).getAllByRole("button").map((b) => b.textContent)).toEqual(["Barras", "Mapa de calor", "Ano por mês", "12 meses móveis"]);
    await waitFor(() => expect(titleOf(panel)).toBe("A renda de 12 meses cresceu 20% em um ano: de R$ 1,2 mil para R$ 1,4 mil"));
    expect(plain(within(panel).getByText(/^Soma dos proventos recebidos/).textContent)).toBe(
      "Soma dos proventos recebidos nos 12 meses até cada mês, de abr/2025 a nov/2026, pela data de pagamento, líquidos",
    );
  });

  it("pede o histórico por mês e total, o mesmo que a soma do topo usa", async () => {
    serve(twoYears());
    await openRolling();
    await waitFor(() => expect(asked).toContain("/api/v1/income/history?interval=month&basis=payment&group=total&value=net"));
  });

  it("desenha a linha com a meta × 12 e o nome de cada uma na ponta", async () => {
    serve(twoYears(), 150);
    const { panel } = await openRolling();
    await waitFor(() => expect(titleOf(panel)).toContain("; a meta pede R$ 1,8 mil"));
    const ends = within(panel).getByTestId("chart-ends");
    expect(plain(ends.textContent)).toContain("Meta por ano");
    expect(plain(ends.textContent)).toContain("Renda de 12 meses");
    expect(panel.querySelector('[data-series="goal"]')).not.toBeNull();
    expect(panel.querySelector('[data-series="rolling"]')?.getAttribute("data-weight")).toBe("focus");
    expect(plain(within(panel).getByText(/^Soma dos proventos recebidos/).textContent)).toContain("a meta é R$ 150,00 por mês × 12");
  });

  it("sem meta, só a linha da renda", async () => {
    serve(twoYears());
    const { panel } = await openRolling();
    await waitFor(() => expect(panel.querySelector('[data-series="rolling"]')).not.toBeNull());
    expect(panel.querySelector('[data-series="goal"]')).toBeNull();
    expect(titleOf(panel)).not.toContain("meta");
  });

  it("a tabela escondida traz cada mês e o ponto de hoje bate com o dos 12 meses até nov/2026", async () => {
    serve(twoYears());
    const { panel } = await openRolling();
    const table = await within(panel).findByRole("table", { name: /Renda de 12 meses até cada mês/ });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(20);
    expect(plain(rows[0]?.textContent)).toBe("abr/2025R$ 1.200,00");
    expect(plain(rows.at(-1)?.textContent)).toBe("nov/2026R$ 1.440,00");
  });

  it("com o olho fechado, o título, o resumo do desenho e a tabela saem mascarados e o percentual fica", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serve(twoYears(), 150);
    const { panel } = await openRolling();
    await waitFor(() => expect(panel.querySelector(".panel__title")).toHaveTextContent("A renda de 12 meses cresceu 20% em um ano: de R$ •••• para R$ ••••; a meta pede R$ ••••"));
    await within(panel).findByRole("table", { name: /Renda de 12 meses até cada mês/ });
    const texts = [panel.textContent ?? "", ...Array.from(panel.querySelectorAll("[aria-label]"), (el) => el.getAttribute("aria-label") ?? "")];
    for (const text of texts) expect(text).not.toMatch(/R\$\s*\d/);
  });

  it("com menos de 12 meses de livro, diz quando a soma começa", async () => {
    serve(twoYears().slice(-8));
    const { panel } = await openRolling();
    expect(await within(panel).findByText(/ainda não tem 12 meses de proventos/)).toBeInTheDocument();
    expect(titleOf(panel)).toBe("Renda de 12 meses, mês a mês");
  });

  it("lembra a escolha ao abrir a tela de novo", async () => {
    serve(twoYears());
    const first = await openRolling();
    await waitFor(() => expect(titleOf(first.panel)).toContain("A renda de 12 meses"));
    first.unmount();
    const second = renderApp("renda/historico");
    const views = await screen.findByRole("group", { name: "Visão do histórico" });
    expect(within(views).getByRole("button", { name: "12 meses móveis" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(titleOf(views.closest("section") as HTMLElement)).toContain("A renda de 12 meses"));
    second.unmount();
  });
});
