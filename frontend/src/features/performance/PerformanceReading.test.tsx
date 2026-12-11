import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Performance, PerformanceYear, YearIndex } from "../../api/performanceTypes";
import { HOW_TO_READ_KEY } from "../../lib/howToRead";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { sampleAttribution, sampleClasses, sampleNetWorth, samplePerformance } from "../../test/performanceHandlers";
import { renderApp } from "../../test/render";
import { heardIn, howToRead, termsIn } from "../../test/riskPages";
import { server } from "../../test/server";

/*
 * A estrutura do Desempenho depois da revisão de usabilidade (docs/design.md,
 * "6. Desempenho"): um resumo só antes do primeiro gráfico, os termos
 * explicados onde aparecem e o "como ler" na contribuição e nos 12 meses
 * móveis. Carteira FICTÍCIA.
 */

function serve(perf: Performance = samplePerformance()) {
  server.use(
    http.get("/api/v1/history/net-worth", () => HttpResponse.json(sampleNetWorth())),
    http.get("/api/v1/performance", () => HttpResponse.json(perf)),
    http.get("/api/v1/performance/classes", () => HttpResponse.json(sampleClasses())),
    http.get("/api/v1/performance/attribution", () => HttpResponse.json(sampleAttribution())),
  );
}

async function open() {
  const rendered = renderApp("desempenho");
  await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
  return rendered;
}

const index = (months: Array<number | null>): YearIndex => ({
  months,
  accumulated: months,
  return_percent: null,
  accumulated_percent: null,
  as_of: null,
});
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

const returnsPanel = () => screen.findByRole("region", { name: /^A carteira (rendeu|caiu)|^Rentabilidade da carteira/ });
const worthPanel = () => screen.findByRole("region", { name: /^O mercado|^Patrimônio × aportado/ });
const attributionPanel = () => screen.findByRole("region", { name: / trouxe .* da carteira |^De onde veio a rentabilidade/ });
const follows = (a: HTMLElement, b: HTMLElement) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

describe("Desempenho: um resumo só, e cada número junto do gráfico dele", () => {
  it("os sinais vitais são o único resumo antes do primeiro gráfico; a rentabilidade vem antes do patrimônio", async () => {
    serve();
    await open();
    const returns = await returnsPanel();
    const worth = await worthPanel();
    const vitals = document.querySelector(".vital-signs") as HTMLElement;
    expect(follows(vitals, returns)).toBe(true);
    expect(follows(returns, worth)).toBe(true);
    // Nenhuma faixa de números solta entre os sinais vitais e o gráfico.
    expect(screen.queryByRole("region", { name: "Resumo do desempenho" })).toBeNull();
    const loose = [...document.querySelectorAll("main .stat-strip")].filter((strip) => !strip.closest(".panel"));
    expect(loose).toHaveLength(0);
    // A rentabilidade do período e a desde o início ficam em cima do gráfico de rentabilidade.
    const stats = [...returns.querySelectorAll(".return-stats dt")].map((dt) => dt.textContent?.replace(/Sobre .*/, ""));
    expect(stats).toEqual(["Em 12 meses", "Desde o início"]);
    // Patrimônio, aplicado, ganho e proventos, junto do gráfico do patrimônio.
    const today = within(worth).getByRole("group", { name: "Hoje" });
    expect(today.querySelectorAll("dt")).toHaveLength(4);
  });

  it("cada termo é apresentado uma vez por bloco: método de cotas e os índices, a contribuição e os pontos percentuais", async () => {
    serve();
    await open();
    const returns = await returnsPanel();
    expect(termsIn(returns)).toEqual(["método de cotas", "CDI", "IPCA", "Ibovespa", "IFIX"]);
    const attribution = await attributionPanel();
    await waitFor(() => expect(termsIn(attribution)).toEqual(["Contribuição", "pontos percentuais"]));
    for (const block of [...document.querySelectorAll<HTMLElement>("main section.panel")]) {
      const marks = termsIn(block).map((text) => text.toLowerCase());
      expect(new Set(marks).size, block.querySelector(".panel__title")?.textContent ?? "").toBe(marks.length);
    }
  });

  it("o termo abre a explicação do glossário, no clique e no foco do teclado", async () => {
    serve();
    const { user } = await open();
    const returns = await returnsPanel();
    await user.click(within(returns).getByRole("button", { name: "método de cotas" }));
    expect(within(returns).getAllByRole("status").some((tip) => /cada aporte compra cotas/.test(tip.textContent ?? ""))).toBe(true);
    await user.keyboard("{Escape}");
    within(returns).getByRole("button", { name: "IFIX" }).focus();
    await waitFor(() =>
      expect(within(returns).getAllByRole("status").some((tip) => /fundos imobiliários mais negociados/.test(tip.textContent ?? ""))).toBe(true),
    );
  });
});

describe("Desempenho: como ler a contribuição e os 12 meses móveis", () => {
  it("a contribuição diz o que cada R$ 100 virou e de onde veio, o que mede e como ler os pontos percentuais", async () => {
    serve();
    await open();
    const panel = await attributionPanel();
    await waitFor(() => expect(howToRead(panel).yours).not.toBeNull());
    const reading = howToRead(panel);
    expect(reading.yours).toMatch(
      /^Cada R\$\s100,00 que estava na carteira no começo virou R\$\s101,23 desde 23\/11\/2026; dos R\$\s1,23 de ganho, R\$\s1,88 vieram de Fundos Imobiliários, e Criptomoedas tirou R\$\s0,65\.$/,
    );
    expect(reading.measures).toMatch(/^Quanto cada classe \(ou ativo\) somou ou tirou da rentabilidade da carteira/);
    expect(reading.scale).toMatch(/as linhas somadas dão a rentabilidade da carteira/);
    // Não repete o título: o título diz o fato em pontos; a leitura, o que isso é em dinheiro de exemplo.
    expect(reading.yours).not.toBe(panel.querySelector(".panel__title")?.textContent);
  });

  it("os 12 meses móveis explicam o termo no subtítulo e dizem em quantos períodos a carteira ficou acima do CDI", async () => {
    serve(samplePerformance({ years: longYears(), window: { from: "2024-11-15", to: "2026-11-30" } }));
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI/ });
    // Na tabela (Ano), nada de "como ler": é consulta, e o título já conta os meses.
    expect(panel.querySelector(".how-to-read")).toBeNull();
    await user.click(within(panel).getByRole("button", { name: "12 meses móveis (visão)" }));
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}desempenho.ano-a-ano`)).toBe("rolling");
    // O seletor e o termo têm o mesmo texto à vista; o nome do seletor leva "(visão)", e o termo é a marca do subtítulo.
    const marks = within(panel).getAllByRole("button", { name: "12 meses móveis" }).filter((button) => button.classList.contains("term"));
    expect(marks).toHaveLength(1);
    await user.click(marks[0] as HTMLElement);
    expect(within(panel).getAllByRole("status").some((tip) => /recalculada a cada dia/.test(tip.textContent ?? ""))).toBe(true);
    const reading = howToRead(panel);
    expect(reading.yours).toBe(
      "Dos 13 períodos de 12 meses medidos, a carteira terminou acima do CDI em 12; no mais recente (dez/2025 a nov/2026), ficou 5,86% acima do CDI.",
    );
    expect(reading.measures).toMatch(/^A rentabilidade da carteira em cada período de 12 meses seguidos/);
    expect(reading.scale).toMatch(/^A linha tracejada do zero é o CDI\./);
  });

  it("série curta: os 12 meses móveis dizem do que precisam, sem “O seu número”", async () => {
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}desempenho.ano-a-ano`, "rolling");
    serve();
    await open();
    const panel = await screen.findByRole("region", { name: "Rentabilidade em 12 meses contra o CDI, mês a mês" });
    expect(panel).toHaveTextContent("A linha aparece com duas janelas de 12 meses");
    const reading = howToRead(panel);
    expect(reading.yours).toBeNull();
    expect(reading.measures).not.toBeNull();
  });

  it("com o “Como ler” desligado, só “O seu número” fica, e a escolha é lembrada", async () => {
    serve();
    const { user } = await open();
    const panel = await attributionPanel();
    await waitFor(() => expect(howToRead(panel).yours).not.toBeNull());
    const toggle = screen.getByRole("button", { name: "Como ler" });
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    await user.click(toggle);
    expect(window.localStorage.getItem(HOW_TO_READ_KEY)).toBe("off");
    const reading = howToRead(panel);
    expect(reading.yours).not.toBeNull();
    expect(reading.measures).toBeNull();
    expect(reading.scale).toBeNull();
  });

  it("com o olho fechado a leitura da contribuição sai em percentual e pontos, sem R$ nenhum", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serve();
    await open();
    const panel = await attributionPanel();
    await waitFor(() => expect(howToRead(panel).yours).not.toBeNull());
    expect(howToRead(panel).yours).toBe(
      "A carteira rendeu 1,23% desde 23/11/2026; 1,88 p.p. vieram de Fundos Imobiliários, e Criptomoedas tirou 0,65 p.p.",
    );
    for (const text of heardIn(panel)) expect(text).not.toMatch(/R\$/);
  });
});
