import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { MASK_BRL } from "../../lib/money";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { ADVICE } from "../../test/riskPages";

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

const panel = () => screen.findByRole("table", { name: "Caminhos para o mesmo valor" });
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
      "Renda a mais por mêsmédia · 12 meses",
      "Meta da carteira depois",
    ]);
    const buttons = within(table).getAllByRole("button");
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
    expect(screen.queryByRole("table", { name: "Caminhos para o mesmo valor" })).not.toBeInTheDocument();
    // O lugar da tabela não deixa vão: o invólucro vazio some pelo CSS.
    expect(document.querySelector(".plan-compare")?.childElementCount ?? 0).toBe(0);
  });
});
