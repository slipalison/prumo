import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import type { ClassesPerformance, NetWorth, Performance } from "../../api/performanceTypes";
import { performanceKeys } from "../../api/performance";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { sampleClasses, sampleNetWorth, samplePerformance } from "../../test/performanceHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { monthLabel } from "../../lib/dates";
import { signedMoney } from "../../lib/money";
import { createMoney } from "../../lib/money";
import { YEAR_VIEW_KEY } from "./YearByYearPanel";

/** Os três pedidos da tela; o das classes pode falhar sozinho. */
function serve(
  worth: NetWorth = sampleNetWorth(),
  perf: Performance = samplePerformance(),
  classes: ClassesPerformance | (() => Response) = sampleClasses(),
) {
  server.use(
    http.get("/api/v1/history/net-worth", () => HttpResponse.json(worth)),
    http.get("/api/v1/performance", () => HttpResponse.json(perf)),
    http.get("/api/v1/performance/classes", () =>
      typeof classes === "function" ? classes() : HttpResponse.json(classes),
    ),
  );
}

async function open() {
  const rendered = renderApp("desempenho");
  await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
  return rendered;
}

/** O painel do patrimônio: o título diz o que o mercado fez. */
const WORTH = /^O mercado|^Patrimônio × aportado/;

/** Um número de uma faixa (o rótulo é o `dt`). */
function statIn(root: HTMLElement, label: string): HTMLElement {
  return within(root).getByText(label, { selector: "dt" }).closest("div") as HTMLElement;
}

/** Um dos dois grupos de números do patrimônio: "Hoje" ou a ponte do período ("Em 12 meses", "Desde o começo"). */
function groupIn(panel: HTMLElement, name: string | RegExp): HTMLElement {
  return within(panel).getByRole("group", { name });
}

describe("Patrimônio × aportado", () => {
  it("desde o começo: o título diz o que o mercado fez; o aportado, o mercado e os proventos", async () => {
    serve();
    await open();
    const panel = await screen.findByRole("region", { name: WORTH });
    expect(panel).toHaveAccessibleName(/^O mercado tirou R\$\s10,00 dos R\$\s1,5\smil aportados desde o começo$/);
    expect(panel).toHaveAccessibleDescription("Patrimônio e dinheiro aportado, em reais, de 23/11/2026 a 25/11/2026");
    expect(within(panel).queryByText("Na base")).toBeNull();
    // Os dois grupos, com nome: onde a carteira está hoje e a ponte do período.
    expect([...panel.querySelectorAll(".stat-group__label")].map((label) => label.textContent)).toEqual([
      "Hoje",
      "Desde o começo",
    ]);
    const bridge = groupIn(panel, "Desde o começo");
    expect(statIn(bridge, "Aportado")).toHaveTextContent(/\+R\$\s1\.500,00desde o começo/);
    const market = statIn(bridge, "Mercado");
    expect(market).toHaveTextContent(/−R\$\s10,00/);
    expect(market).toHaveClass("stat--down");
    expect(statIn(bridge, "Proventos")).toHaveTextContent(/R\$\s12,50/);
  });

  it("hoje: patrimônio, aplicado, ganho e proventos ficam junto do gráfico que os desenha", async () => {
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: WORTH });
    const today = groupIn(panel, "Hoje");
    expect([...today.querySelectorAll("dt")].map((dt) => dt.textContent?.replace(/Sobre .*/, ""))).toEqual([
      "Patrimônio",
      "Aplicado",
      "Ganho",
      "Proventos",
    ]);
    expect(statIn(today, "Patrimônio")).toHaveClass("stat--gold");
    expect(statIn(today, "Aplicado")).toHaveTextContent(/R\$\s1\.500,00/);
    const gain = statIn(today, "Ganho");
    expect(gain).toHaveTextContent(/−R\$\s10,00/);
    expect(gain).toHaveClass("stat--down");
    expect(statIn(today, "Proventos")).toHaveTextContent(/R\$\s12,50/);
    await user.click(within(today).getByRole("button", { name: "Sobre Aplicado" }));
    expect(within(today).getAllByRole("status").some((tip) => /é a ponta da linha tracejada do gráfico/.test(tip.textContent ?? ""))).toBe(true);
    // O resumo do topo deixou de existir: um resumo só antes do primeiro gráfico (os sinais vitais).
    expect(screen.queryByRole("region", { name: "Resumo do desempenho" })).toBeNull();
  });

  it("o patrimônio é a linha da mensagem, sem área e sem forçar o zero, com o nome e o valor na ponta", async () => {
    serve();
    await open();
    const panel = await screen.findByRole("region", { name: WORTH });
    const plot = within(panel).getByTestId("chart-plot");
    expect(plot.querySelector('[data-series="market_value"]')).toHaveAttribute("data-weight", "focus");
    expect(plot.querySelector('[data-series="market_value"] path')).toHaveAttribute("stroke", "var(--series-portfolio)");
    expect(plot.querySelector('[data-series="invested"] path')).toHaveAttribute("stroke", "var(--series-context)");
    // Sem a área dourada: nenhum preenchimento por gradiente.
    expect(plot.querySelector("linearGradient")).toBeNull();
    // A escala cobre só os dados (R$ 1.000 a R$ 1.510): o zero não entra.
    const ticks = [...panel.querySelectorAll(".chart__tick")].map((t) => t.textContent ?? "");
    expect(ticks.length).toBeGreaterThan(1);
    expect(ticks).not.toContain("R$\u00a00");
    const ends = within(panel).getByTestId("chart-ends");
    expect(ends).toHaveTextContent(/Patrimônio\s*R\$\s1,5\smil/);
    expect(ends).toHaveTextContent(/Aportado\s*R\$\s1,5\smil/);
    expect(ends.querySelector(".is-focus")).toHaveTextContent("Patrimônio");
    // No painel estreito, onde os rótulos da ponta saem, a legenda traz o nome e o valor.
    expect(panel.querySelector(".worth-legend")).toHaveTextContent(/PatrimônioR\$\s1,5\smil/);
    // O resumo do leitor de tela começa pela conclusão.
    expect(within(panel).getByRole("img", { name: /^O mercado tirou R\$\s10,00 dos/ })).toBeInTheDocument();
  });

  it("num período: a base, os aportes do período e o que o mercado fez", async () => {
    serve(
      sampleNetWorth({
        period: "ytd",
        summary: {
          from: "2025-12-31",
          to: "2026-11-25",
          start_value: 1000,
          contributions: -200,
          market: 690,
          income: 40,
          end_value: 1490,
          invested: 1500,
          gain: -10,
          income_total: 52.5,
        },
      }),
    );
    await open();
    const panel = await screen.findByRole("region", { name: WORTH });
    // A tela está em 12 meses e a base é 31/12/2025: a frase diz desde quando.
    expect(panel).toHaveAccessibleName(/^O mercado somou R\$\s690,00, com R\$\s200,00 retirados desde 31\/12\/2025$/);
    // O grupo da ponte leva o nome do período, como a frase do título.
    const bridge = groupIn(panel, "Desde 31/12/2025");
    expect(statIn(bridge, "Na base")).toHaveTextContent(/R\$\s1\.000,0031\/12\/2025/);
    expect(statIn(bridge, "Aportes")).toHaveTextContent(/−R\$\s200,00no período/);
    expect(statIn(bridge, "Mercado")).toHaveClass("stat--up");
    expect(statIn(bridge, "Mercado")).toHaveTextContent(/\+R\$\s690,00/);
    expect(statIn(bridge, "Proventos")).toHaveTextContent(/R\$\s40,00no período/);
  });

  it("sem ponte (série vazia no período) não inventa número", async () => {
    serve(sampleNetWorth({ summary: null }));
    await open();
    const panel = await screen.findByRole("region", { name: "Patrimônio × aportado desde o começo" });
    expect(within(panel).queryByText("Mercado")).toBeNull();
  });
});

describe("Por classe", () => {
  it("o título conta quem bateu o índice; cada classe com o peso, a rentabilidade e a diferença contra o índice", async () => {
    serve();
    await open();
    const panel = await screen.findByRole("region", { name: "1 de 2 classes rendeu acima do índice dela desde 23/11/2026" });
    expect(panel).toHaveAccessibleDescription("Rentabilidade de cada classe e do índice dela, de 23/11/2026 a 25/11/2026");
    const rows = within(await within(panel).findByRole("table")).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(rows[1]).toHaveTextContent("Fundos Imobiliários");
    expect(rows[1]).toHaveTextContent("69,3%");
    expect(rows[1]).toHaveTextContent("+2,15%");
    // A diferença composta contra o índice, com o índice entre parênteses; ela leva o tom, a rentabilidade não.
    expect(rows[1]).toHaveTextContent("1,53% acima do IFIX (+0,61%)");
    expect(within(rows[1] as HTMLElement).getByText(/acima do IFIX/)).toHaveClass("delta--good");
    expect((rows[1] as HTMLElement).querySelector(".perf-classes__return")?.className).toBe("perf-classes__return");
    expect(rows[1]).toHaveTextContent(/R\$\s1\.032,50/);
    expect(rows[2]).toHaveTextContent("Criptomoedas");
    expect(rows[2]).toHaveTextContent("desde 24/11");
    expect(rows[2]).toHaveTextContent("−1,50%");
    // Cripto contra o Bitcoin em reais: (1 − 1,5%) / (1 + 0,5%) − 1 = −1,99%.
    expect(rows[2]).toHaveTextContent("1,99% abaixo do Bitcoin em reais (+0,50%)");
    expect(within(rows[2] as HTMLElement).getByText(/abaixo do Bitcoin em reais/)).toHaveClass("delta--bad");
  });

  it("ações dos EUA contra o S&P 500 em reais; renda fixa internacional sem índice", async () => {
    serve(
      undefined,
      undefined,
      sampleClasses({
        window: { from: "2025-11-25", to: "2026-11-25" },
        classes: [
          {
            asset_class: "intl_stocks",
            market_value: 900,
            weight_percent: 75,
            return_percent: 18.2,
            from: "2025-11-25",
            to: "2026-11-25",
            full_window: true,
            benchmark: { code: "sp500_brl", label: "S&P 500 em reais", return_percent: 21.4, as_of: "2026-11-24" },
          },
          {
            asset_class: "intl_fixed_income",
            market_value: 300,
            weight_percent: 25,
            return_percent: 4.1,
            from: "2025-11-25",
            to: "2026-11-25",
            full_window: true,
            benchmark: null,
          },
        ],
      }),
    );
    await open();
    // Uma classe só tem índice: ela e o índice pelo nome.
    const panel = await screen.findByRole("region", {
      name: "Ações Internacionais rendeu abaixo do S&P 500 em reais em 12 meses",
    });
    const rows = within(await within(panel).findByRole("table")).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Ações Internacionais");
    expect(rows[1]).toHaveTextContent("2,64% abaixo do S&P 500 em reais (+21,40%)");
    expect(rows[2]).toHaveTextContent("Renda Fixa Internacional");
    expect(within(rows[2] as HTMLElement).getByText("sem índice de referência")).toBeInTheDocument();
  });

  it("do maior peso para o menor, e a classe abaixo do índice diz isso", async () => {
    serve(
      undefined,
      undefined,
      sampleClasses({
        window: { from: "2025-11-25", to: "2026-11-25" },
        classes: [
          {
            asset_class: "fixed_income",
            market_value: 300,
            weight_percent: 15.3,
            return_percent: 12.43,
            from: "2025-11-25",
            to: "2026-11-25",
            full_window: true,
            benchmark: { code: "cdi", label: "CDI", return_percent: 12.94, as_of: "2026-11-25" },
          },
          {
            asset_class: "br_stocks",
            market_value: 800,
            weight_percent: 41.2,
            return_percent: 9.83,
            from: "2025-11-25",
            to: "2026-11-25",
            full_window: true,
            benchmark: { code: "ibov", label: "Ibovespa", return_percent: 7.42, as_of: "2026-11-25" },
          },
        ],
      }),
    );
    await open();
    const panel = await screen.findByRole("region", { name: "1 de 2 classes rendeu acima do índice dela em 12 meses" });
    const rows = within(await within(panel).findByRole("table")).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Ações Nacionais");
    expect(rows[1]).toHaveTextContent("2,24% acima do Ibovespa (+7,42%)");
    expect(rows[2]).toHaveTextContent("Renda Fixa");
    expect(rows[2]).toHaveTextContent("0,45% abaixo do CDI (+12,94%)");
    expect(within(rows[2] as HTMLElement).getByText(/abaixo do CDI/)).toHaveClass("delta--bad");
  });

  it("a classe que zerou no período diz até quando; índice sem dado é dito", async () => {
    serve(
      undefined,
      undefined,
      sampleClasses({
        window: { from: "2025-11-25", to: "2026-11-25" },
        classes: [
          {
            asset_class: "br_stocks",
            market_value: 0,
            weight_percent: 0,
            return_percent: 3.2,
            from: "2025-11-25",
            to: "2026-03-10",
            full_window: false,
            benchmark: { code: "ibov", label: "Ibovespa", return_percent: null, as_of: null },
          },
        ],
      }),
    );
    await open();
    const panel = await screen.findByRole("region", { name: "Rentabilidade por classe em 12 meses" });
    const table = await within(panel).findByRole("table");
    expect(table).toHaveTextContent("até 10/03/2026");
    expect(table).toHaveTextContent("Ibovespa sem dado no período");
  });

  it("sem classe no período, diz isso; erro tem como tentar de novo", async () => {
    let fail = true;
    serve(undefined, undefined, () =>
      fail
        ? HttpResponse.json({ code: "internal", message: "Falhou." }, { status: 500 })
        : HttpResponse.json(sampleClasses({ classes: [] })),
    );
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: "Por classe" });
    expect(await within(panel).findByRole("alert")).toHaveTextContent("Não consegui carregar as classes");
    fail = false;
    await user.click(within(panel).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(panel).findByText("Nenhuma classe teve patrimônio no período.")).toBeInTheDocument();
  });

  it("olho fechado: o patrimônio da classe sai mascarado; peso e rentabilidade ficam", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serve();
    await open();
    const panel = await screen.findByRole("region", { name: /^1 de 2 classes rendeu acima do índice dela/ });
    const table = await within(panel).findByRole("table");
    expect(table).not.toHaveTextContent(/R\$\s*\d/);
    expect(within(table).getAllByText("R$ ••••")).toHaveLength(2);
    expect(table).toHaveTextContent("69,3%");
  });
});

describe("Ano a ano", () => {
  /** A escolha Ano/Acumulado (o cabeçalho "Acumulado" da tabela também é um botão: o de ordenar). */
  const viewOf = (panel: HTMLElement) => within(panel).getByRole("group", { name: "Visão do ano a ano" });

  it("o título conta os meses acima do índice escolhido; a faixa, o melhor e o pior mês e os positivos", async () => {
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: "A carteira ficou acima do CDI em 1 de 3 meses" });
    expect(panel).toHaveAccessibleDescription("Rentabilidade de cada mês e do ano, com o CDI nas mesmas janelas");
    expect(statIn(panel, "Melhor mês")).toHaveTextContent("+1,23%nov/2026");
    expect(statIn(panel, "Pior mês")).toHaveTextContent("−0,25%fev/2026");
    expect(statIn(panel, "Meses positivos")).toHaveTextContent("3 de 41 negativo");
    // A contagem está no título: não se repete na faixa.
    expect(within(panel).queryByText(/^Acima do/)).toBeNull();

    await user.selectOptions(within(panel).getByRole("combobox", { name: "Comparar com" }), "ifix");
    expect(panel).toHaveAccessibleName("A carteira ficou acima do IFIX em 3 de 4 meses");
    const rows = within(within(panel).getByRole("table")).getAllByRole("row");
    expect(within(rows[2] as HTMLElement).getByRole("rowheader")).toHaveTextContent("2026, IFIX");
    expect(rows[2]).toHaveTextContent("+0,70%");
    expect(rows[2]).toHaveTextContent("+6,10%");

    await user.selectOptions(within(panel).getByRole("combobox", { name: "Comparar com" }), "none");
    expect(panel).toHaveAccessibleName("Ano a ano");
    expect(panel).toHaveAccessibleDescription("Rentabilidade de cada mês e do ano");
    expect(within(within(panel).getByRole("table")).getAllByRole("row")).toHaveLength(3);
  });

  it("modo acumulado: desde o começo até o fim de cada mês", async () => {
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI/ });
    const table = () => within(panel).getByRole("table");
    expect(within(table()).getByRole("columnheader", { name: "No ano" })).toBeInTheDocument();
    await user.click(within(viewOf(panel)).getByRole("button", { name: "Acumulado (visão)" }));
    expect(within(viewOf(panel)).getByRole("button", { name: "Acumulado (visão)" })).toHaveAttribute("aria-pressed", "true");
    expect(panel).toHaveAccessibleDescription(
      "Rentabilidade acumulada do começo da série ao fim de cada mês, com o CDI nas mesmas janelas",
    );
    expect(within(table()).getByRole("columnheader", { name: "Acumulado" })).toBeInTheDocument();
    // Um nome, um botão: o cabeçalho que ordena e a visão não se confundem no leitor de tela.
    for (const name of ["Ano", "Acumulado"]) {
      const buttons = within(panel).getAllByRole("button", { name });
      expect(buttons).toHaveLength(1);
      expect(buttons[0]?.closest("th")).not.toBeNull();
    }
    const rows = within(table()).getAllByRole("row");
    // Uma casa no acumulado.
    expect(rows[1]).toHaveTextContent("+1,5%");
    expect(rows[1]).toHaveTextContent("+2,5%");
    await user.click(within(viewOf(panel)).getByRole("button", { name: "Ano (visão)" }));
    expect(within(table()).getAllByRole("row")[1]).toHaveTextContent("+1,99%");
  });

  it("a visão escolhida (Ano ou Acumulado) fica lembrada neste navegador", async () => {
    window.localStorage.setItem(YEAR_VIEW_KEY, "accumulated");
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI/ });
    expect(within(viewOf(panel)).getByRole("button", { name: "Acumulado (visão)" })).toHaveAttribute("aria-pressed", "true");
    expect(within(within(panel).getByRole("table")).getByRole("columnheader", { name: "Acumulado" })).toBeInTheDocument();
    await user.click(within(viewOf(panel)).getByRole("button", { name: "Ano (visão)" }));
    expect(window.localStorage.getItem(YEAR_VIEW_KEY)).toBe("year");
  });

  it("valor guardado estranho, ou armazenamento bloqueado, cai no padrão (Ano) sem quebrar", async () => {
    window.localStorage.setItem(YEAR_VIEW_KEY, "mensal");
    serve();
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI/ });
    expect(within(viewOf(panel)).getByRole("button", { name: "Ano (visão)" })).toHaveAttribute("aria-pressed", "true");
    const blocked = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    await user.click(within(viewOf(panel)).getByRole("button", { name: "Acumulado (visão)" }));
    expect(within(viewOf(panel)).getByRole("button", { name: "Acumulado (visão)" })).toHaveAttribute("aria-pressed", "true");
    blocked.mockRestore();
  });

  it("índice publicado só até antes do fim (o IPCA) é avisado; sem dado do índice, nada a contar", async () => {
    const perf = samplePerformance();
    perf.months_summary = {
      ...perf.months_summary,
      flat: 1,
      versus: [{ code: "ipca", label: "IPCA", above: 0, compared: 0 }],
    };
    serve(undefined, perf);
    const { user } = await open();
    // O CDI não está entre os índices com contagem: o título diz só o que a tabela é.
    const panel = await screen.findByRole("region", { name: "Ano a ano" });
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Comparar com" }), "ipca");
    expect(await within(panel).findByText("IPCA publicado até 31/10/2026.")).toBeInTheDocument();
    expect(panel).toHaveAccessibleName("Ainda não há mês com o IPCA para comparar");
    expect(statIn(panel, "Meses positivos")).toHaveTextContent("3 de 51 negativo, 1 no zero");
  });

  it("série nova: sem mês fechado, a tabela espera", async () => {
    serve(
      undefined,
      samplePerformance({
        years: [],
        months_summary: { best: null, worst: null, positive: 0, negative: 0, flat: 0, versus: [] },
      }),
    );
    await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI|^Ano a ano/ });
    await waitFor(() =>
      expect(within(panel).getByText("A tabela aparece quando um mês tiver dois fechamentos.")).toBeInTheDocument(),
    );
    expect(within(panel).queryByRole("table")).toBeNull();
  });
});

describe("formatação nova do desempenho", () => {
  it("mês por extenso curto e dinheiro com sinal", () => {
    expect(monthLabel(3, 2025)).toBe("mar/2025");
    expect(monthLabel(13, 2025)).toBe("13/2025");
    const money = createMoney(false);
    expect(signedMoney(money, 10)).toMatch(/^\+R\$\s10,00$/);
    expect(signedMoney(money, -10)).toMatch(/^−R\$\s10,00$/);
    expect(signedMoney(money, 0)).toMatch(/^R\$\s0,00$/);
    expect(signedMoney(createMoney(true), -10)).toBe("R$ ••••");
  });

  it("as classes ficam sob a chave do desempenho: invalidar o desempenho (importação da B3) refaz as duas", () => {
    expect(performanceKeys.classes("5y").slice(0, 1)).toEqual(performanceKeys.performance("5y").slice(0, 1));
  });
});
