import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fakeBenchmarks, sampleBenchmark } from "../../test/benchmarkHandlers";
import { achievedObjective, fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * O placar no alto de Objetivos (frente C, 2026-12-09): "como estou em cada
 * um?" antes de qualquer rolagem, uma linha por objetivo em andamento, o nome
 * levando até a faixa. FICTÍCIO.
 */

async function openObjectives() {
  const objectives = fakeObjectives([sampleObjective({ target_date: "2034-12" }), sampleIncomeObjective(), achievedObjective()]);
  server.use(...objectives.handlers, ...fakeBenchmarks([sampleBenchmark()]).handlers);
  const rendered = renderApp("planejar/objetivos");
  const table = await screen.findByRole("table", { name: "Como está cada objetivo" });
  return { ...rendered, table, objectives };
}

/** O texto com espaço comum no lugar do que não quebra. */
const text = (element: Element) => (element.textContent ?? "").replaceAll(" ", " ");

describe("Objetivos › o placar", () => {
  it("vem antes das faixas, com uma linha por objetivo em andamento, na ordem delas, e as cinco perguntas no cabeçalho", async () => {
    const { table } = await openObjectives();
    const active = screen.getByRole("heading", { name: "Em andamento" });
    expect(table.compareDocumentPosition(active) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(within(table).getAllByRole("columnheader").map((h) => h.textContent)).toEqual(["Objetivo", "Quanto falta", "Quando chega", "Para o prazo", "Andamento"]);
    const names = within(table).getAllByRole("rowheader").map((h) => within(h).getByRole("button").textContent);
    const bands = within(screen.getByRole("heading", { name: "Em andamento" }).closest("section") as HTMLElement)
      .getAllByRole("article")
      .map((a) => a.getAttribute("aria-label"));
    expect(names).toEqual(bands);
    // A conquista não entra no placar: fica no fim, e o placar diz quantas são.
    expect(names).not.toContain("Valor em FIIs");
    expect(screen.getByText(/^1 conquista, no fim da página/)).toBeInTheDocument();
  });

  it("o título é a conclusão da página, e o cabeçalho não a repete", async () => {
    await openObjectives();
    const title = screen.getByRole("heading", { name: /^Com o aporte de hoje, o objetivo com prazo (não )?chega a tempo no cenário base\. Contra os índices/ });
    expect(title.closest(".objective-scoreboard")).not.toBeNull();
    const header = screen.getByRole("heading", { name: "Para onde a carteira vai?", level: 1 }).closest("header") as HTMLElement;
    expect(header.textContent).not.toMatch(/chega a tempo|Contra os índices/);
  });

  it("na renda, quanto falta e o andamento saem do recebido; quando chega mostra a previsão com o nome no número", async () => {
    const { table } = await openObjectives();
    const row = within(table).getByRole("rowheader", { name: /Renda mensal/ }).closest("tr") as HTMLElement;
    const [missing, when, , progress] = within(row).getAllByRole("cell");
    expect(text(missing as HTMLElement)).toBe("R$ 1.598,00 por mêspelo recebido nos 12 meses fechados");
    // O recebido ainda não tem data: a previsão leva o nome no número, e a nota diz que o recebido chega depois (I9).
    expect(within(when as HTMLElement).getByText(/^Previsão: \w{3}\/\d{4}$/)).toHaveClass("objective-score__figure");
    expect(text(when as HTMLElement)).toMatch(/o recebido chega depois, quando os 12 meses fechados cobrirem a meta$/);
    expect(screen.getByText(/^Uma linha por objetivo em andamento\. Na renda, quanto falta e o andamento saem do recebido; quando chega mostra a previsão, com o nome, até o recebido ter data\./)).toBeInTheDocument();
    expect(text(progress as HTMLElement)).toBe("46,7%pelo recebido");
    expect(row.textContent).not.toMatch(/atingi|chegou|conclu/i);
  });

  it("o aporte para o prazo vem da mesma conta da faixa, sem outra ida ao servidor", async () => {
    const { table, objectives } = await openObjectives();
    const row = within(table).getByRole("rowheader", { name: /Patrimônio total/ }).closest("tr") as HTMLElement;
    await waitFor(() => expect(text(within(row).getAllByRole("cell")[2] as HTMLElement)).toBe("R$ 5.335,64 por mêsaté dez/2034, cenário base"));
    expect(objectives.needs.filter((n) => n.id === "o-1")).toEqual([{ id: "o-1", deadline: null }]);
  });

  it("o índice: o placar da janela principal com a palavra, o empate para frente e as janelas acima", async () => {
    const { table } = await openObjectives();
    const row = within(table).getByRole("rowheader", { name: /110% do CDI/ }).closest("tr") as HTMLElement;
    const [missing, when, deadline, progress] = within(row).getAllByRole("cell");
    expect(within(missing as HTMLElement).getByText("abaixo: −2,16%")).toHaveClass("benchmark-verdict--below");
    expect(when).toHaveTextContent("sem data");
    expect(deadline).toHaveTextContent("+15,08%para empatar em 12 meses");
    expect(progress).toHaveTextContent("1 de 5 janelasacima do alvo");
  });

  it("tocar no nome leva até a faixa e põe o foco nela", async () => {
    const { table, user } = await openObjectives();
    await user.click(within(table).getByRole("button", { name: "Patrimônio total" }));
    expect(screen.getByRole("article", { name: "Patrimônio total" })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Ver as conquistas" }));
    expect(screen.getByRole("heading", { name: "Conquistas" })).toHaveFocus();
  });

  it("sem dourado repetido: o placar não usa o dourado; o dourado da faixa fica no Faltam", async () => {
    const { table } = await openObjectives();
    const board = table.closest(".objective-scoreboard") as HTMLElement;
    expect(board.querySelectorAll(".gold, .btn--soft, .btn--primary, .link-btn")).toHaveLength(0);
  });
});
