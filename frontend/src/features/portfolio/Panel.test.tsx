import { act, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it } from "vitest";
import type { LivePrices } from "../../api/types";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { FakeEventSource } from "../../test/eventSource";
import { toPortfolio } from "../../test/fixtures";
import { failMovement, setMovementScenario } from "../../test/movementHandlers";
import { panelState, sampleMonth } from "../../test/panelHandlers";
import { datedReferences, quotePortfolioOn } from "../../test/quoteDays";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { NO_CHANGE_TEXT } from "./dayMoment";

/** Qualquer R$ seguido de dígito é valor vazando. */
const MONEY = /R\$\s*\d/;

async function openPortfolio() {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  return rendered;
}

/** Um cartão da faixa do topo, pelo nome da região. */
const card = (name: string) => screen.findByRole("region", { name });

/** Texto da região mais os atributos que o leitor de tela lê no lugar dele. */
function heardIn(root: HTMLElement): string[] {
  const heard: string[] = [root.textContent ?? ""];
  for (const element of root.querySelectorAll("*")) {
    for (const attribute of ["aria-label", "aria-valuetext", "title"]) {
      const value = element.getAttribute(attribute);
      if (value) heard.push(value);
    }
  }
  return heard;
}

const realMatchMedia = window.matchMedia.bind(window);

afterEach(() => {
  window.matchMedia = realMatchMedia;
});

describe("Faixa de números do topo", () => {
  it("o patrimônio traz a variação do mês e a rentabilidade, o mês anterior; proventos e aporte do mês saem", async () => {
    await openPortfolio();
    // 120.132,23 contra os 112.000,00 do fim de outubro.
    const patrimony = await card("Patrimônio");
    await waitFor(() => expect(patrimony).toHaveTextContent(/▲\s?R\$\s8\.132,23 acima do fim de outubro/));

    const ret = await card("Rentabilidade no mês");
    expect(ret).toHaveTextContent("+1,84%");
    // Com o CDI do mês, a comparação com ele é a resposta: leva a seta e o tom; o número, não.
    expect(ret).toHaveTextContent(/▲\s?0,91% acima do CDI no mês \(200% do CDI\)/);
    expect(within(ret).getByText("+1,84%")).not.toHaveClass("is-up");
    expect(ret).toHaveTextContent("abaixo de outubro (+2,31%)");

    expect(screen.queryByText(/^Proventos em /)).not.toBeInTheDocument();
    expect(screen.queryByText(/^Aporte em /)).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Indicadores do mês" })).not.toBeInTheDocument();
  });

  it("diz abaixo e igual, sem depender da cor", async () => {
    panelState.month = sampleMonth({
      previous_month_end: { date: "2026-10-30", value: 130_000 },
      current_return: { from: "2026-10-30", to: "2026-11-25", return_percent: -0.8, full_window: true },
      previous_return: { from: "2026-09-30", to: "2026-10-30", return_percent: -0.8, full_window: true },
    });
    await openPortfolio();
    const patrimony = await card("Patrimônio");
    await waitFor(() => expect(patrimony).toHaveTextContent(/▼\s?R\$\s9\.867,77 abaixo do fim de outubro/));
    const ret = await card("Rentabilidade no mês");
    expect(ret).toHaveTextContent("−0,80%");
    expect(ret).toHaveTextContent("igual a outubro (−0,80%)");
    // Sem o CDI do mês (os primeiros dias), não compara com ele.
    expect(ret).not.toHaveTextContent("CDI");
  });

  it("série que começou no meio do mês: janela curta e sem mês anterior para comparar", async () => {
    panelState.month = sampleMonth({
      previous_month_end: null,
      current_return: { from: "2026-11-12", to: "2026-11-25", return_percent: 0.6, full_window: false },
      previous_return: null,
      previous: { income: 0, contribution: 0 },
    });
    await openPortfolio();
    const ret = await card("Rentabilidade no mês");
    expect(ret).toHaveTextContent("Sem outubro para comparar · desde 12/11");
    expect(await card("Patrimônio")).not.toHaveTextContent(/fim de outubro/);
  });

  it("sem dias para medir a rentabilidade, diz isso", async () => {
    panelState.month = sampleMonth({ current_return: null });
    await openPortfolio();
    expect(await card("Rentabilidade no mês")).toHaveTextContent("Ainda sem dias para medir neste mês.");
  });

  it("sem série, o lugar da rentabilidade do mês diz isso com o travessão, e a carteira segue", async () => {
    panelState.month = sampleMonth({ as_of: null });
    await openPortfolio();
    await waitFor(() => expect(screen.getByRole("region", { name: "Fundos Imobiliários" })).toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("region", { name: "Rentabilidade no mês" })).toHaveTextContent("—Ainda sem dias para medir neste mês."));
    expect(await card("Patrimônio")).not.toHaveTextContent(/fim de outubro/);
  });

  it("a API fora não derruba a tela: o cartão diz que não carregou e tenta de novo", async () => {
    server.use(http.get("/api/v1/portfolio/month", () => HttpResponse.json({ code: "internal" }, { status: 500 }), { once: true }));
    const { user } = await openPortfolio();
    expect(screen.getByRole("region", { name: "Fundos Imobiliários" })).toBeInTheDocument();
    const month = screen.getByRole("region", { name: "Rentabilidade no mês" });
    await waitFor(() => expect(month).toHaveTextContent("—Não consegui carregar o mês agora."));
    await user.click(within(month).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(month).toHaveTextContent("+1,84%"));
  });

  it("com o olho fechado, a variação do patrimônio vira máscara sem sentido; o percentual do mês fica", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    await openPortfolio();
    const patrimony = await card("Patrimônio");
    await waitFor(() => expect(patrimony).toHaveTextContent(`${MASK_BRL} no mês`));
    for (const text of heardIn(patrimony)) expect(text).not.toMatch(MONEY);
    expect(patrimony).not.toHaveTextContent(/acima|abaixo|▲|▼/);
    expect(await card("Rentabilidade no mês")).toHaveTextContent("abaixo de outubro (+2,31%)");
  });
});

describe("Composição", () => {
  async function openComposition() {
    const rendered = renderApp("carteira/composicao");
    await screen.findByRole("heading", { name: "Do que a carteira é feita?" });
    return rendered;
  }

  /** O painel da composição, aberto no alto de Carteira › Composição (decisão do dono). */
  async function region() {
    return screen.findByRole("region", { name: "Composição da carteira" });
  }

  it("abre aberta, no alto da Composição: o diagrama até o ativo com a conclusão e a descrição", async () => {
    await openComposition();
    const panel = await region();
    expect(panel.querySelector("details")).toBeNull();
    expect(within(panel).getByRole("heading", { name: /^Tesouro IPCA\+ 2035 é 70,8% da carteira$/ })).toBeInTheDocument();
    const diagram = within(panel).getByRole("img", { name: /Composição da carteira até ativo: Renda Fixa 70,8%, Ações Nacionais 23,3%/ });
    expect(diagram.getAttribute("aria-label")).toMatch(/^Tesouro IPCA\+ 2035 é 70,8% da carteira\./);
    expect(diagram.getAttribute("aria-label")).toMatch(/Fundos Imobiliários \d+,\d%/);
    // Nome e fatia no próprio desenho; reais só na tabela.
    expect(diagram).toHaveTextContent("Carteira");
    expect(diagram).toHaveTextContent("ITSA4");
    expect(diagram.textContent).not.toMatch(MONEY);
    expect(within(panel).getByRole("button", { name: "Ativo", pressed: true })).toBeInTheDocument();
    expect(within(panel).getByRole("button", { name: "Diagrama", pressed: true })).toBeInTheDocument();
  });

  it("troca o último nível: setor, segmento e ativo", async () => {
    const { user } = await openComposition();
    const panel = await region();
    await user.click(within(panel).getByRole("button", { name: "Setor" }));
    const bySector = within(panel).getByRole("img", { name: /até setor/ });
    expect(bySector).toHaveTextContent("Financeiro");
    expect(bySector).toHaveTextContent("Tijolo");
    expect(bySector).not.toHaveTextContent("ITSA4");

    await user.click(within(panel).getByRole("button", { name: "Segmento" }));
    const bySegment = within(panel).getByRole("img", { name: /até segmento/ });
    expect(bySegment).toHaveTextContent("Multicategoria");
    expect(bySegment).toHaveTextContent("Holdings Diversificadas");
    expect(within(panel).getByRole("button", { name: "Segmento", pressed: true })).toBeInTheDocument();
  });

  it("a tabela é a terceira visão: cada valor em reais e a fatia da carteira", async () => {
    const { user } = await openComposition();
    const panel = await region();
    await user.click(within(panel).getByRole("button", { name: "Tabela" }));
    const table = within(panel).getByRole("table", { name: /Composição da carteira: valor e fatia/ });
    const row = within(table).getByRole("row", { name: /ITSA4/ });
    expect(row).toHaveTextContent(/R\$\s28\.000,00/);
    expect(row).toHaveTextContent("23,3%");
    expect(row).toHaveTextContent("Ativo");
    expect(within(table).getByRole("row", { name: /^Ações Nacionais Classe/ })).toHaveTextContent("Classe");
  });

  it("as barras empilhadas são a outra visão, e a escolha fica lembrada", async () => {
    const { user, unmount } = await openComposition();
    const panel = await region();
    await user.click(within(panel).getByRole("button", { name: "Barras" }));
    await user.click(within(panel).getByRole("button", { name: "Setor" }));
    expect(within(panel).queryByRole("img", { name: /Composição da carteira até/ })).not.toBeInTheDocument();
    const fiis = within(panel).getByRole("list", { name: "Fundos Imobiliários por setor" });
    expect(within(fiis).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["Tijolo70,3%", "Papel13,0%", "Sem setor16,7%"]);
    unmount();

    await openComposition();
    const reopened = await region();
    expect(within(reopened).getByRole("button", { name: "Barras", pressed: true })).toBeInTheDocument();
  });

  it("no celular o diagrama sai: ficam as barras e a tabela", async () => {
    window.matchMedia = (query: string) =>
      ({ matches: true, media: query, addEventListener: () => undefined, removeEventListener: () => undefined }) as unknown as MediaQueryList;
    await openComposition();
    const panel = await region();
    const views = within(panel).getByRole("group", { name: "Ver a composição como" });
    expect(within(views).getAllByRole("button").map((b) => b.textContent)).toEqual(["Barras", "Tabela"]);
    expect(within(panel).queryByRole("img", { name: /Composição da carteira até/ })).not.toBeInTheDocument();
    expect(within(panel).getByRole("list", { name: "Ações Nacionais por ativo" })).toBeInTheDocument();
  });

  it("sem posição com valor, explica e não desenha", async () => {
    getDb().assets = [];
    await openComposition();
    const panel = await region();
    expect(panel).toHaveTextContent("Sem ativo com valor ainda");
    expect(within(panel).getByRole("link", { name: "Cadastre em Posições" })).toHaveAttribute("href", "#/carteira");
    expect(within(panel).queryByRole("img")).not.toBeInTheDocument();
  });

  it("com o olho fechado, nada em reais aparece, nem na tabela", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openComposition();
    const panel = await region();
    await user.click(within(panel).getByRole("button", { name: "Tabela" }));
    for (const text of heardIn(panel)) expect(text).not.toMatch(MONEY);
    const row = within(panel).getByRole("row", { name: /ITSA4/ });
    expect(row).toHaveTextContent(MASK_BRL);
    expect(row).toHaveTextContent("23,3%");
  });
});

/** Os preços do banco falso como o stream os manda. */
function livePrices(): LivePrices {
  const db = getDb();
  const portfolio = toPortfolio(db.assets, db.goals, db.checklists);
  return {
    total_value: portfolio.total_value,
    quotes_updated_at: portfolio.quotes_updated_at,
    classes: portfolio.classes,
    profit: portfolio.profit,
    assets: portfolio.assets.map((a) => ({
      id: a.id,
      unit_price: a.unit_price,
      currency: a.currency,
      price_source: a.price_source,
      quote_updated_at: a.quote_updated_at,
      current_value: a.current_value,
      class_percent: a.class_percent,
      ideal_class_percent: a.ideal_class_percent,
      unrealized_gain: a.unrealized_gain,
      return_percent: a.return_percent,
    })),
  };
}

describe("Resultado do dia", () => {
  const dayCard = () => card("Resultado do dia");

  it("mostra o ganho da carteira no dia, em reais e em %, com o fechamento de referência", async () => {
    await openPortfolio();
    const result = await dayCard();
    // Ações +500,00 e FIIs −3,40 sobre R$ 32.868,25.
    expect(result).toHaveTextContent(/\+R\$\s496,60/);
    expect(result).toHaveTextContent("+1,51%");
    expect(result).toHaveTextContent("+1,51% desde o fechamento de 24/11");
    expect(within(result).getByRole("button", { name: "Como se chega no resultado do dia" })).toBeInTheDocument();
  });

  it("a compra do dia não vira ganho: entra pelo preço pago", async () => {
    // KNRI11: tinha 5 no fechamento e comprou 5 hoje a 142 (R$ 710): agora são 10 a 142.
    panelState.references = {
      assets: panelState.references.assets.map((r) => (r.asset_id === "a-knri" ? { ...r, previous_quantity: 5, bought: 710 } : r)),
    };
    await openPortfolio();
    const result = await dayCard();
    // KNRI11 passa de +20,00 para +10,00 (só as 5 de ontem andaram de 140 para 142).
    expect(result).toHaveTextContent(/\+R\$\s486,60/);
  });

  it("perda aparece com o sinal escrito", async () => {
    panelState.references = {
      assets: panelState.references.assets.map((r) => (r.asset_id === "a-itsa" ? { ...r, previous_close: 11.5 } : r)),
    };
    await openPortfolio();
    const result = await dayCard();
    // ITSA4 2.500 × (11,20 − 11,50) = −750,00; FIIs −3,40.
    expect(result).toHaveTextContent(/−R\$\s753,40/);
    // Sobre R$ 34.118,25 (o ITSA4 do fechamento a 11,50).
    expect(result).toHaveTextContent("−2,21%");
    expect(result.querySelector(".stat-card__value")).toHaveClass("is-down");
  });

  it("anda com o preço ao vivo", async () => {
    await openPortfolio();
    const result = await dayCard();
    await waitFor(() => expect(FakeEventSource.instances).toHaveLength(1));
    const knri = getDb().assets.find((a) => a.id === "a-knri");
    if (knri) knri.quote_price = 150;
    act(() => FakeEventSource.latest().emit("prices", livePrices()));
    // KNRI11 10 × (150 − 140) = +100,00 no lugar de +20,00.
    await waitFor(() => expect(result).toHaveTextContent(/\+R\$\s576,60/));
  });

  it("sem fechamento anterior, diz que ainda não há", async () => {
    panelState.references = { assets: [] };
    await openPortfolio();
    const result = await dayCard();
    expect(result).toHaveTextContent("—");
    expect(result).toHaveTextContent("sem fechamento anterior ainda");
  });

  it("a API fora não derruba a tela: o cartão diz que não mediu e tenta de novo", async () => {
    server.use(http.get("/api/v1/portfolio/day-reference", () => HttpResponse.json({ code: "internal" }, { status: 500 }), { once: true }));
    const { user } = await openPortfolio();
    await screen.findByRole("region", { name: "Fundos Imobiliários" });
    const day = screen.getByRole("region", { name: "Resultado do dia" });
    await waitFor(() => expect(day).toHaveTextContent("—Não consegui medir o dia agora."));
    expect(screen.queryByRole("region", { name: "Altas e baixas" })).not.toBeInTheDocument();
    await user.click(within(day).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(day).toHaveTextContent("+1,51%"));
  });

  it("com o olho fechado, o valor vira máscara; o percentual fica", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    await openPortfolio();
    const result = await dayCard();
    for (const text of heardIn(result)) expect(text).not.toMatch(MONEY);
    expect(result).toHaveTextContent(MASK_BRL);
    expect(result).toHaveTextContent("+1,51%");
  });
});

describe("Altas e baixas", () => {
  /** As altas e baixas ficam abertas, na coluna ao lado das classes: nada a abrir. */
  const region = () => screen.findByRole("region", { name: "Altas e baixas" });
  /** O que o leitor de tela ouve em cada linha: o ativo, a classe, o dia e para onde o toque leva. */
  const names = (list: HTMLElement) => within(list).getAllByRole("link").map((link) => link.getAttribute("aria-label"));

  it("ficam à vista ao lado das classes, sem botão para abrir, e o total do dia não se repete", async () => {
    await openPortfolio();
    const panel = await region();
    expect(panel.closest(".portfolio__aside")).not.toBeNull();
    expect(within(await card("Resultado do dia")).queryByRole("button", { name: /Altas e baixas/ })).not.toBeInTheDocument();
    expect(panel).not.toHaveTextContent("Carteira no dia");
  });

  it("lista as maiores altas e baixas do dia, com o sentido escrito, e deixa de fora o que não mexeu", async () => {
    await openPortfolio();
    const panel = await region();
    const gainers = within(panel).getByRole("region", { name: "Maiores altas" });
    expect(names(gainers)).toEqual([
      "ITSA4, Ações Nacionais, mais 1,8% no dia, abrir a página",
      "KNRI11, Fundos Imobiliários, mais 1,4% no dia, abrir a página",
    ]);
    const losers = within(panel).getByRole("region", { name: "Maiores baixas" });
    expect(names(losers)).toEqual([
      "HGLG11, Fundos Imobiliários, menos 1,2% no dia, abrir a página",
      "MXRF11, Fundos Imobiliários, menos 0,4% no dia, abrir a página",
    ]);
    // BTLG11 não mexeu; a renda fixa por valor não tem preço de bolsa. BTC e TRXF11 têm, sem fechamento anterior: fora das listas, pelo nome.
    expect(panel).not.toHaveTextContent("BTLG11");
    expect(panel).toHaveTextContent("Sem fechamento anterior: TRXF11 e BTC.");
  });

  it("a segunda linha diz de quando são os números, pelas cotações", async () => {
    setMovementScenario({ session_state: { state: "open", today: "2026-12-21", closure: null, last_session: "2026-12-18", computing: null } });
    quotePortfolioOn("2026-12-18");
    await openPortfolio();
    // O pregão de segunda abriu e o primeiro preço ainda não chegou.
    const panel = await region();
    await waitFor(() => expect(panel).toHaveTextContent("Pregão de sexta, 18/12"));
    expect(within(panel).getByRole("region", { name: "Maiores altas" })).toHaveTextContent("ITSA4");
    expect(panel).not.toHaveTextContent(/\bhoje\b/i);
    expect(await card("Resultado do dia")).toHaveTextContent("desde o fechamento de 17/12");

    quotePortfolioOn("2026-12-21");
    act(() => FakeEventSource.latest().emit("prices", livePrices()));
    await waitFor(() => expect(panel).toHaveTextContent("Hoje, ao vivo"));
  });

  it("com o relógio fora do ar, a data das cotações continua lá, sem dizer hoje", async () => {
    failMovement({ portfolio: true });
    await openPortfolio();
    const panel = await region();
    await waitFor(() => expect(panel).toHaveTextContent("Pregão de quarta, 25/11/2026"));
  });

  it("o papel sem negócio no dia sai das listas, da soma e da coluna No dia, pelo nome", async () => {
    setMovementScenario("andamento");
    quotePortfolioOn("2026-12-23", { KNRI11: "2026-12-22" });
    await openPortfolio();
    const panel = await region();
    await waitFor(() => expect(panel).toHaveTextContent("Sem preço de hoje: KNRI11."));
    expect(names(within(panel).getByRole("region", { name: "Maiores altas" }))).toEqual(["ITSA4, Ações Nacionais, mais 1,8% no dia, abrir a página"]);
    // Os R$ 20,00 de ontem do KNRI11 saem do cartão e da classe, e a posição dele fica na base.
    expect(await card("Resultado do dia")).toHaveTextContent(/\+R\$\s476,60/);
    const classes = within(panel).getByRole("list", { name: "Variação do dia por classe" });
    expect(within(classes).getByRole("button", { name: /FIIs/ })).toHaveTextContent(/−R\$\s23,40/);
    const row = within(await card("Fundos Imobiliários")).getAllByRole("listitem").find((item) => item.textContent?.includes("KNRI11"));
    expect(row).toHaveTextContent("sem variação do dia: a cotação é de um dia anterior");
  });

  it("no sábado, a cripto de hoje sai das listas, aparece embaixo delas e segue na soma da classe dela", async () => {
    setMovementScenario("sabado");
    panelState.references = {
      assets: [...panelState.references.assets, { asset_id: "a-btc", previous_close: 360_000, date: "", previous_quantity: 0.002, bought: 0, sold: 0 }],
    };
    quotePortfolioOn("2026-12-18", { BTC: "2026-12-19" });
    const { user } = await openPortfolio();
    const panel = await region();
    const note = "Também no resultado do dia, com o preço de hoje: BTC, −4,0%.";
    await waitFor(() => expect(within(panel).getByText(note)).toBeInTheDocument());
    const movers = panel.querySelector<HTMLElement>(".today__movers") as HTMLElement;
    const listed = () => within(movers).queryAllByRole("link").map((link) => link.querySelector(".movers__name")?.textContent);
    expect(listed()).toEqual(["ITSA4", "KNRI11", "HGLG11", "MXRF11"]);
    const crypto = within(panel).getByRole("button", { name: /Cripto/ });
    expect(crypto).toHaveTextContent(/−4,0%.*−R\$\s28,82/);
    // Ações +500,00, FIIs −3,40 e cripto −28,82: o cartão é a soma das classes.
    const result = await card("Resultado do dia");
    expect(result).toHaveTextContent(/\+R\$\s467,78/);
    expect(result).toHaveTextContent("desde o fechamento de 17/12, contando a cripto de 19/12");
    // O filtro muda as listas; a linha embaixo delas, não.
    await user.click(crypto);
    expect(listed()).toEqual([]);
    expect(within(panel).getByText(note)).toBeInTheDocument();
  });

  it("mostra o dia por classe e filtra pela classe escolhida", async () => {
    const { user } = await openPortfolio();
    const panel = await region();
    const classes = within(panel).getByRole("list", { name: "Variação do dia por classe" });
    const stocks = within(classes).getByRole("button", { name: /Ações BR/ });
    expect(stocks).toHaveTextContent(/baixa|alta/);
    expect(stocks).toHaveTextContent("+1,8%");
    expect(stocks).toHaveTextContent(/\+R\$\s500,00/);
    const fiis = within(classes).getByRole("button", { name: /FIIs/ });
    expect(fiis).toHaveTextContent("−0,1%");
    expect(fiis).toHaveTextContent(/−R\$\s3,40/);

    await user.click(fiis);
    expect(fiis).toHaveAttribute("aria-pressed", "true");
    expect(names(within(panel).getByRole("region", { name: "Maiores altas" }))).toEqual(["KNRI11, mais 1,4% no dia, abrir a página"]);
    expect(panel).not.toHaveTextContent("ITSA4");
    // Clicar de novo tira o filtro.
    await user.click(fiis);
    expect(panel).toHaveTextContent("ITSA4");
  });

  it("anda com o preço ao vivo", async () => {
    await openPortfolio();
    const panel = await region();
    await waitFor(() => expect(FakeEventSource.instances).toHaveLength(1));
    const knri = getDb().assets.find((a) => a.id === "a-knri");
    if (knri) knri.quote_price = 150;
    act(() => FakeEventSource.latest().emit("prices", livePrices()));
    const gainers = within(panel).getByRole("region", { name: "Maiores altas" });
    // 150 contra 140 de fechamento: +7,1%, agora a maior alta.
    await waitFor(() => expect(names(gainers)[0]).toBe("KNRI11, Fundos Imobiliários, mais 7,1% no dia, abrir a página"));
  });

  it("sem fechamento anterior para nenhum ativo, o cartão e o painel dizem que ainda não há", async () => {
    panelState.references = { assets: [] };
    await openPortfolio();
    const result = await card("Resultado do dia");
    expect(result).toHaveTextContent("sem fechamento anterior ainda");
    expect(await region()).toHaveTextContent("Ainda sem fechamento anterior para medir o dia");
  });

  it("com o dia medido só na compra de hoje, não diz que ninguém está em alta: ainda não se sabe", async () => {
    const bought = { asset_id: "a-knri", previous_close: null, date: "2026-11-24", previous_quantity: 0, bought: 1300, sold: 0 };
    panelState.references = { assets: datedReferences([bought]) };
    await openPortfolio();
    const panel = await region();
    expect(panel).toHaveTextContent(NO_CHANGE_TEXT);
    expect(within(panel).queryByRole("region", { name: "Maiores altas" })).not.toBeInTheDocument();
    expect(panel).not.toHaveTextContent("Sem fechamento anterior");
  });

  it("com o olho fechado, o valor por classe vira máscara; o percentual fica", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    await openPortfolio();
    const panel = await region();
    for (const text of heardIn(panel)) expect(text).not.toMatch(MONEY);
    const classes = within(panel).getByRole("list", { name: "Variação do dia por classe" });
    expect(classes).toHaveTextContent(MASK_BRL);
    expect(classes).toHaveTextContent("+1,8%");
  });
});
