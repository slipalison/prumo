import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { createMoney, MASK_BRL } from "../../lib/money";
import { fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { ADVICE } from "../../test/riskPages";
import { buildStrategies, exampleModel } from "../../test/strategyFake";
import { fakeStrategies } from "../../test/strategyHandlers";
import { headlineMonths, timeDetail, timeMain } from "../strategy/headlineStory";

/*
 * "O mesmo valor em cada caminho", no fim do plano do Aportar (telas-f1 § 3.3):
 * uma chamada ao `POST /plans/paths` com o valor do plano, uma tabela de
 * largura inteira com uma linha por caminho (frente C, 2026-12-09), e tocar no
 * nome de um caminho troca o seletor.
 */

const bodiesOf = (path: string) => getDb().requests.filter((r) => r.path === path).map((r) => r.body);
const kinds = () => screen.getByRole("group", { name: "Como este aporte entra?" });

async function calculate(amount = "600000") {
  const rendered = renderApp("aportar");
  const input = await screen.findByRole("textbox", { name: "Quanto você vai aportar?" });
  await rendered.user.type(input, amount);
  await rendered.user.click(screen.getByRole("button", { name: /Calcular/ }));
  await screen.findByRole("region", { name: "Resultado do aporte" });
  return rendered;
}

const panel = () => screen.findByRole("table", { name: /^Caminhos para o mesmo valor/ });
/** As linhas do corpo da tabela (a primeira é a do cabeçalho). */
const bodyRows = (table: HTMLElement) => within(table).getAllByRole("row").slice(1);
/** O botão que escolhe o caminho, pelo nome. */
const pick = (table: HTMLElement, name: RegExp) => within(table).getByRole("button", { name });

describe("Aportar: o mesmo valor em cada caminho", () => {
  it("uma linha por caminho, com investido, a renda nas duas bases e a distância depois com a palavra", async () => {
    await calculate();
    const table = await panel();
    expect(bodyRows(table).length).toBeGreaterThan(2);
    expect(bodiesOf("/api/v1/plans/paths")).toEqual([{ amount: 6000 }]);
    // As colunas se comparam de cima para baixo: o cabeçalho diz cada uma, uma vez.
    expect(within(table).getAllByRole("columnheader").map((h) => h.textContent)).toEqual([
      "Caminho",
      "Investido",
      "Renda a mais por mês média · 12 meses",
      "Meta da carteira depois",
    ]);
    // Os botões das linhas (os do cabeçalho ordenam).
    const buttons = bodyRows(table).flatMap((row) => within(row).getAllByRole("button"));
    expect(buttons[0]).toHaveAccessibleName("Pela meta da carteira");
    expect(buttons[0]).toHaveAttribute("aria-pressed", "true");
    expect(buttons.slice(1).every((b) => b.getAttribute("aria-pressed") === "false")).toBe(true);
    for (const row of bodyRows(table)) {
      const [invested, income, distance] = within(row).getAllByRole("cell");
      expect(invested).toHaveTextContent(/^R\$\s[\d.]+,\d{2}$/);
      expect(income).toHaveTextContent(/^R\$\s[\d.]+,\d{2} · R\$\s[\d.]+,\d{2}$/);
      expect(distance).toHaveTextContent(/^[\d,]+ p\.p\. · (aproxima|afasta|não muda)/);
      expect(row.textContent).not.toMatch(/[↑↓→←]/);
    }
    // A linha do caminho do seletor fica marcada (o ponto cheio no botão, o fundo na linha).
    expect(bodyRows(table)[0]).toHaveClass("is-current");
    const title = screen.getByRole("heading", { name: /^Com R\$\s6\.000,00, \d dos \d caminhos aproxima(m)? a carteira da meta(; .+)?\.$/ });
    expect(title.textContent).not.toMatch(ADVICE);
  });

  it("fica em largura inteira, depois dos avisos e dos objetivos (não mais numa terceira coluna)", async () => {
    await calculate();
    const table = await panel();
    const compare = table.closest(".plan-compare");
    expect(compare).not.toBeNull();
    expect(compare?.closest(".plan-below")).toBeNull();
    const notices = screen.getByRole("region", { name: /^Avisos/ });
    expect(notices.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const css = readFileSync(resolve(__dirname, "../../styles/contribute.css"), "utf8");
    expect(css).toMatch(/\.plan-compare\s*\{[^}]*grid-column:\s*1\s*\/\s*-1/);
    // Empilhada (celular), uma coluna só: na grade de duas da pilha comum, os rótulos longos se sobrepunham.
    expect(css).toMatch(/\.same-paths__table\.data-table--stack tbody tr\s*\{\s*grid-template-columns:\s*minmax\(0, 1fr\);/);
  });

  it("tocar no nome de um caminho troca o seletor e refaz o plano por aquele caminho", async () => {
    const { user } = await calculate();
    await user.click(pick(await panel(), /^Direcionado a FIIs$/));
    expect(within(kinds()).getByRole("button", { name: "Direcionado" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() =>
      expect(bodiesOf("/api/v1/plans").at(-1)).toEqual({ amount: 6000, strategy: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] } }),
    );
    await waitFor(async () => expect(pick(await panel(), /^Direcionado a FIIs$/)).toHaveAttribute("aria-pressed", "true"));
  });

  it("o direcionado de duas classes vai como sob medida e vira a última linha", async () => {
    const { user } = await calculate();
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await user.click(screen.getByRole("button", { name: /^Ações Nacionais/ }));
    await waitFor(() => expect((bodiesOf("/api/v1/plans/paths").at(-1) as { mix?: unknown[] } | undefined)?.mix).toHaveLength(2));
    await waitFor(async () => expect(within(bodyRows(await panel()).at(-1) as HTMLElement).getByText("sob medida")).toBeInTheDocument());
  });

  it("a cesta é um caminho: só os da carteira recebem, e tocar nela escolhe a cesta no seletor", async () => {
    const { user } = await calculate();
    const table = await panel();
    const basket = pick(table, /^Cesta pelos seus critérios$/);
    const row = basket.closest("tr") as HTMLElement;
    expect(row).toHaveTextContent("só os da carteira recebem");
    const [invested, income] = within(row).getAllByRole("cell");
    expect(invested).toHaveTextContent(/^R\$\s[\d.]+,\d{2}$/);
    expect(income).toHaveTextContent(/^R\$\s[\d.]+,\d{2} · R\$\s[\d.]+,\d{2}$/);
    // Sem a cesta no seletor, o servidor usa as classes que servem à cesta.
    expect(bodiesOf("/api/v1/plans/paths")).toEqual([{ amount: 6000 }]);
    await user.click(basket);
    expect(within(kinds()).getByRole("button", { name: "Cesta pelos seus critérios" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect((bodiesOf("/api/v1/plans").at(-1) as { strategy?: { kind: string } } | undefined)?.strategy?.kind).toBe("basket"));
    // Com a cesta escolhida, as classes dela vão no pedido dos caminhos, e a linha fica marcada.
    await waitFor(() => expect((bodiesOf("/api/v1/plans/paths").at(-1) as { basket?: unknown[] } | undefined)?.basket).toHaveLength(3));
    await waitFor(async () => expect(pick(await panel(), /^Cesta pelos seus critérios$/)).toHaveAttribute("aria-pressed", "true"));
  });

  it("olho fechado mascara todo R$ do painel; os p.p. ficam", async () => {
    const { user } = await calculate();
    const table = await panel();
    await user.click(screen.getByRole("button", { name: "Ocultar valores" }));
    expect(table.textContent).not.toMatch(/R\$\s\d/);
    expect(table.textContent).toContain(MASK_BRL);
    expect(table.textContent).toMatch(/p\.p\./);
  });

  it("se a conta dos caminhos falha, o painel some e o plano segue inteiro", async () => {
    let calls = 0;
    server.use(
      http.post("/api/v1/plans/paths", () => {
        calls += 1;
        return HttpResponse.json({ code: "internal" }, { status: 500 });
      }),
    );
    await calculate();
    await waitFor(() => expect(calls).toBe(1));
    expect(screen.getByRole("heading", { name: /O plano: 4 ativos/ })).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: /^Caminhos para o mesmo valor/ })).not.toBeInTheDocument();
    // O lugar da tabela não deixa vão: o invólucro vazio some pelo CSS.
    expect(document.querySelector(".plan-compare")?.childElementCount ?? 0).toBe(0);
  });
});

describe("Aportar: Valor e Tempo de cada caminho na tabela (revisão do designer, I4)", () => {
  const money = createMoney(false);
  /** O real usa espaço que não quebra entre "R$" e o número; aqui, espaço comum para comparar. */
  const plain = (text: string | null | undefined) => (text ?? "").replaceAll("\u00a0", " ");
  const NO_QUERY = { deadline: null, mix: null, basket: null };

  async function calculateFor(objectiveId: string) {
    const rendered = renderApp("aportar");
    await rendered.user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), objectiveId);
    await rendered.user.type(screen.getByRole("textbox", { name: "Quanto você vai aportar?" }), "600000");
    await rendered.user.click(screen.getByRole("button", { name: /Calcular/ }));
    await screen.findByRole("region", { name: "Resultado do aporte" });
    return rendered;
  }

  /** A linha de um caminho, pelo nome do botão. */
  const rowOf = (table: HTMLElement, name: RegExp) => pick(table, name).closest("tr") as HTMLElement;
  /** As células de Valor e Tempo (as duas últimas). */
  const pair = (row: HTMLElement) => within(row).getAllByRole("cell").slice(-2).map((c) => plain(c.textContent));

  it("renda: duas colunas com os nomes da faixa de Estratégias, o número de cada caminho e o Tempo pelo recebido", async () => {
    // FICTÍCIO: a carteira de exemplo das estratégias, como objetivo de renda.
    const model = exampleModel({ id: "g-1" });
    const board = buildStrategies(model, NO_QUERY);
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers, ...fakeStrategies([model]).handlers);
    await calculateFor("g-1");
    const table = await panel();
    await waitFor(() => expect(within(table).getAllByRole("columnheader")).toHaveLength(6));
    expect(within(table).getAllByRole("columnheader").map((h) => plain(h.textContent))).toEqual([
      "Caminho",
      "Investido",
      "Renda a mais por mês média · 12 meses",
      "Meta da carteira depois",
      "Capital para a meta à vista, pela previsão dos ativos",
      "Chega pelo recebido aportando R$ 1.500,00 por mês",
    ]);
    // Pela meta da carteira: o capital do quadro e a duração pelo recebido, com a data dele e a da previsão, com o nome.
    const balanced = board.strategies.find((e) => e.id === "balanced")?.headline;
    if (!balanced?.capital) throw new Error("o exemplo precisa fechar a conta pela meta da carteira");
    const months = timeMain(headlineMonths(balanced, { kind: "monthly_income" }));
    expect(pair(rowOf(table, /^Pela meta da carteira$/))).toEqual([plain(money.brl(balanced.capital)), `${months}${timeDetail(balanced, { kind: "monthly_income" })}`]);
    expect(timeDetail(balanced, { kind: "monthly_income" })).toMatch(/^pelo recebido em .+ · previsão dos ativos em /);
    // A Renda Fixa não paga provento: sem conta, com o motivo, e o Tempo não inventa data (decisão do dono 3).
    expect(pair(rowOf(table, /^Direcionado a Renda Fixa$/))).toEqual(["Sem contaa classe não paga proventos", "Sem conta"]);
    // O caminho que o quadro não tem diz isso, em vez de uma célula vazia.
    expect(pair(rowOf(table, /^Direcionado a Criptomoedas$/))).toEqual(["Sem contafora do quadro de Estratégias", "Sem conta"]);
    expect(screen.getByText(/Valor e Tempo de cada caminho para Renda mensal \(média\), pelo quadro de Estratégias\./)).toBeInTheDocument();
  });

  it("patrimônio: Valor e Tempo são iguais em todo caminho, então ficam numa frase do subtítulo, sem as duas colunas", async () => {
    const model = exampleModel({ id: "o-1", kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400 });
    server.use(...fakeObjectives([sampleObjective({ id: "o-1" })]).handlers, ...fakeStrategies([model]).handlers);
    await calculateFor("o-1");
    const table = await panel();
    expect(await screen.findByText(/Valor e Tempo são iguais (em todos os caminhos|nos \d+ caminhos com conta): faltam R\$\s[\d.]+,\d{2} e a meta chega em \w{3}\/\d{4}, aportando R\$\s2\.400,00 por mês\./)).toBeInTheDocument();
    expect(within(table).getAllByRole("columnheader")).toHaveLength(4);
  });

  it("sem objetivo, a tabela fica como era: nenhum número de Valor e Tempo inventado", async () => {
    await calculate();
    const table = await panel();
    expect(within(table).getAllByRole("columnheader")).toHaveLength(4);
    expect(screen.queryByText(/Valor e Tempo/)).not.toBeInTheDocument();
  });
});
