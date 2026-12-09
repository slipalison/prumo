import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Objective } from "../../api/objectivesTypes";
import type { AssetClass } from "../../api/types";
import { offending, pageTexts } from "../../test/bannedWords";
import { CANDIDATE_SEEDS, DEFAULT_SETTINGS, basketMembersOf, type CandidateSeed } from "../../test/basketFake";
import { emptyStudyList, failBasket, rulerQueries, savedBasketSettings, setBasketSeeds } from "../../test/basketHandlers";
import { fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { exampleModel, type FakeModel } from "../../test/strategyFake";
import { deadlineHandler, fakeStrategies, withDeadlines } from "../../test/strategyHandlers";
import { INCOME_LIST_LINE } from "./rulerStory";

/*
 * Planejar › Cesta (brief de 2026-12-09): a régua que saiu de Estratégias,
 * com filtros, contagens e páginas de 50. Cada decisão do dono tem um teste
 * que quebra sem ela: "Sem nenhum Não" ligado por padrão sem esconder membro
 * nem ativo da carteira (decisão 2); no objetivo de renda, só quem paga
 * provento, com "Ver todos" a um toque (decisão 3). FICTÍCIO: o objetivo
 * `g-1` é de renda no banco falso da cesta; `o-1`, de patrimônio.
 */

const withBasket = (model: FakeModel, classes: AssetClass[]): FakeModel => ({
  ...model,
  basket: classes.map((c) => basketMembersOf(c, CANDIDATE_SEEDS[c], DEFAULT_SETTINGS, model.objective.kind === "monthly_income")),
});

const incomeModel = () => withBasket(exampleModel({ id: "g-1" }), ["br_stocks", "br_reits"]);
const worthModel = () => withBasket(exampleModel({ id: "o-1", kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400 }), ["br_stocks", "br_reits"]);
const incomeGoal = () => sampleIncomeObjective({ id: "g-1" });
const worthGoal = () => sampleObjective({ id: "o-1" });

async function openBasket(hash = "planejar/cesta?objetivo=g-1", objectives: Objective[] = [incomeGoal(), worthGoal()], models: FakeModel[] = [incomeModel(), worthModel()]) {
  const strategies = fakeStrategies(models);
  const fake = fakeObjectives(withDeadlines(objectives, models));
  server.use(deadlineHandler(strategies, fake), ...strategies.handlers, ...fake.handlers);
  const rendered = renderApp(hash);
  await screen.findByRole("heading", { name: "Que ativos passam nos seus critérios?", level: 1 });
  const ruler = await screen.findByRole("region", { name: "A régua inteira" });
  await within(ruler).findByRole("table");
  return { ...rendered, strategies, ruler };
}

/** Os tickers da tabela da régua, na ordem. */
function tickers(ruler: HTMLElement): string[] {
  return within(ruler)
    .getAllByRole("rowheader")
    .map((h) => h.querySelector(".ruler-asset__symbol")?.textContent ?? "");
}

const chip = (ruler: HTMLElement, name: RegExp) => within(within(ruler).getByRole("group", { name: "Mostrar" })).getByRole("button", { name });
const lastQuery = () => new URLSearchParams(rulerQueries().at(-1) ?? "");

/** Ações fictícias sem nenhum Não, para passar de uma página (50). */
function manySeeds(count: number): CandidateSeed[] {
  const [template] = CANDIDATE_SEEDS.br_stocks.filter((s) => s.symbol === "DELT3");
  if (!template) throw new Error("sem a semente DELT3");
  return Array.from({ length: count }, (_, i) => {
    const n = String(i + 10);
    return { ...template, symbol: `Q${n}X3`, name: `EMPRESA FICTÍCIA ${n}`, issuer: `Q${n}X`, segment: `Subsetor ${n}`, liquidity: 50_000_000 + i };
  });
}

describe("Planejar › Cesta", () => {
  it("tem nome e descrição na navegação, depois de Estratégias", async () => {
    await openBasket();
    const pages = screen.getByRole("navigation", { name: "Páginas de Planejar" });
    const links = within(pages).getAllByRole("link").map((link) => link.textContent);
    expect(links.slice(0, 3)).toEqual(["Objetivos", "Estratégias", "Cesta"]);
    expect(within(pages).getByRole("link", { name: "Cesta" })).toHaveAttribute("aria-current", "page");
    expect(document.title).toBe("Cesta · Planejar · Prumo");
  });

  it("decisão 2: abre em Sem nenhum Não, e o membro com um Não continua à vista, marcado", async () => {
    const { ruler } = await openBasket("planejar/cesta?objetivo=o-1");
    expect(chip(ruler, /^Sem nenhum Não/)).toHaveAttribute("aria-pressed", "true");
    expect(lastQuery().get("answers")).toBe("without_no");
    const rows = tickers(ruler);
    // FORT3 é membro com 1 Não; ITSA4 está na carteira com 1 Não: os dois ficam, com a marca.
    expect(rows).toEqual(expect.arrayContaining(["FORT3", "ITSA4", "DELT3"]));
    const fort = within(ruler).getByRole("rowheader", { name: /^FORT3/ });
    expect(fort).toHaveTextContent("tem 1 Não");
    // ALFA3 tem 1 Não e não é membro nem da carteira: fica fora, contado.
    expect(rows).not.toContain("ALFA3");
    expect(within(ruler).getByText(/com algum Não ficaram fora/)).toBeInTheDocument();
    expect(within(ruler).getByText("Membros da cesta e ativos da sua carteira aparecem sempre, mesmo com algum Não, marcados.")).toBeInTheDocument();
    // Nunca "nota negativa": um Não vale −1 e não deixa a nota negativa sozinho.
    expect(document.body).not.toHaveTextContent(/nota negativa/i);
  });

  it("Ver todos mostra a classe inteira e diz como voltar; a escolha fica lembrada", async () => {
    const { user, ruler, unmount } = await openBasket("planejar/cesta?objetivo=o-1");
    const before = tickers(ruler).length;
    await user.click(within(ruler).getByRole("button", { name: /^Ver todos os 13$/ }));
    await waitFor(() => expect(within(ruler).getByText(/^Mostrando os 13/)).toBeInTheDocument());
    expect(tickers(ruler).length).toBeGreaterThan(before);
    expect(tickers(ruler)).toContain("ALFA3");
    expect(lastQuery().get("answers")).toBeNull();
    expect(chip(ruler, /^Sem nenhum Não/)).toHaveAttribute("aria-pressed", "false");
    unmount();
    // Lembrada (useViewChoice): ao voltar, o filtro segue desligado.
    const again = await openBasket("planejar/cesta?objetivo=o-1");
    expect(chip(again.ruler, /^Sem nenhum Não/)).toHaveAttribute("aria-pressed", "false");
    await again.user.click(within(again.ruler).getByRole("button", { name: "Voltar ao padrão" }));
    await waitFor(() => expect(chip(again.ruler, /^Sem nenhum Não/)).toHaveAttribute("aria-pressed", "true"));
  });

  it("decisão 3: no objetivo de renda, só quem paga provento, com a linha que diz e Ver todos a um toque", async () => {
    const { user, ruler } = await openBasket("planejar/cesta?objetivo=g-1");
    expect(chip(ruler, /^Pagam proventos/)).toHaveAttribute("aria-pressed", "true");
    expect(within(ruler).getByText(INCOME_LIST_LINE)).toBeInTheDocument();
    expect(lastQuery().get("payer")).toBe("paying");
    // BOVX11 nunca pagou e RECU3 parou: fora da lista, contados na frase.
    expect(tickers(ruler)).not.toContain("BOVX11");
    expect(within(ruler).getByText(/não pagam proventos e .* com algum Não ficaram fora/)).toBeInTheDocument();
    await user.click(within(ruler).getByRole("button", { name: /^Ver todos os 13$/ }));
    await waitFor(() => expect(tickers(ruler)).toContain("BOVX11"));
    // Mostrado, quem não paga leva a marca, com o motivo para o leitor de tela.
    expect(within(ruler).getByRole("rowheader", { name: /^BOVX11/ })).toHaveTextContent("não paga: Nunca pagou proventos");
  });

  it("no patrimônio, Pagam proventos fica disponível e desligado, e quem não paga é marcado", async () => {
    const { ruler } = await openBasket("planejar/cesta?objetivo=o-1");
    expect(chip(ruler, /^Pagam proventos/)).toHaveAttribute("aria-pressed", "false");
    expect(within(ruler).queryByText(INCOME_LIST_LINE)).toBeNull();
    expect(lastQuery().get("payer")).toBeNull();
    // BOVX11 é membro no patrimônio: aparece, com "não paga".
    expect(within(ruler).getByRole("rowheader", { name: /^BOVX11/ })).toHaveTextContent("não paga");
  });

  it("pagina de 50 em 50, com o intervalo nomeado", async () => {
    setBasketSeeds("br_stocks", [...CANDIDATE_SEEDS.br_stocks, ...manySeeds(60)]);
    const { user, ruler } = await openBasket("planejar/cesta?objetivo=o-1");
    const pager = within(ruler).getByRole("navigation", { name: "Páginas da régua" });
    expect(tickers(ruler)).toHaveLength(50);
    expect(pager).toHaveTextContent(/^1–50 de \d+/);
    expect(within(pager).getByRole("button", { name: "Anterior" })).toBeDisabled();
    expect(lastQuery().get("page_size")).toBe("50");
    await user.click(within(pager).getByRole("button", { name: "Próxima" }));
    await waitFor(() => expect(lastQuery().get("page")).toBe("2"));
    expect(await within(ruler).findByText(/^51–\d+ de \d+/)).toBeInTheDocument();
    // Trocar um filtro volta à primeira página.
    await user.click(chip(ruler, /^Na carteira/));
    await waitFor(() => expect(lastQuery().get("holding")).toBe("in"));
    expect(lastQuery().get("page")).toBe("1");
  });

  it("busca por nome em toda a classe, e o motivo filtra com ou sem Não", async () => {
    const { user, ruler } = await openBasket("planejar/cesta?objetivo=o-1");
    await user.type(within(ruler).getByRole("searchbox", { name: /Achar um ativo/ }), "varejo");
    await waitFor(() => expect(tickers(ruler)).toEqual(["BETA3"]));
    expect(ruler.querySelector(".ruler-status-line")).toHaveTextContent(/^1 resultado para "varejo" em todos os 13/);
    await user.click(within(ruler).getByRole("button", { name: "Limpar busca" }));
    await waitFor(() => expect(tickers(ruler).length).toBeGreaterThan(1));
    const reasons = within(ruler).getByRole("list", { name: "Fora da cesta, por motivo:" });
    await user.click(within(reasons).getByRole("button", { name: /parte calculável negativa/ }));
    await waitFor(() => expect(lastQuery().get("reason")).toBe("negative_calculable_score"));
    expect(lastQuery().get("answers")).toBeNull();
    expect(tickers(ruler)).toEqual(["BETA3"]);
  });

  it("o aviso de estudar vai uma vez, e cada linha de fora tem Estudar", async () => {
    const { ruler } = await openBasket("planejar/cesta?objetivo=o-1");
    expect(within(ruler).getAllByText(/^Nesta tabela, quem está fora da sua carteira/)).toHaveLength(1);
    expect(within(ruler).getByRole("link", { name: "Estudar DELT3" })).toHaveAttribute("href", "#/mercado/ativo/DELT3?secao=seus-criterios");
    expect(within(ruler).getAllByRole("link", { name: "Abrir na aba Nota" })[0]).toHaveAttribute("href", "#/carteira?ativo=ITSA4&aba=nota");
  });

  it("o seletor de classe conta quantos passam em cada uma e troca a régua", async () => {
    const { user, ruler } = await openBasket("planejar/cesta?objetivo=o-1");
    const classes = within(ruler).getByRole("group", { name: "Classe da régua" });
    const reits = within(classes).getByRole("button", { name: /^FIIs \d+ de \d+$/ });
    await user.click(reits);
    await waitFor(() => expect(reits).toHaveAttribute("aria-pressed", "true"));
    expect(await within(ruler).findByText(/de \d+ FIIs entram na cesta/)).toBeInTheDocument();
    expect(tickers(ruler)).toContain("HGLG11");
  });

  it("mudar a regra refaz a cesta só para ver; guardar grava; trocar classes vai para o endereço", async () => {
    const { user, strategies } = await openBasket("planejar/cesta?objetivo=o-1");
    const size = await screen.findByRole("textbox", { name: "Tamanho da cesta (por classe)" });
    await user.clear(size);
    await user.type(size, "3");
    expect(await screen.findByText(/só para ver/)).toBeInTheDocument();
    await waitFor(() => expect(rulerQueries().some((q) => q.includes("basket_size=3"))).toBe(true));
    await user.click(screen.getByRole("button", { name: "Guardar esta regra" }));
    await waitFor(() => expect(savedBasketSettings().at(-1)).toEqual({ ...DEFAULT_SETTINGS, basket_size: 3 }));
    const rule = screen.getByRole("group", { name: "Classes" });
    await user.click(within(rule).getByRole("button", { name: /^Ações Internacionais/ }));
    await waitFor(() => expect(strategies.requests.some((r) => r.url.includes("basket="))).toBe(true));
    expect(window.location.hash).toMatch(/^#\/planejar\/cesta\?objetivo=o-1&cesta=br_stocks%3A\d+(\.\d+)?%2Cbr_reits/);
    // O caminho de volta leva objetivo e classes.
    expect(screen.getByRole("link", { name: "Ver os caminhos deste objetivo" }).getAttribute("href")).toMatch(/^#\/planejar\/estrategias\?objetivo=o-1&cesta=/);
  });

  it("os membros por classe e o resumo do topo", async () => {
    await openBasket("planejar/cesta?objetivo=g-1");
    const members = await screen.findByRole("region", { name: "Membros da cesta" });
    expect(await within(members).findByText("DELT3 · FORT3 · ITSA4 (na carteira) · ALFA4 · GAMA11")).toBeInTheDocument();
    expect(screen.getByText(/^10 membros em 2 classes; .* A régua mediu \d+ ativos\.$/)).toBeInTheDocument();
  });

  it("lista de estudo dos EUA vazia: a régua diz onde pôr papéis", async () => {
    emptyStudyList();
    const objective = sampleObjective({ id: "o-1" });
    const model = withBasket(exampleModel({ id: "o-1", kind: "net_worth", income_mode: null, target: 1_000_000 }), ["intl_stocks"]);
    const { ruler } = await openBasket("planejar/cesta?objetivo=o-1", [objective], [model]);
    expect(await within(ruler).findByText(/Sua lista de estudo dos EUA está vazia/)).toBeInTheDocument();
  });

  it("a régua falha: diz e tenta de novo", async () => {
    failBasket(true);
    const strategies = fakeStrategies([worthModel()]);
    const fake = fakeObjectives(withDeadlines([worthGoal()], [worthModel()]));
    server.use(...strategies.handlers, ...fake.handlers);
    const { user } = renderApp("planejar/cesta?objetivo=o-1");
    const ruler = await screen.findByRole("region", { name: "A régua inteira" });
    const retry = await within(ruler).findByRole("button", { name: "Tentar de novo" });
    failBasket(false);
    await user.click(retry);
    expect(await within(ruler).findByRole("table")).toBeInTheDocument();
  });

  it("sem objetivo em andamento: diz e leva a Objetivos", async () => {
    const fake = fakeObjectives([]);
    server.use(...fake.handlers);
    renderApp("planejar/cesta");
    expect(await screen.findByRole("heading", { name: "Nenhum objetivo em andamento" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Criar um objetivo/ })).toBeInTheDocument();
  });

  it("o endereço antigo da cesta em Estratégias leva para a página nova", async () => {
    await openBasket("planejar/estrategias?secao=estrategias-cesta&objetivo=o-1");
    expect(window.location.hash).toBe("#/planejar/cesta?objetivo=o-1");
  });

  it("nenhuma palavra de conselho", async () => {
    await openBasket("planejar/cesta?objetivo=g-1");
    expect(offending(pageTexts())).toEqual([]);
  });
});
