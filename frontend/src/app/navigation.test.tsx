import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { canonicalHash, LEGACY_PATHS } from "../lib/route";
import { renderApp } from "../test/render";
import { pagePath, pageTitle, resolvePage } from "./navigation";
import { NAV_AREAS } from "./routes";

const GOALS_HEADING = "Quanto você quer em cada classe?";
const CRITERIA_HEADING = "As perguntas que dão a nota";

const main = () => screen.getByRole("navigation", { name: "Principal" });
const pagesOf = (area: string) => screen.getByRole("navigation", { name: `Páginas de ${area}` });
const labels = (nav: HTMLElement) =>
  within(nav)
    .getAllByRole("link")
    .map((link) => link.textContent);

describe("A arquitetura de informação (NAV_AREAS)", () => {
  it("toda página tem nome, uma linha que diz o que faz e um endereço só dela", () => {
    const paths = NAV_AREAS.flatMap((area) => area.pages.map((page) => pagePath(area, page)));
    expect(new Set(paths).size).toBe(paths.length);
    for (const area of NAV_AREAS) {
      expect(area.label.trim()).not.toBe("");
      expect(area.question.endsWith("?")).toBe(true);
      const names = area.pages.map((page) => page.label);
      expect(new Set(names).size).toBe(names.length);
      for (const page of area.pages) {
        expect(page.description.length).toBeGreaterThan(20);
        expect(page.description.endsWith(".")).toBe(true);
      }
    }
  });

  it("nenhum nome da navegação é sigla solta ou nome interno", () => {
    const names = NAV_AREAS.flatMap((area) => [area.label, ...area.pages.map((page) => page.label)]);
    for (const name of names) {
      // "B3" é o nome próprio da bolsa e "IA" é palavra do dia a dia (como "TV"); fora isso, nada de palavra só em maiúsculas.
      expect(name.replace("B3", "").replace(/\bde IA$/, "")).not.toMatch(/\b[A-Z]{2,}\b/);
      expect(name).not.toMatch(/[_/]/);
    }
  });

  it("seis áreas ficam na barra do celular, com a Agenda, e “Tudo” é uma delas", () => {
    const primary = NAV_AREAS.filter((area) => area.primary).map((area) => area.label);
    expect(primary).toEqual(["Início", "Aportar", "Carteira", "Renda", "Agenda", "Tudo"]);
  });

  it("o endereço resolve a área e a página; o que não existe cai na primeira", () => {
    expect(resolvePage(NAV_AREAS, "desempenho", "risco").page.label).toBe("Risco");
    expect(resolvePage(NAV_AREAS, "desempenho", null).page.label).toBe("Rentabilidade");
    expect(resolvePage(NAV_AREAS, "ajustes", "nada").page.label).toBe("Metas por classe");
    expect(resolvePage(NAV_AREAS, "nada", null).area.id).toBe("inicio");
    expect(resolvePage(NAV_AREAS, "", null).area.id).toBe("inicio");
    // O ativo do mercado leva o símbolo no terceiro trecho: a página continua a mesma.
    expect(resolvePage(NAV_AREAS, "mercado", "ativo").page.label).toBe("Página do ativo");
  });

  it("a primeira página de uma área de mesmo nome mora no endereço da área", () => {
    const { area: carteira, page: posicoes } = resolvePage(NAV_AREAS, "carteira", null);
    expect(pagePath(carteira, posicoes)).toBe("carteira");
    const { area: ajustes, page: metas } = resolvePage(NAV_AREAS, "ajustes", null);
    expect(pagePath(ajustes, metas)).toBe("ajustes/metas");
    expect(pageTitle(carteira, posicoes)).toBe("Posições · Carteira · Prumo");
    const { area: aportar, page: calcular } = resolvePage(NAV_AREAS, "aportar", null);
    expect(pageTitle(aportar, calcular)).toBe("Aportar · Prumo");
    const { area: inicio, page: resumo } = resolvePage(NAV_AREAS, "inicio", null);
    expect(pagePath(inicio, resumo)).toBe("inicio");
    expect(pageTitle(inicio, resumo)).toBe("Início · Prumo");
  });
});

describe("Endereços antigos", () => {
  it("cada endereço que mudou aponta para um endereço que existe hoje", () => {
    for (const [old, target] of Object.entries(LEGACY_PATHS)) {
      const [areaId = "", pageId = null] = target.split("/");
      const { area, page } = resolvePage(NAV_AREAS, areaId, pageId);
      expect(area.id, old).toBe(areaId);
      if (pageId !== null) expect(page.id, old).toBe(pageId);
    }
  });

  it("o resto do caminho e a consulta seguem junto", () => {
    expect(canonicalHash("#/analise/comparar?ativos=PETR4,VALE3")).toBe("#/mercado/comparar?ativos=PETR4,VALE3");
    expect(canonicalHash("#/analise/ativo/PETR4")).toBe("#/mercado/ativo/PETR4");
    // A Agenda voltou a ser área própria: o endereço de sempre vale, e o que durou pouco redireciona.
    expect(canonicalHash("#/agenda")).toBeNull();
    expect(canonicalHash("#/renda/agenda")).toBe("#/agenda");
    expect(canonicalHash("#metas")).toBe("#/ajustes/metas");
    // O que não mudou não é trocado.
    expect(canonicalHash("#/analise")).toBeNull();
    expect(canonicalHash("#/analise/resultados")).toBeNull();
    expect(canonicalHash("#/desempenho/risco")).toBeNull();
    expect(canonicalHash("#/ajustes/metas")).toBeNull();
    expect(canonicalHash("")).toBeNull();
  });

  it.each([
    ["metas", GOALS_HEADING, "#/ajustes/metas"],
    ["criterios", CRITERIA_HEADING, "#/ajustes/criterios"],
    ["ajustes/saude", "Regras da análise", "#/ajustes/analise"],
    ["ajustes/objetivos", "Para onde a carteira vai?", "#/planejar/objetivos"],
    ["ajustes/impostos", "Quanto devo de imposto?", "#/impostos"],
    ["ajustes/importar-b3", "Importar da B3", "#/carteira/importar-b3"],
    ["ajustes/carteiras", "Gerenciar carteiras", "#/carteira/gerenciar"],
    ["analise/comparar?ativos=ITSA4", "Como os ativos escolhidos se comparam?", "#/mercado/comparar?ativos=ITSA4"],
    ["analise/rastreador", "Que papéis da B3 passam nos seus critérios?", "#/mercado/rastreador"],
    ["analise/seguidos", "Como estão os ativos que você segue?", "#/mercado/seguidos"],
    ["renda/agenda", "O que vem para os seus ativos?", "#/agenda"],
  ])("#/%s continua abrindo e troca o endereço pelo novo", async (old, heading, address) => {
    renderApp(old);
    expect(await screen.findByRole("heading", { level: 1, name: heading })).toBeInTheDocument();
    await waitFor(() => expect(window.location.hash).toBe(address));
  });

  it.each([
    ["agenda", "O que vem para os seus ativos?"],
    ["desempenho/risco", "Sua carteira oscila mais que o Ibovespa?"],
    ["analise/resultados", "Como foi o último trimestre das suas empresas?"],
    ["ajustes/alertas", "Alertas no Telegram"],
    ["ajustes/proventos-automaticos", "Proventos automáticos"],
  ])("#/%s não mudou de endereço", async (address, heading) => {
    renderApp(address);
    expect(await screen.findByRole("heading", { level: 1, name: heading })).toBeInTheDocument();
    expect(window.location.hash).toBe(`#/${address}`);
  });

  it("o redirecionamento não deixa entrada no histórico (Voltar não cai no link antigo)", async () => {
    window.location.hash = "#/metas";
    const before = window.history.length;
    renderApp("metas");
    await waitFor(() => expect(window.location.hash).toBe("#/ajustes/metas"));
    expect(window.history).toHaveLength(before);
  });
});

describe("A abertura", () => {
  it.each([[""], ["inicio"], ["nada"]])("#/%s abre o Início, a única área marcada", async (path) => {
    renderApp(path);
    expect(await screen.findByRole("heading", { level: 1, name: "Como está a carteira hoje?" })).toBeInTheDocument();
    expect(document.title).toBe("Início · Prumo");
    const current = within(main()).getAllByRole("link").filter((link) => link.getAttribute("aria-current") === "page");
    expect(current.map((link) => link.textContent)).toEqual(["Início"]);
    // Área de uma página só: sem subnavegação.
    expect(screen.queryByRole("navigation", { name: "Páginas de Início" })).not.toBeInTheDocument();
  });

  it("o logo leva ao Início, e Aportar segue no endereço de sempre", async () => {
    const { user } = renderApp("aportar");
    expect(await screen.findByRole("heading", { name: "Quanto você vai aportar?" })).toBeInTheDocument();
    await user.click(within(main()).getByRole("link", { name: "Prumo, ir para o Início" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Como está a carteira hoje?" })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/inicio");
  });
});

describe("Navegação em dois níveis", () => {
  it("o primeiro nível traz as doze áreas, com o nome de cada uma e a de agora marcada", async () => {
    renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    // O logo também é um link da barra, fora da lista de áreas.
    expect(labels(within(main()).getByRole("list"))).toEqual([
      "Início",
      "Aportar",
      "Carteira",
      "Renda",
      "Agenda",
      "Desempenho",
      "Análise",
      "Mercado",
      "Planejar",
      "Impostos",
      "Ajustes",
      "Tudo",
    ]);
    expect(within(main()).getByRole("link", { name: "Aportar" })).toHaveAttribute("aria-current", "page");
    expect(within(main()).getByRole("link", { name: "Ajustes" })).not.toHaveAttribute("aria-current");
    // Área de uma página só não tem o que escolher: sem segundo nível.
    expect(screen.queryByRole("navigation", { name: "Páginas de Aportar" })).not.toBeInTheDocument();
  });

  it("a Agenda é área própria, a um clique, no endereço de sempre, com as notícias numa página ao lado; a Renda tem três páginas", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    await user.click(within(main()).getByRole("link", { name: "Agenda" }));
    expect(await screen.findByRole("heading", { level: 1, name: "O que vem para os seus ativos?" })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/agenda");
    expect(document.title).toBe("Eventos · Agenda · Prumo");
    expect(within(main()).getByRole("link", { name: "Agenda" })).toHaveAttribute("aria-current", "page");
    const agendaPages = screen.getByRole("navigation", { name: "Páginas de Agenda" });
    expect(within(agendaPages).getAllByRole("link").map((link) => link.textContent)).toEqual(["Eventos", "Notícias"]);
    await user.click(within(main()).getByRole("link", { name: "Renda" }));
    await screen.findByRole("heading", { level: 1, name: "Quanto sua carteira paga?" });
    const incomePages = screen.getByRole("navigation", { name: "Páginas de Renda" });
    expect(within(incomePages).getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(["#/renda", "#/renda/historico", "#/renda/projecao"]);
  });

  it.each(NAV_AREAS.filter((area) => area.pages.length > 1).map((area) => [area.label, area] as const))(
    "%s: o segundo nível lista todas as páginas da área, pelo nome, com o endereço de cada uma",
    async (_label, area) => {
      renderApp(area.id);
      const pages = await screen.findByRole("navigation", { name: `Páginas de ${area.label}` });
      const links = within(pages).getAllByRole("link");
      expect(links.map((link) => link.textContent)).toEqual(area.pages.map((page) => page.label));
      expect(links.map((link) => link.getAttribute("href"))).toEqual(area.pages.map((page) => `#/${pagePath(area, page)}`));
      expect(links[0]).toHaveAttribute("aria-current", "page");
      expect(within(main()).getByRole("link", { name: area.label })).toHaveAttribute("aria-current", "page");
    },
  );

  it("o que estava em Ajustes sem ser ajuste saiu de lá, e o que é ajuste ficou", async () => {
    renderApp("ajustes");
    expect(await screen.findByRole("heading", { name: GOALS_HEADING })).toBeInTheDocument();
    expect(document.title).toBe("Metas por classe · Ajustes · Prumo");
    expect(labels(pagesOf("Ajustes"))).toEqual(["Metas por classe", "Critérios", "Regras da análise", "Selo Prumo", "Alertas", "Assistentes de IA", "Proventos automáticos"]);
  });

  it("trocar de página troca o conteúdo e o endereço, sem sair da área", async () => {
    const { user } = renderApp("ajustes");
    await screen.findByRole("heading", { name: GOALS_HEADING });
    await user.click(within(pagesOf("Ajustes")).getByRole("link", { name: "Critérios" }));
    expect(await screen.findByRole("heading", { name: CRITERIA_HEADING })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/ajustes/criterios");
    expect(within(pagesOf("Ajustes")).getByRole("link", { name: "Critérios" })).toHaveAttribute("aria-current", "page");
    expect(within(pagesOf("Ajustes")).getByRole("link", { name: "Metas por classe" })).not.toHaveAttribute("aria-current");
    expect(within(main()).getByRole("link", { name: "Ajustes" })).toHaveAttribute("aria-current", "page");
    expect(screen.queryByRole("heading", { name: GOALS_HEADING })).not.toBeInTheDocument();
  });

  it("Risco está a dois cliques de qualquer tela: Desempenho, Risco", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    await user.click(within(main()).getByRole("link", { name: "Desempenho" }));
    await user.click(await within(await screen.findByRole("navigation", { name: "Páginas de Desempenho" })).findByRole("link", { name: "Risco" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Sua carteira oscila mais que o Ibovespa?" })).toBeInTheDocument();
    expect(document.title).toBe("Risco · Desempenho · Prumo");
    expect(within(pagesOf("Desempenho")).getByRole("link", { name: "Rentabilidade" })).toHaveAttribute("href", "#/desempenho");
  });

  it("a reserva de emergência está a dois cliques de qualquer tela: Planejar, Reserva de emergência", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    await user.click(within(main()).getByRole("link", { name: "Planejar" }));
    await user.click(await within(await screen.findByRole("navigation", { name: "Páginas de Planejar" })).findByRole("link", { name: "Reserva de emergência" }));
    expect(await screen.findByRole("heading", { level: 1, name: "De quanto é a sua reserva de emergência?" })).toBeInTheDocument();
  });

  it("a página do ativo, sem símbolo no endereço, pede o ticker", async () => {
    renderApp("mercado/ativo");
    expect(await screen.findByRole("heading", { level: 1, name: "Qual ativo você quer ver?" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Ticker ou nome" })).toBeInTheDocument();
    expect(within(pagesOf("Mercado")).getByRole("link", { name: "Página do ativo" })).toHaveAttribute("aria-current", "page");
  });

  it("no celular, a área fora da barra de baixo é marcada para “Tudo” levar o realce, e a subnavegação diz a área", async () => {
    renderApp("impostos");
    await screen.findByRole("heading", { level: 1, name: "Quanto devo de imposto?" });
    expect(main().className).toContain("nav--beyond");
    const beyond = [...main().querySelectorAll(".nav__entry--beyond")].map((entry) => entry.textContent);
    expect(beyond).toEqual(["Desempenho", "Análise", "Mercado", "Planejar", "Impostos", "Ajustes"]);
    expect(main().querySelector(".nav__entry--all")?.textContent).toBe("Tudo");
  });

  it("página que não existe cai na primeira da área", async () => {
    renderApp("ajustes/nada");
    expect(await screen.findByRole("heading", { name: GOALS_HEADING })).toBeInTheDocument();
    expect(within(pagesOf("Ajustes")).getByRole("link", { name: "Metas por classe" })).toHaveAttribute("aria-current", "page");
  });
});

describe("Atalho da busca de funções", () => {
  it("a barra, de qualquer tela, abre “Tudo” com o foco na busca; Enter abre o primeiro resultado", async () => {
    const { user } = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await user.keyboard("/");
    const search = await screen.findByRole("searchbox", { name: "Buscar função ou termo" });
    await waitFor(() => expect(search).toHaveFocus());
    expect(window.location.hash).toBe("#/tudo");
    await user.keyboard("reserva");
    expect(within(screen.getByRole("region", { name: "Resultado da busca" })).getAllByRole("link")[0]).toHaveTextContent("Reserva de emergência");
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("heading", { level: 1, name: "De quanto é a sua reserva de emergência?" })).toBeInTheDocument();
  });

  it("Ctrl + K também; com a tela já aberta, só leva o foco ao campo", async () => {
    const { user } = renderApp("tudo");
    const search = await screen.findByRole("searchbox", { name: "Buscar função ou termo" });
    expect(search).not.toHaveFocus();
    await user.keyboard("{Control>}k{/Control}");
    expect(search).toHaveFocus();
  });

  it("digitando num campo de texto, a barra é texto e não atalho", async () => {
    const { user } = renderApp("mercado/seguidos");
    const field = await screen.findByRole("combobox", { name: "Seguir um ativo da B3" });
    await user.click(field);
    await user.keyboard("/");
    expect(window.location.hash).toBe("#/mercado/seguidos");
  });

  it("em Aportar, com o foco no valor do aporte (campo só de números), a barra abre a busca", async () => {
    const { user } = renderApp();
    const amount = await screen.findByRole("textbox", { name: "Quanto você vai aportar?" });
    await waitFor(() => expect(amount).toHaveFocus());
    await user.keyboard("/");
    await waitFor(() => expect(window.location.hash).toBe("#/tudo"));
    expect(amount).not.toBeInTheDocument();
  });
});
