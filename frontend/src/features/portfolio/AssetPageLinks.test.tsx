import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { PORTFOLIO_STORAGE_KEY } from "../../app/portfolioScope";
import type { StoredAsset } from "../../test/fixtures";
import { seedDb } from "../../test/handlers";
import { panelState } from "../../test/panelHandlers";
import { renderApp, renderScopedApp } from "../../test/render";
import { SECOND_PORTFOLIO_ID, useTwoPortfolios } from "../../test/scope";
import { getDb } from "../../test/server";

/*
 * Da Carteira para a página do ativo (docs/design.md, "A linha do ativo").
 * Papéis FICTÍCIOS.
 */

const stored = (asset: Partial<StoredAsset> & Pick<StoredAsset, "id" | "asset_class" | "display_name">): StoredAsset => ({
  symbol: null,
  quantity: 10,
  quote_price: 100,
  manual_price: null,
  currency: "BRL",
  score_override: null,
  answers: {},
  cost_basis: 900,
  ...asset,
});

const FORT3 = stored({ id: "x-fort", asset_class: "br_stocks", symbol: "FORT3", display_name: "Forte Indústria" });
/** O fundo do agro não tem classe própria: o que o separa do imobiliário é o instrumento que o servidor lê do nome. */
const AGRO11 = stored({ id: "x-fiagro", asset_class: "br_reits", symbol: "AGRO11", display_name: "Agro Fictício Fiagro" });
const FAKE11 = stored({ id: "x-fake", asset_class: "br_reits", symbol: "FAKE11", display_name: "FII Fake Logística" });

/** Um caso de cada tipo sem página, com a frase que a folha mostra. */
const PAGELESS: { asset: StoredAsset; sentence: string }[] = [
  {
    asset: stored({ id: "x-etf", asset_class: "br_stocks", symbol: "INDX11", display_name: "Índice Fictício", etf: { venue: "b3", evidence: "b3_list", suggested: "etf_broad" } }),
    sentence: "ETF não tem página no Prumo. O que há dele está nas abas desta folha.",
  },
  {
    asset: stored({
      id: "x-etf-intl",
      asset_class: "intl_stocks",
      symbol: "INTL11",
      display_name: "Índice de Fora Fictício",
      listed_on_b3: true,
      etf: { venue: "b3", evidence: "b3_list", suggested: "etf_broad" },
    }),
    sentence: "ETF não tem página no Prumo. O que há dele está nas abas desta folha.",
  },
  {
    asset: stored({ id: "x-bdr", asset_class: "intl_stocks", symbol: "XMPL34", display_name: "Exemplo", listed_on_b3: true }),
    sentence: "BDR não tem página no Prumo. O que há dele está nas abas desta folha.",
  },
  {
    asset: AGRO11,
    sentence: "Fiagro não tem página no Prumo. O que há dele está nas abas desta folha.",
  },
  {
    asset: stored({ id: "x-btc", asset_class: "crypto", symbol: "BTC", display_name: "Bitcoin" }),
    sentence: "Criptomoeda não tem página no Prumo. O que há dela está nas abas desta folha.",
  },
  {
    asset: stored({ id: "x-cdb", asset_class: "fixed_income", display_name: "CDB Fictício", quantity: 1000, quote_price: 1, manual_price: 1 }),
    sentence: "Título de renda fixa não tem página no Prumo: não há balanço nem negócios em bolsa para mostrar.",
  },
  {
    asset: stored({ id: "x-td", asset_class: "fixed_income", symbol: "TD-IPCA-20350515", display_name: "Tesouro IPCA+ 2035", treasury: true }),
    sentence: "Título de renda fixa não tem página no Prumo: não há balanço nem negócios em bolsa para mostrar.",
  },
];

async function openPositions(path = "carteira") {
  const rendered = renderApp(path);
  await screen.findByRole("heading", { level: 1, name: "A carteira está na meta?" });
  return rendered;
}

/** A linha (`<li>`) do ativo na lista da classe. */
function rowOf(name: string): HTMLElement {
  const row = [...document.querySelectorAll<HTMLElement>(".asset-list > li")].find((li) => li.querySelector(".asset-row")?.textContent?.includes(name));
  if (!row) throw new Error(`Sem a linha de ${name}`);
  return row;
}

/** Nenhum alvo dentro de outro: link em botão (e o contrário) não tem nome certo para o leitor de tela. */
const nestedTargets = () => document.querySelectorAll("a a, a button, button a, button button");

/** Um link seguido pelo navegador: o endereço muda e a tela responde ao `hashchange`. */
async function go(hash: string) {
  await act(async () => {
    window.location.hash = hash;
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

describe("Carteira › a linha do ativo abre a folha, a seta abre a página", () => {
  it("botão e link são irmãos na linha, cada um com o seu nome e o seu destino", async () => {
    getDb().assets = [FORT3, FAKE11];
    const { user } = await openPositions();
    for (const symbol of ["FORT3", "FAKE11"]) {
      const row = rowOf(symbol);
      const link = within(row).getByRole("link", { name: `Abrir a página de ${symbol}` });
      expect(link).toHaveAttribute("href", `#/mercado/ativo/${symbol}`);
      expect(within(row).getAllByRole("link")).toHaveLength(1);
      expect(within(row).getAllByRole("button")).toHaveLength(1);
    }
    expect(nestedTargets()).toHaveLength(0);
    // A linha continua abrindo a folha.
    await user.click(within(rowOf("FORT3")).getByRole("button"));
    expect(await screen.findByRole("dialog", { name: "FORT3" })).toBeInTheDocument();
  });

  it("a seta tem nome para quem vê: no balão e no cabeçalho da coluna", async () => {
    getDb().assets = [FORT3];
    await openPositions();
    const row = rowOf("FORT3");
    expect(row.querySelector(".name-tip__bubble")).toHaveTextContent("Página de FORT3");
    const head = screen.getByRole("region", { name: "Ações Nacionais" }).querySelector(".asset-list__head");
    expect(head).toHaveTextContent("Página");
  });

  it("quem não tem página fica sem o link, e a classe sem nenhum fica sem o nome da coluna", async () => {
    getDb().assets = [FORT3, ...PAGELESS.map((one) => one.asset)];
    await openPositions();
    for (const { asset } of PAGELESS) {
      const row = rowOf(asset.symbol && !asset.treasury ? asset.symbol : asset.display_name);
      expect(within(row).queryAllByRole("link")).toHaveLength(0);
    }
    const head = (name: string) => screen.getByRole("region", { name }).querySelector(".asset-list__head");
    expect(head("Ações Nacionais")).toHaveTextContent("Página");
    expect(head("Criptomoedas")).not.toHaveTextContent("Página");
    expect(head("Renda Fixa")).not.toHaveTextContent("Página");
  });

  it("em Todas a linha tem a mesma seta, e o endereço abre a folha por carteira", async () => {
    useTwoPortfolios();
    getDb().assets = [FORT3];
    seedDb(SECOND_PORTFOLIO_ID, { assets: [{ ...FORT3, id: "r-fort", quantity: 30 }] });
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("carteira?ativo=FORT3");
    const sheet = await screen.findByRole("dialog", { name: "FORT3" });
    expect(within(sheet).getAllByRole("rowheader").map((cell) => cell.textContent)).toEqual(["Minha carteira", "Reserva"]);
    expect(within(sheet).getByRole("link", { name: "Abrir a página de FORT3" })).toHaveAttribute("href", "#/mercado/ativo/FORT3");
    const arrow = rowOf("FORT3").querySelector("a");
    expect(arrow).toHaveAttribute("href", "#/mercado/ativo/FORT3");
  });

  it("em Todas, a folha de um ativo sem página para na primeira frase: ali não há abas", async () => {
    useTwoPortfolios();
    getDb().assets = [stored({ id: "x-btc", asset_class: "crypto", symbol: "BTC", display_name: "Bitcoin" })];
    seedDb(SECOND_PORTFOLIO_ID, { assets: [] });
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("carteira?ativo=BTC");
    const sheet = await screen.findByRole("dialog", { name: "BTC" });
    expect(within(sheet).getByText("Criptomoeda não tem página no Prumo.")).toBeInTheDocument();
    expect(within(sheet).queryByText(/abas desta folha/)).toBeNull();
  });
});

describe("Folha do ativo › o caminho para a página", () => {
  it("fica acima das abas e continua ali em qualquer uma; na volta a folha reabre na mesma aba", async () => {
    getDb().assets = [FORT3];
    const { user } = await openPositions("carteira?ativo=FORT3");
    const sheet = await screen.findByRole("dialog", { name: "FORT3" });
    const link = () => within(sheet).getByRole("link", { name: "Abrir a página de FORT3" });
    expect(link()).toHaveAttribute("href", "#/mercado/ativo/FORT3");
    const tabs = within(sheet).getByRole("tablist");
    expect(link().compareDocumentPosition(tabs) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    for (const tab of within(tabs).getAllByRole("tab")) {
      await user.click(tab);
      expect(link()).toBeVisible();
    }
    await user.click(within(tabs).getByRole("tab", { name: "Proventos" }));
    const left = window.location.hash;
    expect(left).toBe("#/carteira?ativo=FORT3&aba=proventos");
    await go("#/mercado/ativo/FORT3");
    expect(await screen.findByRole("heading", { level: 1, name: /^FORT3 · / })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(window.location.hash).toBe("#/mercado/ativo/FORT3");
    await go(left);
    const again = await screen.findByRole("dialog", { name: "FORT3" });
    expect(within(again).getByRole("tab", { name: "Proventos" })).toHaveAttribute("aria-selected", "true");
  });

  it.each(PAGELESS)("$asset.display_name ($asset.id): no lugar do link, a frase do porquê", async ({ asset, sentence }) => {
    getDb().assets = [asset];
    await openPositions(`carteira?ativo=${asset.id}`);
    const sheet = await screen.findByRole("dialog");
    // O termo leva a explicação no próprio nome: a frase se lê pelo texto à vista.
    const line = sheet.querySelector(".asset-page-line")?.cloneNode(true) as HTMLElement;
    for (const hidden of line.querySelectorAll("output")) hidden.remove();
    expect(line.textContent?.replaceAll(/\s+/g, " ").trim()).toBe(sentence);
    expect(within(sheet).queryByRole("link", { name: /^Abrir a página de/ })).toBeNull();
  });
});

describe("O endereço da folha com a Carteira já aberta", () => {
  it("trocar o endereço abre a outra folha; tirar o ativo fecha", async () => {
    getDb().assets = [FORT3, FAKE11];
    await openPositions();
    expect(screen.queryByRole("dialog")).toBeNull();
    await go("#/carteira?ativo=FAKE11");
    expect(await screen.findByRole("dialog", { name: "FAKE11" })).toBeInTheDocument();
    await go("#/carteira?ativo=FORT3&aba=nota");
    const sheet = await screen.findByRole("dialog", { name: "FORT3" });
    expect(within(sheet).getByRole("tab", { name: "Nota" })).toHaveAttribute("aria-selected", "true");
    await go("#/carteira");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("um ativo que não está nesta carteira: a tela diz, em vez de abrir sem nada", async () => {
    getDb().assets = [FORT3];
    await openPositions("carteira?ativo=NOVA3");
    expect(screen.getByText("NOVA3 não está nesta carteira.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
    // Abrir uma folha encerra o aviso.
    await go("#/carteira?ativo=FORT3");
    await screen.findByRole("dialog", { name: "FORT3" });
    expect(screen.queryByText("NOVA3 não está nesta carteira.")).toBeNull();
  });

  it("um texto que não é código não vai para a tela", async () => {
    getDb().assets = [FORT3];
    await openPositions(`carteira?ativo=${encodeURIComponent("clique aqui agora")}`);
    expect(screen.getByText("Esse ativo não está nesta carteira.")).toBeInTheDocument();
  });
});

describe("O nome do ativo é link nas outras listas da Carteira", () => {
  const MIXED = [FORT3, FAKE11, stored({ id: "x-btc", asset_class: "crypto", symbol: "BTC", display_name: "Bitcoin" })];
  /** FORT3 e FAKE11 levam à página; o BTC, que não tem, à folha. */
  const HREFS: Record<string, string> = {
    FORT3: "#/mercado/ativo/FORT3",
    FAKE11: "#/mercado/ativo/FAKE11",
    BTC: "#/carteira?ativo=BTC",
  };

  function expectLinks(root: HTMLElement) {
    for (const [symbol, href] of Object.entries(HREFS)) {
      const links = within(root).getAllByRole("link", { name: symbol });
      expect(links.length).toBeGreaterThan(0);
      for (const link of links) expect(link).toHaveAttribute("href", href);
    }
  }

  it("Composição: a legenda, a tabela, os maiores ativos e ganhos e perdas", async () => {
    getDb().assets = MIXED;
    const { user } = renderApp("carteira/composicao");
    await screen.findByRole("heading", { level: 1, name: "Do que a carteira é feita?" });
    const composition = screen.getByRole("region", { name: "Composição da carteira" });
    await user.click(within(composition).getByRole("button", { name: "Barras" }));
    await waitFor(() => expectLinks(composition));
    await user.click(within(composition).getByRole("button", { name: "Tabela" }));
    expectLinks(await within(composition).findByRole("table"));
    expectLinks(await screen.findByRole("list", { name: "Os maiores ativos" }));
    const result = await screen.findByRole("region", { name: /no lucro/ });
    expectLinks(result);
    expect(nestedTargets()).toHaveLength(0);
  });

  it("Altas e baixas de hoje: quem tem página abre a página; quem não tem, a folha", async () => {
    getDb().assets = [
      { ...FORT3, quote_price: 110 },
      { ...stored({ id: "x-btc", asset_class: "crypto", symbol: "BTC", display_name: "Bitcoin" }), quote_price: 90 },
    ];
    panelState.references = {
      assets: [
        { asset_id: "x-fort", previous_close: 100, date: "2026-11-24", previous_quantity: 10, bought: 0, sold: 0 },
        { asset_id: "x-btc", previous_close: 100, date: "2026-11-24", previous_quantity: 10, bought: 0, sold: 0 },
      ],
    };
    await openPositions();
    const panel = await screen.findByRole("region", { name: "Altas e baixas de hoje" });
    const up = await within(panel).findByRole("link", { name: "FORT3, Ações Nacionais, mais 10,0% no dia, abrir a página" });
    expect(up).toHaveAttribute("href", "#/mercado/ativo/FORT3");
    const down = within(panel).getByRole("link", { name: "BTC, Criptomoedas, menos 10,0% no dia, abrir a folha" });
    expect(down).toHaveAttribute("href", "#/carteira?ativo=BTC");
    expect(nestedTargets()).toHaveLength(0);
  });
});
