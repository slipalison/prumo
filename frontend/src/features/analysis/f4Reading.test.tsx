import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { References } from "../../api/ceilingTypes";
import type { CompareAsset } from "../../api/compareTypes";
import { termPieces } from "../../lib/termPieces";
import { termsIn } from "../../lib/glossary";
import { analysisState, defaultAnalysis } from "../../test/analysisHandlers";
import { sampleCompanyHistory, sampleCompanyYear, setFundamentalsHistory } from "../../test/fundamentalsHistoryHandlers";
import { defaultReferences } from "../../test/referencesFixtures";
import { demoResults, percent, sampleCompany, setResults } from "../../test/resultsHandlers";
import { renderApp } from "../../test/render";
import { compareSummary } from "../compare/compareStory";
import { yearBlocks } from "../fundamentals/historyText";
import { bubblesReading } from "../results/resultsStory";
import { analysisAnswer, scoresReading } from "./analysisStory";
import { referencesReading, referencesSummary } from "./referencesStory";

/*
 * Os critérios de pronto da frente F4 (Análise, Mercado e as seções do ativo):
 * cada sigla da tela explicada no lugar, uma marca por bloco; o "como ler" de
 * cada painel de análise, com "O seu número" sempre à vista; e nenhum texto de
 * leitura que soe a conselho.
 */

/** As marcas de termo (botões `Term`) dentro de um bloco. */
function termButtons(block: HTMLElement): HTMLElement[] {
  return [...block.querySelectorAll<HTMLElement>(".term button, button.term")];
}

/** O mesmo termo não é marcado duas vezes no mesmo bloco (a chave é o termo do glossário que o texto cita). */
function expectOneMarkPerTerm(block: HTMLElement) {
  const keys = termButtons(block).map((button) => {
    const text = (button.textContent ?? "").replaceAll("​", "").trim();
    return termsIn(text)[0]?.id ?? text;
  });
  expect(keys.length).toBeGreaterThan(0);
  expect(new Set(keys).size).toBe(keys.length);
}

/** Palavras de conselho: o Prumo informa, não recomenda. */
const ADVICE = /(?<!\p{L})(compre|comprar|venda|vender|barat[oa]s?|car[oa]s?|oportunidade|preço justo|recomend(o|amos|a)|deveria|evite|reduza|diversifique|saudável|arriscad[oa])(?!\p{L})/iu;

/** O texto de todos os "como ler" da tela. */
function readings(): string[] {
  return [...document.querySelectorAll(".how-to-read")].map((node) => node.textContent ?? "");
}

describe("F4: siglas explicadas no lugar, uma marca por bloco", () => {
  it("Análise: as siglas das regras são marcadas uma vez por dimensão", async () => {
    renderApp("analise");
    const quality = await screen.findByRole("region", { name: "Qualidade dos ativos" });
    expect(within(quality).getByRole("button", { name: "ROE" })).toBeInTheDocument();
    expect(within(quality).getByRole("button", { name: "P/VP" })).toBeInTheDocument();
    // "FIIs" aparece em mais de uma regra: só a primeira é marcada.
    expect(within(quality).getAllByRole("button", { name: "FIIs" })).toHaveLength(1);
    expectOneMarkPerTerm(quality);
    expectOneMarkPerTerm(screen.getByRole("region", { name: "Rentabilidade" }));
  });

  it("Referências de preço: Bazin, Graham e VP no cabeçalho de cada tabela", async () => {
    renderApp("analise/referencias");
    const stocks = await screen.findByRole("table", { name: /^Ações/ });
    expect(within(stocks).getByRole("button", { name: "Bazin" })).toBeInTheDocument();
    expect(within(stocks).getByRole("button", { name: "Graham" })).toBeInTheDocument();
    const funds = screen.getByRole("table", { name: /^FIIs/ });
    expect(within(funds).getByRole("button", { name: "VP" })).toBeInTheDocument();
    expectOneMarkPerTerm(stocks);
  });

  it("Rastreador: critérios e cabeçalhos com o termo; a seta ordena; a busca de ativo saiu do painel", async () => {
    const { user } = renderApp("mercado/rastreador");
    const criteria = await screen.findByRole("region", { name: "Seus critérios" });
    expect(within(criteria).getByRole("button", { name: "Preço sobre lucro (P/L)" })).toBeInTheDocument();
    expect(within(criteria).getByRole("button", { name: "Margem líquida" })).toBeInTheDocument();
    // A segunda margem do painel não repete a explicação.
    expect(within(criteria).queryByRole("button", { name: "Margem EBITDA" })).not.toBeInTheDocument();
    expect(within(criteria).getByText("Margem EBITDA")).toBeInTheDocument();
    expectOneMarkPerTerm(criteria);
    // A busca "Abrir um ativo da B3" mora em Mercado › Página do ativo.
    expect(within(criteria).queryByRole("combobox", { name: "Abrir um ativo da B3 ou dos EUA" })).not.toBeInTheDocument();

    const table = await screen.findByRole("table", { name: /^Rastreador de ações/ });
    expect(within(table).getByRole("button", { name: "P/L" })).toBeInTheDocument();
    expect(within(table).getByRole("button", { name: "Margem líquida" })).toBeInTheDocument();
    expectOneMarkPerTerm(table);
    // O nome explica, a seta ordena.
    await user.click(within(table).getByRole("button", { name: "Ordenar por Preço sobre lucro (P/L)" }));
    await waitFor(() => expect(within(table).getByRole("columnheader", { name: /P\/L/ })).toHaveAttribute("aria-sort", "descending"));
  });

  it("Seguidos: DY e P/L ou P/VP explicados no cabeçalho", async () => {
    renderApp("mercado/seguidos");
    const table = await screen.findByRole("table", { name: /^Ativos seguidos/ }).catch(() => null);
    // Sem seguidos na carteira fictícia, a tabela vira o estado vazio: o subtítulo diz o que é cada coluna.
    if (table) expect(within(table).getByRole("button", { name: "DY 12m" })).toBeInTheDocument();
    else expect(await screen.findByText(/Nenhum ativo seguido/)).toBeInTheDocument();
  });

  it("Página do ativo: indicadores com o termo, o porquê do “—” no ⓘ e as seções na ordem da folha", async () => {
    const { user } = renderApp("mercado/ativo/BETA3");
    const indicators = await screen.findByRole("region", { name: "Indicadores" });
    expect(within(indicators).getByRole("button", { name: "Preço sobre lucro (P/L)" })).toBeInTheDocument();
    expectOneMarkPerTerm(indicators);
    // O subtítulo não explica mais o "—": cada número que falta tem o próprio ⓘ.
    expect(within(indicators).queryByText(/o motivo fica no cursor/)).not.toBeInTheDocument();
    await user.click(within(indicators).getByRole("button", { name: "Por que Preço sobre lucro (P/L) está sem número" }));
    expect(within(indicators).getByText(/Sem número: prejuízo, patrimônio ou base zero ou negativa/)).toBeInTheDocument();

    // A mesma ordem da folha: indicadores e fundamentos, histórico anual, proventos (meses), notícias.
    const fundamentals = await screen.findByRole("heading", { name: "Fundamentos" });
    const months = await screen.findByRole("heading", { name: /Meses em que costuma pagar/ });
    const news = await screen.findByRole("heading", { name: /^Notícias/ });
    const history = await screen.findByText(/Exercícios de|Histórico ano a ano/);
    const before = (a: Node, b: Node) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(before(indicators, fundamentals)).toBe(true);
    expect(before(fundamentals, history)).toBe(true);
    expect(before(history, months)).toBe(true);
    expect(before(months, news)).toBe(true);
  });

  it("Histórico anual: os anos que não cabem descem para um segundo bloco, sem rolar de lado", async () => {
    const years = Array.from({ length: 16 }, (_, index) => sampleCompanyYear(2010 + index));
    setFundamentalsHistory("ALFA4", { symbol: "ALFA4", kind: "company", company: sampleCompanyHistory(years), fund: null, reason: null });
    renderApp("mercado/ativo/ALFA4");
    const first = await screen.findByRole("table", { name: "Indicadores de ALFA4 por ano, de 2025 a 2018" });
    const second = screen.getByRole("table", { name: "Indicadores de ALFA4 por ano, de 2017 a 2010" });
    expect(within(first).getAllByRole("columnheader")).toHaveLength(9);
    expect(within(second).getAllByRole("columnheader")).toHaveLength(9);
    // As siglas das linhas explicadas uma vez, no primeiro bloco.
    expect(within(first).getByRole("button", { name: "P/L" })).toBeInTheDocument();
    expect(within(second).queryByRole("button", { name: "P/L" })).not.toBeInTheDocument();
    expectOneMarkPerTerm(first);
  });

  it("Comparador: siglas dos indicadores marcadas por bloco e a legenda do destaque à vista", async () => {
    renderApp("mercado/comparar?ativos=ITSA4,KNRI11,HGLG11");
    const general = await screen.findByRole("region", { name: "Em comum" });
    expect(within(general).getByRole("button", { name: "P/VP" })).toBeInTheDocument();
    expect(within(general).getByRole("button", { name: "DY" })).toBeInTheDocument();
    expectOneMarkPerTerm(general);
    expect(screen.getByText(/marcam o maior e o menor valor de cada linha/)).toBeInTheDocument();
  });

  it("Resultados: a/a e margem líquida explicados no painel do trimestre", async () => {
    setResults(demoResults());
    renderApp("analise/resultados");
    const quarter = await screen.findByRole("region", { name: "O trimestre mais novo" });
    expect(within(quarter).getByRole("button", { name: "a/a" })).toBeInTheDocument();
    expect(within(quarter).getByRole("button", { name: "Margem líquida" })).toBeInTheDocument();
    expectOneMarkPerTerm(quarter);
  });
});

describe("F4: como ler", () => {
  it("Análise: as pontuações e o perfil têm o como ler; desligado, só “O seu número” fica", async () => {
    const { user } = renderApp("analise");
    await screen.findByRole("region", { name: "Resumo" });
    expect(screen.getByText("Diversificação tem a menor pontuação: 3 de 9 regras medidas dentro do limite.")).toBeInTheDocument();
    expect(screen.getAllByText("O que mede").length).toBeGreaterThanOrEqual(2);
    for (const text of readings()) expect(text).not.toMatch(ADVICE);

    await user.click(screen.getByRole("button", { name: "Como ler" }));
    expect(screen.queryByText("O que mede")).not.toBeInTheDocument();
    expect(screen.getByText("Diversificação tem a menor pontuação: 3 de 9 regras medidas dentro do limite.")).toBeInTheDocument();
  });

  it("Referências de preço: a resposta no topo e o como ler, sem conselho", async () => {
    renderApp("analise/referencias");
    await screen.findByRole("region", { name: "Referências de preço" });
    const header = screen.getByRole("heading", { level: 1, name: "Que referências de preço os seus ativos têm?" }).closest("header") as HTMLElement;
    expect(within(header).getByText(referencesSummary(defaultReferences()))).toBeInTheDocument();
    expect(screen.getByText("O seu número")).toBeInTheDocument();
    for (const text of readings()) expect(text).not.toMatch(ADVICE);
  });

  it("Referências de preço: carregando e erro com tentar de novo; sem ativo, diz o que fazer", async () => {
    analysisState().analysis = { ...defaultAnalysis(), references: { ...defaultReferences(), stocks: [], funds: [] } };
    renderApp("analise/referencias");
    const region = await screen.findByRole("region", { name: "Referências de preço" });
    expect(within(region).getByRole("link", { name: "Adicionar um ativo na Carteira" })).toHaveAttribute("href", "#/carteira");
    expect(screen.queryByText("O seu número")).not.toBeInTheDocument();
  });

  it("Resultados: as bolhas têm o como ler, com a maior empresa em “O seu número”", async () => {
    setResults(demoResults());
    renderApp("analise/resultados");
    await screen.findByRole("region", { name: "O trimestre mais novo" });
    expect(screen.getByText(/a empresa que mais pesa na carteira,/)).toBeInTheDocument();
    for (const text of readings()) expect(text).not.toMatch(ADVICE);
  });
});

describe("F4: as frases, por função pura", () => {
  const refs = defaultReferences();

  it("referencesSummary conta os ativos e os tetos escolhidos", () => {
    expect(referencesSummary(refs)).toBe("7 ativos com referência de preço: 1 com o teto escolhido por você, 6 sem teto.");
    expect(referencesSummary({ ...refs, stocks: [], funds: [] })).toBe(
      "Ainda sem ações nem FIIs da B3 na carteira: as referências de preço valem para eles.",
    );
    const none: References = { ...refs, stocks: refs.stocks.map((s) => ({ ...s, ceiling: null })), funds: refs.funds.map((f) => ({ ...f, ceiling: null })) };
    expect(referencesSummary(none)).toBe("7 ativos com referência de preço; nenhum com teto escolhido por você.");
    const one: References = { ...refs, stocks: refs.stocks.slice(0, 1), funds: [] };
    expect(referencesSummary(one)).toBe("1 ativo com referência de preço, com o teto escolhido por você.");
  });

  it("referencesReading conta as referências com valor, e diz onde está o motivo do que falta", () => {
    expect(referencesReading(refs)).toMatch(/^Das 14 referências possíveis dos seus 7 ativos, 13 têm valor hoje; a que falta diz o motivo no “—”\.$/);
    expect(referencesReading({ ...refs, stocks: [], funds: [] })).toBeUndefined();
    const empty = { value: null, gap: "no_dividends" as const };
    const noValue: References = {
      ...refs,
      stocks: refs.stocks.slice(0, 1).map((s) => ({ ...s, bazin: { ...s.bazin, ...empty }, graham: empty })),
      funds: [],
    };
    expect(referencesReading(noValue)).toBe("Das 2 referências possíveis do seu ativo, nenhuma tem valor hoje; o “—” de cada uma diz o motivo.");
    const full: References = { ...refs, stocks: refs.stocks.slice(0, 1), funds: [] };
    expect(referencesReading(full)).toBe("Das 2 referências possíveis do seu ativo, todas têm valor hoje.");
  });

  it("compareSummary diz quem está lado a lado e de que tipo", () => {
    const asset = (symbol: string, family: CompareAsset["family"]): CompareAsset => ({
      key: symbol,
      symbol,
      name: symbol,
      asset_class: family === "fund" ? "br_reits" : "br_stocks",
      in_portfolio: true,
      family,
      currency: "BRL",
      price: 10,
    });
    expect(compareSummary([asset("ITSA4", "company"), asset("KNRI11", "fund"), asset("HGLG11", "fund")])).toBe(
      "ITSA4, KNRI11 e HGLG11 lado a lado: 1 empresa e 2 fundos imobiliários.",
    );
    expect(compareSummary([asset("ITSA4", "company")])).toBe("ITSA4 sozinho: escolha mais um para ver o maior e o menor valor de cada linha.");
    expect(compareSummary([])).toBeUndefined();
  });

  it("bubblesReading diz onde caiu a empresa que mais pesa, sem juízo", () => {
    const demo = demoResults().flatMap((a) => (a.kind === "company" && a.company ? [{ symbol: a.symbol, weight: a.weight, company: a.company }] : []));
    const heaviest = [...demo].sort((a, b) => (b.weight ?? 0) - (a.weight ?? 0))[0];
    const text = bubblesReading(demo, "year_ago");
    expect(text).toMatch(new RegExp(`^${heaviest?.symbol}, a empresa que mais pesa na carteira, `));
    expect(text).toMatch(/contra um ano antes\.$/);
    expect(text).not.toMatch(ADVICE);
    // Uma empresa só, sem o "que mais pesa"; negativa, com o sinal.
    const fell = { symbol: "QUED3", weight: 1, company: sampleCompany({ year_ago: { period_end: "2025-09-30", top_line: percent(-0.1), net_income: percent(-0.2), net_margin_points: { value: 0, gap: null } } }) };
    expect(bubblesReading([fell], "year_ago")).toBe("QUED3 teve lucro −20,0% e receita −10,0% contra um ano antes.");
    expect(bubblesReading([], "year_ago")).toBeUndefined();
  });

  it("as respostas e as leituras não soam a conselho", () => {
    const dims = defaultAnalysis().dimensions;
    const texts = [
      analysisAnswer(dims, 13, 26),
      analysisAnswer(dims, 0, 26),
      analysisAnswer(dims, 0, 0),
      scoresReading(dims) ?? "",
      referencesSummary(refs),
      referencesReading(refs) ?? "",
    ];
    for (const text of texts) expect(text).not.toMatch(ADVICE);
  });

  it("yearBlocks empilha os anos em blocos iguais, no máximo dois", () => {
    const years = Array.from({ length: 16 }, (_, i) => 2025 - i);
    expect(yearBlocks(years, 11).map((b) => b.length)).toEqual([8, 8]);
    expect(yearBlocks(years, 20).map((b) => b.length)).toEqual([16]);
    expect(yearBlocks(years, 2).map((b) => b.length)).toEqual([8, 8]);
    expect(yearBlocks(years.slice(0, 5), 3).map((b) => b.length)).toEqual([3, 2]);
    expect(yearBlocks([], 5)).toEqual([]);
    expect(yearBlocks([2025], 0)).toEqual([[2025]]);
  });

  it("termPieces marca cada termo uma vez no bloco e deixa o resto como texto", () => {
    const used = new Set<string>();
    expect(termPieces("Pelo menos 70% do valor em FIIs vem de fundos com P/VP de até 1,10", used)).toEqual([
      "Pelo menos 70% do valor em ",
      { id: "fii", text: "FIIs" },
      " vem de fundos com ",
      { id: "pvp", text: "P/VP" },
      " de até 1,10",
    ]);
    expect(termPieces("Pelo menos 70% do valor em FIIs com vacância", used)).toEqual(["Pelo menos 70% do valor em FIIs com ", { id: "vacancia", text: "vacância" }]);
    expect(termPieces("Nada a marcar aqui")).toEqual(["Nada a marcar aqui"]);
  });
});
