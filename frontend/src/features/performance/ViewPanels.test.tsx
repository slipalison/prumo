import { screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Attribution, NetWorth, Performance, PerformanceYear, YearIndex } from "../../api/performanceTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { sampleAttribution, sampleClasses, sampleNetWorth, samplePerformance } from "../../test/performanceHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * As visões novas do Desempenho (docs/design.md, "6. Desempenho"): 12 meses
 * móveis contra o CDI (no ano a ano), a ponte do patrimônio mês a mês e de
 * onde veio o retorno. Carteira FICTÍCIA.
 */

function serve({
  worth = sampleNetWorth(),
  perf = samplePerformance(),
  attribution = sampleAttribution(),
}: { worth?: NetWorth; perf?: Performance; attribution?: Attribution | (() => Response) } = {}) {
  server.use(
    http.get("/api/v1/history/net-worth", () => HttpResponse.json(worth)),
    http.get("/api/v1/performance", () => HttpResponse.json(perf)),
    http.get("/api/v1/performance/classes", () => HttpResponse.json(sampleClasses())),
    http.get("/api/v1/performance/attribution", () =>
      typeof attribution === "function" ? attribution() : HttpResponse.json(attribution),
    ),
  );
}

async function open() {
  const rendered = renderApp("desempenho");
  await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
  return rendered;
}

/** Tudo o que se vê ou se ouve dentro de `root`: o texto e os rótulos. */
function heard(root: HTMLElement): string[] {
  const texts = [root.textContent ?? ""];
  for (const element of root.querySelectorAll("*")) {
    for (const attribute of ["aria-label", "title", "alt"]) {
      const value = element.getAttribute(attribute);
      if (value) texts.push(value);
    }
  }
  return texts;
}

const CLASS_TITLE = "Fundos Imobiliários trouxe 1,88 p.p. dos 1,23% da carteira desde 23/11/2026; Criptomoedas tirou 0,65 p.p.";

describe("De onde veio o retorno", () => {
  it("por classe: o título diz quem trouxe e quem tirou; as barras somam a carteira, na última linha", async () => {
    serve();
    await open();
    const panel = await screen.findByRole("region", { name: CLASS_TITLE });
    expect(panel).toHaveAccessibleDescription(
      /^Contribuição ? de cada classe para a rentabilidade da carteira, em pontos percentuais ?, de 23\/11\/2026 a 25\/11\/2026$/,
    );
    // Os dois termos, uma vez, no subtítulo.
    expect(within(panel).getByRole("button", { name: "Contribuição" })).toBeInTheDocument();
    expect(within(panel).getByRole("button", { name: "pontos percentuais" })).toBeInTheDocument();
    const list = within(panel).getByRole("list", { name: /^Fundos Imobiliários trouxe/ });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveTextContent("Fundos Imobiliários+1,88 p.p.peso médio 69,3%rendeu +2,15%");
    expect(rows[0]).toHaveClass("is-focus");
    expect(rows[1]).toHaveTextContent("Criptomoedasdesde 24/11−0,65 p.p.");
    expect(rows[2]).toHaveTextContent("Sua carteira+1,23 p.p.");
    expect(rows[2]).toHaveClass("is-total");
    // A soma das barras é a carteira: 1,88 − 0,65 = 1,23.
    expect(within(panel).queryByRole("table")).toBeNull();
  });

  it("por ativo: os que trouxeram e tiraram com barra e a tabela inteira aberta; a escolha fica lembrada", async () => {
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: CLASS_TITLE });
    await user.click(within(panel).getByRole("button", { name: "Por ativo" }));
    expect(panel).toHaveAccessibleName(
      "KNRI11 trouxe 1,60 p.p. dos 1,23% da carteira desde 23/11/2026; BTC tirou 0,65 p.p.",
    );
    expect(panel).toHaveAccessibleDescription(/^Contribuição ? de cada ativo para a rentabilidade da carteira/);
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}desempenho.atribuicao`)).toBe("assets");
    const table = within(panel).getByRole("table", { name: /cada ativo no período/ });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveTextContent("KNRI11Fundos Imobiliários+1,60 p.p.69,3%+2,40%");
    // Só recebeu provento depois de vender: a contribuição conta, a rentabilidade não tem dia.
    expect(rows[1]).toHaveTextContent("HGLG11Fundos Imobiliários · só proventos+0,28 p.p.0,0%sem dia com dinheiro");
    expect(rows[2]).toHaveTextContent("BTCCriptomoedas · desde 24/11−0,65 p.p.");
    const bars = within(panel).getByRole("list", { name: /^KNRI11 trouxe/ });
    expect(within(bars).getAllByRole("listitem").at(-1)).toHaveTextContent("Sua carteira+1,23 p.p.");
  });

  it("sem série, o estado vazio; com erro, tentar de novo", async () => {
    let fail = true;
    serve({
      attribution: () =>
        fail
          ? HttpResponse.json({ code: "internal", message: "falhou" }, { status: 500 })
          : HttpResponse.json(sampleAttribution({ window: null, total_pp: null, classes: [], assets: [] })),
    });
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: "De onde veio a rentabilidade" });
    expect(await within(panel).findByRole("alert")).toHaveTextContent("Não consegui carregar a contribuição");
    fail = false;
    await user.click(within(panel).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(panel).findByText("A contribuição aparece com dois fechamentos no período.")).toBeInTheDocument();
  });
});

function index(months: Array<number | null>): YearIndex {
  return { months, accumulated: months, return_percent: null, accumulated_percent: null, as_of: null };
}

const n = null;
const months = (value: number, count = 12) => Array.from({ length: 12 }, (_, i) => (i < count ? value : null));

/** Dois anos e um mês de série (15/11/2024 a 30/11/2026): 13 janelas de 12 meses. */
function longYears(): PerformanceYear[] {
  const year = (y: number, ret: Array<number | null>, cdi: Array<number | null>): PerformanceYear => ({
    year: y,
    months: ret,
    return_percent: 0,
    cdi_percent: null,
    accumulated: ret,
    accumulated_percent: 0,
    benchmarks: { cdi: index(cdi) },
  });
  return [
    year(2024, [n, n, n, n, n, n, n, n, n, n, 1, 1], [n, n, n, n, n, n, n, n, n, n, 1, 1]),
    year(2025, months(1.2), months(1)),
    year(2026, [0.2, 0.2, 0.2, 2, 2, 2, 2, 2, 2, 2, 2, n], months(1, 11)),
  ];
}

describe("Ano a ano, 12 meses móveis", () => {
  it("conta as janelas acima do CDI; sem o Comparar com, com a última, a maior e a menor diferença", async () => {
    serve({ perf: samplePerformance({ years: longYears(), window: { from: "2024-11-15", to: "2026-11-30" } }) });
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI/ });
    await user.click(within(panel).getByRole("button", { name: "12 meses móveis (visão)" }));
    expect(panel).toHaveAccessibleName("Em 12 das últimas 13 janelas de 12 meses, a carteira rendeu acima do CDI");
    expect(panel).toHaveAccessibleDescription(/a cada fim de mês, de nov\/2025 a nov\/2026$/);
    expect(within(panel).queryByRole("combobox", { name: "Comparar com" })).toBeNull();
    expect(within(panel).getByText("Última janela", { selector: "dt" }).closest("div")).toHaveTextContent(
      /acima do CDI, dez\/2025 a nov\/2026/,
    );
    expect(within(panel).getByRole("img", { name: /^Em 12 das últimas 13 janelas/ })).toBeInTheDocument();
    expect(within(panel).getByTestId("chart-ends")).toHaveTextContent("CDI");
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}desempenho.ano-a-ano`)).toBe("rolling");
  });

  it("série curta: sem conclusão e sem linha", async () => {
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI/ });
    await user.click(within(panel).getByRole("button", { name: "12 meses móveis (visão)" }));
    expect(panel).toHaveAccessibleName("Rentabilidade em 12 meses contra o CDI, mês a mês");
    expect(within(panel).getByText(/A linha aparece com duas janelas de 12 meses/)).toBeInTheDocument();
  });
});

describe("Patrimônio, mês a mês", () => {
  it("o título soma o aporte e o mercado; cada mês com aporte, mercado, proventos e a soma", async () => {
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^O mercado tirou/ });
    await user.click(within(panel).getByRole("button", { name: "Mês a mês" }));
    expect(panel).toHaveAccessibleName(
      /^Desde o começo, o aporte somou R\$\s1,5\smil e o mercado tirou R\$\s10,00; o mercado não passou do aporte em nenhum mês$/,
    );
    expect(panel).toHaveAccessibleDescription(/^Variação do patrimônio em cada mês: aporte, mercado e proventos, em reais/);
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}desempenho.patrimonio`)).toBe("months");
    // A ponte do período continua em cima.
    expect(within(panel).getByText("Mercado", { selector: "dt" })).toBeInTheDocument();
    const table = within(panel).getByRole("table", { hidden: true });
    const row = within(table).getAllByRole("row", { hidden: true })[1] as HTMLElement;
    expect(row).toHaveTextContent(/nov\/2026 \(de 23\/11 a 25\/11\)\+R\$\s1\.500,00−R\$\s10,00\+R\$\s12,50\+R\$\s1\.502,50/);
    expect(within(panel).getByRole("img", { name: /^Desde o começo, o aporte somou/ })).toBeInTheDocument();
  });

  it("olho fechado: nenhum R$ nem sentido no título, no eixo, no balão e na tabela", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}desempenho.patrimonio`, "months");
    serve();
    await open();
    const panel = await screen.findByRole("region", { name: "Aporte, mercado e proventos, mês a mês, desde o começo" });
    for (const text of heard(panel)) {
      expect(text).not.toMatch(/R\$\s*\d/);
      expect(text).not.toMatch(/[+−]R\$/);
    }
    expect(within(panel).getAllByText("R$ ••••").length).toBeGreaterThan(0);
  });

  it("com resgate no mês, o aporte vai para baixo do zero", async () => {
    const worth = sampleNetWorth({
      points: [
        { date: "2026-09-30", market_value: 2000, invested: 2000, gain: 0, income: 0, partial: false },
        { date: "2026-10-31", market_value: 1100, invested: 1000, gain: 100, income: 0, partial: false },
      ],
      summary: { ...(sampleNetWorth().summary as NonNullable<NetWorth["summary"]>), from: "2026-09-30", to: "2026-10-31" },
    });
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}desempenho.patrimonio`, "months");
    serve({ worth });
    await open();
    const panel = await screen.findByRole("region", { name: /^Desde 30\/09\/2026, as retiradas passaram dos aportes em R\$\s1\smil/ });
    const contribution = panel.querySelector(".bridge-bars__part.is-contributions") as SVGRectElement;
    const market = panel.querySelector(".bridge-bars__part.is-market") as SVGRectElement;
    expect(contribution).not.toBeNull();
    expect(market).not.toBeNull();
    // O valor do maior mês vem escrito: a soma de outubro.
    expect(panel.querySelector(".bridge-bars__value")).toHaveTextContent("−R$ 900,00");
  });
});
