import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { MASK_BRL } from "../../lib/money";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { ADVICE } from "../../test/riskPages";

/*
 * "O mesmo valor em cada caminho", no fim do plano do Aportar (telas-f1 § 3.3):
 * uma chamada ao `POST /plans/paths` com o valor do plano, uma linha por
 * caminho, e tocar numa linha troca o seletor.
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

const panel = () => screen.findByRole("list", { name: "Caminhos para o mesmo valor" });

describe("Aportar: o mesmo valor em cada caminho", () => {
  it("uma linha por caminho, com investido, distância depois com a palavra e a renda nas duas bases", async () => {
    await calculate();
    const list = await panel();
    expect(bodiesOf("/api/v1/plans/paths")).toEqual([{ amount: 6000 }]);
    const rows = within(list).getAllByRole("button");
    expect(rows[0]).toHaveAccessibleName(/^Pela meta da carteira/);
    expect(rows[0]).toHaveAttribute("aria-pressed", "true");
    expect(rows.length).toBeGreaterThan(2);
    for (const row of rows) {
      expect(row).toHaveTextContent(/InvestidoR\$\s[\d.]+,\d{2}/);
      expect(row).toHaveTextContent(/Distância depois[\d,]+ p\.p\. · (aproxima|afasta|não muda)/);
      expect(row).toHaveTextContent(/Renda a mais por mêsR\$\s[\d.]+,\d{2} · R\$\s[\d.]+,\d{2}/);
      expect(row.textContent).not.toMatch(/[↑↓→←]/);
    }
    const title = screen.getByRole("heading", { name: /^Com R\$\s6\.000,00, \d dos \d caminhos aproxima(m)? a carteira da meta(; .+)?\.$/ });
    expect(title.textContent).not.toMatch(ADVICE);
  });

  it("tocar numa linha troca o seletor e refaz o plano por aquele caminho", async () => {
    const { user } = await calculate();
    const list = await panel();
    await user.click(within(list).getByRole("button", { name: /^Direcionado a FIIs/ }));
    expect(within(kinds()).getByRole("button", { name: "Direcionado" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() =>
      expect(bodiesOf("/api/v1/plans").at(-1)).toEqual({ amount: 6000, strategy: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] } }),
    );
    expect(within(await panel()).getByRole("button", { name: /^Direcionado a FIIs/ })).toHaveAttribute("aria-pressed", "true");
  });

  it("o direcionado de duas classes vai como sob medida e vira a última linha", async () => {
    const { user } = await calculate();
    await user.click(within(kinds()).getByRole("button", { name: "Direcionado" }));
    await user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await user.click(screen.getByRole("button", { name: /^Ações Nacionais/ }));
    await waitFor(() => expect((bodiesOf("/api/v1/plans/paths").at(-1) as { mix?: unknown[] } | undefined)?.mix).toHaveLength(2));
    const rows = within(await panel()).getAllByRole("button");
    const last = rows.at(-1);
    await waitFor(() => expect(within(last as HTMLElement).getByText("sob medida")).toBeInTheDocument());
  });

  it("a cesta é um caminho: só os da carteira recebem, e tocar nela escolhe a cesta no seletor", async () => {
    const { user } = await calculate();
    const list = await panel();
    const basket = within(list).getByRole("button", { name: /^Cesta pelos seus critérios/ });
    expect(basket).toHaveTextContent("só os da carteira recebem");
    expect(basket).toHaveTextContent(/InvestidoR\$\s[\d.]+,\d{2}/);
    expect(basket).toHaveTextContent(/Renda a mais por mêsR\$\s[\d.]+,\d{2} · R\$\s[\d.]+,\d{2}/);
    // Sem a cesta no seletor, o servidor usa as classes que servem à cesta.
    expect(bodiesOf("/api/v1/plans/paths")).toEqual([{ amount: 6000 }]);
    await user.click(basket);
    expect(within(kinds()).getByRole("button", { name: "Cesta pelos seus critérios" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect((bodiesOf("/api/v1/plans").at(-1) as { strategy?: { kind: string } } | undefined)?.strategy?.kind).toBe("basket"));
    // Com a cesta escolhida, as classes dela vão no pedido dos caminhos, e a linha fica marcada.
    await waitFor(() => expect((bodiesOf("/api/v1/plans/paths").at(-1) as { basket?: unknown[] } | undefined)?.basket).toHaveLength(3));
    await waitFor(async () =>
      expect(within(await panel()).getByRole("button", { name: /^Cesta pelos seus critérios/ })).toHaveAttribute("aria-pressed", "true"),
    );
  });

  it("olho fechado mascara todo R$ do painel; os p.p. ficam", async () => {
    const { user } = await calculate();
    const list = await panel();
    await user.click(screen.getByRole("button", { name: "Ocultar valores" }));
    expect(list.textContent).not.toMatch(/R\$\s\d/);
    expect(list.textContent).toContain(MASK_BRL);
    expect(list.textContent).toMatch(/p\.p\./);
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
    expect(screen.queryByRole("list", { name: "Caminhos para o mesmo valor" })).not.toBeInTheDocument();
  });
});
