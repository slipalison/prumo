import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";
import { REBUILD_POLL_MS, whileRebuilding } from "../../api/performance";
import type { ClassesPerformance, NetWorth, Performance, PerformanceYear } from "../../api/performanceTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import {
  emptyClasses,
  sampleClasses,
  sampleNetWorth as worthFixture,
  samplePerformance as perfFixture,
} from "../../test/performanceHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { isoDay, spansYears } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { direction } from "../../lib/story";

/** O painel da rentabilidade: o título é a conclusão, que muda com o dado. */
const RETURNS = /^A carteira (rendeu|caiu)|^Rentabilidade da carteira/;
/** O painel do patrimônio: o título diz o que o mercado fez (ou só o que é, com o olho fechado). */
const WORTH = /^O mercado|^Patrimônio × aportado/;
/** O painel das classes: o título conta quantas bateram o índice. */
const CLASSES = /rendeu (acima|abaixo|igual)|classes? rend|^Rentabilidade por classe|^Por classe/;
/** O painel do ano a ano: o título conta os meses acima do índice escolhido. */
const YEARS = /^A carteira ficou acima|^Ano a ano|^Ainda não há mês/;

/** Os caminhos pedidos, na ordem. */
let asked: string[] = [];

function serve(worth: NetWorth, perf: Performance, classes: ClassesPerformance = sampleClasses()) {
  asked = [];
  const path = (request: Request) => {
    const url = new URL(request.url);
    asked.push(url.pathname + url.search);
  };
  server.use(
    http.get("/api/v1/history/net-worth", ({ request }) => {
      path(request);
      return HttpResponse.json(worth);
    }),
    http.get("/api/v1/performance", ({ request }) => {
      path(request);
      return HttpResponse.json(perf);
    }),
    http.get("/api/v1/performance/classes", ({ request }) => {
      path(request);
      return HttpResponse.json(classes);
    }),
  );
}

async function open() {
  const rendered = renderApp("desempenho");
  await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
  return rendered;
}

/** Os números da rentabilidade (o período do chip e desde o início), em cima do gráfico dela. */
async function returnStats() {
  await screen.findByRole("region", { name: RETURNS });
  return waitFor(() => {
    const strip = document.querySelector<HTMLElement>(".return-stats");
    if (!strip) throw new Error("Sem os números da rentabilidade");
    return strip;
  });
}

/**
 * Um dos números que antes ficavam no resumo do topo e hoje moram junto do
 * gráfico que os desenha: a rentabilidade (do período e desde o início) no
 * painel dela; patrimônio, aplicado, ganho e proventos no grupo "Hoje" do
 * painel do patrimônio. O rótulo é o `dt`; o número, o detalhe e o ⓘ ficam na
 * mesma caixa.
 */
async function stat(label: string) {
  const scope = ["Patrimônio", "Aplicado", "Ganho", "Proventos"].includes(label)
    ? within(await screen.findByRole("region", { name: WORTH })).getByRole("group", { name: "Hoje" })
    : await returnStats();
  return within(scope).getByText(label, { selector: "dt" }).closest("div") as HTMLElement;
}

/** O título dos sinais vitais (a resposta da tela nos 12 meses), quando ele já tem o número. */
async function vitalsTitle() {
  return waitFor(() => {
    const title = document.querySelector(".vital-signs .panel__title");
    expect(title).not.toHaveTextContent("Sinais vitais da carteira");
    return title as HTMLElement;
  });
}

/** Abre o ⓘ de nome `name` dentro de `root` e devolve o texto que ele mostra. */
async function openTip(user: ReturnType<typeof userEvent.setup>, root: HTMLElement, name: string) {
  const button = within(root).getByRole("button", { name });
  await user.click(button);
  // Cada ⓘ tem a própria região de estado; a deste botão é a que ele controla.
  return document.getElementById(button.getAttribute("aria-controls") ?? "") as HTMLElement;
}

afterEach(() => vi.restoreAllMocks());

describe("Desempenho", () => {
  it("está na navegação e abre pela rota", async () => {
    serve(worthFixture(), perfFixture());
    await open();
    const nav = screen.getByRole("navigation", { name: "Principal" });
    expect(within(nav).getByRole("link", { name: "Desempenho" })).toHaveAttribute("aria-current", "page");
    expect(document.title).toBe("Rentabilidade · Desempenho · Prumo");
  });

  it("sem patrimônio, explica de onde a série começa", async () => {
    serve(
      worthFixture({ starts_on: null, points: [], summary: null }),
      perfFixture({ starts_on: null, window: null, return_percent: null, benchmarks: [], points: [], years: [], summary: { twelve_months: null, since_start: null } }),
      emptyClasses(),
    );
    await open();
    const heading = await screen.findByRole("heading", { name: "Ainda não há série" });
    const card = heading.closest("section") as HTMLElement;
    expect(within(card).getByRole("link", { name: "Carteira" })).toHaveAttribute("href", "#/carteira");
  });

  it("série nova: diz a data de início em vez de inventar número", async () => {
    const day = { from: "2026-11-25", to: "2026-11-25", return_percent: 0, cdi_percent: null, cdi_as_of: null, excess_over_cdi: null, percent_of_cdi: null, full_window: false };
    serve(
      worthFixture({
        starts_on: "2026-11-25",
        points: [{ date: "2026-11-25", market_value: 837, invested: 837, gain: 0, income: 0, partial: true }],
        summary: { from: null, to: "2026-11-25", start_value: 0, contributions: 837, market: 0, income: 0, end_value: 837, invested: 837, gain: 0, income_total: 0 },
      }),
      perfFixture({
        starts_on: "2026-11-25",
        window: { from: "2026-11-25", to: "2026-11-25" },
        return_percent: 0,
        points: [{ date: "2026-11-25", portfolio: 0, benchmarks: { cdi: 0, ipca: 0, ibov: 0 } }],
        summary: { twelve_months: day, since_start: { ...day, full_window: true } },
        years: [],
      }),
    );
    await open();
    expect(await screen.findByRole("note")).toHaveTextContent("A série começa em 25/11/2026.");
    expect(screen.getAllByText("Ainda não há dois fechamentos para comparar.")).toHaveLength(2);
    expect(screen.getByText("A linha aparece com dois fechamentos no período.")).toBeInTheDocument();
    expect(screen.getByText("A tabela aparece quando um mês tiver dois fechamentos.")).toBeInTheDocument();
    expect(screen.getByText("Hoje é parcial")).toBeInTheDocument();
  });

  it("mostra os números contra o CDI, o patrimônio e a tabela", async () => {
    serve(worthFixture(), perfFixture());
    const { user } = await open();
    // O primeiro número é o do período escolhido (12 meses), com a comparação composta contra o CDI dele.
    const year = await stat("Em 12 meses");
    expect(within(year).getByText("+1,23%")).toBeInTheDocument();
    expect(year).toHaveTextContent("1,13% acima do CDI");
    expect(year).toHaveTextContent("(1.215% do CDI)");
    // A comparação com o CDI leva a direção e o tom; o número fica sem cor.
    expect(within(year).getByText(/acima do CDI/)).toHaveClass("delta--good");
    expect(year).not.toHaveClass("stat--up");
    expect(year).toHaveTextContent("a série começa em 23/11/2026");
    expect(await openTip(user, year, "Sobre Em 12 meses")).toHaveTextContent(/De 23\/11\/2026 a 25\/11\/2026\. O CDI rendeu \+0,10% no período\./);
    const since = await stat("Desde o início");
    expect(within(since).getByText("−0,20%")).toBeInTheDocument();
    expect(since).toHaveTextContent("0,30% abaixo do CDI");
    expect(within(since).getByText(/abaixo do CDI/)).toHaveClass("delta--bad");
    expect(since).not.toHaveClass("stat--down");

    expect(await stat("Aplicado")).toHaveTextContent("R$ 1.500,00");
    expect(await stat("Proventos")).toHaveTextContent("R$ 12,50");
    const gain = await stat("Ganho");
    expect(gain).toHaveTextContent(/−R\$\s10,00/);
    expect(await openTip(user, gain, "Sobre Ganho")).toHaveTextContent(/os proventos recebidos ficam ao lado/);

    const worth = screen.getByRole("region", { name: WORTH });
    expect(worth).toHaveAccessibleName(/^O mercado tirou R\$\s10,00 dos R\$\s1,5\smil aportados desde o começo$/);
    expect(within(worth).getByText("Hoje é parcial")).toBeInTheDocument();
    expect(within(worth).getByRole("img", { name: /Patrimônio de 23\/11 a 25\/11: R\$\s1\.490,00, com R\$\s1\.500,00 aportados/ })).toBeInTheDocument();
    expect(await openTip(user, worth, "Como ler patrimônio × aportado")).toHaveTextContent(/O ponto de hoje \(25\/11\) usa o preço do momento/);

    const returns = screen.getByRole("region", { name: RETURNS });
    expect(within(returns).getByRole("img", { name: /carteira \+1,23%, CDI \+0,10%, IPCA sem dado, Ibovespa −0,43%, IFIX \+0,61%/ })).toBeInTheDocument();
    const notes = await openTip(user, returns, "De quando é cada índice");
    expect(notes).toHaveTextContent(/Ibovespa até 24\/11\/2026/);
    expect(notes).toHaveTextContent(/Ainda sem dado no período: IPCA/);

    const years = screen.getByRole("region", { name: "A carteira ficou acima do CDI em 1 de 3 meses" });
    const rows = within(within(years).getByRole("table")).getAllByRole("row");
    // Cabeçalho, e cada ano com a linha do CDI embaixo.
    expect(rows).toHaveLength(5);
    // Ano mais novo em cima.
    expect(within(rows[1] as HTMLElement).getByRole("rowheader")).toHaveTextContent("2026");
    expect(rows[1]).toHaveTextContent("−0,25%");
    expect(within(rows[1] as HTMLElement).getAllByText("sem dado")).toHaveLength(9);
    expect(within(rows[2] as HTMLElement).getByRole("rowheader")).toHaveTextContent("2026, CDI");
    expect(rows[2]).toHaveTextContent("+12,10%");
    expect(rows[3]).toHaveTextContent("+0,50%");
  });

  it("olho fechado: R$ mascarado na tela, na régua e no que o leitor de tela lê; percentuais ficam", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serve(worthFixture(), perfFixture());
    await open();
    // Com o olho fechado, o título não diz quanto nem para que lado o mercado foi.
    const worth = await screen.findByRole("region", { name: "Patrimônio × aportado desde o começo" });
    await within(await screen.findByRole("region", { name: CLASSES })).findByText("Fundos Imobiliários");
    const plot = within(worth).getByTestId("chart-plot");
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue({
      left: 0, top: 0, width: 300, height: 220, right: 300, bottom: 220, x: 0, y: 0, toJSON: () => ({}),
    });
    fireEvent.pointerMove(plot, { clientX: 150 });
    expect(plot.querySelector(".chart__tooltip")).toHaveTextContent("PatrimônioR$ ••••");
    expect(within(worth).getByTestId("chart-ends")).toHaveTextContent("PatrimônioR$ ••••");
    // Nada que se vê ou se ouve na tela traz um valor em reais.
    const main = document.querySelector("main") as HTMLElement;
    const heard = [main.textContent ?? ""];
    for (const element of main.querySelectorAll("*")) {
      for (const attribute of ["aria-label", "title", "alt"]) {
        const value = element.getAttribute(attribute);
        if (value) heard.push(value);
      }
    }
    for (const text of heard) expect(text).not.toMatch(/R\$\s*\d/);
    expect(within(worth).getByRole("img", { name: /R\$ ••••, com R\$ •••• aportados/ })).toBeInTheDocument();
    // O ganho e o mercado não dizem o sentido com o olho fechado.
    expect(within(await stat("Ganho")).queryByText(/^[+−]/)).toBeNull();
    const market = within(worth).getByText("Mercado", { selector: "dt" }).closest("div") as HTMLElement;
    expect(within(market).getByText("R$ ••••")).toBeInTheDocument();
    expect(market).not.toHaveClass("stat--down");
    // A rentabilidade continua à vista.
    expect(within(await stat("Em 12 meses")).getByText("+1,23%")).toBeInTheDocument();
    // A resposta do topo é feita de percentuais: fica (nos 12 meses, no título dos sinais vitais).
    expect(await vitalsTitle()).toHaveTextContent(/^Desde 23\/11\/2026, a carteira rendeu 1\.215% do CDI/);
  });

  it("rentabilidade: o título é a conclusão, a carteira é a linha da mensagem e cada linha tem o nome na ponta", async () => {
    serve(worthFixture(), perfFixture());
    await open();
    const returns = await screen.findByRole("region", { name: "A carteira rendeu 1.215% do CDI desde 23/11/2026" });
    // O subtítulo apresenta o método e cada índice com o termo do glossário (a marca pode ganhar um espaço no nome acessível).
    expect(returns).toHaveAccessibleDescription(
      /^Rentabilidade acumulada pelo método de cotas ?, contra CDI ?, IPCA ?, Ibovespa ? e IFIX ?, de 23\/11\/2026 a 25\/11\/2026$/,
    );
    for (const name of ["método de cotas", "CDI", "IPCA", "Ibovespa", "IFIX"]) {
      expect(within(returns).getAllByRole("button", { name }).filter((button) => button.classList.contains("term"))).toHaveLength(1);
    }
    // O resumo do leitor de tela começa pela conclusão.
    expect(within(returns).getByRole("img", { name: /^A carteira rendeu 1\.215% do CDI desde 23\/11\/2026\. Rentabilidade acumulada/ })).toBeInTheDocument();
    const plot = within(returns).getByTestId("chart-plot");
    // A carteira por cima e mais grossa; o CDI na cor dele; os outros índices em cinza.
    const layers = [...plot.querySelectorAll("[data-series]")].map((g) => g.getAttribute("data-series"));
    expect(layers.at(-1)).toBe("portfolio");
    expect(plot.querySelector('[data-series="portfolio"]')).toHaveAttribute("data-weight", "focus");
    expect(plot.querySelector('[data-series="cdi"] path')).toHaveAttribute("stroke", "var(--series-cdi)");
    expect(plot.querySelector('[data-series="ibov"] path')).toHaveAttribute("stroke", "var(--series-context)");
    // Rótulo direto: o nome e o último valor de cada linha, sem depender de legenda.
    const ends = within(returns).getByTestId("chart-ends");
    expect(ends).toHaveTextContent("Sua carteira+1,23%");
    expect(ends).toHaveTextContent("CDI+0,10%");
    expect(ends).toHaveTextContent("Ibovespa−0,43%");
    expect(ends.querySelector(".is-focus")).toHaveTextContent("Sua carteira");
    // O eixo em números redondos, com o zero.
    const ticks = [...returns.querySelectorAll(".chart__tick")].map((t) => t.textContent);
    expect(ticks).toEqual(["−0,5%", "0,0%", "+0,5%", "+1,0%", "+1,5%"]);
  });

  it("a legenda liga e desliga cada índice", async () => {
    serve(worthFixture(), perfFixture());
    const { user } = await open();
    const returns = await screen.findByRole("region", { name: RETURNS });
    const plot = () => within(returns).getByTestId("chart-plot");
    expect(plot().querySelectorAll("[data-series]")).toHaveLength(5);
    expect(plot().querySelector('[data-series="ifix"]')).not.toBeNull();
    const ibov = within(within(returns).getByRole("list", { name: "Linhas do gráfico" })).getByRole("button", { name: /Ibovespa/ });
    expect(ibov).toHaveAttribute("aria-pressed", "true");
    await user.click(ibov);
    expect(ibov).toHaveAttribute("aria-pressed", "false");
    expect(plot().querySelector('[data-series="ibov"]')).toBeNull();
    await user.click(ibov);
    expect(plot().querySelector('[data-series="ibov"]')).not.toBeNull();
  });

  it("o ponteiro mostra o valor de cada linha no dia", async () => {
    serve(worthFixture(), perfFixture());
    await open();
    const returns = await screen.findByRole("region", { name: RETURNS });
    const plot = within(returns).getByTestId("chart-plot");
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue({
      left: 0, top: 0, width: 300, height: 220, right: 300, bottom: 220, x: 0, y: 0, toJSON: () => ({}),
    });
    fireEvent.pointerMove(plot, { clientX: 150 });
    const tooltip = plot.querySelector(".chart__tooltip");
    expect(tooltip).toHaveTextContent("24/11/2026");
    expect(tooltip).toHaveTextContent("Sua carteira+1,00%");
    expect(tooltip).toHaveTextContent("IPCA—");
    fireEvent.pointerMove(plot, { clientX: 300 });
    expect(plot.querySelector(".chart__tooltip")).toHaveClass("is-left");
    fireEvent.pointerLeave(plot);
    expect(plot.querySelector(".chart__tooltip")).toBeNull();
  });

  it("troca o período pelo chip, e o período vale para todos os painéis", async () => {
    serve(worthFixture(), perfFixture());
    const { user } = await open();
    await stat("Em 12 meses");
    expect(asked).toContain("/api/v1/performance?period=12m&benchmarks=cdi,ipca,ibov,ifix");
    for (const [label, period] of [
      ["Mês", "month"],
      ["Ano atual", "ytd"],
      ["12 meses", "12m"],
      ["2 anos", "2y"],
      ["5 anos", "5y"],
      ["Tudo", "all"],
    ] as const) {
      await user.click(screen.getByRole("button", { name: label }));
      await waitFor(() => expect(asked).toContain(`/api/v1/performance?period=${period}&benchmarks=cdi,ipca,ibov,ifix`));
      expect(asked).toContain(`/api/v1/history/net-worth?period=${period}`);
      await waitFor(() => expect(asked).toContain(`/api/v1/performance/classes?period=${period}`));
      expect(screen.getByRole("button", { name: label })).toHaveAttribute("aria-pressed", "true");
    }
    // Em "Tudo", o período escolhido é desde o início: um número só, não dois iguais.
    expect(await stat("Desde o início")).toBeInTheDocument();
    expect(within(await returnStats()).getAllByText("Desde o início", { selector: "dt" })).toHaveLength(1);
  });

  it("o chip troca juntos a resposta do topo, o título do gráfico e o primeiro número", async () => {
    const year = perfFixture({
      window: { from: "2025-11-25", to: "2026-11-25" },
      return_percent: 13.95,
      benchmarks: [{ code: "cdi", label: "CDI", return_percent: 14.6, as_of: "2026-11-25" }],
    });
    const ytd = perfFixture({
      period: "ytd",
      window: { from: "2025-12-31", to: "2026-11-25" },
      return_percent: 8,
      benchmarks: [{ code: "cdi", label: "CDI", return_percent: 12, as_of: "2026-11-25" }],
    });
    server.use(
      http.get("/api/v1/history/net-worth", () => HttpResponse.json(worthFixture())),
      http.get("/api/v1/performance/classes", () => HttpResponse.json(sampleClasses())),
      http.get("/api/v1/performance", ({ request }) =>
        HttpResponse.json(new URL(request.url).searchParams.get("period") === "ytd" ? ytd : year),
      ),
    );
    const { user } = await open();
    // Nos 12 meses a resposta é o começo do título dos sinais vitais, e o cabeçalho não a repete.
    expect(await vitalsTitle()).toHaveTextContent(/^Em 12 meses, a carteira rendeu 96% do CDI/);
    expect(document.querySelector(".page-header__summary")).toBeNull();
    expect(screen.getByRole("region", { name: "A carteira rendeu 96% do CDI em 12 meses" })).toBeInTheDocument();
    const twelve = await stat("Em 12 meses");
    expect(twelve).toHaveTextContent("+13,95%");
    // A diferença composta: (1 + 13,95%) / (1 + 14,60%) − 1.
    expect(twelve).toHaveTextContent("0,57% abaixo do CDI (96% do CDI)");
    expect(within(twelve).getByText(/abaixo do CDI/)).toHaveClass("delta--bad");

    await user.click(screen.getByRole("button", { name: "Ano atual" }));
    // A resposta do topo marca as siglas dela (o CDI) com a explicação no lugar.
    await waitFor(() => expect(document.querySelector(".page-header__summary")).toHaveTextContent("No ano, a carteira rendeu 67% do CDI: +8,00% contra +12,00%."));
    expect(within(document.querySelector(".page-header__summary") as HTMLElement).getByRole("button", { name: "CDI" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "A carteira rendeu 67% do CDI no ano" })).toBeInTheDocument();
    const ytdStat = await stat("No ano");
    expect(ytdStat).toHaveTextContent("+8,00%");
    expect(ytdStat).toHaveTextContent("3,57% abaixo do CDI (67% do CDI)");
    expect(screen.queryByText("Em 12 meses", { selector: "dt" })).toBeNull();

    // De volta aos 12 meses, o cabeçalho cala de novo; os sinais vitais seguem com a resposta.
    await user.click(screen.getByRole("button", { name: "12 meses" }));
    await waitFor(() => expect(document.querySelector(".page-header__summary")).toBeNull());
    expect(await vitalsTitle()).toHaveTextContent(/^Em 12 meses, a carteira rendeu 96% do CDI/);
  });

  it("CDI do período ainda não publicado: o número fica, a comparação diz que falta, a resposta não inventa razão", async () => {
    serve(
      worthFixture(),
      perfFixture({
        benchmarks: [{ code: "cdi", label: "CDI", return_percent: null, as_of: null }],
      }),
    );
    const { user } = await open();
    const period = await stat("Em 12 meses");
    expect(period).toHaveTextContent("+1,23%");
    expect(period).toHaveTextContent("O CDI do período ainda não foi publicado.a série começa em 23/11/2026");
    // Fora dos 12 meses a resposta volta ao cabeçalho, sem inventar a razão.
    await user.click(screen.getByRole("button", { name: "2 anos" }));
    expect(await screen.findByText("Desde 23/11/2026, a carteira rendeu +1,23%.")).toHaveClass("page-header__summary");
  });

  it("o Risco é a página ao lado, na subnavegação, e não um link no cabeçalho", async () => {
    serve(worthFixture(), perfFixture());
    const { user } = await open();
    const header = screen.getByRole("heading", { name: "Você está ganhando do CDI?" }).closest("header") as HTMLElement;
    expect(within(header).queryByRole("link", { name: /Risco/ })).not.toBeInTheDocument();
    const pages = screen.getByRole("navigation", { name: "Páginas de Desempenho" });
    expect(within(pages).getByRole("link", { name: "Risco" })).toHaveAttribute("href", "#/desempenho/risco");
    expect(within(pages).getByRole("link", { name: "Rentabilidade" })).toHaveAttribute("aria-current", "page");
    await user.click(within(header).getByRole("button", { name: "2 anos" }));
    await waitFor(() =>
      expect(header.querySelector(".page-header__summary")).toHaveTextContent(/^Desde 23\/11\/2026, a carteira rendeu 1\.215% do CDI/),
    );
  });

  it("série longa vinda do livro: datas com ano e uma linha por ano na tabela", async () => {
    const dates = daysBetween("2023-03-01", "2026-11-25");
    const worth = worthFixture({
      period: "all",
      starts_on: "2023-03-01",
      points: dates.map((date, i) => ({
        date,
        market_value: 10000 + i * 10,
        invested: 10000 + i * 5,
        gain: i * 5,
        income: i,
        partial: i === dates.length - 1,
      })),
    });
    const years: PerformanceYear[] = [2023, 2024, 2025, 2026].map((year) => {
      const months = Array.from({ length: 12 }, (_, m) => ((year === 2023 && m < 2) || (year === 2026 && m > 10) ? null : 0.8));
      return {
        year,
        months,
        return_percent: 9.6,
        cdi_percent: 11.2,
        accumulated: months,
        accumulated_percent: 9.6,
        benchmarks: { cdi: { months, accumulated: months, return_percent: 11.2, accumulated_percent: 11.2, as_of: `${year}-12-31` } },
      };
    });
    const perf = perfFixture({
      starts_on: "2023-03-01",
      window: { from: "2023-03-01", to: "2026-11-25" },
      return_percent: 38.5,
      points: dates.map((date, i) => ({ date, portfolio: i / 36, benchmarks: { cdi: i / 30, ipca: i / 60, ibov: null } })),
      years,
    });
    serve(worth, perf);
    await open();
    const worthCard = await screen.findByRole("region", { name: WORTH });
    expect(within(worthCard).getByRole("img", { name: /Patrimônio de 01\/03\/2023 a 25\/11\/2026/ })).toBeInTheDocument();
    // As pontas do eixo levam o ano.
    expect(worthCard.querySelector(".chart__dates")).toHaveTextContent("01/03/2023");
    expect(await stat("Proventos")).toHaveTextContent(`R$ ${(dates.length - 1).toLocaleString("pt-BR")},00`);
    const returns = screen.getByRole("region", { name: RETURNS });
    expect(within(returns).getByRole("img", { name: /de 01\/03\/2023 a 25\/11\/2026/ })).toBeInTheDocument();

    const yearPanel = screen.getByRole("region", { name: YEARS });
    const rows = within(within(yearPanel).getByRole("table")).getAllByRole("row");
    expect(rows).toHaveLength(9);
    expect(within(rows[1] as HTMLElement).getByRole("rowheader")).toHaveTextContent("2026");
    expect(within(rows[7] as HTMLElement).getByRole("rowheader")).toHaveTextContent("2023");
    expect(within(rows[7] as HTMLElement).getAllByText("sem dado")).toHaveLength(2);
  });

  it("série sendo refeita: avisa desde quando e pergunta de novo até acabar", async () => {
    let rebuilding: string | null = "2025-03-04";
    server.use(
      http.get("/api/v1/history/net-worth", () => HttpResponse.json(worthFixture({ rebuilding_since: rebuilding }))),
      http.get("/api/v1/performance", () => HttpResponse.json(perfFixture({ rebuilding_since: rebuilding }))),
    );
    await open();
    expect(await screen.findByText(/Refazendo a série desde 04\/03\/2025/)).toBeInTheDocument();
    rebuilding = null;
    await waitFor(() => expect(screen.queryByText(/Refazendo a série/)).toBeNull(), { timeout: REBUILD_POLL_MS + 3000 });
  }, REBUILD_POLL_MS + 8000);

  it("erro na API: mensagem e tentar de novo", async () => {
    let fail = true;
    server.use(
      http.get("/api/v1/history/net-worth", () =>
        fail ? HttpResponse.json({ code: "internal" }, { status: 500 }) : HttpResponse.json(worthFixture()),
      ),
      http.get("/api/v1/performance", () => HttpResponse.json(perfFixture())),
    );
    const { user } = await open();
    expect(await screen.findByRole("alert")).toHaveTextContent("Não consegui carregar o desempenho");
    fail = false;
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("region", { name: WORTH })).toBeInTheDocument();
  });
});

/** Todo dia corrido de `from` a `to`, como a série guarda. */
function daysBetween(from: string, to: string): string[] {
  const out: string[] = [];
  for (let day = new Date(`${from}T12:00:00Z`); day <= new Date(`${to}T12:00:00Z`); day.setUTCDate(day.getUTCDate() + 1)) {
    out.push(day.toISOString().slice(0, 10));
  }
  return out;
}

describe("formatação do desempenho", () => {
  it("pergunta de novo só enquanto a série é refeita", () => {
    expect(whileRebuilding({ rebuilding_since: "2025-03-04" })).toBe(REBUILD_POLL_MS);
    expect(whileRebuilding({ rebuilding_since: null })).toBe(false);
    expect(whileRebuilding(undefined)).toBe(false);
  });

  it("datas, sinais e comparação", () => {
    expect(spansYears("2025-12-31", "2026-01-02")).toBe(true);
    expect(spansYears("2026-01-01", "2026-11-25")).toBe(false);
    expect(spansYears(undefined, "2026-11-25")).toBe(false);
    expect(isoDay("2026-11-05")).toBe("05/11");
    expect(isoDay("2026-11-05", true)).toBe("05/11/2026");
    expect(isoDay("x")).toBe("x");
    expect(formatSignedPercent(1.234, 2)).toBe("+1,23%");
    expect(formatSignedPercent(-0.5, 1)).toBe("−0,5%");
    expect(formatSignedPercent(0.001, 2)).toBe("0,00%");
    expect(direction(null)).toBe("flat");
    expect(direction(0.001)).toBe("flat");
    expect(direction(2)).toBe("up");
    expect(direction(-2)).toBe("down");
  });
});
