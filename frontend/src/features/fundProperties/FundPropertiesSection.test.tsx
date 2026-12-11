import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { FundProperties } from "../../api/fundPropertiesTypes";
import { sampleFundProperties, sampleProperty, setFundProperties, vacancyPoint } from "../../test/fundPropertiesHandlers";
import { renderApp, renderWithProviders } from "../../test/render";
import { server } from "../../test/server";
import { FundPropertiesSection } from "./FundPropertiesSection";

const REGION = /^4 imóveis, 3 deles em 2 estados/;

/** Sem seção, sem aviso e sem esqueleto (o que sobra no contêiner é a camada dos avisos do app). */
const expectNothing = (container: HTMLElement) => expect(container.querySelector(".fund-properties, .fund-properties-notice, .field__hint, .skeleton")).toBeNull();

function show(symbol = "KNRI11", assetClass: "br_reits" | "br_stocks" = "br_reits") {
  return renderWithProviders(<FundPropertiesSection symbol={symbol} assetClass={assetClass} />);
}

describe("Imóveis do FII", () => {
  it("abre na lista inteira: título-conclusão, nome legível, endereço, estado, área, vacância e receita", async () => {
    setFundProperties("KNRI11", sampleFundProperties());
    show();
    const region = await screen.findByRole("region", { name: REGION });
    expect(within(region).getByText(/Informe trimestral de 30\/09\/2026/)).toBeInTheDocument();
    const table = within(region).getByRole("table", { name: /^Imóveis de KNRI11/ });
    const rows = within(table).getAllByRole("row");
    // Cabeçalho + os quatro imóveis, sem cortar nenhum.
    expect(rows).toHaveLength(5);
    // A ordem é a da receita (a pergunta do painel): o maior primeiro.
    expect(within(rows[1] as HTMLElement).getByRole("rowheader")).toHaveTextContent("Torre Alfa");
    // O nome em caixa alta ficou legível; o endereço vai embaixo, também legível.
    expect(rows[1]).toHaveTextContent("Av. Exemplo, 1000 - São Paulo - SP");
    expect(rows[1]).toHaveTextContent("SP");
    expect(rows[1]).toHaveTextContent("12.000 m²");
    expect(rows[1]).toHaveTextContent("10,0%");
    expect(rows[1]).toHaveTextContent("40,0%");
    // O que o endereço não diz fica "—", com o motivo para o leitor de tela.
    const last = rows[4] as HTMLElement;
    expect(last).toHaveTextContent("Loja Delta");
    expect(within(last).getByText("o endereço não diz o estado")).toBeInTheDocument();
    // Aviso de que o estado é lido do endereço, e a fonte no ⓘ.
    expect(region).toHaveTextContent("A CVM não tem coluna de estado: o Prumo o lê do endereço, e ele aparece em 3 dos 4 imóveis.");
    expect(within(region).queryByText(/^Fonte:/)).toBeNull();
  });

  it("a fonte e a data de conferência moram no ⓘ", async () => {
    setFundProperties("KNRI11", sampleFundProperties());
    const { user } = show();
    const region = await screen.findByRole("region", { name: REGION });
    await user.click(within(region).getByRole("button", { name: "De onde vêm os imóveis de KNRI11" }));
    expect(region).toHaveTextContent(
      "Fonte: CVM, informe trimestral de 30/09/2026 · conferido em 26/11/2026. Tudo como o fundo declarou; só o estado é lido do endereço.",
    );
  });

  it("troca para o agrupamento por estado e para a vacância, e lembra a escolha", async () => {
    setFundProperties("KNRI11", sampleFundProperties());
    const { user } = show();
    let region = await screen.findByRole("region", { name: REGION });
    await user.click(within(region).getByRole("button", { name: "Por estado" }));

    region = await screen.findByRole("region", { name: /^São Paulo responde por 70% da receita do fundo; 1 sem estado no endereço/ });
    const states = within(region).getByRole("list", { name: "Imóveis de KNRI11 por estado" });
    const items = within(states).getAllByRole("listitem");
    expect(items.map((li) => li.textContent)).toEqual([
      "São Paulo (SP)70,0%2 imóveis · 42.000 m²",
      "Paraná (PR)15,0%1 imóvel · 8.000 m²",
      "Sem estado no endereço5,0%1 imóvel · 500 m²",
    ]);

    await user.click(within(region).getByRole("button", { name: "Vacância" }));
    region = await screen.findByRole("region", { name: "A vacância caiu 2,1 p.p. em 2 trimestres, de 6,2% para 4,1%" });
    expect(within(region).getByRole("img", { name: /^A vacância caiu 2,1 p.p./ })).toBeInTheDocument();
    // O valor de cada trimestre está escrito embaixo da linha.
    const values = within(region).getByRole("list", { name: "Vacância física do fundo por trimestre" });
    expect(within(values).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["mar/20266,2%", "jun/20265,0%", "set/20264,1%"]);
    expect(window.localStorage.getItem("prumo.view.imoveis.visao")).toBe("vacancy");
  });

  it("abre na visão que a pessoa deixou, se o fundo tem dado para ela", async () => {
    window.localStorage.setItem("prumo.view.imoveis.visao", "vacancy");
    setFundProperties("KNRI11", sampleFundProperties());
    show();
    expect(await screen.findByRole("region", { name: /^A vacância caiu/ })).toBeInTheDocument();
  });

  it("a visão lembrada sem dado neste fundo volta para a lista, e as visões sem dado nem aparecem", async () => {
    window.localStorage.setItem("prumo.view.imoveis.visao", "vacancy");
    setFundProperties(
      "KNRI11",
      sampleFundProperties({
        properties: [sampleProperty({ state: null })],
        vacancy_history: [vacancyPoint("2026-09-30", 0.04)],
        revenue: { value: null, gap: "not_reported" },
      }),
    );
    show();
    const region = await screen.findByRole("region", { name: /^1 imóvel/ });
    // Só a lista: sem seletor de uma visão só.
    expect(within(region).queryByRole("group", { name: "Ver os imóveis como" })).toBeNull();
    expect(region).toHaveTextContent("O fundo não informou a receita por imóvel neste informe.");
    expect(region).toHaveTextContent("Os endereços que o fundo declarou não dizem o estado.");
  });

  it("ordena por qualquer coluna e a linha continua a mesma: a chave é a posição na lista do servidor", async () => {
    setFundProperties("KNRI11", sampleFundProperties());
    const { user } = show();
    const region = await screen.findByRole("region", { name: REGION });
    const table = within(region).getByRole("table", { name: /^Imóveis de KNRI11/ });
    const names = () => within(table).getAllByRole("rowheader").map((cell) => cell.querySelector("strong")?.textContent);
    const rowOf = (name: string) => within(table).getByRole("rowheader", { name: new RegExp(`^${name}`) }).closest("tr");
    // Padrão (caso B): por tipo e pelo peso, sem coluna ativa.
    expect(names()).toEqual(["Torre Alfa", "Galpão Beta", "Centro Gama", "Loja Delta"]);
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(0);
    const torre = rowOf("Torre Alfa");
    await user.click(within(table).getByRole("button", { name: "Imóvel" }));
    expect(names()).toEqual(["Centro Gama", "Galpão Beta", "Loja Delta", "Torre Alfa"]);
    // O mesmo elemento, em outro lugar: a linha não foi remontada com o conteúdo de outra.
    expect(rowOf("Torre Alfa")).toBe(torre);
    await user.click(within(table).getByRole("button", { name: "Área" }));
    expect(names()).toEqual(["Galpão Beta", "Torre Alfa", "Centro Gama", "Loja Delta"]);
    // O estado que o endereço não diz vai para o fim nos dois sentidos.
    await user.click(within(table).getByRole("button", { name: "UF" }));
    expect(names().at(-1)).toBe("Loja Delta");
    await user.click(within(table).getByRole("button", { name: "UF" }));
    expect(names().at(-1)).toBe("Loja Delta");
    // O ⓘ da receita fica ao lado do botão de ordenar, nunca dentro.
    expect(table.querySelectorAll("button button")).toHaveLength(0);
    expect(within(table).getByRole("button", { name: "Sobre a parte da receita" })).toBeInTheDocument();
    await user.click(within(table).getByRole("button", { name: "% da receita" }));
    expect(names()).toEqual(["Torre Alfa", "Galpão Beta", "Centro Gama", "Loja Delta"]);
    expect(localStorage.getItem("prumo.sort.v1.ativo.imoveis")).toBe('{"by":"revenue","dir":"desc"}');
  });

  it("vacância: o imóvel que não é para renda vai para o fim, como a célula diz", async () => {
    setFundProperties(
      "KNRI11",
      sampleFundProperties({
        properties: [
          sampleProperty({ kind: "land", name: "Terreno Um", vacancy: 0.9, delinquency: null, revenue_share: null }),
          sampleProperty({ name: "Torre", vacancy: 0.05, revenue_share: 0.5 }),
          sampleProperty({ name: "Galpão", vacancy: 0.2, revenue_share: 0.3 }),
        ],
        revenue: { value: 0.8, gap: null },
      }),
    );
    const { user } = show();
    const table = await screen.findByRole("table", { name: /^Imóveis de KNRI11/ });
    const names = () => within(table).getAllByRole("rowheader").map((cell) => cell.querySelector("strong")?.textContent);
    await user.click(within(table).getByRole("button", { name: "Ordenar por Vacância" }));
    expect(names()).toEqual(["Galpão", "Torre", "Terreno Um"]);
    await user.click(within(table).getByRole("button", { name: "Ordenar por Vacância" }));
    expect(names()).toEqual(["Torre", "Galpão", "Terreno Um"]);
  });

  it("mostra os outros tipos de imóvel com o tipo escrito e sem vacância", async () => {
    setFundProperties(
      "KNRI11",
      sampleFundProperties({
        properties: [
          sampleProperty({ name: "Torre", revenue_share: 0.5 }),
          sampleProperty({ kind: "rental_construction", name: "Obra Nova", vacancy: null, delinquency: null, revenue_share: null }),
          sampleProperty({ kind: "land", name: "", address: "Rua do Terreno, 7", state: null, vacancy: null, delinquency: null, revenue_share: null }),
        ],
        revenue: { value: 0.5, gap: null },
      }),
    );
    show();
    const region = await screen.findByRole("region", { name: /^1 imóvel em SP/ });
    const rows = within(region).getAllByRole("row");
    expect(rows).toHaveLength(4);
    expect(rows[2]).toHaveTextContent("Obra Nova");
    expect(rows[2]).toHaveTextContent("Para renda, em construção");
    expect(within(rows[2] as HTMLElement).getAllByText("não se aplica a este tipo de imóvel").length).toBeGreaterThan(0);
    expect(rows[3]).toHaveTextContent("Rua do Terreno, 7");
    expect(rows[3]).toHaveTextContent("Terreno");
    expect(region).toHaveTextContent("mais 1 para renda em construção e 1 terreno");
  });

  it("avisa quando o informe do fundo é mais velho que o mais novo da CVM", async () => {
    setFundProperties("KNRI11", sampleFundProperties({ reference_date: "2026-06-30", newest_reference_date: "2026-09-30" }));
    show();
    const region = await screen.findByRole("region", { name: REGION });
    expect(region).toHaveTextContent("O informe mais novo deste fundo é de 30/06/2026; o de 30/09/2026 já chegou à CVM para outros fundos e este ainda não.");
  });

  it("o trimestre com todos os imóveis a 100% vagos fica fora da linha, com o motivo escrito", async () => {
    window.localStorage.setItem("prumo.view.imoveis.visao", "vacancy");
    setFundProperties(
      "KNRI11",
      sampleFundProperties({
        vacancy_history: [
          vacancyPoint("2026-03-31", 0.05),
          vacancyPoint("2026-06-30", 0.05),
          { reference_date: "2026-09-30", vacancy: { value: null, gap: "implausible" }, properties: 19 },
        ],
      }),
    );
    show();
    const region = await screen.findByRole("region", { name: /^A vacância ficou em 5,0%/ });
    expect(region).toHaveTextContent("Em 30/09/2026 (19 imóveis), quase todos os imóveis declaram vacância de 100%");
    const values = within(region).getByRole("list", { name: "Vacância física do fundo por trimestre" });
    expect(within(values).getAllByRole("listitem")[2]).toHaveTextContent("declarado fora do possível (erro de preenchimento)");
  });

  it("fundo de papel sem imóvel não ganha seção", async () => {
    setFundProperties("MXRF11", sampleFundProperties({ symbol: "MXRF11", status: "no_properties", fund_type: "paper", properties: [], vacancy_history: [] }));
    const { container } = show("MXRF11");
    await waitFor(() => expect(container.querySelector(".skeleton")).toBeNull());
    expectNothing(container);
  });

  it("fundo de tijolo sem imóvel no informe diz o porquê, em vez de uma seção vazia", async () => {
    setFundProperties(
      "KNRI11",
      sampleFundProperties({ status: "no_properties", properties: [], vacancy_history: [], revenue: { value: null, gap: "not_reported" } }),
    );
    show();
    const region = await screen.findByRole("region", { name: "Imóveis" });
    expect(region).toHaveTextContent("O informe trimestral de 30/09/2026 não lista imóveis deste fundo.");
  });

  it("fundo que a B3 e o informe mensal não identificam não ganha seção", async () => {
    const { container } = show("ZZZZ11");
    await waitFor(() => expect(container.querySelector(".skeleton")).toBeNull());
    expectNothing(container);
  });

  it("não é FII (ou não tem símbolo): nem pede o dado", () => {
    let asked = 0;
    server.use(
      http.get("/api/v1/funds/:symbol/properties", () => {
        asked += 1;
        return HttpResponse.json({});
      }),
    );
    const stock = renderWithProviders(<FundPropertiesSection symbol="WEGE3" assetClass="br_stocks" />);
    const noSymbol = renderWithProviders(<FundPropertiesSection symbol={null} assetClass="br_reits" />);
    expectNothing(stock.container);
    expectNothing(noSymbol.container);
    expect(asked).toBe(0);
  });

  it("falha ao carregar: diz sem derrubar a folha", async () => {
    server.use(http.get("/api/v1/funds/:symbol/properties", () => HttpResponse.json({ code: "internal" }, { status: 500 })));
    show();
    expect(await screen.findByText("Não consegui carregar os imóveis do fundo agora.")).toBeInTheDocument();
  });

  it("aparece na folha do FII da carteira, abaixo dos fundamentos", async () => {
    setFundProperties("KNRI11", { ...sampleFundProperties(), symbol: "KNRI11" } satisfies FundProperties);
    const rendered = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await rendered.user.click(screen.getByRole("button", { name: /KNRI11/ }));
    const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
    await rendered.user.click(within(dialog).getByRole("tab", { name: "Imóveis" }));
    expect(await within(dialog).findByRole("region", { name: REGION })).toBeInTheDocument();
  });
});
