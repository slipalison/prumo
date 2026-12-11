import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { Risk } from "../../api/riskTypes";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { answer, howToRead, openRisk, serveRisk } from "../../test/riskPages";
import { largeRisk, sampleRisk } from "../../test/riskHandlers";
import { resetRiskWindow } from "./riskWindow";

afterEach(resetRiskWindow);

const open = () => openRisk("desempenho/risco-de-onde-vem");

/** O título do risco × retorno na carteira de exemplo: os sete ativos oscilam mais que ela. */
const SPREAD = "Os 7 ativos oscilaram mais que a carteira inteira (8,4% ao ano)";

const follows = (a: HTMLElement, b: HTMLElement) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

describe("Risco › de onde vem", () => {
  it("a resposta primeiro: as maiores partes do risco, depois o risco × retorno e a tabela inteira", async () => {
    serveRisk(sampleRisk());
    await open();
    const shares = await screen.findByRole("region", { name: "ITSA4 responde por 61,2% do risco com 23,3% do peso" });
    const chart = await screen.findByRole("region", { name: SPREAD });
    const table = await screen.findByRole("region", { name: "Por ativo" });
    expect(follows(shares, chart)).toBe(true);
    expect(follows(chart, table)).toBe(true);
    for (const panel of [shares, chart, table]) expect(panel.querySelector("details")).toBeNull();
  });

  it("as maiores partes do risco em barras duplas com o peso, e a leitura soma as cinco", async () => {
    serveRisk(sampleRisk());
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: "ITSA4 responde por 61,2% do risco com 23,3% do peso" });
    expect(panel).toHaveAccessibleDescription(
      "Parte do risco (a primeira barra) e peso (a segunda) dos 5 ativos que mais pesam na oscilação da carteira de hoje",
    );
    await user.click(within(panel).getByRole("button", { name: "Parte do risco" }));
    expect(within(panel).getAllByRole("status").some((tip) => /fatia da oscilação da carteira/.test(tip.textContent ?? ""))).toBe(true);
    const items = within(within(panel).getByRole("list")).getAllByRole("listitem");
    expect(items).toHaveLength(5);
    expect(items[0]).toHaveTextContent("ITSA461,2% do risco23,3% do peso");
    expect(items[1]).toHaveTextContent("BTC9,2% do risco0,6% do peso");
    // As duas barras na mesma escala: a maior delas (61,2%) vai até o fim.
    const bars = (items[0] as HTMLElement).querySelectorAll<HTMLElement>(".risk-shares__bar");
    expect(bars[0]?.style.width).toBe("100%");
    expect(Number.parseFloat(bars[1]?.style.width ?? "")).toBeCloseTo((23.31 / 61.2) * 100, 1);
    expect((items[0] as HTMLElement).querySelector(".risk-shares__bars")).toHaveAttribute("aria-hidden", "true");
    const reading = howToRead(panel);
    expect(reading.yours).toBe(
      "Os 5 ativos de maior parte respondem juntos por 91,8% do risco com 27,4% do peso: pesam mais na oscilação da carteira do que no valor dela.",
    );
    expect(reading.measures).toMatch(/As partes de todos somam 100%\.$/);
  });

  it("o risco × retorno abre com todos os ativos, cada um com o nome e a cor da classe", async () => {
    serveRisk(sampleRisk());
    await open();
    const panel = await screen.findByRole("region", { name: SPREAD });
    expect(panel).toHaveAccessibleDescription(
      "Volatilidade ao ano × retorno em 12 meses; cada círculo é um ativo, e a área é o peso; a cor é a classe",
    );
    // Os dois eixos são apresentados com o termo, uma vez, no subtítulo.
    expect(within(panel).getByRole("button", { name: "Volatilidade" })).toBeInTheDocument();
    expect(within(panel).getByRole("button", { name: "retorno" })).toBeInTheDocument();
    const group = within(panel).getByRole("group", { name: "Ativos no gráfico" });
    expect(within(group).getByRole("button", { name: "Todos" })).toHaveAttribute("aria-pressed", "true");
    const chart = within(panel).getByRole("img", { name: new RegExp(`^${SPREAD.replace(/[()]/g, "\\$&")}`) });
    const bubbles = [...chart.querySelectorAll<HTMLElement>(".bubble--asset")];
    expect(bubbles).toHaveLength(7);
    // Todo ativo com o nome à vista, nenhum como destaque.
    expect(bubbles.map((b) => b.textContent).sort()).toEqual(["BTC", "BTLG11", "HGLG11", "ITSA4", "KNRI11", "MXRF11", "TRXF11"]);
    expect(chart.querySelectorAll(".bubble--asset.is-named")).toHaveLength(0);
    // A cor é a da classe; o Ibovespa vira contexto (cinza), com o nome.
    const knri = chart.querySelector<HTMLElement>("[data-key='a-knri']");
    expect(knri).toHaveClass("has-color");
    expect(knri?.style.getPropertyValue("--bubble-color")).toBe("var(--c-br_reits)");
    expect(chart.querySelector<HTMLElement>("[data-key='a-btc']")?.style.getPropertyValue("--bubble-color")).toBe("var(--c-crypto)");
    const ibov = chart.querySelector<HTMLElement>("[data-key='benchmark']");
    expect(ibov?.style.getPropertyValue("--bubble-color")).toBe("var(--series-context)");
    expect(ibov).toHaveTextContent("Ibovespa");
    // A chave das cores: só as classes que estão no desenho.
    const key = within(panel).getByRole("list", { name: "Cor de cada classe" });
    expect(within(key).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Ações Nacionais",
      "Fundos Imobiliários",
      "Criptomoedas",
    ]);
    // A leitura ensina os eixos com as duas pontas do próprio dado.
    expect(howToRead(panel).yours).toBe(
      "Mais à direita está BTC, quem mais oscilou (48,6% ao ano), com retorno de +32,50%; mais à esquerda, MXRF11 (9,8% ao ano), com +11,20%.",
    );
  });

  it("na visão Destaques, os ativos ficam cinza e só os cinco do risco levam o nome; a escolha é lembrada", async () => {
    serveRisk(sampleRisk());
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: SPREAD });
    await user.click(within(within(panel).getByRole("group", { name: "Ativos no gráfico" })).getByRole("button", { name: "Destaques" }));
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}risco.risco-retorno`)).toBe("destaques");
    expect(panel).toHaveAccessibleDescription(
      "Volatilidade ao ano × retorno em 12 meses; cada círculo é um ativo, e a área é o peso; com nome, os 5 com a maior parte do risco",
    );
    expect(within(panel).queryByRole("list", { name: "Cor de cada classe" })).toBeNull();
    // O resumo do leitor de tela começa pela conclusão.
    const chart = within(panel).getByRole("img", { name: /^Os 7 ativos oscilaram mais que a carteira inteira.*Risco × retorno em 12 meses/ });
    expect(chart).toHaveAccessibleName(expect.stringContaining("ITSA4, volatilidade 21,4% ao ano, retorno +18,20%"));
    expect(chart).toHaveAccessibleName(expect.stringContaining("Sua carteira, volatilidade 8,4% ao ano"));
    expect(chart).toHaveAccessibleName(expect.stringContaining("Ibovespa"));
    expect(chart.querySelectorAll(".bubble--asset")).toHaveLength(7);
    expect(chart.querySelectorAll(".bubble--asset.has-color")).toHaveLength(0);
    expect(chart.querySelector(".bubble--portfolio")).not.toBeNull();
    expect(chart.querySelector(".bubble--benchmark")).not.toHaveClass("has-color");
    // Só os cinco com a maior parte do risco levam o nome (os mesmos do painel ao lado); os outros, no ponteiro.
    const named = [...chart.querySelectorAll(".bubble--asset.is-named")].map((b) => b.getAttribute("data-key"));
    expect(named.sort()).toEqual(["a-btc", "a-btlg", "a-hglg", "a-itsa", "a-trxf"]);
    expect((chart.querySelector("[data-key='a-btc']") as HTMLElement).textContent).toBe("BTC");
    const knri = chart.querySelector("[data-key='a-knri']") as HTMLElement;
    expect(knri.textContent).toBe("");
    fireEvent.pointerEnter(knri);
    expect(knri).toHaveTextContent("KNRI11");
    const tip = chart.querySelector(".bubble-chart__tooltip") as HTMLElement;
    expect(tip).toHaveTextContent("KNRI11");
    expect(tip).toHaveTextContent("12,8% ao ano");
    expect(tip).toHaveTextContent("+9,70%");
    expect(tip).toHaveTextContent("1,2%");
    fireEvent.pointerLeave(chart);
    expect(chart.querySelector(".bubble-chart__tooltip")).toBeNull();
    fireEvent.pointerDown(chart.querySelector("[data-key='portfolio']") as HTMLElement);
    expect(chart.querySelector(".bubble-chart__tooltip")).toHaveTextContent("Sua carteira");
  });

  it("a tabela por ativo traz a carteira, o Ibovespa e por que cada ativo tem ou não número", async () => {
    serveRisk(sampleRisk());
    await open();
    const panel = await screen.findByRole("region", { name: "Por ativo" });
    const table = within(panel).getByRole("table");
    // Os termos, uma vez, no cabeçalho de cada coluna.
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Ativo",
      "Parte do risco",
      "Peso",
      "Volatilidade ao ano",
      "Retorno",
      "Maior queda",
    ]);
    for (const name of ["Parte do risco", "Volatilidade ao ano", "Retorno", "Maior queda"]) {
      expect(within(table).getByRole("button", { name })).toBeInTheDocument();
    }
    // A carteira e o Ibovespa no topo; depois da maior parte do risco para a menor, e quem está fora da conta no fim.
    const names = within(table)
      .getAllByRole("rowheader")
      .map((cell) => cell.textContent?.split(/(?=Sem preço)/)[0]);
    expect(names).toEqual(["Sua carteira", "Ibovespa", "ITSA4", "BTC", "HGLG11", "BTLG11", "TRXF11", "KNRI11", "MXRF11", "Tesouro IPCA+ 2035"]);
    // Com poucos ativos, a tabela vem inteira.
    expect(within(panel).queryByRole("button", { name: /Mostrar/ })).toBeNull();
    const portfolio = within(table).getByRole("row", { name: /^Sua carteira/ });
    expect(portfolio).toHaveTextContent("8,4%");
    expect(portfolio).toHaveTextContent("100%");
    const ibov = within(table).getByRole("row", { name: /^Ibovespa/ });
    expect(ibov).toHaveTextContent("04/03/26 a 08/04/26 · ainda não recuperou");
    const itsa = within(table).getByRole("row", { name: /^ITSA4/ });
    expect(itsa).toHaveTextContent("23,3%");
    expect(itsa).toHaveTextContent("21,4%");
    expect(itsa).toHaveTextContent("+18,20%");
    expect(itsa).toHaveTextContent("−14,10%");
    expect(itsa).toHaveTextContent("61,2%");
    expect(itsa).toHaveTextContent("04/03/26 a 08/04/26 · recuperou em 21/05/26");
    expect(itsa.querySelector(".risk-dd")).toHaveAttribute(
      "title",
      "Do pico ao fundo: de 04/03/2026 a 08/04/2026; recuperou em 21/05/2026",
    );
    const cdb = within(table).getByRole("row", { name: /^Tesouro IPCA\+ 2035/ });
    expect(cdb).toHaveTextContent("Sem preço de mercado");
    expect(cdb).toHaveClass("risk-row--muted");
    expect(howToRead(panel).yours).toBe(
      "Dos 8 ativos, 7 têm preço bastante para medir na janela e 7 entram na conta da parte do risco; os outros dizem o motivo na própria linha.",
    );
  });

  it("carteira grande: a tabela vem inteira, e qualquer coluna ordena, com as referências no topo", async () => {
    serveRisk((window) => largeRisk(window as Risk["window"]));
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: "Por ativo" });
    expect(panel).toHaveAccessibleDescription("36 ativos, por Parte do risco, maior primeiro");
    const assets = () => within(panel).getByRole("table");
    expect(within(assets()).getAllByRole("row")).toHaveLength(1 + 2 + 36);
    expect(within(panel).queryByRole("button", { name: /Mostrar/ })).toBeNull();
    // O segmentado saiu: a ordem é o "Ordenar por" e os cabeçalhos.
    expect(within(panel).queryByRole("group", { name: "Ordem da tabela" })).toBeNull();
    expect(within(assets()).getByRole("columnheader", { name: /Parte do risco/ })).toHaveAttribute("aria-sort", "descending");
    // Fora da conta (no fim, pelo peso): o CDB (sem série) e o título com juros semestrais.
    const names = () => within(assets()).getAllByRole("rowheader").map((cell) => cell.textContent ?? "");
    expect(names().at(-2)).toMatch(/^CDB Banco Fictício/);
    expect(within(assets()).getByRole("row", { name: /^CDB Banco Fictício/ })).toHaveTextContent("Sem preço de mercado");
    expect(within(assets()).getByRole("row", { name: /^Tesouro IPCA\+ com Juros/ })).toHaveTextContent("Paga juros");
    // Pelo peso (a ordem da Carteira), o CDB, que pesa mais, sobe; a carteira e o Ibovespa ficam no topo.
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Peso");
    expect(panel).toHaveAccessibleDescription("36 ativos, por Peso, maior primeiro");
    expect(names().slice(0, 2)).toEqual(["Sua carteira", "Ibovespa"]);
    const weights = () =>
      within(assets())
        .getAllByRole("row")
        .slice(3)
        .map((row) => Number.parseFloat((within(row).getAllByRole("cell")[1]?.textContent ?? "0").replace(",", ".")));
    expect(weights()).toEqual([...weights()].sort((a, b) => b - a));
    expect(window.localStorage.getItem("prumo.sort.v1.risco.ativos")).toBe('{"by":"weight","dir":"desc"}');
    // O ponteiro acha o ativo pela chave da linha, não pela posição: depois de ordenar, destaca o certo.
    const cdb = within(assets()).getByRole("row", { name: /^CDB Banco Fictício/ });
    fireEvent.pointerOver(within(cdb).getByRole("rowheader"));
    expect(cdb).toHaveClass("is-pointed");
    expect(within(assets()).getAllByRole("row").filter((row) => row.classList.contains("is-pointed"))).toHaveLength(1);
    // O segundo clique no cabeçalho inverte; as referências não se movem.
    await user.click(within(assets()).getByRole("button", { name: "Peso" }));
    expect(weights()).toEqual([...weights()].sort((a, b) => a - b));
    expect(names().slice(0, 2)).toEqual(["Sua carteira", "Ibovespa"]);
  });

  it("a escolha antiga do segmentado (Peso) abre a tabela pelo peso", async () => {
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}risco.por-ativo`, "peso");
    serveRisk((window) => largeRisk(window as Risk["window"]));
    await open();
    const panel = await screen.findByRole("region", { name: "Por ativo" });
    expect(panel).toHaveAccessibleDescription("36 ativos, por Peso, maior primeiro");
    expect(window.localStorage.getItem("prumo.sort.v1.risco.ativos")).toBe('{"by":"weight","dir":"desc"}');
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}risco.por-ativo`)).toBeNull();
  });

  it("explica o que falta em vez de inventar número", async () => {
    const base = sampleRisk();
    const itsa = base.assets[1];
    const btc = base.assets[7];
    if (!itsa || !btc || !itsa.metrics || !base.portfolio) throw new Error("fixture");
    serveRisk({
      ...base,
      portfolio: { ...base.portfolio, full_window: false, from: "2026-02-10", volatility_percent: null, return_percent: null, drawdown: null, returns: 12 },
      model: null,
      assets: [
        { ...itsa, status: "short", metrics: { ...itsa.metrics, returns: 12, volatility_percent: null, return_percent: null, drawdown: null }, risk_share_percent: null, in_correlation: false },
        { ...btc, metrics: btc.metrics ? { ...btc.metrics, full_window: false, from: "2026-02-10", drawdown: null } : null, risk_share_percent: null, in_correlation: false },
        { ...btc, asset_id: "a-bond", label: "Tesouro IPCA+ com Juros Semestrais 2035", status: "pays_along_the_way", metrics: null, risk_share_percent: null, in_correlation: false },
      ],
      correlation: { asset_ids: [], values: [], top_pairs: [] },
    });
    await open();
    const table = within(await screen.findByRole("region", { name: "Por ativo" })).getByRole("table");
    expect(within(table).getByRole("row", { name: /^ITSA4/ })).toHaveTextContent("Histórico curto: 12 pregões na janela (o mínimo é 20)");
    const btcRow = within(table).getByRole("row", { name: /^BTC/ });
    expect(btcRow).toHaveTextContent("Histórico desde 10/02/2026");
    expect(btcRow).toHaveTextContent("Sem queda");
    expect(within(table).getByRole("row", { name: /^Tesouro IPCA\+ com Juros/ })).toHaveTextContent("Paga juros ou renda no caminho");
    const shares = await screen.findByRole("region", { name: "As maiores partes do risco" });
    expect(shares).toHaveTextContent("Aparecem com ativos que tenham histórico na janela inteira");
    expect(howToRead(shares).yours).toBeNull();
    expect(howToRead(shares).measures).not.toBeNull();
    // Sem parte do risco calculada, nada de resposta inventada no topo.
    expect(answer()).toBeNull();
    // A carteira sem número fica fora do gráfico; o BTC continua, e o título diz só o que o gráfico é.
    const chart = within(await screen.findByRole("region", { name: "Risco × retorno em 12 meses" })).getByRole("img");
    expect(chart.querySelector(".bubble--portfolio")).toBeNull();
  });

  it("sem ativo com preço, o gráfico diz do que precisa", async () => {
    const base = sampleRisk();
    serveRisk({
      ...base,
      benchmark: null,
      assets: base.assets.filter((a) => a.status !== "ok"),
      correlation: { asset_ids: [], values: [], top_pairs: [] },
    });
    await open();
    const panel = await screen.findByRole("region", { name: "Risco × retorno em 12 meses" });
    expect(panel).toHaveTextContent("O gráfico aparece com um ativo que tenha pelo menos 20 pregões");
    expect(howToRead(panel).yours).toBeNull();
  });
});
