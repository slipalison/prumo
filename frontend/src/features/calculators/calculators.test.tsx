import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { getDb } from "../../test/handlers";
import { renderApp, renderWithProviders } from "../../test/render";
import { server } from "../../test/server";
import { MagicNumberSection } from "./MagicNumberSection";

const MONEY = /R\$\s*\d/;

/** Texto da página mais os atributos que o leitor de tela lê no lugar dele (e o valor dos campos). */
function everythingHeard(root: HTMLElement = document.body): string[] {
  const heard: string[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) heard.push(node.textContent ?? "");
  for (const element of root.querySelectorAll("*")) {
    for (const attribute of ["aria-label", "aria-valuetext", "title", "alt", "placeholder"]) {
      const value = element.getAttribute(attribute);
      if (value) heard.push(value);
    }
    if (element instanceof HTMLInputElement) heard.push(element.value);
  }
  return heard;
}

const plain = (text: string | null | undefined) => (text ?? "").replaceAll(" ", " ");

/** O título (h2) do painel de resultado da calculadora aberta. */
const resultTitle = () => plain(document.querySelector(".calc-result .panel__title")?.textContent);

/** O nome de cada calculadora na navegação e o endereço dela, em Planejar. */
const CALCULATORS = {
  "Juros compostos": "planejar/juros-compostos",
  "Reserva de emergência": "planejar/reserva-de-emergencia",
  "Renda com proventos": "planejar/renda-com-proventos",
  "Número mágico": "planejar/numero-magico",
} as const;

type CalculatorName = keyof typeof CALCULATORS;

/** O título de cada página: a pergunta que a calculadora responde. */
const QUESTIONS: Record<CalculatorName, string> = {
  "Juros compostos": "Quanto o seu dinheiro vira com juros compostos?",
  "Reserva de emergência": "De quanto é a sua reserva de emergência?",
  "Renda com proventos": "Quanto patrimônio paga a renda que você quer?",
  "Número mágico": "Quantas cotas de um FII pagam uma cota nova por mês?",
};

async function openCalculator(name: CalculatorName = "Juros compostos") {
  const rendered = renderApp(CALCULATORS[name]);
  await screen.findByRole("heading", { level: 1, name: QUESTIONS[name] });
  return rendered;
}

/** O primeiro painel da página: o resultado, antes das premissas (no celular, acima da dobra). */
function firstPanel(name: CalculatorName): HTMLElement {
  const page = screen.getByRole("heading", { level: 1, name: QUESTIONS[name] }).closest<HTMLElement>(".calculators");
  const first = page?.querySelector<HTMLElement>(".panel");
  if (!first) throw new Error("a página da calculadora sumiu");
  return first;
}

describe("Calculadoras (Planejar)", () => {
  it("abre em juros compostos, com as premissas à vista e o patrimônio pré-preenchido", async () => {
    await openCalculator();
    expect(screen.getByText(/Um cenário com as suas premissas, não uma promessa/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText("O que você já tem")).not.toHaveValue("R$ 0,00"));
    expect(screen.getByLabelText("Taxa ao ano")).toHaveValue("8");
    expect(screen.getByLabelText("Horizonte")).toHaveValue("20");
    expect(resultTitle()).toMatch(/^Neste cenário, em 20 anos o saldo é R\$ /);
  });

  it("pré-preenche o aporte com o aporte médio dos objetivos (o dinheiro novo), uma definição só", async () => {
    await openCalculator();
    await waitFor(() => expect(plain(screen.getByLabelText<HTMLInputElement>("Aporte por mês").value)).toBe("R$ 1.500,00"));
  });

  it.each(Object.keys(CALCULATORS) as CalculatorName[])(
    "%s abre com o título-pergunta e o resultado como primeiro painel, antes das premissas",
    async (name) => {
      await openCalculator(name);
      const first = firstPanel(name);
      expect(first).toHaveClass("calc-result");
      // Os campos vêm depois do resultado, na ordem da página e do teclado.
      const premises = screen.getByRole("region", { name: "Premissas" });
      expect(first.compareDocumentPosition(premises) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    },
  );

  it.each([
    ["Juros compostos", "juros compostos"],
    ["Renda com proventos", "rendimento em proventos"],
    ["Número mágico", "Número mágico"],
    ["Reserva de emergência", "CDI"],
  ] as Array<[CalculatorName, string]>)("%s explica o termo da conta no lugar: %s", async (name, term) => {
    await openCalculator(name);
    const marks = within(firstPanel(name)).getAllByRole("button", { name: term });
    expect(marks).toHaveLength(1);
  });

  it("com uma meta, diz o tempo até ela", async () => {
    const { user } = await openCalculator();
    const initial = screen.getByLabelText("O que você já tem");
    await user.click(initial);
    await user.keyboard("{Control>}a{/Control}100000000");
    await user.click(screen.getByLabelText("Aporte por mês"));
    await user.keyboard("{Control>}a{/Control}0");
    const target = screen.getByLabelText("Valor que quer alcançar (opcional)");
    await user.click(target);
    await user.keyboard("200000000");
    // R$ 1 milhão, sem aporte, a 8% ao ano, até R$ 2 milhões: ln(2) ÷ ln(1,08) = 9,006 anos, ou 109 meses.
    await waitFor(() => expect(resultTitle()).toBe("Neste cenário, o saldo chega a R$ 2.000.000,00 em 9 anos e 1 mês"));
  });

  it("reserva de emergência: meta, o que falta e onde guardar como informação", async () => {
    const { user } = await openCalculator("Reserva de emergência");
    // Abre respondendo, com um gasto de exemplo que a pessoa troca pelo dela.
    expect(resultTitle()).toBe("A reserva de 6 meses de gasto é de R$ 30.000,00; faltam R$ 30.000,00");
    await user.click(screen.getByLabelText("Gasto por mês"));
    await user.keyboard("400000");
    expect(resultTitle()).toBe("A reserva de 6 meses de gasto é de R$ 24.000,00; faltam R$ 24.000,00");
    await user.click(screen.getByRole("button", { name: "12 meses" }));
    expect(resultTitle()).toBe("A reserva de 12 meses de gasto é de R$ 48.000,00; faltam R$ 48.000,00");
    await user.click(screen.getByLabelText("Quanto separa por mês"));
    await user.keyboard("200000");
    expect(screen.getByText("Separando R$ 2.000,00 por mês, completa em 2 anos.")).toBeInTheDocument();
    // Informação neutra: o que importa, sem apontar um produto como o certo.
    const note = screen.getByRole("region", { name: "Onde a reserva costuma ficar" });
    expect(within(note).getByText(/Informação, não recomendação/)).toBeInTheDocument();
    expect(note.textContent).not.toMatch(/melhor|compre|invista em/i);
  });

  it("renda com proventos: o patrimônio que paga a renda ao rendimento escolhido", async () => {
    const { user } = await openCalculator("Renda com proventos");
    expect(resultTitle()).toMatch(/^Para R\$ 5\.000,00 por mês a .+% ao ano, o patrimônio é de R\$ /);
    const rate = screen.getByLabelText("Rendimento em proventos");
    await user.clear(rate);
    await user.type(rate, "10");
    await waitFor(() => expect(resultTitle()).toBe("Para R$ 5.000,00 por mês a 10,0% ao ano, o patrimônio é de R$ 600.000,00"));
    // A mesma renda a outros rendimentos, lado a lado.
    const table = screen.getByRole("table", { name: /^A mesma renda a outros rendimentos/ });
    expect(within(table).getAllByRole("row").length).toBeGreaterThan(4);
  });

  it("número mágico: abre no primeiro FII da carteira, nunca vazio (revisão do designer, P15)", async () => {
    // FICTÍCIO: todo fundo com preço e rendimento guardados (100 ÷ 1 = 100 cotas).
    server.use(
      http.get("/api/v1/fii/magic-number", ({ request }) =>
        HttpResponse.json({ symbol: new URL(request.url).searchParams.get("symbol"), price: 100, price_at: "2026-11-25T17:00:00Z", last_yield: 1, last_yield_ex_date: "2026-11-28", owned: 40 }),
      ),
    );
    await openCalculator("Número mágico");
    // O primeiro FII da carteira, em ordem alfabética.
    await waitFor(() => expect(screen.getByLabelText("Fundo")).toHaveValue("BTLG11"));
    await waitFor(() => expect(resultTitle()).toBe("O número mágico de BTLG11 é de 100 cotas"));
    expect(screen.queryByText("Preencha o preço da cota e o rendimento por cota (maiores que zero).")).toBeNull();
  });

  it("número mágico: escolhe um FII da carteira e o resultado é um fato", async () => {
    const { user } = await openCalculator("Número mágico");
    await user.selectOptions(screen.getByLabelText("Fundo"), "KNRI11");
    await waitFor(() => expect(resultTitle()).toBe("O número mágico de KNRI11 é de 150 cotas"));
    expect(plain(screen.getByLabelText<HTMLInputElement>("Preço da cota").value)).toBe("R$ 142,00");
    expect(screen.getByLabelText("Último rendimento por cota")).toHaveValue("0,95");
    const fact = plain(document.querySelector(".calc-result .panel__body p")?.textContent);
    expect(fact).toContain("Você tem 10 cotas; faltam 140 cotas para o rendimento do mês comprar uma cota");
    expect(fact).toContain("R$ 19.880,00");

    // Preço e rendimento são editáveis: com R$ 1,00 por cota, o número cai para 142.
    const yieldField = screen.getByLabelText("Último rendimento por cota");
    await user.clear(yieldField);
    await user.type(yieldField, "1");
    await waitFor(() => expect(resultTitle()).toBe("O número mágico de KNRI11 é de 142 cotas"));

    // Trocar de fundo larga o que foi editado e usa os números do outro.
    await user.selectOptions(screen.getByLabelText("Fundo"), "HGLG11");
    await waitFor(() => expect(resultTitle()).toBe("O número mágico de HGLG11 é de 128 cotas"));
  });

  it("número mágico digitando os valores, sem fundo escolhido", async () => {
    const { user } = await openCalculator("Número mágico");
    await user.selectOptions(screen.getByLabelText("Fundo"), "");
    expect(screen.getByText("Preencha o preço da cota e o rendimento por cota (maiores que zero).")).toBeInTheDocument();
    await user.click(screen.getByLabelText("Preço da cota"));
    await user.keyboard("1000");
    const rate = screen.getByLabelText("Último rendimento por cota");
    await user.type(rate, "0,0953");
    // 10 ÷ 0,0953 = 104,93: 105 cotas.
    await waitFor(() => expect(resultTitle()).toBe("O número mágico é de 105 cotas"));
  });

  it("recusa um rendimento que não é número", async () => {
    const { user } = await openCalculator("Número mágico");
    await user.type(screen.getByLabelText("Último rendimento por cota"), "abc");
    expect(await screen.findByRole("alert")).toHaveTextContent("Use um número de 0 a 1000.");
  });

  it("cada calculadora tem nome na navegação e endereço próprio, a um clique das outras", async () => {
    const { user } = await openCalculator();
    const pages = screen.getByRole("navigation", { name: "Páginas de Planejar" });
    expect(within(pages).getAllByRole("link").map((link) => link.textContent)).toEqual([
      "Objetivos",
      "Estratégias",
      "Cesta",
      "Juros compostos",
      "Reserva de emergência",
      "Renda com proventos",
      "Número mágico",
    ]);
    expect(within(pages).getByRole("link", { name: "Juros compostos" })).toHaveAttribute("aria-current", "page");
    await user.click(within(pages).getByRole("link", { name: "Reserva de emergência" }));
    expect(await screen.findByRole("heading", { level: 1, name: QUESTIONS["Reserva de emergência"] })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/planejar/reserva-de-emergencia");
    expect(document.title).toBe("Reserva de emergência · Planejar · Prumo");
  });

  it("os objetivos não trazem mais as calculadoras embaixo: elas têm página", async () => {
    renderApp("planejar/objetivos");
    await screen.findByRole("heading", { level: 1, name: "Para onde a carteira vai?" });
    expect(screen.queryByLabelText("Taxa ao ano")).not.toBeInTheDocument();
    expect(within(screen.getByRole("navigation", { name: "Páginas de Planejar" })).getByRole("link", { name: "Juros compostos" })).toHaveAttribute(
      "href",
      "#/planejar/juros-compostos",
    );
  });

  it.each(Object.keys(CALCULATORS) as CalculatorName[])(
    "com o olho fechado, %s não mostra nenhum valor em reais, nem para o leitor de tela",
    async (name) => {
      window.localStorage.setItem(HIDE_VALUES_KEY, "1");
      const { user } = await openCalculator(name);
      if (name === "Número mágico") {
        await user.selectOptions(screen.getByLabelText("Fundo"), "KNRI11");
        await waitFor(() => expect(resultTitle()).toMatch(/O número mágico de KNRI11/));
      }
      if (name === "Reserva de emergência") {
        await user.click(screen.getByLabelText("Gasto por mês"));
        await user.keyboard("400000");
        await user.click(screen.getByLabelText("Quanto separa por mês"));
        await user.keyboard("200000");
        // Fora do foco o campo mostra a máscara.
        await user.click(screen.getByRole("button", { name: "12 meses" }));
      }
      const calculators = screen.getByRole("heading", { level: 1, name: QUESTIONS[name] }).closest<HTMLElement>(".calculators");
      if (!calculators) throw new Error("a página da calculadora sumiu");
      for (const text of everythingHeard(calculators)) expect(text).not.toMatch(MONEY);
      expect(calculators.textContent).toContain(MASK_BRL);
    },
  );
});

/** As células de uma coluna da tabela, de cima para baixo (sem o cabeçalho). */
function column(table: HTMLElement, index: number): string[] {
  return [...table.querySelectorAll("tbody tr")].map((row) => plain(row.children[index]?.textContent));
}

describe("Calculadoras: ordenar as tabelas", () => {
  it("juros compostos: do primeiro ano ao último por padrão; Saldo ordena do maior e fica lembrado", async () => {
    const { user } = await openCalculator();
    const table = screen.getByRole("table", { name: /^O saldo ano a ano/ });
    expect(table).toHaveAccessibleName(/Ordenada por Ano, do primeiro ano ao último\. Os cabeçalhos com botão ordenam\.$/);
    // Vinte anos: a tabela mostra de 5 em 5, e a ordem vale sobre o que ela mostra.
    expect(column(table, 0)).toEqual(["5º ano", "10º ano", "15º ano", "20º ano"]);
    // O caso A: a coluna do padrão aparece ativa, e a opção leva "(padrão)".
    expect(within(table).getByRole("columnheader", { name: /^Ano/ })).toHaveAttribute("aria-sort", "ascending");
    expect(screen.getByRole("option", { name: "Ano (padrão)" })).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.calc.juros-compostos")).toBeNull();

    await user.click(within(table).getByRole("button", { name: "Saldo" }));
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(1);
    expect(within(table).getByRole("columnheader", { name: /^Saldo/ })).toHaveAttribute("aria-sort", "descending");
    expect(column(table, 0)[0]).toBe("20º ano");
    expect(screen.getByRole("button", { name: "Sentido: Maior primeiro" })).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.calc.juros-compostos")).toBe('{"by":"balance","dir":"desc"}');
    expect(screen.getByText("Ordenado por Saldo, maior primeiro.")).toBeInTheDocument();

    // De volta ao padrão pelo nome: a chave sai.
    await user.selectOptions(screen.getByRole("combobox", { name: "Ordenar por" }), "Ano (padrão)");
    expect(column(table, 0)[0]).toBe("5º ano");
    expect(window.localStorage.getItem("prumo.sort.v1.calc.juros-compostos")).toBeNull();
  });

  it("juros compostos: a ordem lembrada volta ao abrir, com o sentido do ano em palavras", async () => {
    window.localStorage.setItem("prumo.sort.v1.calc.juros-compostos", '{"by":"year","dir":"desc"}');
    await openCalculator();
    const table = screen.getByRole("table", { name: /^O saldo ano a ano/ });
    expect(column(table, 0)).toEqual(["20º ano", "15º ano", "10º ano", "5º ano"]);
    expect(screen.getByRole("button", { name: "Sentido: Do último ano ao primeiro" })).toBeInTheDocument();
  });

  it("um ano só não tem o que ordenar: sem setas nem Ordenar por", async () => {
    const { user } = await openCalculator();
    const horizon = screen.getByLabelText("Horizonte");
    await user.clear(horizon);
    await user.type(horizon, "1");
    const table = await screen.findByRole("table", { name: "O saldo ano a ano" });
    expect(within(table).queryAllByRole("button")).toHaveLength(0);
    expect(screen.queryByRole("combobox", { name: "Ordenar por" })).not.toBeInTheDocument();
  });

  it("renda com proventos: do menor rendimento ao maior por padrão; Patrimônio necessário ordena e inverte", async () => {
    const { user } = await openCalculator("Renda com proventos");
    const table = screen.getByRole("table", { name: /^A mesma renda a outros rendimentos/ });
    const yields = () => column(table, 0).map((text) => Number(text.replace("%", "").replace(",", ".")));
    expect(yields()).toEqual([...yields()].sort((a, b) => a - b));
    expect(screen.getByRole("option", { name: "Rendimento ao ano (padrão)" })).toBeInTheDocument();

    const required = within(table).getByRole("button", { name: "Patrimônio necessário" });
    await user.click(required);
    expect(within(table).getByRole("columnheader", { name: /^Patrimônio necessário/ })).toHaveAttribute("aria-sort", "descending");
    // Pede mais patrimônio quem rende menos: do maior para o menor é a ordem do rendimento.
    expect(yields()).toEqual([...yields()].sort((a, b) => a - b));
    await user.click(required);
    expect(yields()).toEqual([...yields()].sort((a, b) => b - a));
    expect(window.localStorage.getItem("prumo.sort.v1.calc.renda-rendimentos")).toBe('{"by":"required","dir":"asc"}');
    // O foco fica no cabeçalho clicado.
    expect(required).toHaveFocus();

    // O rendimento abre do menor (é a leitura da conta): o primeiro clique devolve o padrão, e a chave sai.
    await user.click(within(table).getByRole("button", { name: "Rendimento ao ano" }));
    expect(within(table).getByRole("columnheader", { name: /^Rendimento ao ano/ })).toHaveAttribute("aria-sort", "ascending");
    expect(window.localStorage.getItem("prumo.sort.v1.calc.renda-rendimentos")).toBeNull();
  });

  it("com o olho fechado, ordenar por valor funciona e nenhuma opção do Ordenar por leva R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openCalculator();
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    expect([...select.querySelectorAll("option")].some((option) => MONEY.test(option.textContent ?? ""))).toBe(false);
    await user.selectOptions(select, "Saldo");
    const table = screen.getByRole("table", { name: /^O saldo ano a ano/ });
    expect(column(table, 0)[0]).toBe("20º ano");
  });
});

describe("MagicNumberSection (a seção da folha do FII)", () => {
  it("diz o número, o que a pessoa tem e o que falta, como fato", async () => {
    renderWithProviders(<MagicNumberSection symbol="KNRI11" assetClass="br_reits" />);
    expect(await screen.findByText("O número mágico de KNRI11 é de 150 cotas")).toBeInTheDocument();
    expect(plain(screen.getByText(/Você tem 10 cotas/).textContent)).toBe(
      "Com 150 cotas, o rendimento de um mês compra uma cota nova. Você tem 10 cotas; faltam 140 cotas para o rendimento do mês comprar uma cota, que ao preço informado custariam R$ 19.880,00.",
    );
    expect(plain(screen.getByText(/último rendimento de/).textContent)).toBe(
      "Preço de R$ 142,00 e último rendimento de R$ 0,95 por cota (data ex em 28/11/2026).",
    );
    expect(screen.getByRole("link", { name: "Trocar o preço e o rendimento na calculadora" })).toHaveAttribute("href", "#/planejar/numero-magico");
  });

  it("conta exata: 140,8 ÷ 1,1 são 128 cotas, não 129", async () => {
    renderWithProviders(<MagicNumberSection symbol="HGLG11" assetClass="br_reits" />);
    expect(await screen.findByText("O número mágico de HGLG11 é de 128 cotas")).toBeInTheDocument();
  });

  it("quem já passou do número não tem falta", async () => {
    renderWithProviders(<MagicNumberSection symbol="MXRF11" assetClass="br_reits" />);
    expect(await screen.findByText("O número mágico de MXRF11 é de 93 cotas")).toBeInTheDocument();
    expect(screen.getByText(/já passa desse número/)).toBeInTheDocument();
  });

  it("fundo fora da carteira: o número vem, sem a quantidade", async () => {
    server.use(
      http.get("/api/v1/fii/magic-number", () =>
        HttpResponse.json({ symbol: "XPLG11", price: 100, price_at: null, last_yield: 0.8, last_yield_ex_date: null, owned: null }),
      ),
    );
    renderWithProviders(<MagicNumberSection symbol="XPLG11" assetClass="br_reits" />);
    expect(await screen.findByText("Com 125 cotas, o rendimento de um mês compra uma cota nova.")).toBeInTheDocument();
    expect(screen.queryByText(/Você tem/)).not.toBeInTheDocument();
  });

  it("sem preço ou rendimento guardados, diz isso", async () => {
    renderWithProviders(<MagicNumberSection symbol="NOVO11" assetClass="br_reits" />);
    expect(await screen.findByText(/Sem preço ou rendimento guardados para NOVO11/)).toBeInTheDocument();
  });

  it("falha do servidor não vira alerta", async () => {
    server.use(http.get("/api/v1/fii/magic-number", () => HttpResponse.json({ code: "x", title: "x", detail: "falhou" }, { status: 500 })));
    renderWithProviders(<MagicNumberSection symbol="KNRI11" assetClass="br_reits" />);
    expect(await screen.findByText("Não consegui carregar o preço e o rendimento agora.")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("fora de FII a seção não existe e nada é pedido", async () => {
    let asked = 0;
    server.use(
      http.get("/api/v1/fii/magic-number", () => {
        asked += 1;
        return HttpResponse.json({});
      }),
    );
    const { container } = renderWithProviders(<MagicNumberSection symbol="ITSA4" assetClass="br_stocks" />);
    expect(container.querySelector(".magic-section")).toBeNull();
    // Dá tempo de um pedido indevido sair antes de conferir.
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(asked).toBe(0);
  });

  it("com o olho fechado, o que é da pessoa vira máscara e a conta continua", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { container } = renderWithProviders(<MagicNumberSection symbol="KNRI11" assetClass="br_reits" />);
    expect(await screen.findByText("O número mágico de KNRI11 é de 150 cotas")).toBeInTheDocument();
    for (const text of everythingHeard(container)) expect(text).not.toMatch(MONEY);
    expect(container.textContent).toContain("Você tem •• cotas; faltam •• cotas");
    expect(container.textContent).toContain(MASK_BRL);
  });
});

describe("a folha do ativo", () => {
  it("ganha o número mágico e as notícias de um FII da carteira, pelo ticker", async () => {
    const { user } = renderApp("carteira");
    const asset = getDb().assets.find((a) => a.symbol === "KNRI11");
    expect(asset).toBeDefined();
    await user.click(await screen.findByRole("button", { name: /Editar Kinea Renda Imobiliária|Kinea Renda Imobiliária/ }));
    // A folha do ativo tem as partes em abas: o número mágico mora em Proventos; as notícias, em Notícias.
    await user.click(await screen.findByRole("tab", { name: "Proventos" }));
    expect(await screen.findByRole("heading", { name: "Número mágico" })).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Notícias" }));
    expect(await screen.findByRole("heading", { name: "Notícias" })).toBeInTheDocument();
    expect(await screen.findByText("3 notícias de KNRI11 nos últimos 30 dias")).toBeInTheDocument();
  });
});

/*
 * O número de apoio quebrava no meio ("R$ 1.083.066," numa linha, "21" na
 * outra): na grade da faixa de números, o principal em `1 / -1` impedia as
 * trilhas vazias de sumir, e os de apoio ficavam com ~160 px num painel de 900.
 * Sem leiaute no jsdom, o teste lê a regra; a medida no navegador está no
 * registro da frente C em docs/design.md (frente C, 2026-12-09).
 */
describe("Calculadoras: o número do resultado não quebra no meio", () => {
  const css = readFileSync(resolve(__dirname, "calculators.css"), "utf8");
  /** O corpo da regra de um seletor exato, sem os comentários. */
  const rule = (selector: string) => {
    const clean = css.replaceAll(/\/\*[\s\S]*?\*\//g, "");
    const at = clean.indexOf(`${selector} {`);
    expect(at, selector).toBeGreaterThanOrEqual(0);
    return clean.slice(at, clean.indexOf("}", at));
  };

  it("os de apoio dividem a linha em caixas de pelo menos 12rem, e o principal ocupa a linha sem prender a grade", () => {
    expect(rule(".calc-result .stat-strip--inset")).toMatch(/display:\s*flex;[\s\S]*flex-wrap:\s*wrap/);
    expect(rule(".calc-result .stat-strip--inset .stat")).toMatch(/flex:\s*1 1 12rem/);
    expect(rule(".calc-result .stat-strip--inset .stat:first-child")).toMatch(/flex-basis:\s*100%/);
    expect(css).not.toMatch(/\.calc-result[^{]*\{[^}]*grid-column:\s*1\s*\/\s*-1/);
  });

  // O Número mágico abre no primeiro FII da carteira, que no banco falso não tem preço guardado: o teste dele está acima.
  const opened = Object.entries(CALCULATORS).filter(([name]) => name !== "Número mágico");
  it.each(opened)("%s usa a faixa de números do resultado", async (_name, path) => {
    renderApp(path);
    await waitFor(() => expect(document.querySelector(".calc-result .stat-strip--inset")).not.toBeNull());
    expect(document.querySelectorAll(".calc-result .stat-strip--inset .stat").length).toBeGreaterThan(1);
  });
});
