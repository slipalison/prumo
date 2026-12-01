import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it } from "vitest";
import { PORTFOLIO_STORAGE_KEY } from "../../app/portfolioScope";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp, renderScopedApp } from "../../test/render";
import { useTwoPortfolios } from "../../test/scope";
import { getDb, server } from "../../test/server";

/** Qualquer R$ seguido de dígito é valor vazando. */
const MONEY = /R\$\s*\d/;

const ANSWER = "Renda Fixa está 35,8 p.p. acima da meta; Ações Internacionais, 20,0 p.p. abaixo";

async function openPositions(path = "carteira") {
  const rendered = renderApp(path);
  await screen.findByRole("heading", { level: 1, name: "A carteira está na meta?" });
  return rendered;
}

async function openComposition() {
  const rendered = renderApp("carteira/composicao");
  await screen.findByRole("heading", { level: 1, name: "Do que a carteira é feita?" });
  return rendered;
}

const realMatchMedia = window.matchMedia.bind(window);
afterEach(() => {
  window.matchMedia = realMatchMedia;
});

/** As marcas de termo (`Term`) dentro de um bloco, pelo nome. */
const termsIn = (root: HTMLElement, name: string) => within(root).queryAllByRole("button", { name });

/** Os botões dourados cheios (a ação primária) da tela, fora das folhas. */
const primaryButtons = () => [...document.querySelectorAll("main .btn--primary")];

describe("Carteira › Posições: a resposta primeiro", () => {
  it("a resposta é o primeiro bloco depois do cabeçalho; o resumo dos números vem depois, num bloco só", async () => {
    await openPositions();
    // Com metas, o cabeçalho não repete a resposta: ela é o título do primeiro bloco, logo abaixo.
    expect(document.querySelector(".page-header__summary")).toBeNull();
    const header = screen.getByRole("heading", { level: 1 }).closest("header") as HTMLElement;
    const goal = screen.getByRole("region", { name: ANSWER });
    const summary = screen.getByRole("region", { name: "Resumo da carteira" });
    // Nenhuma região entre o cabeçalho e a resposta.
    const regions = screen.getAllByRole("region").filter((r) => header.compareDocumentPosition(r) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(regions[0]).toBe(goal);
    expect(goal.compareDocumentPosition(summary) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // Os cinco números moram no mesmo bloco, e só o resumo é cartão de vidro (um só ponto de moldura).
    for (const name of ["Patrimônio", "Resultado do dia", "Rentabilidade no mês", "Lucro total"]) {
      expect(await within(summary).findByRole("region", { name })).toBeInTheDocument();
    }
    expect(await within(summary).findByRole("region", { name: "Análise da carteira" })).toBeInTheDocument();
    expect(within(summary).getByRole("region", { name: "Patrimônio" })).not.toHaveClass("glass");
    // As classes vêm depois do resumo.
    const firstClass = screen.getByRole("region", { name: "Renda Fixa" });
    expect(summary.compareDocumentPosition(firstClass) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("nada recolhido: nem setores, nem histórico, nem composição; o que saiu daqui está em Composição", async () => {
    await openPositions();
    await screen.findByRole("region", { name: "Histórico de aportes" });
    expect(document.querySelector("main details")).toBeNull();
    expect(screen.queryByRole("region", { name: "Composição da carteira" })).toBeNull();
    const pages = screen.getByRole("navigation", { name: "Páginas de Carteira" });
    expect(within(pages).getByRole("link", { name: "Posições" })).toHaveAttribute("aria-current", "page");
    expect(within(pages).getByRole("link", { name: "Composição" })).toHaveAttribute("href", "#/carteira/composicao");
  });

  it("uma ação primária: Adicionar ativo", async () => {
    await openPositions();
    await screen.findByRole("region", { name: "Histórico de aportes" });
    expect(primaryButtons().map((b) => b.textContent?.trim())).toEqual(["Adicionar ativo"]);
  });

  it("siglas: PM, ideal e nota explicados uma vez por classe, no cabeçalho das colunas; p.p. no subtítulo da distância", async () => {
    const { user } = await openPositions();
    const fiis = screen.getByRole("region", { name: "Fundos Imobiliários" });
    for (const name of ["PM", "ideal", "Nota"]) expect(termsIn(fiis, name)).toHaveLength(1);
    // Nenhuma linha de ativo leva a marca: a sigla da linha é explicada pelo cabeçalho.
    for (const row of within(fiis).getAllByRole("listitem")) expect(within(row).queryAllByRole("button", { name: "PM" })).toHaveLength(0);
    const goal = screen.getByRole("region", { name: ANSWER });
    expect(termsIn(goal, "p.p.")).toHaveLength(1);
    // A explicação é a do glossário.
    const pm = termsIn(fiis, "PM")[0] as HTMLElement;
    await user.click(pm);
    expect(pm.closest(".toggletip")?.querySelector("output")).toHaveTextContent("preço médio");
  });

  it("vazio do histórico diz o que fazer, com o link; com erro, tenta de novo", async () => {
    let fail = true;
    server.use(
      http.get("/api/v1/contributions", () => (fail ? new HttpResponse(null, { status: 500 }) : HttpResponse.json([]))),
    );
    const { user } = await openPositions();
    const history = screen.getByRole("region", { name: "Histórico de aportes" });
    const retry = await within(history).findByRole("button", { name: "Tentar de novo" }, { timeout: 4000 });
    fail = false;
    await user.click(retry);
    expect(await within(history).findByText(/Nenhum aporte registrado ainda/)).toBeInTheDocument();
    expect(within(history).getByRole("link", { name: "Aportar" })).toHaveAttribute("href", "#/aportar");
  });

  it("em Todas: a soma sem meta, sem a ação de adicionar, e o histórico de todas", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("carteira");
    await screen.findByRole("heading", { level: 1, name: "Como está a soma das carteiras?" });
    expect(screen.getByText(/A soma das carteiras, sem meta/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar ativo" })).toBeNull();
    expect(await screen.findByRole("region", { name: "Histórico de aportes" })).toBeInTheDocument();
  });
});

describe("Carteira › Composição", () => {
  it("responde do que a carteira é feita, com tudo aberto: diagrama, setores, concentração, lucro × prejuízo e a meta no tempo", async () => {
    await openComposition();
    expect(screen.getByText(/^\d+ ativos em \d classes; Renda Fixa é a maior, com \d+,\d% da carteira\.$/)).toBeInTheDocument();
    const composition = screen.getByRole("region", { name: "Composição da carteira" });
    expect(within(composition).getByRole("img", { name: /Composição da carteira até ativo/ })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Tijolo é 70,3% dos Fundos Imobiliários" })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: /^A carteira equivale a / })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: /estão no lucro/ })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: /^Renda Fixa foi de / })).toBeInTheDocument();
    expect(document.querySelector("main details")).toBeNull();
    expect(primaryButtons()).toHaveLength(0);
  });

  it("no celular os setores também ficam abertos", async () => {
    window.matchMedia = (query: string) =>
      ({ matches: true, media: query, addEventListener: () => undefined, removeEventListener: () => undefined }) as unknown as MediaQueryList;
    await openComposition();
    expect(await screen.findByRole("region", { name: "Tijolo é 70,3% dos Fundos Imobiliários" })).toBeVisible();
    expect(document.querySelector("main details")).toBeNull();
  });

  it("sem posição: a resposta diz o que fazer, com o link para Posições", async () => {
    getDb().assets = [];
    await openComposition();
    const summary = screen.getByText(/Sem ativo com valor ainda: /, { selector: ".page-header__summary" });
    expect(within(summary).getByRole("link", { name: "cadastre em Posições" })).toHaveAttribute("href", "#/carteira");
  });

  it("com o olho fechado, nada em reais aparece na página", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openComposition();
    await user.click(within(screen.getByRole("region", { name: "Composição da carteira" })).getByRole("button", { name: "Tabela" }));
    await screen.findByRole("region", { name: /estão no lucro/ });
    expect(document.querySelector("main")?.textContent ?? "").not.toMatch(MONEY);
  });

  it("em Todas, a composição é a da soma, só de leitura", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("carteira/composicao");
    await screen.findByRole("heading", { level: 1, name: "Do que a carteira é feita?" });
    expect(await screen.findByRole("region", { name: "Composição da carteira" })).toBeInTheDocument();
    expect(primaryButtons()).toHaveLength(0);
  });
});

describe("Folha do ativo em abas", () => {
  async function openKnri() {
    const rendered = await openPositions();
    await rendered.user.click(within(screen.getByRole("region", { name: "Fundos Imobiliários" })).getByRole("button", { name: /KNRI11/ }));
    const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
    return { ...rendered, dialog };
  }

  it("todas as partes com nome à vista, uma aberta; abre em Posição", async () => {
    const { dialog } = await openKnri();
    const tabs = within(dialog).getByRole("tablist", { name: "Partes de KNRI11" });
    expect(within(tabs).getAllByRole("tab").map((t) => t.textContent)).toEqual([
      "Posição",
      "Nota",
      "Lançamentos",
      "Fundamentos",
      "Proventos",
      "Notícias",
      "Imóveis",
    ]);
    expect(within(tabs).getByRole("tab", { name: "Posição" })).toHaveAttribute("aria-selected", "true");
    expect(within(dialog).getAllByRole("tabpanel")).toHaveLength(1);
    expect(within(dialog).getByRole("tabpanel", { name: "Posição" })).toContainElement(within(dialog).getByLabelText("Quantidade"));
  });

  it("teclado: as setas andam e abrem, Home e End vão às pontas; o endereço guarda a aba", async () => {
    const { user, dialog } = await openKnri();
    within(dialog).getByRole("tab", { name: "Posição" }).focus();
    await user.keyboard("{ArrowRight}");
    expect(within(dialog).getByRole("tab", { name: "Nota" })).toHaveFocus();
    expect(within(dialog).getByRole("tab", { name: "Nota" })).toHaveAttribute("aria-selected", "true");
    expect(within(dialog).getByRole("region", { name: "Checklist" })).toBeVisible();
    await user.keyboard("{End}");
    expect(within(dialog).getByRole("tab", { name: "Imóveis" })).toHaveFocus();
    expect(window.location.hash).toBe("#/carteira?ativo=KNRI11&aba=imoveis");
    await user.keyboard("{ArrowRight}");
    expect(within(dialog).getByRole("tab", { name: "Posição" })).toHaveFocus();
    await user.keyboard("{ArrowLeft}{Home}");
    expect(within(dialog).getByRole("tab", { name: "Posição" })).toHaveAttribute("aria-selected", "true");
  });

  it("Salvar fica ao alcance de qualquer aba e grava o que se mudou em outra", async () => {
    const { user, dialog } = await openKnri();
    await user.click(within(dialog).getByRole("button", { name: "Aumentar quantidade" }));
    await user.click(within(dialog).getByRole("tab", { name: "Fundamentos" }));
    expect(within(dialog).getByRole("tabpanel", { name: "Fundamentos" })).toBeVisible();
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(getDb().requests.filter((r) => r.method === "PATCH").at(-1)?.body).toEqual({ quantity: 11 }),
    );
  });

  it("o endereço abre o ativo na aba pedida; fechar limpa o endereço", async () => {
    const { user } = await openPositions("carteira?ativo=knri11&aba=imoveis");
    const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
    expect(within(dialog).getByRole("tab", { name: "Imóveis" })).toHaveAttribute("aria-selected", "true");
    await user.click(within(dialog).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(window.location.hash).toBe("#/carteira");
  });

  it("aba pedida sem ativo: a tela diz para tocar num ativo, e ele abre nela", async () => {
    const { user } = await openPositions("carteira?aba=lancamentos");
    expect(screen.getByText("Toque num ativo para abrir a folha dele em Lançamentos.")).toHaveAttribute("role", "status");
    await user.click(within(screen.getByRole("region", { name: "Ações Nacionais" })).getByRole("button", { name: /ITSA4/ }));
    const dialog = await screen.findByRole("dialog", { name: "ITSA4" });
    expect(within(dialog).getByRole("tab", { name: "Lançamentos" })).toHaveAttribute("aria-selected", "true");
    expect(within(dialog).queryByRole("tab", { name: "Imóveis" })).toBeNull();
  });

  it("aba que o ativo não tem cai em Posição; a Nota explica o checklist pelo glossário", async () => {
    const { user } = await openPositions("carteira?ativo=ITSA4&aba=imoveis");
    const dialog = await screen.findByRole("dialog", { name: "ITSA4" });
    expect(within(dialog).getByRole("tab", { name: "Posição" })).toHaveAttribute("aria-selected", "true");
    await user.click(within(dialog).getByRole("tab", { name: "Nota" }));
    const checklist = within(dialog).getByRole("region", { name: "Checklist" });
    expect(termsIn(checklist, "Checklist")).toHaveLength(1);
  });
});
