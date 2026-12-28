import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Transaction } from "../../api/ledgerTypes";
import type { Contribution } from "../../api/types";
import { PORTFOLIO_STORAGE_KEY } from "../../app/portfolioScope";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { contributionRequests, objectiveReference, setContributionsContext } from "../../test/contributionsHandlers";
import { fakeObjectives, sampleIncomeObjective } from "../../test/objectivesHandlers";
import { renderApp, renderScopedApp } from "../../test/render";
import { FIRST_PORTFOLIO_ID, SECOND_PORTFOLIO_ID, useTwoPortfolios } from "../../test/scope";
import { getDb, resetDb, server } from "../../test/server";

/*
 * Carteira › Aportes: a resposta, os filtros no endereço, a lista do servidor
 * (ordem e páginas), os estados e o "Lançar compra". FICTÍCIO: o livro sai dos
 * ativos de exemplo dos fixtures (KNRI11, HGLG11, ITSA4).
 */

/** A ordem da lista Por aporte, lembrada no aparelho. */
const STORAGE_ID = "prumo.sort.v1.aportes.por-aporte";

/** Qualquer R$ seguido de dígito é valor vazando. */
const MONEY = /R\$\s*\d/;

const ASSET = {
  KNRI11: { asset_id: "a-knri", asset_class: "br_reits", display_name: "Kinea Renda Imobiliária" },
  HGLG11: { asset_id: "a-hglg", asset_class: "br_reits", display_name: "Pátria Log" },
  ITSA4: { asset_id: "a-itsa", asset_class: "br_stocks", display_name: "Itaúsa" },
} as const;

type Symbol = keyof typeof ASSET;

let next = 0;

function entry(symbol: Symbol, kind: Transaction["kind"], trade_date: string, quantity: number, unit_price: number | null, extra: Partial<Transaction> = {}): Transaction {
  next += 1;
  return {
    id: `t-${next}`,
    symbol,
    ...ASSET[symbol],
    kind,
    trade_date,
    quantity,
    unit_price,
    fees: 0,
    currency: "BRL",
    fx_rate: null,
    source: "b3_import",
    external_ref: null,
    contribution_id: null,
    created_at: `${trade_date}T12:00:00Z`,
    ...extra,
  };
}

/** Uma compra do título sem símbolo dos fixtures (renda fixa por valor: a quantidade é o valor). */
function byValue(trade_date: string, amount: number): Transaction {
  next += 1;
  return {
    id: `t-${next}`,
    asset_id: "a-ipca",
    asset_class: "fixed_income",
    symbol: null,
    display_name: "Tesouro IPCA+ 2035",
    kind: "buy",
    trade_date,
    quantity: amount,
    unit_price: 1,
    fees: 0,
    currency: "BRL",
    fx_rate: null,
    source: "manual",
    external_ref: null,
    contribution_id: null,
    created_at: `${trade_date}T12:00:00Z`,
  };
}

/**
 * O livro do exemplo, em 12 meses até 25/11/2026: três aportes (fev, mai, set),
 * um deles com venda no dia, uma retirada sozinha e um saldo inicial à parte.
 */
function sampleBook(): Transaction[] {
  return [
    entry("ITSA4", "opening", "2025-06-10", 500, 10, { source: "migration" }),
    entry("KNRI11", "buy", "2026-02-10", 10, 150, { fees: 0.5 }),
    entry("HGLG11", "buy", "2026-02-10", 5, 160),
    entry("KNRI11", "buy", "2026-05-12", 4, 150, { source: "manual" }),
    entry("ITSA4", "sell", "2026-05-12", 100, 10, { source: "manual" }),
    entry("HGLG11", "buy", "2026-09-08", 10, 160, { source: "plan", contribution_id: "c-new" }),
    entry("KNRI11", "sell", "2026-10-01", 2, 155),
  ];
}

async function openPage(path = "carteira/aportes") {
  const rendered = renderApp(path);
  await screen.findByRole("heading", { level: 1, name: "Quanto você tem aportado?" });
  return rendered;
}

const list = () => screen.findByRole("list", { name: "Aportes" });
const days = async () => within(await list()).getAllByRole("listitem").filter((li) => li.classList.contains("contrib-day"));
const lastRequest = (path: string) => contributionRequests.filter((u) => u.pathname.endsWith(path)).at(-1);

describe("Carteira › Aportes: a resposta e a lista", () => {
  it("a resposta diz o total, a contagem, os meses e a média; a lista separa aporte de retirada", async () => {
    resetDb({ transactions: sampleBook() });
    await openPage();
    await waitFor(() =>
      expect(screen.getByText(/Em 12 meses, você aportou/).closest("p")).toHaveTextContent(
        /^Em 12 meses, você aportou R\$\s4,5 mil em 3 aportes, em 3 dos 12 meses: R\$\s1\.500,17 por aporte, em média\.$/,
      ),
    );
    const region = screen.getByRole("region", { name: "Todos os aportes" });
    await waitFor(() => expect(region).toHaveTextContent("3 aportes e 1 retirada, de 01/12/2025 a 25/11/2026. Ordenada por Data, mais recente primeiro."));
    const blocks = await days();
    expect(blocks).toHaveLength(4);
    // A venda do mesmo dia fica no aporte, com a marca e o líquido.
    const may = blocks.find((b) => b.textContent?.includes("12/05/2026")) as HTMLElement;
    expect(within(may).getByText("com venda no dia")).toBeInTheDocument();
    // O saldo inicial fica fora da lista até a pessoa pedir.
    expect(region).not.toHaveTextContent("10/06/2025");
  });

  it("a frase da lista conta os blocos pelo que são com qualquer recorte: tipo desligado, saldo inicial ligado, filtro de classe", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage();
    const region = await screen.findByRole("region", { name: "Todos os aportes" });
    await waitFor(() => expect(region).toHaveTextContent("3 aportes e 1 retirada, de 01/12/2025"));
    // Sem as compras: a troca de 12/05 continua um aporte (só a venda à vista), e 01/10 uma retirada.
    await user.click(within(region).getByRole("button", { name: /^Compras/ }));
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("kinds")).toBe("withdrawal,amortization"));
    await waitFor(() => expect(region).toHaveTextContent("1 aporte e 1 retirada, de 01/12/2025"));
    await user.click(within(region).getByRole("button", { name: /^Compras/ }));
    // Com o saldo inicial à vista (Datas desde ele), ele entra na conta.
    await user.click(await screen.findByRole("button", { name: "Mostrar na lista, desde 10/06/2025" }));
    await waitFor(() => expect(region).toHaveTextContent("3 aportes, 1 retirada e 1 saldo inicial, de 10/06/2025"));
    // Com um filtro da página (a origem Manual: a troca de 12/05 e o saldo da migração), a frase segue a lista.
    const filters = screen.getByRole("region", { name: "Filtros dos aportes" });
    await user.click(within(filters).getByRole("button", { name: /^Manual/ }));
    await waitFor(() => expect(region).toHaveTextContent("1 aporte e 1 saldo inicial, de 10/06/2025"));
    expect(region).not.toHaveTextContent("dias com lançamento");
  });

  it("'Mostrar na lista' do saldo inicial liga o Saldo inicial; de antes do período, abre Datas desde ele", async () => {
    resetDb({ transactions: sampleBook() });
    // O saldo inicial do exemplo é de jun/2025, antes dos 12 meses (e antes da primeira compra).
    const { user } = await openPage();
    await user.click(await screen.findByRole("button", { name: "Mostrar na lista, desde 10/06/2025" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=custom&de=2025-06-10&ate=2026-11-25"));
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("include")).toBe("opening"));
    const region = screen.getByRole("region", { name: "Todos os aportes" });
    expect(within(region).getByRole("button", { name: /^Saldo inicial/ })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(region).toHaveTextContent("10/06/2025"));
  });

  it("Por lançamento: uma linha por lançamento, do servidor", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage();
    await list();
    await user.click(screen.getByRole("button", { name: "Por lançamento" }));
    const table = await screen.findByRole("table", { name: /Todos os lançamentos do recorte/ });
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(1 + 6));
    expect(lastRequest("/contributions/entries")).toBeDefined();
    // O nome abre a folha do ativo, igual em "Por aporte": o livro mora lá.
    const names = within(table).getAllByRole("link", { name: /: abrir a folha do ativo$/ });
    expect(names).toHaveLength(6);
    expect(within(table).getAllByRole("link", { name: "KNRI11: abrir a folha do ativo" })[0]).toHaveAttribute("href", "#/carteira?ativo=KNRI11");
  });

  it("o caminho do Aportar: o caminho, a distância e o objetivo; o de antes diz que não tem", async () => {
    const base = { amount: 1600, cash_used: 0, invested: 1600, items: [] };
    const directed = {
      ...base,
      id: "c-new",
      created_at: "2026-09-08T12:00:00Z",
      strategy: {
        kind: "directed",
        classes: [{ asset_class: "br_reits", share: 100 }],
        objective_id: "g-1",
        goal_distance_before: 5,
        goal_distance_after: 4.41,
        objective_before: 390.83,
        objective_after: 402.83,
      },
    } as unknown as Contribution;
    const old = { ...base, id: "c-old", created_at: "2026-03-01T12:00:00Z" } as Contribution;
    resetDb({ contributions: [directed, old], transactions: [...sampleBook(), entry("KNRI11", "buy", "2026-03-02", 3, 150, { source: "plan", contribution_id: "c-old" })] });
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers);
    await openPage();
    const region = await screen.findByRole("region", { name: "Todos os aportes" });
    expect(
      await within(region).findByText(/^Pelo Aportar: direcionado a FIIs · Renda mensal \(média\) · distância 5,00 → 4,41 p\.p\. · renda R\$\s390,83 → R\$\s402,83$/),
    ).toBeInTheDocument();
    expect(within(region).getByText("Pelo Aportar: sem caminho registrado")).toBeInTheDocument();
  });
});

describe("Carteira › Aportes: os filtros moram no endereço", () => {
  it("escolher o ativo filtra, escreve no endereço e conta; Limpar volta ao período", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage("carteira/aportes?periodo=2y");
    const filters = screen.getByRole("region", { name: "Filtros dos aportes" });
    await user.selectOptions(await within(filters).findByRole("combobox", { name: "Ativo" }), "KNRI11");
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=2y&ativo=KNRI11"));
    await waitFor(() => expect(lastRequest("/contributions/overview")?.searchParams.get("symbol")).toBe("KNRI11"));
    expect(lastRequest("/contributions/overview")?.searchParams.get("period")).toBe("2y");
    await waitFor(() => expect(within(filters).getByText(/^2 de 3 aportes com esses filtros$/)).toBeInTheDocument());

    await user.click(within(filters).getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=2y"));
    expect(within(filters).queryByRole("button", { name: "Limpar filtros" })).toBeNull();
  });

  it("o ativo sem símbolo (renda fixa por valor) é clicável em Para onde foi e filtra a página pelo id", async () => {
    resetDb({ transactions: [...sampleBook(), byValue("2026-03-16", 1_000), byValue("2026-07-14", 500)] });
    const { user } = await openPage();
    const panel = (await screen.findByRole("table", { name: /O que cada classe recebeu/ })).closest(".contrib-dest") as HTMLElement;
    await user.click(within(panel).getByRole("button", { name: "Ativo" }));
    const pick = await within(panel).findByRole("button", { name: "Tesouro IPCA+ 2035" });
    expect(pick).toHaveAttribute("aria-pressed", "false");
    await user.click(pick);
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?ativo_id=a-ipca"));
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("asset_id")).toBe("a-ipca"));
    expect(lastRequest("/contributions/overview")?.searchParams.get("asset_id")).toBe("a-ipca");
    await waitFor(() => expect(within(panel).getByRole("button", { name: "Tesouro IPCA+ 2035" })).toHaveAttribute("aria-pressed", "true"));
    // O campo Ativo mostra o escolhido, e a resposta diz o nome dele.
    const filters = screen.getByRole("region", { name: "Filtros dos aportes" });
    expect(within(filters).getByRole("combobox", { name: "Ativo" })).toHaveDisplayValue("Tesouro IPCA+ 2035");
    await waitFor(() => expect(screen.getByText(/Em 12 meses, você aportou/).closest("p")).toHaveTextContent(/em Tesouro IPCA\+ 2035 em 2 aportes/));
    const region = screen.getByRole("region", { name: "Todos os aportes" });
    await waitFor(() => expect(region).toHaveTextContent("2 aportes, de 01/12/2025"));
    // Tocar de novo desliga.
    await user.click(within(panel).getByRole("button", { name: "Tesouro IPCA+ 2035" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes"));
  });

  it("o endereço guarda o ativo por id (o 'Ver nos aportes' da folha de um ativo sem símbolo)", async () => {
    resetDb({ transactions: [...sampleBook(), byValue("2026-03-16", 1_000)] });
    await openPage("carteira/aportes?periodo=all&ativo_id=a-ipca");
    await waitFor(() => expect(lastRequest("/contributions/overview")?.searchParams.get("asset_id")).toBe("a-ipca"));
    const filters = screen.getByRole("region", { name: "Filtros dos aportes" });
    await waitFor(() => expect(within(filters).getByText(/^1 de 4 aportes com esses filtros$/)).toBeInTheDocument());
    expect(within(filters).getByRole("combobox", { name: "Ativo" })).toHaveDisplayValue("Tesouro IPCA+ 2035");
  });

  it("id de ativo desconhecido no endereço: o servidor recusa e a página mostra o aviso de falha", async () => {
    resetDb({ transactions: sampleBook() });
    await openPage("carteira/aportes?ativo_id=nao-existe");
    expect(await screen.findByRole("heading", { name: "Não consegui carregar os números agora" })).toBeInTheDocument();
    expect(screen.getByText(/Valor desconhecido em asset_id: nao-existe\./)).toBeInTheDocument();
  });

  it("a origem vem de fora (o 'Ver em Aportes' do Aportar) e filtra a lista", async () => {
    resetDb({ transactions: sampleBook() });
    await openPage("carteira/aportes?origem=aportar");
    expect(screen.getByRole("button", { name: /^Aportar/ })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("origin")).toBe("aportar"));
    await waitFor(async () => expect(await days()).toHaveLength(1));
  });

  it("período sem aporte: um aviso só, com o caminho para o período inteiro", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage("carteira/aportes?periodo=month");
    expect(await screen.findByRole("heading", { name: "Nenhum aporte nesse período" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Resumo dos aportes" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Ver o período inteiro" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=all"));
    expect(await screen.findByRole("region", { name: "Resumo dos aportes" })).toBeInTheDocument();
  });
});

describe("Carteira › Aportes: Mês a mês comparado com um objetivo", () => {
  const compareOptions = async () => {
    const select = await screen.findByRole("combobox", { name: "Comparar com" });
    return { select, texts: within(select).getAllByRole("option").map((o) => o.textContent) };
  };

  it("o nome do objetivo vem pronto do servidor; a meta só entra entre objetivos de mesmo nome", async () => {
    resetDb({ transactions: sampleBook() });
    // Nenhum desses objetivos está na lista de Objetivos do teste: o nome é o do servidor.
    setContributionsContext({
      references: [
        objectiveReference("o-fii", 900, { objective_kind: "class_value", asset_class: "fixed_income", target: 50_000 }),
        objectiveReference("o-1", 2_000, { kind: "objective_informed", deadline: null }),
        objectiveReference("o-2", 3_000, { kind: "objective_informed", target: 2_000_000, deadline: null }),
        objectiveReference("g-1", 400, { kind: "objective_informed", objective_kind: "monthly_income", label: "Renda mensal (todo mês)", target: 500, deadline: null }),
      ],
    });
    const { user } = await openPage();
    const { select, texts } = await compareOptions();
    expect(texts).toEqual([
      "Média do período",
      "O que Valor em Renda Fixa pede",
      "O informado em Patrimônio total · R$\u00a01.000.000,00",
      "O informado em Patrimônio total · R$\u00a02.000.000,00",
      "O informado em Renda mensal (todo mês)",
      "Nenhum",
    ]);
    await user.selectOptions(select, "O que Valor em Renda Fixa pede");
    expect(await screen.findByRole("heading", { name: /por mês que Valor em Renda Fixa pede$/ })).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Legenda" })).toHaveTextContent("O que Valor em Renda Fixa pede por mês");
  });

  it("objetivo sem conta para o prazo ou que chega sem aporte novo aparece, com o aviso em texto no lugar da linha", async () => {
    resetDb({ transactions: sampleBook() });
    setContributionsContext({
      references: [
        objectiveReference("g-1", null, { objective_kind: "monthly_income", label: "Renda mensal (todo mês)", target: 500, reason: "uncovered_month", deadline: "2030-06" }),
        objectiveReference("o-1", 0, { already_enough: true, deadline: "2034-12" }),
        objectiveReference("o-fii", 800, { objective_kind: "class_value", asset_class: "br_reits", target: 90_000, already_enough: true, deadline: "2031-03" }),
      ],
    });
    const { user } = await openPage();
    const { select, texts } = await compareOptions();
    expect(texts).toEqual([
      "Média do período",
      "O que Renda mensal (todo mês) pede (sem conta para o prazo)",
      "O que Patrimônio total pede (chega sem aporte novo)",
      "O que Valor em Fundos Imobiliários pede (o aporte de hoje já basta)",
      "Nenhum",
    ]);
    const legend = () => screen.getByRole("list", { name: "Legenda" });

    await user.selectOptions(select, "O que Renda mensal (todo mês) pede (sem conta para o prazo)");
    expect(
      await screen.findByText(
        "Sem linha para Renda mensal (todo mês): não há aporte que chegue em jun/2030, porque em algum mês do ano a carteira não paga proventos, e a meta todo mês pede renda em todos os meses.",
      ),
    ).toBeInTheDocument();
    // Sem linha: nem o traço na legenda, nem a conta dos meses que chegaram no título.
    expect(legend()).not.toHaveTextContent(/pede por mês/);
    expect(screen.queryByRole("heading", { name: /meses fechados chegaram/ })).toBeNull();

    await user.selectOptions(select, "O que Patrimônio total pede (chega sem aporte novo)");
    expect(await screen.findByText("Sem linha para Patrimônio total: no cenário base, a meta chega em dez/2034 sem aporte novo.")).toBeInTheDocument();
    expect(legend()).not.toHaveTextContent(/pede por mês/);

    // O aporte de hoje já basta: a linha fica, e o aviso vem junto.
    await user.selectOptions(select, "O que Valor em Fundos Imobiliários pede (o aporte de hoje já basta)");
    expect(await screen.findByText("O aporte de hoje já basta para Valor em Fundos Imobiliários chegar em mar/2031, no cenário base.")).toBeInTheDocument();
    expect(legend()).toHaveTextContent("O que Valor em Fundos Imobiliários pede por mês");
    expect(screen.getByRole("heading", { name: /por mês que Valor em Fundos Imobiliários pede$/ })).toBeInTheDocument();
  });
});

describe("Carteira › Aportes: a lista ordena e pagina no servidor", () => {
  it("Por lançamento, Ordenar por Tipo diz a ordem dos tipos e a lista vem nela: compras, vendas, saldo inicial", async () => {
    resetDb({ transactions: sampleBook() });
    // Desde o saldo inicial (jun/2025), que "Tudo" deixa de fora: começa na primeira compra.
    const { user } = await openPage("carteira/aportes?periodo=custom&de=2025-06-10&ate=2026-11-25");
    const region = await screen.findByRole("region", { name: "Todos os aportes" });
    await user.click(await within(region).findByRole("button", { name: "Por lançamento" }));
    await user.click(await within(region).findByRole("button", { name: /^Saldo inicial/ }));
    await user.selectOptions(within(region).getByRole("combobox", { name: "Ordenar por" }), "Tipo");
    await waitFor(() => expect(lastRequest("/contributions/entries")?.searchParams.get("sort")).toBe("kind"));
    expect(lastRequest("/contributions/entries")?.searchParams.get("direction")).toBe("asc");
    expect(within(region).getByRole("button", { name: "Sentido: Na ordem dos tipos" })).toBeInTheDocument();
    const table = await within(region).findByRole("table", { name: /Todos os lançamentos do recorte/ });
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(1 + 7));
    const column = within(table)
      .getAllByRole("columnheader")
      .findIndex((th) => th.textContent === "Tipo");
    const kinds = () =>
      within(table)
        .getAllByRole("row")
        .slice(1)
        .map((row) => row.children[column]?.textContent);
    expect(kinds()).toEqual(["Compra", "Compra", "Compra", "Compra", "Venda", "Venda", "Saldo inicial"]);
    await user.click(within(region).getByRole("button", { name: "Sentido: Na ordem dos tipos" }));
    await waitFor(() => expect(lastRequest("/contributions/entries")?.searchParams.get("direction")).toBe("desc"));
    expect(await within(region).findByRole("button", { name: "Sentido: Na ordem inversa dos tipos" })).toBeInTheDocument();
    await waitFor(() => expect(kinds()).toEqual(["Saldo inicial", "Venda", "Venda", "Compra", "Compra", "Compra", "Compra"]));
  });

  it("Ordenar por Valor pede ao servidor e lembra no aparelho; a falha mantém a lista e avisa", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage();
    const region = await screen.findByRole("region", { name: "Todos os aportes" });
    await list();
    await user.selectOptions(within(region).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("sort")).toBe("bought"));
    expect(lastRequest("/contributions/days")?.searchParams.get("direction")).toBe("desc");
    await waitFor(async () => expect((await days())[0]).toHaveTextContent("10/02/2026"));
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"bought","dir":"desc"}');

    server.use(http.get("/api/v1/contributions/days", () => HttpResponse.json({ title: "falhou" }, { status: 500 })));
    await user.selectOptions(within(region).getByRole("combobox", { name: "Ordenar por" }), "Itens");
    expect(await within(region).findByText(/Não deu para ordenar agora\./)).toBeInTheDocument();
    expect(await days()).toHaveLength(4);
  });

  it("de 50 em 50: o contador e Anterior/Próxima", async () => {
    const many = Array.from({ length: 60 }, (_, i) => {
      const day = new Date(Date.UTC(2026, 0, 2) + i * 4 * 86_400_000).toISOString().slice(0, 10);
      return entry("KNRI11", "buy", day, 1, 150);
    });
    resetDb({ transactions: many });
    const { user } = await openPage();
    const pager = await screen.findByRole("navigation", { name: "Páginas dos aportes" });
    expect(pager).toHaveTextContent("1–50 de 60");
    expect(within(pager).getByRole("button", { name: "Anterior" })).toBeDisabled();
    await user.click(within(pager).getByRole("button", { name: "Próxima" }));
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("page")).toBe("2"));
    await waitFor(() => expect(pager).toHaveTextContent("51–60 de 60"));
    await waitFor(async () => expect(await days()).toHaveLength(10));
    await user.click(within(pager).getByRole("button", { name: "Anterior" }));
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("page")).toBe("1"));
    await waitFor(() => expect(pager).toHaveTextContent("1–50 de 60"));
  });

  it("a lista que falha avisa no lugar dela, e Tentar de novo traz os aportes", async () => {
    resetDb({ transactions: sampleBook() });
    server.use(http.get("/api/v1/contributions/days", () => HttpResponse.json({ title: "falhou", detail: "O servidor não respondeu." }, { status: 500 }), { once: true }));
    const { user } = await openPage();
    const region = await screen.findByRole("region", { name: "Todos os aportes" });
    const alert = await within(region).findByRole("alert");
    expect(alert).toHaveTextContent(/^Não consegui carregar a lista agora\./);
    await user.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(async () => expect(await days()).toHaveLength(4));
    expect(within(region).queryByRole("alert")).toBeNull();
  });
});

describe("Carteira › Aportes: o período e o endereço", () => {
  it("Datas abre com o trecho à vista; a data errada avisa no campo, sem perguntar ao servidor; outro período tira as datas", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage();
    await screen.findByRole("region", { name: "Resumo dos aportes" });
    await user.click(screen.getByRole("button", { name: "Datas" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=custom&de=2025-12-01&ate=2026-11-25"));
    // O campo sempre do que está na tela: o cabeçalho se refaz enquanto os números não chegam.
    const dates = () => screen.getByRole("group", { name: "Datas do período" });
    const field = (label: "De" | "Até") => within(dates()).getByLabelText(label);
    expect(field("De")).toHaveValue("2025-12-01");
    const asked = contributionRequests.length;
    fireEvent.change(field("De"), { target: { value: "2026-12-01" } });
    expect(await within(dates()).findByText("A data de início vem antes da data de fim.")).toBeInTheDocument();
    expect(field("De")).toHaveAttribute("aria-invalid", "true");
    expect(field("De")).toHaveAccessibleDescription("A data de início vem antes da data de fim.");
    // Uma data de fim depois de hoje também avisa, no campo dela.
    fireEvent.change(field("Até"), { target: { value: "2099-01-10" } });
    expect(await within(dates()).findByText("Escolha uma data até hoje.")).toBeInTheDocument();
    expect(field("Até")).toHaveAttribute("aria-invalid", "true");
    expect(contributionRequests.slice(asked).filter((u) => u.pathname.endsWith("/overview"))).toEqual([]);
    // Datas certas perguntam de novo, com o trecho escolhido.
    fireEvent.change(field("De"), { target: { value: "2026-02-01" } });
    // As duas trocas seguidas ficam: o endereço que a página acabou de escrever não desfaz a segunda.
    fireEvent.change(field("Até"), { target: { value: "2026-06-30" } });
    expect(field("De")).toHaveValue("2026-02-01");
    expect(field("Até")).toHaveValue("2026-06-30");
    await waitFor(() => expect(lastRequest("/contributions/overview")?.searchParams.get("from")).toBe("2026-02-01"));
    expect(lastRequest("/contributions/overview")?.searchParams.get("to")).toBe("2026-06-30");
    // Sem a data de fim, o aviso pede a data.
    fireEvent.change(field("Até"), { target: { value: "" } });
    expect(await within(dates()).findByText("Escolha a data de fim.")).toBeInTheDocument();
    expect(window.location.hash).toBe("#/carteira/aportes?periodo=custom&de=2026-02-01");
    await user.click(screen.getByRole("button", { name: "2 anos" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=2y"));
    expect(screen.queryByRole("group", { name: "Datas do período" })).toBeNull();
  });

  it("um link de outra tela com a página aberta troca o recorte e volta a lista à primeira página", async () => {
    const many = Array.from({ length: 60 }, (_, i) => {
      const day = new Date(Date.UTC(2026, 0, 2) + i * 4 * 86_400_000).toISOString().slice(0, 10);
      return entry("KNRI11", "buy", day, 1, 150);
    });
    resetDb({ transactions: [...many, entry("ITSA4", "buy", "2026-01-05", 10, 10)] });
    const { user } = await openPage();
    const pager = await screen.findByRole("navigation", { name: "Páginas dos aportes" });
    await user.click(within(pager).getByRole("button", { name: "Próxima" }));
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("page")).toBe("2"));
    act(() => {
      window.location.hash = "#/carteira/aportes?periodo=2y&classe=br_stocks";
    });
    await waitFor(() => expect(lastRequest("/contributions/days")?.searchParams.get("asset_class")).toBe("br_stocks"));
    expect(lastRequest("/contributions/days")?.searchParams.get("page")).toBe("1");
    const filters = screen.getByRole("region", { name: "Filtros dos aportes" });
    expect(within(filters).getByRole("combobox", { name: "Classe" })).toHaveDisplayValue("Ações Nacionais");
    expect(screen.getByRole("button", { name: "2 anos" })).toHaveAttribute("aria-pressed", "true");
  });

  it("'lancar=1' no endereço abre a folha e sai do endereço", async () => {
    resetDb({ transactions: sampleBook() });
    await openPage();
    act(() => {
      window.location.hash = "#/carteira/aportes?periodo=2y&lancar=1";
    });
    expect(await screen.findByRole("dialog", { name: "Lançar compra" })).toBeInTheDocument();
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=2y"));
  });

  it("a contagem da resposta leva à lista", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage();
    const count = await screen.findByRole("button", { name: "3 aportes" });
    await user.click(count);
    expect(screen.getByRole("region", { name: "Todos os aportes" })).toHaveFocus();
  });

  it("com o livro chegando ao trecho anterior, o resumo compara com os 12 meses anteriores", async () => {
    resetDb({ transactions: [entry("KNRI11", "buy", "2024-06-10", 10, 100), entry("KNRI11", "buy", "2025-03-10", 10, 100), ...sampleBook()] });
    await openPage();
    const stats = await screen.findByRole("region", { name: "Resumo dos aportes" });
    await waitFor(() => expect(stats).toHaveTextContent(/dos 12 meses anteriores/));
  });
});

describe("Carteira › Aportes: os filtros da página", () => {
  it("a classe tira o ativo escolhido; 'Todos os ativos' tira o ativo", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage("carteira/aportes?ativo=KNRI11");
    const filters = screen.getByRole("region", { name: "Filtros dos aportes" });
    const asset = await within(filters).findByRole("combobox", { name: "Ativo" });
    await user.selectOptions(within(filters).getByRole("combobox", { name: "Classe" }), "Fundos Imobiliários");
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?classe=br_reits"));
    expect(asset).toHaveDisplayValue("Todos os ativos");
    await user.selectOptions(asset, "HGLG11");
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?classe=br_reits&ativo=HGLG11"));
    await user.selectOptions(asset, "Todos os ativos");
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?classe=br_reits"));
    await user.selectOptions(within(filters).getByRole("combobox", { name: "Classe" }), "Todas as classes");
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes"));
  });

  it("o valor do aporte pede quando a pessoa para de digitar; o início acima do fim avisa; Limpar zera os campos", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage();
    const filters = screen.getByRole("region", { name: "Filtros dos aportes" });
    const from = within(filters).getByLabelText<HTMLInputElement>("De");
    const to = within(filters).getByLabelText<HTMLInputElement>("Até");
    await user.type(from, "160000");
    await waitFor(() => expect(lastRequest("/contributions/overview")?.searchParams.get("min")).toBe("1600"));
    expect(window.location.hash).toBe("#/carteira/aportes?min=1600");
    await waitFor(() => expect(within(filters).getByText(/^2 de 3 aportes com esses filtros$/)).toBeInTheDocument());
    await user.type(to, "100000");
    expect(within(filters).getByText("O valor inicial fica acima do valor final.")).toBeInTheDocument();
    expect(within(filters).getByRole("group", { name: /^Valor do aporte/ })).toHaveAccessibleDescription("O valor inicial fica acima do valor final.");
    await user.click(within(filters).getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes"));
    expect(from.value.replaceAll("\u00a0", " ")).toBe("R$ 0,00");
    expect(to.value.replaceAll("\u00a0", " ")).toBe("R$ 0,00");
    expect(within(filters).queryByText("O valor inicial fica acima do valor final.")).toBeNull();
  });

  it("período sem aporte com filtro: Limpar filtros no aviso volta ao recorte sem filtro", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage("carteira/aportes?periodo=month&origem=aportar");
    const none = (await screen.findByRole("heading", { name: "Nenhum aporte nesse período com esses filtros" })).closest("section") as HTMLElement;
    await user.click(within(none).getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(window.location.hash).toBe("#/carteira/aportes?periodo=month"));
    expect(await screen.findByRole("heading", { name: "Nenhum aporte nesse período" })).toBeInTheDocument();
  });
});

describe("Carteira › Aportes: os estados", () => {
  it("livro vazio: um aviso com os caminhos, sem filtros nem lista", async () => {
    resetDb({ transactions: [] });
    await openPage();
    expect(await screen.findByRole("heading", { name: "Nenhum aporte ainda" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Filtros dos aportes" })).toBeNull();
    expect(screen.queryByRole("region", { name: "Todos os aportes" })).toBeNull();
  });

  it("livro vazio: 'lançando uma compra' abre a folha", async () => {
    resetDb({ transactions: [] });
    const { user } = await openPage();
    await screen.findByRole("heading", { name: "Nenhum aporte ainda" });
    await user.click(screen.getByRole("button", { name: "lançando uma compra" }));
    expect(await screen.findByRole("dialog", { name: "Lançar compra" })).toBeInTheDocument();
  });

  it("só saldo inicial: diz que os números chegam com a primeira compra", async () => {
    resetDb({ transactions: [entry("ITSA4", "opening", "2025-06-10", 500, 10)] });
    await openPage();
    expect(await screen.findByRole("heading", { name: "Os números chegam com a primeira compra" })).toBeInTheDocument();
    expect(screen.getByText(/^Nenhuma compra lançada ainda; 1 ativo entrou como saldo inicial em 10\/06\/2025\.$/)).toBeInTheDocument();
  });

  it("falha: o aviso com Tentar de novo, que traz os números", async () => {
    resetDb({ transactions: sampleBook() });
    server.use(http.get("/api/v1/contributions/overview", () => HttpResponse.json({ title: "falhou" }, { status: 500 }), { once: true }));
    const { user } = await openPage();
    expect(await screen.findByRole("heading", { name: "Não consegui carregar os números agora" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("region", { name: "Resumo dos aportes" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Não consegui carregar os números agora" })).toBeNull();
  });

  it("com o olho fechado, nenhum R$ com número na página", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    resetDb({ transactions: sampleBook() });
    await openPage();
    await waitFor(async () => expect(await days()).toHaveLength(4));
    await screen.findByRole("region", { name: "Resumo dos aportes" });
    expect(screen.getByRole("main").textContent).not.toMatch(MONEY);
    expect(screen.getByText(/Em 12 meses, você fez/).closest("p")).toHaveTextContent(/^Em 12 meses, você fez 3 aportes, em 3 dos 12 meses\.$/);
  });
});

describe("Carteira › Aportes: Lançar compra", () => {
  it("sem ativo no filtro, a folha pede o ativo e abre o formulário dele", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage();
    await user.click(screen.getByRole("button", { name: "Lançar compra" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar compra" });
    const asset = within(dialog).getByRole("combobox", { name: "Ativo" });
    expect(asset).toHaveValue("");
    expect(within(dialog).queryByLabelText("Quantidade")).toBeNull();
    await user.selectOptions(asset, "a-itsa");
    expect(within(dialog).getByLabelText("Quantidade")).toBeInTheDocument();
  });

  it("escolhe o ativo, preenche a compra no formulário do livro e a página se refaz", async () => {
    resetDb({ transactions: sampleBook() });
    const { user } = await openPage("carteira/aportes?ativo=KNRI11");
    await user.click(screen.getByRole("button", { name: "Lançar compra" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar compra" });
    // O ativo do filtro já vem escolhido.
    const asset = within(dialog).getByRole("combobox", { name: "Ativo" });
    expect(asset).toHaveValue("a-knri");
    await user.type(within(dialog).getByLabelText("Quantidade"), "3");
    await user.type(within(dialog).getByLabelText("Preço por unidade"), "152");
    const asked = contributionRequests.length;
    await user.click(within(dialog).getByRole("button", { name: "Adicionar lançamento" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Lançar compra" })).toBeNull());
    expect(getDb().transactions.some((t) => t.symbol === "KNRI11" && t.kind === "buy" && t.quantity === 3 && t.unit_price === 152)).toBe(true);
    // A página pergunta de novo (números e lista), já com a compra no livro.
    await waitFor(() => expect(contributionRequests.slice(asked).map((u) => u.pathname.split("/").at(-1))).toEqual(expect.arrayContaining(["overview", "days"])));
  });

  it("em Todas, pergunta a carteira primeiro e volta com a folha aberta", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    const { user } = renderScopedApp("carteira/aportes");
    await screen.findByRole("heading", { level: 1, name: "Quanto você tem aportado?" });
    await user.click(screen.getByRole("button", { name: "Lançar compra" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar compra" });
    expect(within(dialog).getByText("Em qual carteira?")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: /Reserva/ }));
    const again = await screen.findByRole("dialog", { name: "Lançar compra" });
    // A Reserva começa vazia: a folha diz onde adicionar o primeiro ativo.
    expect(await within(again).findByRole("link", { name: "Carteira › Posições" })).toHaveAttribute("href", "#/carteira/posicoes");
    expect(window.location.hash).toBe("#/carteira/aportes");
  });
});

describe("Carteira › Aportes em Todas", () => {
  it("a transferência é um bloco só, entre as duas carteiras", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    const leg = { trade_date: "2026-07-01", source: "manual" as const, transfer_id: "tr-1" };
    getDb(FIRST_PORTFOLIO_ID).transactions = [entry("KNRI11", "buy", "2026-03-02", 10, 150), entry("KNRI11", "transfer_out", "2026-07-01", 4, 131.5, leg)];
    getDb(SECOND_PORTFOLIO_ID).assets = getDb().assets.filter((a) => a.id === ASSET.KNRI11.asset_id).map((a) => ({ ...a }));
    getDb(SECOND_PORTFOLIO_ID).transactions = [entry("KNRI11", "transfer_in", "2026-07-01", 4, 131.5, leg)];
    const { user } = renderScopedApp("carteira/aportes");
    await screen.findByRole("heading", { level: 1, name: "Quanto você tem aportado?" });
    const region = await screen.findByRole("region", { name: "Todos os aportes" });
    await user.click(await within(region).findByRole("button", { name: /^Transferências/ }));
    const block = await within(region).findByRole("listitem", { name: /^01\/07\/2026, qua\., Entre carteiras, Manual$/ });
    expect(block).toHaveTextContent("Transferência de Minha carteira para Reserva");
    expect(block).toHaveTextContent(/R\$\s526,00/);
    expect(within(region).getAllByRole("listitem", { name: /01\/07\/2026/ })).toHaveLength(1);
  });

  it("por lançamento, a coluna Carteira; a transferência fica entre carteiras", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    const leg = { trade_date: "2026-07-01", source: "manual" as const, transfer_id: "tr-1" };
    getDb(FIRST_PORTFOLIO_ID).transactions = [entry("KNRI11", "buy", "2026-03-02", 10, 150), entry("KNRI11", "transfer_out", "2026-07-01", 4, 131.5, leg)];
    getDb(SECOND_PORTFOLIO_ID).assets = getDb().assets.filter((a) => a.id === ASSET.KNRI11.asset_id).map((a) => ({ ...a }));
    getDb(SECOND_PORTFOLIO_ID).transactions = [entry("KNRI11", "transfer_in", "2026-07-01", 4, 131.5, leg)];
    const { user } = renderScopedApp("carteira/aportes");
    await screen.findByRole("heading", { level: 1, name: "Quanto você tem aportado?" });
    const region = await screen.findByRole("region", { name: "Todos os aportes" });
    await user.click(await within(region).findByRole("button", { name: "Por lançamento" }));
    await user.click(await within(region).findByRole("button", { name: /^Transferências/ }));
    const table = await within(region).findByRole("table", { name: /Todos os lançamentos do recorte/ });
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(1 + 2));
    expect(within(table).getAllByRole("columnheader").map((th) => th.textContent)).toContain("Carteira");
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows.map((row) => row.lastElementChild?.textContent)).toEqual(["Entre carteiras", "Minha carteira"]);
  });

  it("em Todas, Para onde foi e Mês a mês veem por carteira, com o nome e a cor de cada uma", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    getDb(FIRST_PORTFOLIO_ID).transactions = [entry("KNRI11", "buy", "2026-03-02", 10, 150), entry("KNRI11", "buy", "2026-06-02", 10, 150)];
    getDb(SECOND_PORTFOLIO_ID).assets = getDb().assets.filter((a) => a.id === ASSET.KNRI11.asset_id).map((a) => ({ ...a }));
    getDb(SECOND_PORTFOLIO_ID).transactions = [entry("KNRI11", "buy", "2026-04-01", 4, 150)];
    const { user } = renderScopedApp("carteira/aportes");
    const table = await screen.findByRole("table", { name: /O que cada classe recebeu/ });
    const destination = table.closest(".contrib-dest") as HTMLElement;
    await user.click(within(destination).getByRole("button", { name: "Carteira" }));
    const rows = await within(destination).findAllByRole("rowheader");
    expect(rows.map((th) => th.textContent)).toEqual(["Minha carteira", "Reserva"]);
    expect(rows.map((th) => (th.querySelector(".dot") as HTMLElement).style.background)).toEqual(["var(--cat-1)", "var(--cat-2)"]);
    const rhythm = screen.getByRole("list", { name: "Legenda" }).closest(".contrib-rhythm") as HTMLElement;
    await user.click(within(rhythm).getByRole("button", { name: "Carteira" }));
    expect(within(rhythm).getByRole("heading", { level: 2 })).toHaveTextContent(/^Maior carteira em 12 meses: Minha carteira, com R\$\s3 mil$/);
    expect(within(rhythm).getByRole("list", { name: "Legenda" })).toHaveTextContent("Minha carteiraReserva");
  });
});
