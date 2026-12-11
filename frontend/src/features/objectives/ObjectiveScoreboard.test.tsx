import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fakeBenchmarks, sampleBenchmark } from "../../test/benchmarkHandlers";
import type { NeedResponse, Objective } from "../../api/objectivesTypes";
import { achievedObjective, fakeObjectives, sampleIncomeObjective, sampleNeed, sampleObjective } from "../../test/objectivesHandlers";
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
  const table = await screen.findByRole("table", { name: /^Como está cada objetivo/ });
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

/*
 * Ordenar o placar (inventário 18 e § 7.4): o padrão é a ordem das faixas, e
 * as faixas "Em andamento" seguem a ordem escolhida. FICTÍCIO.
 */

const STORAGE_ID = "prumo.sort.v1.objetivos.placar";

/** Ações Nacionais quase na meta, com prazo mais perto e aporte para o prazo menor que o do patrimônio. */
const stocks = () =>
  sampleObjective({ id: "o-2", kind: "class_value", asset_class: "br_stocks", target: 300_000, current: 270_000, percent: 90, missing: 30_000, target_date: "2030-12" });

/** O `/need` de cada um: o do patrimônio é o da amostra; o das Ações pede R$ 1.000,00 por mês no base. */
function needOf(objective: Objective | undefined, asked: string | null): NeedResponse {
  const deadline = asked ?? objective?.target_date ?? null;
  const base = sampleNeed({ objective_id: objective?.id ?? "o-1", saved_deadline: objective?.target_date ?? null, deadline });
  if (!deadline) return { ...base, required_contribution: null };
  if (objective?.id !== "o-2") return base;
  const amount = (value: number) => ({ amount: value, already_enough: false, reason: null });
  return { ...base, required_contribution: { pessimistic: { today: amount(1_200), nominal: amount(1_100) }, base: { today: amount(1_000), nominal: amount(900) }, optimistic: { today: amount(800), nominal: amount(700) } } };
}

async function openSorted() {
  const objectives = fakeObjectives([sampleObjective({ target_date: "2034-12" }), stocks(), sampleIncomeObjective()], [], needOf);
  server.use(...objectives.handlers, ...fakeBenchmarks([sampleBenchmark()]).handlers);
  const rendered = renderApp("planejar/objetivos");
  const table = await screen.findByRole("table", { name: /^Como está cada objetivo/ });
  return { ...rendered, table, objectives };
}

/** Os nomes na ordem do placar e na das faixas logo abaixo. */
const names = (table: HTMLElement) => within(table).getAllByRole("rowheader").map((h) => within(h).getByRole("button").textContent);
/** O painel do placar: cada faixa de objetivo tem o "Ordenar por" das tabelas dela. */
const board = (table: HTMLElement) => within(table.closest(".objective-scoreboard") as HTMLElement);
const bands = () =>
  within(screen.getByRole("heading", { name: "Em andamento" }).closest("section") as HTMLElement)
    .getAllByRole("article")
    .map((a) => a.getAttribute("aria-label"));

describe("Objetivos › ordenar o placar", () => {
  it("abre na ordem das faixas (degraus juntos, índices depois), com o Ordenar por e a frase na legenda", async () => {
    const { table } = await openSorted();
    expect(names(table)).toEqual(["Patrimônio total", "Valor em Ações Nacionais", "Renda mensal (média)", "Ganhar de 110% do CDI"]);
    expect(names(table)).toEqual(bands());
    expect(board(table).getByRole("combobox", { name: "Ordenar por" })).toHaveDisplayValue("Padrão: na ordem das faixas");
    expect(table).toHaveAccessibleName(/^Como está cada objetivo\. Na ordem padrão: na ordem das faixas\. Os cabeçalhos com botão ordenam\.$/);
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();
  });

  it("ordenar pelo Andamento reordena o placar e as faixas; o índice, sem barra, fica no fim", async () => {
    const { table, user } = await openSorted();
    await user.click(within(table).getByRole("button", { name: "Andamento" }));
    expect(names(table)).toEqual(["Valor em Ações Nacionais", "Renda mensal (média)", "Patrimônio total", "Ganhar de 110% do CDI"]);
    expect(bands()).toEqual(names(table));
    expect(within(table).getByRole("columnheader", { name: /Andamento/ })).toHaveAttribute("aria-sort", "descending");
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"progress","dir":"desc"}');
    // "Degrau N de M" e o nome de cada faixa continuam os dela.
    expect(screen.getByRole("article", { name: "Patrimônio total" })).toBeInTheDocument();
  });

  it("Quando chega: mais cedo primeiro, com a frase de tempo; quem não tem data vai para o fim", async () => {
    const { table, user } = await openSorted();
    await user.selectOptions(board(table).getByRole("combobox", { name: "Ordenar por" }), "Quando chega");
    expect(board(table).getByRole("button", { name: /^Sentido: Mais cedo primeiro/ })).toBeInTheDocument();
    const order = names(table);
    expect(order.at(-1)).toBe("Ganhar de 110% do CDI");
    expect(bands()).toEqual(order);
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"when","dir":"asc"}');
  });

  it("Para o prazo: a ordem lembrada espera a conta chegar e se refaz uma vez; sem prazo vai para o fim", async () => {
    window.localStorage.setItem(STORAGE_ID, '{"by":"deadline","dir":"asc"}');
    const { table, objectives } = await openSorted();
    await waitFor(() => expect(names(table)).toEqual(["Valor em Ações Nacionais", "Patrimônio total", "Renda mensal (média)", "Ganhar de 110% do CDI"]));
    expect(bands()).toEqual(names(table));
    // A conta é a mesma da faixa: uma ida por objetivo com prazo.
    expect(objectives.needs.filter((n) => n.id === "o-2")).toEqual([{ id: "o-2", deadline: null }]);
  });

  it("voltar ao padrão devolve a ordem das faixas e apaga a chave", async () => {
    window.localStorage.setItem(STORAGE_ID, '{"by":"name","dir":"desc"}');
    const { table, user } = await openSorted();
    expect(names(table)[0]).toBe("Valor em Ações Nacionais");
    await user.selectOptions(board(table).getByRole("combobox", { name: "Ordenar por" }), "Padrão: na ordem das faixas");
    expect(names(table)).toEqual(["Patrimônio total", "Valor em Ações Nacionais", "Renda mensal (média)", "Ganhar de 110% do CDI"]);
    expect(bands()).toEqual(names(table));
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();
  });
});
