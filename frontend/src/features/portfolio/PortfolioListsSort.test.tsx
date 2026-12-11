import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Contribution } from "../../api/types";
import { SECOND_PORTFOLIO_ID } from "../../test/scope";
import type { CompositionNode } from "../../lib/composition";
import { NO_SECTOR } from "../../lib/composition";
import { getDb, seedDb } from "../../test/handlers";
import { renderApp, renderScopedApp } from "../../test/render";
import { useTwoPortfolios } from "../../test/scope";
import { server } from "../../test/server";
import { COMPOSITION_SORT, sortTree } from "./compositionSort";
import { historySortSpec, historySubtitle } from "./historyOrder";

/*
 * Ordenar na Carteira (docs/design.md, "Ordenar tabelas e listas"): a árvore
 * de Composição › Tabela, o Histórico de aportes (o servidor ordena antes do
 * teto de 200) e a quebra de um ativo por carteira, em "Todas". FICTÍCIO.
 */

const node = (id: string, parent: string | null, label: string, value: number, kind: CompositionNode["kind"] = "group"): CompositionNode => ({
  id,
  label,
  value,
  percent: value / 5,
  column: parent === null ? 1 : 2,
  parent,
  assetClass: null,
  kind,
  assets: 1,
});

describe("Composição › Tabela: a árvore ordena entre irmãos", () => {
  // Na ordem padrão (maior valor em cada nível), como `buildComposition` entrega.
  const nodes = [
    node("b", null, "Fundos", 300, "class"),
    node("b-none", "b", NO_SECTOR, 200),
    node("b-bank", "b", "Bancos", 60),
    node("b-energy", "b", "Energia", 40),
    node("a", null, "Ações", 100, "class"),
    node("a-other", "a", "Outros", 70, "others"),
    node("a-z", "a", "Zeta", 30),
  ];
  const labels = (list: CompositionNode[]) => list.map((n) => n.label);

  it("cada filho logo depois do pai; Outros e Sem setor no fim do nível, nos dois sentidos", () => {
    expect(labels(sortTree(nodes, COMPOSITION_SORT, null))).toEqual(["Fundos", "Bancos", "Energia", NO_SECTOR, "Ações", "Zeta", "Outros"]);
    expect(labels(sortTree(nodes, COMPOSITION_SORT, { by: "label", dir: "asc" }))).toEqual(["Ações", "Zeta", "Outros", "Fundos", "Bancos", "Energia", NO_SECTOR]);
    expect(labels(sortTree(nodes, COMPOSITION_SORT, { by: "value", dir: "asc" }))).toEqual(["Ações", "Zeta", "Outros", "Fundos", "Energia", "Bancos", NO_SECTOR]);
  });

  it("na tela: clicar no Item ordena de A a Z e a escolha fica lembrada", async () => {
    const { user } = renderApp("carteira/composicao");
    await screen.findByRole("heading", { level: 1, name: "Do que a carteira é feita?" });
    const composition = screen.getByRole("region", { name: "Composição da carteira" });
    await user.click(within(composition).getByRole("button", { name: "Tabela" }));
    const table = within(composition).getByRole("table", { name: /^Composição da carteira: valor e fatia de cada item/ });
    expect(table.querySelector("caption")).toHaveTextContent("Ordenada por Valor, maior primeiro.");
    await user.click(within(table).getByRole("button", { name: "Item" }));
    expect(within(table).getByRole("button", { name: "Item" }).closest("th")).toHaveAttribute("aria-sort", "ascending");
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.composicao")).toBe('{"by":"label","dir":"asc"}');
  });
});

const contribution = (id: string, created_at: string, invested: number): Contribution => ({
  id,
  created_at,
  amount: invested,
  cash_used: 0,
  invested,
  items: [],
});

describe("Histórico de aportes: o servidor ordena antes do teto", () => {
  function seedHistory() {
    getDb().contributions = [
      contribution("c-1", "2026-09-10T12:00:00Z", 500),
      contribution("c-2", "2026-10-10T12:00:00Z", 2000),
      contribution("c-3", "2026-11-10T12:00:00Z", 800),
    ];
  }
  /** Os endereços pedidos à rota do histórico. */
  function watch() {
    const urls: URL[] = [];
    server.events.on("request:start", ({ request }) => {
      const url = new URL(request.url);
      if (url.pathname.endsWith("/contributions") && request.method === "GET") urls.push(url);
    });
    return urls;
  }
  const amounts = (history: HTMLElement) => [...history.querySelectorAll("ol > li")].map((li) => li.textContent?.match(/R\$\s?[\d.]+,\d{2}/)?.[0]?.replaceAll(" ", " "));

  it("abre pela data; Valor investido manda sort e direction e mostra a frase da ordem", async () => {
    seedHistory();
    const urls = watch();
    const { user } = renderApp("carteira");
    const history = await screen.findByRole("region", { name: "Histórico de aportes" });
    expect(await within(history).findByText("3 aportes registrados, do mais novo para o mais antigo")).toBeInTheDocument();
    expect(urls.at(-1)?.searchParams.toString()).toBe("sort=created_at&direction=desc");

    await user.selectOptions(within(history).getByRole("combobox", { name: "Ordenar por" }), "Valor investido");
    await waitFor(() => expect(within(history).getByText("3 aportes registrados, do maior para o menor")).toBeInTheDocument());
    expect(urls.at(-1)?.searchParams.toString()).toBe("sort=invested&direction=desc");
    expect(amounts(history)[0]).toBe("R$ 2.000,00");
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.aportes")).toBe('{"by":"invested","dir":"desc"}');
  });

  it("ordem que falha: a lista fica, o controle volta e nada é gravado", async () => {
    seedHistory();
    let fail = false;
    server.use(
      http.get("/api/v1/portfolios/:pid/contributions", ({ request }) =>
        fail && new URL(request.url).searchParams.get("sort") === "invested" ? new HttpResponse(null, { status: 500 }) : undefined,
      ),
    );
    const { user } = renderApp("carteira");
    const history = await screen.findByRole("region", { name: "Histórico de aportes" });
    await within(history).findByText("3 aportes registrados, do mais novo para o mais antigo");
    fail = true;
    await user.selectOptions(within(history).getByRole("combobox", { name: "Ordenar por" }), "Valor investido");
    expect(await within(history).findByText(/Não deu para ordenar agora/, undefined, { timeout: 4000 })).toBeInTheDocument();
    expect(within(history).getByText("3 aportes registrados, do mais novo para o mais antigo")).toBeInTheDocument();
    expect(within(history).getByRole("combobox", { name: "Ordenar por" })).toHaveValue("created_at");
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.aportes")).toBeNull();
  });

  it("o subtítulo, por ordem e no teto de 200", () => {
    const spec = historySortSpec(true, () => null);
    expect(historySubtitle(200, spec, null)).toBe("Os 200 aportes mais recentes");
    expect(historySubtitle(200, spec, { by: "invested", dir: "asc" })).toBe("Os 200 menores aportes");
    expect(historySubtitle(200, spec, { by: "portfolio", dir: "desc" })).toBe("Os 200 primeiros pela carteira, de Z a A");
    expect(historySubtitle(1, spec, { by: "created_at", dir: "asc" })).toBe("1 aporte registrado, do mais antigo para o mais novo");
    expect(historySubtitle(0, spec, null)).toBeUndefined();
    // Fora de "Todas", não há o campo Carteira.
    expect(historySortSpec(false, () => null).fields.map((field) => field.key)).toEqual(["created_at", "invested"]);
  });
});

describe("Em Todas: um ativo por carteira", () => {
  it("abre na ordem das carteiras; pela Quantidade, do maior para o menor", async () => {
    useTwoPortfolios();
    seedDb(SECOND_PORTFOLIO_ID, {
      assets: [
        {
          id: "r-knri",
          asset_class: "br_reits",
          symbol: "KNRI11",
          display_name: "Kinea Renda Imobiliária",
          quantity: 60,
          quote_price: 142,
          manual_price: null,
          currency: "BRL",
          score_override: null,
          answers: {},
          cost_basis: 8100,
        },
      ],
    });
    window.localStorage.setItem("prumo.portfolio", "all");
    const { user } = renderScopedApp("carteira");
    await user.click(await screen.findByRole("button", { name: /KNRI11/ }));
    const sheet = await screen.findByRole("dialog", { name: "KNRI11" });
    const table = within(sheet).getByRole("table");
    const names = () => within(table).getAllByRole("rowheader").map((cell) => cell.textContent);
    expect(names()).toEqual(["Minha carteira", "Reserva"]);
    const select = within(sheet).getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getByRole("option", { name: "Padrão: na ordem das carteiras" })).toBeInTheDocument();
    await user.click(within(table).getByRole("button", { name: "Quantidade" }));
    expect(names()).toEqual(["Reserva", "Minha carteira"]);
    await user.selectOptions(select, "Padrão: na ordem das carteiras");
    expect(names()).toEqual(["Minha carteira", "Reserva"]);
  });
});
