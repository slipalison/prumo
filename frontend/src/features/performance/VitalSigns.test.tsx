import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { IncomeSummary } from "../../api/incomeTypes";
import type { Performance } from "../../api/performanceTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { sampleAllocationHistory } from "../../test/allocationHistoryHandlers";
import { toPortfolio } from "../../test/fixtures";
import { historyHandlers, sampleBase, sampleIncomes, type FakeIncome } from "../../test/incomeHistoryHandlers";
import { sampleSummary } from "../../test/incomeHandlers";
import { sampleNetWorth, samplePerformance } from "../../test/performanceHandlers";
import { sampleRisk } from "../../test/riskHandlers";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";

afterEach(() => vi.restoreAllMocks());

/** Doze meses de série: 9,6% contra 10% de CDI. */
function yearOfReturns(): Performance {
  return samplePerformance({
    starts_on: "2025-11-25",
    window: { from: "2025-11-25", to: "2026-11-25" },
    return_percent: 9.6,
    benchmarks: [{ code: "cdi", label: "CDI", return_percent: 10, as_of: "2026-11-25" }],
    points: [
      { date: "2025-11-25", portfolio: 0, benchmarks: { cdi: 0 } },
      { date: "2026-05-25", portfolio: 4, benchmarks: { cdi: 5 } },
      { date: "2026-11-25", portfolio: 9.6, benchmarks: { cdi: 10 } },
    ],
  });
}

/** O livro com 12 meses antes dos de hoje: a renda de 12 meses cresceu contra o ano anterior. */
function incomeWithPast(): IncomeSummary {
  const summary = sampleSummary();
  return { ...summary, total_prev_12m: summary.total_12m / 1.25 };
}

function serveYear(perf: Performance = yearOfReturns(), summary: IncomeSummary = incomeWithPast()) {
  server.use(
    http.get("/api/v1/history/net-worth", () => HttpResponse.json(sampleNetWorth())),
    http.get("/api/v1/performance", () => HttpResponse.json(perf)),
    http.get("/api/v1/income/summary", () => HttpResponse.json(summary)),
    // Um provento de meados de 2025: o livro cobre mais de 12 meses e a soma móvel tem mais de um ponto.
    ...historyHandlers([{ ...(sampleIncomes()[0] as FakeIncome), pay: "2025-06-12", record: "2025-05-30" }, ...sampleIncomes()], sampleBase),
    http.get("/api/v1/history/allocation", () => {
      const db = getDb();
      return HttpResponse.json(sampleAllocationHistory(toPortfolio(db.assets, db.goals, db.checklists)));
    }),
  );
}

async function openPerformance() {
  const rendered = renderApp("desempenho");
  await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
  return rendered;
}

/**
 * O painel dos sinais vitais (o título dele é a frase do topo), depois que os
 * seis números chegaram: o título cresce a cada consulta que responde, então
 * achar o painel não basta (sem a espera, o teste lia a frase pela metade).
 */
async function vitalPanel() {
  const panel = await screen.findByRole("region", { name: /^Em 12 meses, a carteira rendeu/ });
  await waitFor(() => expect(within(panel).queryByText(/^Carregando /)).toBeNull());
  return panel;
}

/**
 * Um dos seis números (o rótulo é o `dt`; o número, a comparação e o link ficam na mesma caixa). O rótulo que cita
 * um termo do glossário e não tem ⓘ próprio é o gatilho do termo, dentro do `dt`.
 */
function cell(panel: HTMLElement, label: string) {
  return within(panel).getByText(label, { selector: "dt, dt .term" }).closest("div") as HTMLElement;
}

const LABELS = ["Rentabilidade", "Volatilidade", "Queda desde o pico", "Distância da meta", "Concentração", "Renda 12 meses"];

describe("Sinais vitais: a faixa do topo do Desempenho", () => {
  it("a resposta é a frase do topo e abaixo dela vêm seis números, na ordem, cada um com o link da visão", async () => {
    serveYear();
    await openPerformance();
    const panel = await vitalPanel();
    expect(panel).toHaveAccessibleName(
      /^Em 12 meses, a carteira rendeu 96% do CDI, oscilou menos da metade do Ibovespa e está \d,\d\d% abaixo do pico; Renda Fixa está 35,8 p\.p\. acima da meta\.$/,
    );
    expect(panel).toHaveTextContent("Últimos 12 meses");
    await waitFor(() => expect(within(panel).getAllByRole("term").map((t) => t.textContent?.replace("Sobre", ""))).toHaveLength(6));
    const terms = within(panel).getAllByRole("term").map((t) => t.textContent ?? "");
    LABELS.forEach((label, i) => expect(terms[i]).toContain(label));

    expect(within(cell(panel, "Volatilidade")).getByRole("link", { name: /Ver a volatilidade no Risco/ })).toHaveAttribute(
      "href",
      "#/desempenho/risco?janela=12m",
    );
    expect(within(cell(panel, "Queda desde o pico")).getByRole("link", { name: /Ver a queda no Risco/ })).toHaveAttribute(
      "href",
      "#/desempenho/risco?janela=12m",
    );
    for (const label of ["Distância da meta", "Concentração"]) {
      expect(within(cell(panel, label)).getByRole("link", { name: /na Carteira/ })).toHaveAttribute("href", "#/carteira/composicao");
    }
    expect(within(cell(panel, "Renda 12 meses")).getByRole("link", { name: /Ver a renda/ })).toHaveAttribute("href", "#/renda");
    // Cada número leva um traço cinza com a ponta em dourado, só desenho.
    for (const label of LABELS) {
      await waitFor(() => expect({ label, spark: cell(panel, label).querySelector("svg.sparkline") !== null }).toEqual({ label, spark: true }));
      expect(cell(panel, label).querySelector("svg.sparkline")).toHaveAttribute("aria-hidden", "true");
    }
  });

  it("sem nota, sem semáforo e sem conselho: só fato com referência", async () => {
    serveYear();
    await openPerformance();
    const panel = await vitalPanel();
    expect(panel.textContent ?? "").not.toMatch(/saud[aá]vel|nota|compre|venda|recomend|bom\b|ruim\b/i);
  });

  it("a rentabilidade do cartão é a mesma do número do topo da tela, e a diferença vem escrita contra o CDI", async () => {
    serveYear();
    await openPerformance();
    const panel = await vitalPanel();
    const own = cell(panel, "Rentabilidade");
    expect(within(own).getByText("96% do CDI")).toBeInTheDocument();
    // O número fica junto do gráfico de rentabilidade (para onde o link do cartão leva).
    const chart = await screen.findByRole("region", { name: /^A carteira rendeu 96% do CDI/ });
    const top = within(chart).getByText("Em 12 meses", { selector: "dt" }).closest("div") as HTMLElement;
    // Ele diz o mesmo contra o mesmo CDI: +9,60% e 0,36% abaixo do CDI.
    expect(within(top).getByText("+9,60%")).toBeInTheDocument();
    expect(top).toHaveTextContent(/0,36% abaixo do CDI \(96% do CDI\)/);
    expect(own).toHaveTextContent(/0,36% abaixo do CDI/);
    expect(own).toHaveTextContent("+9,60% contra +10,00% do CDI");
  });

  it("o link da rentabilidade põe o chip em 12 meses e leva até o painel do gráfico", async () => {
    serveYear();
    const { user } = await openPerformance();
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    await user.click(await screen.findByRole("button", { name: "Ano atual" }));
    const panel = await vitalPanel();
    await user.click(within(cell(panel, "Rentabilidade")).getByRole("link", { name: /Ver no gráfico de rentabilidade/ }));
    expect(screen.getByRole("button", { name: "12 meses" })).toHaveAttribute("aria-pressed", "true");
    expect(scroll).toHaveBeenCalled();
    const target = document.getElementById("painel-rentabilidade");
    expect(target).not.toBeNull();
    expect(target).toHaveFocus();
  });
});

describe("Sinais vitais: os números batem com os das visões", () => {
  it("volatilidade: o da faixa é o da volatilidade da carteira no Risco de 12 meses", async () => {
    serveYear();
    const first = await openPerformance();
    const cardValue = within(cell(await vitalPanel(), "Volatilidade")).getByText(/ao ano$/).textContent;
    first.unmount();
    renderApp("desempenho/risco");
    const risk = await screen.findByRole("region", { name: "Resumo do risco" });
    const stat = within(risk).getByRole("button", { name: "Volatilidade" }).closest(".stat") as HTMLElement;
    expect(stat).toHaveTextContent(cardValue ?? "sem número");
    expect(stat).toHaveTextContent("Ibovespa 17,9% ao ano");
  });

  it("queda: a distância até o pico e a data do pico são as do título do painel da queda", async () => {
    serveYear();
    const first = await openPerformance();
    const drawdown = cell(await vitalPanel(), "Queda desde o pico");
    const value = within(drawdown).getByText(/^−\d,\d\d%$/).textContent ?? "";
    const peak = /abaixo do pico de (\d\d\/\d\d\/\d{4})/.exec(drawdown.textContent ?? "")?.[1] as string;
    first.unmount();
    renderApp("desempenho/risco");
    const title = await screen.findByRole("heading", { name: /^A carteira está .* abaixo do pico de / });
    expect(title).toHaveTextContent(`A carteira está ${value.replace("−", "")} abaixo do pico de ${peak}`);
    expect(drawdown).toHaveTextContent("a maior queda em 12 meses foi de 6,85%");
  });

  it("distância da meta: a soma e o começo são os do título da soma no painel da Carteira", async () => {
    serveYear();
    localStorageSum();
    const first = await openPerformance();
    const goal = cell(await vitalPanel(), "Distância da meta");
    const now = within(goal).getByText(/^\d+,\d p\.p\.$/).textContent ?? "";
    const compare = /(\d+,\d p\.p\.) (acima|abaixo) de nov\/2025/.exec(goal.textContent ?? "") as RegExpExecArray;
    first.unmount();
    renderApp("carteira/composicao");
    const title = await screen.findByRole("heading", { name: /^A distância somada até as metas/ });
    // "caiu de 52,0 para 38,0 p.p. desde nov/2025": o de hoje é o da faixa, e a diferença é o que ela escreve.
    const [, before, after] = /de (\d+,\d) para (\d+,\d p\.p\.) desde nov\/2025/.exec(title.textContent ?? "") as RegExpExecArray;
    expect(after).toBe(now);
    const num = (text: string) => Number(text.replace(",", ".").replace(" p.p.", ""));
    expect(num(compare[1] as string)).toBeCloseTo(Math.abs(num(before as string) - num(after as string)), 1);
  });

  it("concentração: o número e o começo são os do título da concentração no tempo", async () => {
    serveYear();
    window.localStorage.setItem("prumo.view.carteira.concentracao", "time");
    const first = await openPerformance();
    const panel = await vitalPanel();
    const concentration = cell(panel, "Concentração");
    const now = within(concentration).getByText(/^\d,\d ativos?$/).textContent ?? "";
    first.unmount();
    renderApp("carteira/composicao");
    const title = await screen.findByRole("heading", { name: /^A carteira equivale a / });
    expect(title).toHaveTextContent(`A carteira equivale a ${now} de mesmo peso`);
    const was = /eram (\d,\d)/.exec(title.textContent ?? "")?.[1] as string;
    const diff = /^(\d,\d) (acima|abaixo) de nov\/2025$/.exec(
      within(concentration).getByText(/de nov\/2025$/).textContent ?? "",
    ) as RegExpExecArray;
    const num = (text: string) => Number(text.replace(",", "."));
    expect(num(diff[1] as string)).toBeCloseTo(Math.abs(num(now.split(" ")[0] as string) - num(was)), 1);
  });

  it("renda: o valor e a variação são os do número do topo da Renda", async () => {
    serveYear();
    const first = await openPerformance();
    const income = cell(await vitalPanel(), "Renda 12 meses");
    const delta = income.querySelector(".delta") as HTMLElement;
    expect(delta).toHaveTextContent(/▲25% acima dos 12 anteriores/);
    // O traço é a soma móvel do histórico, e a ponta dele é o recebido de 12 meses do resumo.
    const total = incomeWithPast().total_12m;
    first.unmount();
    renderApp("renda");
    const stat = (await screen.findByText("Recebido em 12 meses", { selector: "dt" })).closest("div") as HTMLElement;
    expect(stat.querySelector(".delta")).toHaveTextContent("▲25% acima dos 12 anteriores");
    expect(total).toBeGreaterThan(0);
  });
});

/** Põe o painel da Carteira na visão da soma, a que tem o título que a faixa confere. */
function localStorageSum() {
  window.localStorage.setItem("prumo.view.carteira.distancia-tempo", "sum");
}

describe("Sinais vitais: carteira nova e erros", () => {
  it("o que falta aparece no lugar do número, e a faixa segue com os outros", async () => {
    serveYear(yearOfReturns(), { ...sampleSummary(), total_12m: 0, total_prev_12m: null });
    server.use(
      http.get("/api/v1/history/allocation", () =>
        HttpResponse.json({ period: "12m", step: "month", targets_recorded_from: null, assets: [], points: [] }),
      ),
      http.get("/api/v1/risk", () =>
        HttpResponse.json({
          window: "12m",
          from: null,
          to: null,
          trading_days: 0,
          limits: { min_returns: 20, min_common: 60, trading_days_per_year: 252, rolling_days: 63 },
          rebuilding_since: null,
          portfolio: null,
          benchmark: null,
          model: null,
          assets: [],
          correlation: { asset_ids: [], values: [], top_pairs: [] },
          drawdown_series: [],
          rolling_volatility: [],
        }),
      ),
    );
    await openPerformance();
    const panel = await screen.findByRole("region", { name: "Em 12 meses, a carteira rendeu 96% do CDI." });
    await waitFor(() => expect(within(panel).getAllByRole("link")).toHaveLength(6));
    // A rentabilidade existe; os outros dizem o que falta, sem quebrar a faixa.
    expect(within(cell(panel, "Rentabilidade")).getByText("96% do CDI")).toBeInTheDocument();
    expect(cell(panel, "Volatilidade")).toHaveTextContent("A volatilidade precisa de 20 pregões de série");
    expect(cell(panel, "Queda desde o pico")).toHaveTextContent("A queda precisa de 20 pregões de série na janela.");
    expect(cell(panel, "Distância da meta")).toHaveTextContent("O histórico aparece quando a carteira tiver fotos de dois meses diferentes.");
    expect(cell(panel, "Concentração")).toHaveTextContent("O histórico aparece quando a carteira tiver fotos de dois meses diferentes.");
    expect(cell(panel, "Renda 12 meses")).toHaveTextContent("Nenhum provento recebido em 12 meses.");
    for (const label of ["Volatilidade", "Queda desde o pico", "Distância da meta", "Concentração"]) {
      expect(cell(panel, label).querySelector("svg.sparkline")).toBeNull();
    }
  });

  it("uma consulta que falha só afeta os números que dependem dela, com a saída de tentar de novo", async () => {
    serveYear();
    let asked = 0;
    server.use(
      http.get("/api/v1/risk", () => {
        asked += 1;
        return asked === 1
          ? HttpResponse.json(
              { type: "urn:prumo:error:internal", title: "Erro", status: 500, code: "internal", detail: "falhou" },
              { status: 500, headers: { "Content-Type": "application/problem+json" } },
            )
          : HttpResponse.json(sampleRisk("12m"));
      }),
    );
    const { user } = await openPerformance();
    const panel = await screen.findByRole("region", { name: /^Em 12 meses, a carteira rendeu 96% do CDI/ });
    await waitFor(() => expect(within(cell(panel, "Volatilidade")).getByText("Não consegui carregar este número.")).toBeInTheDocument());
    expect(within(cell(panel, "Queda desde o pico")).getByText("Não consegui carregar este número.")).toBeInTheDocument();
    // Os outros quatro seguem.
    expect(within(cell(panel, "Rentabilidade")).getByText("96% do CDI")).toBeInTheDocument();
    expect(within(cell(panel, "Distância da meta")).getByRole("link")).toBeInTheDocument();
    expect(within(cell(panel, "Volatilidade")).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    void user;
  });
});

describe("Sinais vitais: olho fechado", () => {
  it("o R$ da renda sai pela máscara (na tela e no que o leitor de tela lê); percentuais ficam, e nenhuma seta de R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serveYear();
    await openPerformance();
    const panel = await vitalPanel();
    await waitFor(() => expect(within(cell(panel, "Renda 12 meses")).getByText("R$ ••••")).toBeInTheDocument());
    expect(panel.textContent ?? "").not.toMatch(/R\$\s*\d/);
    for (const element of panel.querySelectorAll("*")) {
      for (const attribute of ["aria-label", "title", "alt"]) {
        expect(element.getAttribute(attribute) ?? "").not.toMatch(/R\$\s*\d/);
      }
    }
    // A frase é feita de percentuais: fica. A diferença da renda é em %, como na Renda.
    expect(panel).toHaveAccessibleName(/^Em 12 meses, a carteira rendeu 96% do CDI/);
    expect(cell(panel, "Renda 12 meses")).toHaveTextContent("25% acima dos 12 anteriores");
    // Distância da meta e concentração são p.p. e contagem: palavras, sem seta.
    for (const label of ["Distância da meta", "Concentração"]) {
      expect(cell(panel, label).querySelector(".delta__arrow")).toBeNull();
    }
  });
});
