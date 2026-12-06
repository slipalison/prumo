import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Objective } from "../../api/objectivesTypes";
import type { AssetClass, PlanItem } from "../../api/types";
import { offending, pageTexts } from "../../test/bannedWords";
import { CANDIDATE_SEEDS, DEFAULT_SETTINGS, assetCriteriaOf, basketMembersOf } from "../../test/basketFake";
import { emptyStudyList, failBasket, onlyPortfolioSeeds, savedBasketSettings, setBasketSeeds } from "../../test/basketHandlers";
import { wireAssetCriteria } from "../../test/basketWire";
import { samplePlan } from "../../test/fixtures";
import { fakeObjectives, sampleIncomeObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { exampleModel, type FakeModel } from "../../test/strategyFake";
import { deadlineHandler, fakeStrategies, withDeadlines } from "../../test/strategyHandlers";

/*
 * A cesta pelos seus critérios nas quatro telas (telas-f2-h): a visão 7 de
 * Estratégias, "Para estudar" no Aportar, a coluna do Rastreador e a seção
 * da Página do ativo. Regras que não podem quebrar: quem está fora leva o
 * aviso fixo e nunca recebe dinheiro; a ordem do Rastreador é a do ticker;
 * nenhuma palavra de conselho. FICTÍCIO.
 */

const OUTSIDE = /^Fora da sua carteira\. Esta nota é só a parte que o dado público responde: \d+ de \d+ perguntas? dos seus critérios\./;

const withBasket = (classes: AssetClass[]): FakeModel => ({
  ...exampleModel(),
  basket: classes.map((c) => basketMembersOf(c, CANDIDATE_SEEDS[c], DEFAULT_SETTINGS)),
});

async function openStrategies(models: FakeModel[] = [withBasket(["br_stocks", "br_reits"])], objectives: Objective[] = [sampleIncomeObjective({ id: "g-1" })], hash = "planejar/estrategias") {
  const strategies = fakeStrategies(models);
  const fake = fakeObjectives(withDeadlines(objectives, models));
  server.use(deadlineHandler(strategies, fake), ...strategies.handlers, ...fake.handlers);
  const rendered = renderApp(hash);
  await screen.findByRole("heading", { name: "Como chegar lá?", level: 1 });
  const section = await screen.findByRole("region", { name: "A cesta, a régua inteira" });
  return { ...rendered, strategies, section };
}

const classPanel = (name: RegExp) => screen.findByRole("region", { name });

describe("Estratégias › A cesta, a régua inteira", () => {
  it("a linha do quadro diz quantos estão fora e leva à visão 7", async () => {
    const { user, section } = await openStrategies();
    const table = await screen.findByRole("table", { name: /lado a lado/ });
    const row = within(table).getByRole("rowheader", { name: /^Cesta pelos seus critérios/ }).closest("tr") as HTMLElement;
    expect(within(row).getByText("Ações Nacionais: 5 · FIIs: 5, em partes iguais")).toBeInTheDocument();
    expect(within(row).getByText(/8 de 10 fora da carteira: o cenário conta com eles; no Aportar, só os 2 da carteira recebem\./)).toBeInTheDocument();
    await user.click(within(row).getByRole("button", { name: /Ver a cesta/ }));
    await waitFor(() => expect(document.activeElement).toBe(section));
  });

  it("cada classe mostra a régua inteira, os motivos e o aviso de quem está fora", async () => {
    const { user } = await openStrategies();
    expect(await screen.findByText("10 membros em 2 classes; 8 estão fora da sua carteira e ficam para estudar.")).toBeInTheDocument();
    const stocks = await classPanel(/^5 de 13 ativos de Ações Nacionais entram na cesta/);
    expect(stocks).toHaveTextContent("Membros: DELT3 · BOVX11 · FORT3 · ITSA4 (na carteira) · ALFA4");
    // Os 4 membros de fora levam o aviso inteiro, cada um com Estudar.
    const notices = within(stocks).getAllByText(OUTSIDE);
    expect(notices).toHaveLength(4);
    const study = within(stocks).getAllByRole("link", { name: "Estudar" });
    expect(study[0]).toHaveAttribute("href", "#/mercado/ativo/DELT3?secao=seus-criterios");
    // O filtro por motivo mostra só os de fora daquele motivo, e volta.
    await user.click(within(stocks).getByRole("button", { name: /1\s*parte calculável negativa/ }));
    expect(within(stocks).getByText(/Mostrando 1 de 13/)).toBeInTheDocument();
    expect(within(stocks).getByRole("rowheader", { name: /^BETA3/ })).toBeInTheDocument();
    await user.click(within(stocks).getByRole("button", { name: "Mostrar todos" }));
    expect(within(stocks).queryByText(/Mostrando 1 de 13/)).toBeNull();
    // Pelo ticker: a ordem alfabética.
    await user.click(within(stocks).getByRole("button", { name: "Pelo ticker" }));
    const symbols = within(stocks)
      .getAllByRole("rowheader")
      .map((h) => h.querySelector(".basket-asset__symbol")?.textContent ?? "");
    expect(symbols).toEqual([...symbols].sort((a, b) => a.localeCompare(b)));
    // A busca acha pelo nome.
    await user.type(within(stocks).getByRole("searchbox", { name: /Achar um ativo/ }), "varejo");
    expect(within(stocks).getAllByRole("rowheader").map((h) => h.textContent)).toEqual([expect.stringMatching(/^BETA3/)]);
  });

  it("mudar a regra refaz a cesta só para ver; guardar grava; valor fora da faixa avisa", async () => {
    const { user } = await openStrategies();
    const size = await screen.findByRole("textbox", { name: "Tamanho da cesta (por classe)" });
    expect(screen.getByText("guardada")).toBeInTheDocument();
    await user.clear(size);
    await user.type(size, "3");
    expect(await screen.findByText(/só para ver/)).toBeInTheDocument();
    expect(await classPanel(/^3 de 13 ativos de Ações Nacionais/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Guardar esta regra" }));
    await waitFor(() => expect(savedBasketSettings().at(-1)).toEqual({ ...DEFAULT_SETTINGS, basket_size: 3 }));
    expect(await screen.findByText("guardada")).toBeInTheDocument();
    await user.clear(size);
    await user.type(size, "12");
    await user.tab();
    expect(await screen.findByRole("alert")).toHaveTextContent("O tamanho vai de 3 a 10.");
  });

  it("trocar as classes pede a régua das novas; a última marcada não desmarca", async () => {
    const { user, strategies } = await openStrategies();
    const rule = await screen.findByRole("group", { name: "Classes" });
    await user.click(within(rule).getByRole("button", { name: /^Ações Nacionais/ }));
    await waitFor(() => expect(strategies.requests.some((r) => r.url.includes("basket="))).toBe(true));
    expect(within(rule).getByRole("button", { name: /^FIIs/ })).toBeDisabled();
    await user.click(within(rule).getByRole("button", { name: /^Ações Internacionais/ }));
    expect(await classPanel(/Ações Internacionais/)).toBeInTheDocument();
  });

  it("estados de borda: cesta vazia, só carteira, SEC desligada e lista de estudo vazia", async () => {
    setBasketSeeds("br_reits", []);
    onlyPortfolioSeeds();
    const { user } = await openStrategies();
    expect(await classPanel(/^Nenhum ativo de FIIs para medir/)).toBeInTheDocument();
    const stocks = await classPanel(/Ações Nacionais/);
    expect(within(stocks).queryAllByText(OUTSIDE)).toHaveLength(0);
    // SEC desligada: os papéis dos EUA ficam fora com o motivo.
    const rule = await screen.findByRole("group", { name: "Classes" });
    setBasketSeeds("intl_stocks", CANDIDATE_SEEDS.intl_stocks.map((s) => (s.origin.startsWith("us_") ? { ...s, reading: "sec_disabled" as const } : s)));
    await user.click(within(rule).getByRole("button", { name: /^Ações Internacionais/ }));
    const intl = await classPanel(/Ações Internacionais/);
    expect(await within(intl).findByText(/A leitura da SEC está desligada neste servidor/)).toBeInTheDocument();
    expect(within(intl).getAllByText("fora: a leitura da SEC está desligada").length).toBeGreaterThan(0);
  });

  it("lista de estudo vazia: o painel diz onde pôr papéis", async () => {
    emptyStudyList();
    const { user } = await openStrategies();
    await user.click(within(await screen.findByRole("group", { name: "Classes" })).getByRole("button", { name: /^Ações Internacionais/ }));
    const intl = await classPanel(/Ações Internacionais/);
    expect(await within(intl).findByText(/Sua lista de estudo dos EUA está vazia/)).toBeInTheDocument();
  });

  it("a régua falha: diz e tenta de novo", async () => {
    failBasket(true);
    const { user } = await openStrategies();
    const retry = await screen.findAllByRole("button", { name: "Tentar de novo" });
    failBasket(false);
    await user.click(retry[0] as HTMLElement);
    expect(await classPanel(/Ações Nacionais/)).toBeInTheDocument();
  });

  it("chega pela âncora da visão e não tem palavra de conselho", async () => {
    const { section } = await openStrategies(undefined, undefined, "planejar/estrategias?secao=estrategias-cesta&objetivo=g-1");
    await screen.findAllByText(OUTSIDE);
    await waitFor(() => expect(document.activeElement).toBe(section));
    expect(offending(pageTexts())).toEqual([]);
  });
});

/* ---------------------------------------------------------------- Aportar */

const plansBodies = () => getDb().requests.filter((r) => r.path === "/api/v1/plans").map((r) => r.body as { strategy?: { kind: string } });

async function calculateBasket() {
  const rendered = renderApp("aportar");
  const { user } = rendered;
  await user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "600000");
  const kinds = screen.getByRole("group", { name: "Como este aporte entra?" });
  await user.click(within(kinds).getByRole("button", { name: "Cesta pelos seus critérios" }));
  await user.click(screen.getByRole("button", { name: /Calcular/ }));
  const result = await screen.findByRole("region", { name: "Resultado do aporte" });
  return { ...rendered, result };
}

describe("Aportar › Cesta pelos seus critérios", () => {
  it("manda a cesta, e quem está fora vai para Para estudar com o aviso, nunca para o plano", async () => {
    const { result } = await calculateBasket();
    await waitFor(() => expect(plansBodies().at(-1)?.strategy?.kind).toBe("basket"));
    expect(await screen.findByText(/A cesta de hoje: /)).toBeInTheDocument();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora da sua carteira: para estudar antes de qualquer aporte\./ });
    const items = within(study).getAllByRole("listitem");
    expect(items.length).toBeGreaterThan(1);
    for (const item of items) {
      expect(within(item).getByText(OUTSIDE)).toBeInTheDocument();
      expect(within(item).getByRole("link", { name: "Estudar" })).toBeInTheDocument();
      // O símbolo de quem está fora não aparece fora de Para estudar (nenhum R$ para ele).
      const symbol = within(item).getByRole("link", { name: /^[A-Z0-9]{4,6}$/ }).textContent ?? "";
      const elsewhere = within(result)
        .queryAllByText(symbol, { exact: true })
        .filter((el) => !study.contains(el));
      expect(elsewhere).toHaveLength(0);
    }
    expect(offending(pageTexts())).toEqual([]);
  });

  it("a parte de uma classe que não compra vai para as outras, com o aviso (caso de 06/12/2026, fictício)", async () => {
    // R$ 1.000 em Ações Nacionais 46,48%, FIIs 7,04% e Ações Internacionais
    // 46,48%: o único membro da carteira em Internacionais (TECX) custa
    // R$ 761,74, mais que os R$ 464,80 da classe, e a parte foi para as outras
    // duas. O servidor manda o aviso; a tela mostra o painel Avisos na cesta.
    const kinds: string[] = [];
    server.use(
      http.post("/api/v1/plans", async ({ request }) => {
        const { amount, strategy } = (await request.json()) as { amount: number; strategy?: { kind: string; classes: unknown[] } };
        kinds.push(strategy?.kind ?? "");
        const base = samplePlan(amount);
        const [itsa, btlg] = base.items as [PlanItem, PlanItem];
        return HttpResponse.json({
          ...base,
          invested: 956.95,
          change: 43.05,
          unallocated: 0,
          items: [
            { ...itsa, quantity: 77, value: 862.4 },
            { ...btlg, quantity: 1, value: 94.55 },
          ],
          notices: [
            {
              code: "basket_part_moved",
              asset_class: "intl_stocks",
              amount: 464.8,
              reason: "price_above_part",
              symbols: ["TECX"],
              unit_price: 761.74,
              to: ["br_stocks", "br_reits"],
            },
          ],
          strategy: { kind: "basket", classes: strategy?.classes ?? [], objective_id: null },
          study: [],
        });
      }),
    );
    const rendered = renderApp("aportar");
    const { user } = rendered;
    await user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "100000");
    await user.click(within(screen.getByRole("group", { name: "Como este aporte entra?" })).getByRole("button", { name: "Cesta pelos seus critérios" }));
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const result = await screen.findByRole("region", { name: "Resultado do aporte" });
    expect(kinds).toEqual(["basket"]);
    expect(within(result).getByRole("heading", { name: "Avisos (1)" })).toBeInTheDocument();
    expect(
      within(result).getByText(
        "Ações Internacionais: a parte de R$ 464,80 não compra nada — TECX custa R$ 761,74, mais que os R$ 464,80 da classe. O valor foi para Ações Nacionais e Fundos Imobiliários, na mesma proporção entre elas.",
      ),
    ).toBeInTheDocument();
    // O troco é o do arredondamento das cotas, não a parte inteira da classe.
    expect(within(result).getByText(/troco de R\$\s43,05/)).toBeInTheDocument();
    expect(within(result).queryByText(/troco de R\$\s4\d\d,/)).toBeNull();
    expect(offending(pageTexts())).toEqual([]);
  });

  it("classe sem membro da cesta na carteira: o aviso diz e a ação é adicionar na classe", async () => {
    server.use(
      http.post("/api/v1/plans", async ({ request }) => {
        const { amount, strategy } = (await request.json()) as { amount: number; strategy?: { classes: unknown[] } };
        return HttpResponse.json({
          ...samplePlan(amount),
          notices: [
            { code: "basket_part_moved", asset_class: "intl_stocks", amount: 464.8, reason: "no_member_in_portfolio", symbols: [], unit_price: null, to: ["br_stocks"] },
          ],
          strategy: { kind: "basket", classes: strategy?.classes ?? [], objective_id: null },
          study: [],
        });
      }),
    );
    const { result, user } = await calculateBasket();
    expect(within(result).getByText(/^Ações Internacionais: a parte de R\$\s464,80 não compra nada — nenhum membro da cesta está na sua carteira\. O valor foi para Ações Nacionais\.$/)).toBeInTheDocument();
    await user.click(within(result).getByRole("button", { name: /Adicionar em Ações EUA/ }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("só ativos da carteira: Para estudar diz que não há nada para estudar", async () => {
    onlyPortfolioSeeds();
    await calculateBasket();
    expect(await screen.findByText(/nada para estudar neste aporte\./)).toBeInTheDocument();
  });

  it("Adicionar à carteira abre o cadastro com o ticker", async () => {
    const { user } = await calculateBasket();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora/ });
    const [first] = within(study).getAllByRole("listitem");
    const symbol = within(first as HTMLElement).getByRole("link", { name: /^[A-Z0-9]{4,6}$/ }).textContent ?? "";
    await user.click(within(first as HTMLElement).getByRole("button", { name: "Adicionar à carteira" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByDisplayValue(symbol)).toBeInTheDocument();
  });

  it("a célula da régua abre a folha De onde vem, e o cadastro sai dela", async () => {
    const { user } = await calculateBasket();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora/ });
    const [first] = within(study).getAllByRole("listitem");
    const symbol = within(first as HTMLElement).getByRole("link", { name: /^[A-Z0-9]{4,6}$/ }).textContent ?? "";
    await user.click(within(first as HTMLElement).getByRole("button", { name: new RegExp(symbol) }));
    const sheet = await screen.findByRole("dialog", { name: new RegExp(`${symbol}: o que o dado público responde`) });
    expect(await within(sheet).findByText(OUTSIDE)).toBeInTheDocument();
    await user.click(within(sheet).getByRole("button", { name: "Adicionar à carteira" }));
    expect(await screen.findByDisplayValue(symbol)).toBeInTheDocument();
  });
});

/* ------------------------------------------------------------- Rastreador */

describe("Rastreador › Seus critérios", () => {
  it("a coluna aparece no fim, ordenar por ela não muda o título, e a folha mostra a evidência", async () => {
    const { user } = renderApp("mercado");
    const table = await screen.findByRole("table", { name: /Rastreador de/ });
    expect(screen.getByRole("heading", { name: "8 ações negociadas nos últimos pregões" })).toBeInTheDocument();
    const headers = within(table).getAllByRole("columnheader");
    expect(headers.at(-1)).toHaveTextContent(/Seus critérios/);
    expect(screen.getByText(/É informação para estudar, não recomendação/)).toBeInTheDocument();
    await user.click(within(headers.at(-1) as HTMLElement).getByRole("button", { name: "Ordenar por Seus critérios (aderência)" }));
    await waitFor(() => expect(getDb().requests.some((r) => r.path === "/api/v1/market/screen" && JSON.stringify(r.body).includes('"criteria"'))).toBe(true));
    expect(screen.getByRole("heading", { name: "8 ações negociadas nos últimos pregões" })).toBeInTheDocument();
    // A folha "De onde vem" pelo botão da célula.
    const alfa = screen.getByRole("row", { name: /ALFA4/ });
    await user.click(within(alfa).getByRole("button", { name: /ALFA4/ }));
    const sheet = await screen.findByRole("dialog", { name: /ALFA4: o que o dado público responde/ });
    expect(await within(sheet).findByText(OUTSIDE)).toBeInTheDocument();
    expect(within(sheet).getByRole("link", { name: "Abrir a página do ativo" })).toHaveAttribute("href", expect.stringMatching(/^#\/mercado\/ativo\/ALFA4/));
    expect(offending(pageTexts())).toEqual([]);
  });

  it("filtra pela aderência e cobertura mínimas", async () => {
    const { user } = renderApp("mercado");
    await screen.findByRole("table", { name: /Rastreador de/ });
    await user.type(screen.getByRole("textbox", { name: "Aderência mínima (%)" }), "80");
    await waitFor(() => expect(getDb().requests.some((r) => r.path === "/api/v1/market/screen" && JSON.stringify(r.body).includes("adherence_min"))).toBe(true));
  });
});

/* ------------------------------------------------------- Página do ativo */

describe("Página do ativo › Seus critérios", () => {
  it("B3 de fora: a contagem, o aviso, a evidência e o intervalo da nota completa", async () => {
    renderApp("mercado/ativo/FAKE11");
    const section = await screen.findByRole("region", { name: /Seus critérios/ });
    expect(await within(section).findByText("O dado público responde 6 das suas 7 perguntas ligadas de FII: 6 sim e 0 não.")).toBeInTheDocument();
    expect(within(section).getByText(OUTSIDE)).toBeInTheDocument();
    expect(within(section).getByText(/Nota completa possível: de −6 a \+18\. Faltam 12 perguntas que só você responde\./)).toBeInTheDocument();
    expect(within(section).getByRole("button", { name: "Adicionar à carteira" })).toBeInTheDocument();
    expect(offending(pageTexts())).toEqual([]);
  });

  it("B3 da carteira: a nota é a sua, e o caminho para a aba Nota", async () => {
    const [seed] = CANDIDATE_SEEDS.br_reits.filter((s) => s.symbol === "FAKE11");
    if (!seed) throw new Error("semente FAKE11");
    const inside = { ...seed, inPortfolio: { asset_id: "a-fake", full_score: 11, answered: 18 } };
    server.use(http.get("/api/v1/market/assets/FAKE11/criteria", () => HttpResponse.json(wireAssetCriteria(assetCriteriaOf(inside), "br_reits"))));
    renderApp("mercado/ativo/FAKE11");
    const section = await screen.findByRole("region", { name: /Seus critérios/ });
    expect(await within(section).findByText(/Na sua carteira, a nota completa é \+11, com as suas respostas\./)).toBeInTheDocument();
    expect(within(section).queryByText(OUTSIDE)).toBeNull();
    expect(within(section).getByRole("link", { name: "Abrir na aba Nota" })).toBeInTheDocument();
  });

  it("ETF da B3 de ouro: diz que não cabe em classe nenhuma e fica fora da cesta", async () => {
    const [seed] = CANDIDATE_SEEDS.br_reits.filter((s) => s.symbol === "FAKE11");
    if (!seed) throw new Error("semente FAKE11");
    // O papel da página falsa, com a ficha que o servidor manda para um ETF de ouro.
    const gold = { ...assetCriteriaOf(seed), off_class: "precious_metal" as const };
    server.use(http.get("/api/v1/market/assets/FAKE11/criteria", () => HttpResponse.json(wireAssetCriteria(gold, "br_stocks"))));
    renderApp("mercado/ativo/FAKE11");
    const section = await screen.findByRole("region", { name: /Seus critérios/ });
    expect(
      await within(section).findByText(
        "ETF de ouro ou prata: não é ação, FII, renda fixa nem cripto, e o Prumo não tem classe para ele. Fica fora da cesta e da régua das classes; a parte calculável abaixo é pela régua de ETF.",
      ),
    ).toBeInTheDocument();
    expect(within(section).getByText(OUTSIDE)).toBeInTheDocument();
    expect(offending(pageTexts())).toEqual([]);
  });

  it("EUA sem questionário ligado: diz que não há parte calculável", async () => {
    renderApp("mercado/ativo/XMPL");
    const section = await screen.findByRole("region", { name: /Seus critérios/ });
    expect(await within(section).findByText(/^Nenhuma pergunta sua ligada a uma regra automática/)).toBeInTheDocument();
    expect(within(section).getByText(OUTSIDE)).toBeInTheDocument();
  });

  it("a régua falha: diz e tenta de novo", async () => {
    failBasket(true);
    const { user } = renderApp("mercado/ativo/FAKE11");
    const section = await screen.findByRole("region", { name: /Seus critérios/ });
    const retry = await within(section).findByRole("button", { name: "Tentar de novo" });
    failBasket(false);
    await user.click(retry);
    expect(await within(section).findByText(/O dado público responde 6/)).toBeInTheDocument();
  });

  it("Estudar chega na seção e põe o foco nela", async () => {
    renderApp("mercado/ativo/FAKE11?secao=seus-criterios");
    const section = await screen.findByRole("region", { name: /Seus critérios/ });
    await within(section).findByText(/O dado público responde 6/);
    await waitFor(() => expect(document.activeElement).toBe(section));
  });
});
