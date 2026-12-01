import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it } from "vitest";
import { PORTFOLIO_STORAGE_KEY } from "../../app/portfolioScope";
import type { Risk } from "../../api/riskTypes";
import { HOW_TO_READ_KEY } from "../../lib/howToRead";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp, renderScopedApp } from "../../test/render";
import { ADVICE, answer, asked, heardIn, howToRead, openRisk, RISK_PAGES, serveRisk, termsIn } from "../../test/riskPages";
import { largeRisk, sampleRisk } from "../../test/riskHandlers";
import { useTwoPortfolios } from "../../test/scope";
import { server } from "../../test/server";
import {
  describeCoefficient,
  drawdownDates,
  drawdownShort,
  formatCoefficient,
  formatVolatility,
  niceTicks,
  shortDay,
  windowLabel,
} from "./riskFormat";
import { strongestPairs } from "./riskStory";
import { resetRiskWindow } from "./riskWindow";

// A janela escolhida vale para as três páginas e mora fora delas: cada teste começa nos 12 meses.
afterEach(resetRiskWindow);

/** Os rótulos dos números do topo, na ordem (o `dt` é o rótulo; com termo, o texto fica dentro da marca). */
async function statLabels() {
  const summary = await screen.findByRole("region", { name: "Resumo do risco" });
  return [...summary.querySelectorAll<HTMLElement>(".stat__label")];
}

/** Um dos números do topo, pelo rótulo. */
async function stat(label: string) {
  const found = (await statLabels()).find((dt) => dt.textContent === label);
  if (!found) throw new Error(`Sem o número “${label}” no resumo do risco`);
  return found.closest("div") as HTMLElement;
}

/** O risco sem nada para medir: carteira sem série e sem ativo. */
function emptyRisk(): Risk {
  return {
    ...sampleRisk(),
    portfolio: null,
    benchmark: null,
    model: null,
    assets: [],
    correlation: { asset_ids: [], values: [], top_pairs: [] },
  };
}

describe("Risco: as três páginas", () => {
  it("abre pela aba do Desempenho e volta pela Rentabilidade", async () => {
    serveRisk(sampleRisk());
    // A tela-mãe sem série: só a subnavegação importa aqui.
    server.use(
      http.get("/api/v1/history/net-worth", () =>
        HttpResponse.json({ period: "12m", starts_on: null, rebuilding_since: null, points: [] }),
      ),
      http.get("/api/v1/performance", () =>
        HttpResponse.json({
          period: "12m",
          starts_on: null,
          rebuilding_since: null,
          window: null,
          return_percent: null,
          benchmarks: [],
          points: [],
          summary: { twelve_months: null, since_start: null },
          years: [],
        }),
      ),
    );
    const { user } = renderApp("desempenho");
    await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
    const link = screen.getByRole("link", { name: "Risco" });
    expect(link).toHaveAttribute("href", "#/desempenho/risco");
    await user.click(link);
    await screen.findByRole("heading", { name: "Sua carteira oscila mais que o Ibovespa?" });
    // Continua na área Desempenho da navegação.
    const nav = screen.getByRole("navigation", { name: "Principal" });
    expect(within(nav).getByRole("link", { name: "Desempenho" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("link", { name: "Rentabilidade" })).toHaveAttribute("href", "#/desempenho");
  });

  it("as três têm nome na subnavegação, na ordem, cada uma com a pergunta dela", async () => {
    serveRisk(sampleRisk());
    const { user } = await openRisk();
    const pages = screen.getByRole("navigation", { name: "Páginas de Desempenho" });
    expect(within(pages).getAllByRole("link").map((link) => link.textContent)).toEqual([
      "Rentabilidade",
      "Risco",
      "Risco: o que anda junto",
      "Risco: de onde vem",
    ]);
    for (const page of RISK_PAGES.slice(1)) {
      await user.click(within(pages).getByRole("link", { name: page.label }));
      expect(await screen.findByRole("heading", { level: 1, name: page.heading })).toBeInTheDocument();
      expect(window.location.hash).toBe(`#/${page.path}`);
      expect(document.title).toBe(`${page.label} · Desempenho · Prumo`);
      expect(within(pages).getByRole("link", { name: page.label })).toHaveAttribute("aria-current", "page");
    }
  });

  it("o endereço antigo continua abrindo a primeira página, sem trocar de endereço", async () => {
    serveRisk(sampleRisk());
    await openRisk("desempenho/risco");
    expect(window.location.hash).toBe("#/desempenho/risco");
    expect(await stat("Volatilidade")).toHaveTextContent("8,4% ao ano");
  });

  it("a janela escolhida numa página vale nas outras duas", async () => {
    serveRisk((window) => sampleRisk(window as Risk["window"]));
    const { user } = await openRisk();
    await user.click(within(screen.getByRole("group", { name: "Janela" })).getByRole("button", { name: "2 anos" }));
    await waitFor(() => expect(asked).toContain("/api/v1/risk?window=24m"));
    for (const page of RISK_PAGES.slice(1)) {
      await user.click(screen.getByRole("link", { name: page.label }));
      await screen.findByRole("heading", { level: 1, name: page.heading });
      const group = screen.getByRole("group", { name: "Janela" });
      expect(within(group).getByRole("button", { name: "2 anos" })).toHaveAttribute("aria-pressed", "true");
      expect(document.querySelector(".risk__window")).toHaveTextContent("Janela de 2 anos");
    }
    // Só as duas janelas foram pedidas: trocar de página não volta aos 12 meses.
    expect(new Set(asked.filter((path) => path.startsWith("/api/v1/risk?")))).toEqual(
      new Set(["/api/v1/risk?window=12m", "/api/v1/risk?window=24m"]),
    );
  });

  it("o link que diz a janela (o dos sinais vitais) abre nela e limpa o endereço", async () => {
    serveRisk((window) => sampleRisk(window as Risk["window"]));
    const { user } = await openRisk();
    await user.click(within(screen.getByRole("group", { name: "Janela" })).getByRole("button", { name: "5 anos" }));
    await waitFor(() => expect(asked).toContain("/api/v1/risk?window=60m"));
    await user.click(screen.getByRole("link", { name: "Rentabilidade" }));
    await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
    asked.length = 0;
    window.location.hash = "#/desempenho/risco?janela=12m";
    await screen.findByRole("heading", { name: "Sua carteira oscila mais que o Ibovespa?" });
    const group = screen.getByRole("group", { name: "Janela" });
    expect(within(group).getByRole("button", { name: "12 meses" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(window.location.hash).toBe("#/desempenho/risco"));
    // Não pediu a janela antiga antes da certa.
    expect(asked.filter((path) => path.startsWith("/api/v1/risk?"))).not.toContain("/api/v1/risk?window=60m");
    // Janela que não existe é ignorada.
    window.location.hash = "#/desempenho/risco-de-onde-vem?janela=7m";
    await screen.findByRole("heading", { name: "De onde vem o risco da carteira?" });
    expect(within(screen.getByRole("group", { name: "Janela" })).getByRole("button", { name: "12 meses" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it.each(RISK_PAGES)("$label: a resposta do topo responde a pergunta do título", async ({ path }) => {
    serveRisk(sampleRisk());
    await openRisk(path);
    const expected: Record<string, string> = {
      "desempenho/risco":
        "Em 12 meses, a carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%); a maior queda foi de 6,85%, já recuperada.",
      "desempenho/risco-anda-junto":
        "Em 12 meses, os ativos andam em parte juntos: a correlação média dos pares é 0,30, numa escala de −1 a 1; o par que mais anda junto é HGLG11 e BTLG11 (0,71).",
      "desempenho/risco-de-onde-vem":
        "Com os pesos de hoje, a carteira teria oscilado 5,6% ao ano em 12 meses; ITSA4 é quem mais pesa nisso: 61,2% do risco com 23,3% do peso.",
    };
    await waitFor(() => expect(answer()).toHaveTextContent(expected[path] ?? ""));
    expect(document.querySelector(".risk__window")).toHaveTextContent(
      "Janela de 12 meses: do fechamento de 26/11/2025 ao último fechamento guardado, 26/11/2026 (249 pregões; o de hoje entra depois do fechamento).",
    );
  });

  it.each(RISK_PAGES)("$label: carregando, depois erro com como tentar de novo", async ({ path, heading }) => {
    let calls = 0;
    server.use(
      http.get("/api/v1/risk", () => {
        calls += 1;
        return calls === 1 ? HttpResponse.json({ detail: "x" }, { status: 500 }) : HttpResponse.json(sampleRisk());
      }),
    );
    const { user } = renderApp(path);
    await screen.findByRole("heading", { level: 1, name: heading });
    expect(screen.getByLabelText("Carregando o risco")).toBeInTheDocument();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Não consegui carregar o risco");
    expect(screen.queryByLabelText("Carregando o risco")).toBeNull();
    await user.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(document.querySelector(".risk__window")).not.toBeNull());
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it.each(RISK_PAGES)("$label: sem série e sem ativo, diz o que fazer em seguida", async ({ path, heading }) => {
    serveRisk(emptyRisk());
    renderApp(path);
    await screen.findByRole("heading", { level: 1, name: heading });
    const card = (await screen.findByRole("heading", { name: "Ainda não há o que medir" })).closest("section") as HTMLElement;
    expect(within(card).getByRole("link", { name: "Carteira" })).toHaveAttribute("href", "#/carteira");
    expect(within(card).getByRole("link", { name: "importe o extrato da B3" })).toHaveAttribute("href", "#/carteira/importar-b3");
    // Sem dado, nada de resposta inventada no topo.
    expect(answer()).toBeNull();
  });

  it.each(RISK_PAGES)("$label: a série sendo refeita avisa, e os números seguem na tela", async ({ path }) => {
    serveRisk({ ...sampleRisk(), rebuilding_since: "2026-11-20" });
    await openRisk(path);
    expect(await screen.findByText(/Refazendo a série desde 20\/11\/2026/)).toHaveRole("status");
    expect(document.querySelector(".risk__window")).not.toBeNull();
  });

  it.each(RISK_PAGES)("$label: abre em “Todas”, só de leitura, com os mesmos números", async ({ path, heading }) => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp(path);
    expect(await screen.findByRole("heading", { level: 1, name: heading })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryAllByLabelText(/Carregando/)).toHaveLength(0));
    await waitFor(() => expect(document.querySelector(".risk__window")).toHaveTextContent("Janela de 12 meses"));
    // O risco é só leitura: nenhuma das páginas tem botão principal nem pede a carteira.
    expect(document.querySelector("main .btn--primary")).toBeNull();
  });

  it.each(RISK_PAGES)("$label: com o olho fechado não há valor em reais em nada do que se vê ou se ouve", async ({ path }) => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serveRisk((window) => largeRisk(window as Risk["window"]));
    await openRisk(path);
    await waitFor(() => expect(screen.queryAllByLabelText(/Carregando/)).toHaveLength(0));
    await waitFor(() => expect(document.querySelectorAll("main .how-to-read").length).toBeGreaterThan(0));
    const main = document.querySelector("main") as HTMLElement;
    for (const text of heardIn(main)) expect(text).not.toMatch(/R\$/);
    // Os percentuais e as correlações continuam.
    expect(main).toHaveTextContent(/\d,\d%|0,\d\d/);
  });

  it.each(RISK_PAGES)("$label: todo painel de análise tem o “como ler”, e nada na página aconselha", async ({ path }) => {
    serveRisk((window) => largeRisk(window as Risk["window"]));
    await openRisk(path);
    await waitFor(() => expect(screen.queryAllByLabelText(/Carregando/)).toHaveLength(0));
    const main = document.querySelector("main") as HTMLElement;
    const panels = [...main.querySelectorAll<HTMLElement>("section.panel")];
    expect(panels.length).toBeGreaterThanOrEqual(2);
    for (const panel of panels) {
      const reading = howToRead(panel);
      const name = panel.querySelector(".panel__title")?.textContent ?? "";
      expect(reading.yours, name).not.toBeNull();
      expect(reading.measures, name).not.toBeNull();
      expect(reading.scale, name).not.toBeNull();
      // Não repete o título: "O seu número" diz o que ele significa, não o mesmo fato.
      expect(reading.yours, name).not.toBe(name);
    }
    // Nenhum texto da página (títulos, rótulos, células, leituras) manda fazer ou julga o número.
    const walker = document.createTreeWalker(main, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      expect(node.textContent ?? "").not.toMatch(ADVICE);
    }
  });

  it.each(RISK_PAGES)("$label: com o “Como ler” desligado, só “O seu número” fica; a escolha vale nas três", async ({ path }) => {
    serveRisk(sampleRisk());
    const { user } = await openRisk(path);
    await waitFor(() => expect(screen.queryAllByLabelText(/Carregando/)).toHaveLength(0));
    const toggle = screen.getByRole("button", { name: "Como ler" });
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    const main = document.querySelector("main") as HTMLElement;
    const before = main.querySelectorAll(".how-to-read").length;
    expect(within(main).getAllByText("O que mede", { selector: "dt" })).toHaveLength(before);
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    expect(window.localStorage.getItem(HOW_TO_READ_KEY)).toBe("off");
    expect(within(main).queryByText("O que mede", { selector: "dt" })).toBeNull();
    expect(within(main).queryByText("Como ler", { selector: "dt" })).toBeNull();
    // A conclusão fica: é o número da pessoa, não explicação.
    expect(within(main).getAllByText("O seu número", { selector: "dt" })).toHaveLength(before);
  });

  it.each(RISK_PAGES)("$label: cada termo é marcado uma vez por bloco", async ({ path }) => {
    serveRisk(sampleRisk());
    await openRisk(path);
    await waitFor(() => expect(screen.queryAllByLabelText(/Carregando/)).toHaveLength(0));
    const main = document.querySelector("main") as HTMLElement;
    const blocks = [
      ...main.querySelectorAll<HTMLElement>("section.panel, .page-header, .risk__window, .risk__summary"),
    ];
    for (const block of blocks) {
      const marks = termsIn(block).map((text) => text.toLowerCase());
      expect(new Set(marks).size, block.className).toBe(marks.length);
    }
    // A janela e o pregão são explicados na linha que diz de quando a quando a janela vai.
    const line = main.querySelector(".risk__window") as HTMLElement;
    expect(within(line).getByRole("button", { name: "Janela" })).toBeInTheDocument();
    expect(within(line).getByRole("button", { name: "pregões" })).toBeInTheDocument();
  });
});

describe("Risco › quanto oscila e quanto cai", () => {
  it("os dois números da pergunta vêm primeiro; depois a rentabilidade e a volatilidade com os pesos de hoje", async () => {
    serveRisk(sampleRisk());
    await openRisk();
    expect((await statLabels()).map((dt) => dt.textContent)).toEqual([
      "Volatilidade",
      "Maior queda",
      "Rentabilidade em 12 meses",
      "Volatilidade com os pesos de hoje",
    ]);
    expect(await stat("Volatilidade")).toHaveTextContent("8,4% ao ano");
    expect(await stat("Volatilidade")).toHaveTextContent("Ibovespa 17,9% ao ano");
    expect(await stat("Maior queda")).toHaveTextContent("−6,85%");
    expect(await stat("Maior queda")).toHaveTextContent("de 04/03/2026 a 08/04/2026; recuperou em 21/05/2026");
    expect(await stat("Rentabilidade em 12 meses")).toHaveTextContent("+11,37%");
    expect(await stat("Rentabilidade em 12 meses")).toHaveTextContent("Ibovespa +9,12%");
    // A segunda volatilidade diz no rótulo e no detalhe por que é diferente da primeira.
    const model = await stat("Volatilidade com os pesos de hoje");
    expect(model).toHaveTextContent("5,6% ao ano");
    expect(model).toHaveTextContent("se os pesos de hoje valessem os 12 meses inteiros");
    expect(model).toHaveTextContent("29,3% da carteira na conta");
  });

  it("a volatilidade e a maior queda levam o termo no rótulo; o Ibovespa, na resposta", async () => {
    serveRisk(sampleRisk());
    const { user } = await openRisk();
    const strip = await screen.findByRole("region", { name: "Resumo do risco" });
    await user.click(within(strip).getByRole("button", { name: "Volatilidade" }));
    expect(within(strip).getAllByRole("status").some((tip) => /O tamanho do sobe e desce do preço de um dia para o outro/.test(tip.textContent ?? ""))).toBe(true);
    expect(within(strip).getByRole("button", { name: "Maior queda" })).toBeInTheDocument();
    // Os dois números de contexto têm o ⓘ com a conta deles: um gatilho só por número.
    expect(within(strip).getByRole("button", { name: "Sobre Rentabilidade em 12 meses" })).toBeInTheDocument();
    expect(within(strip).getByRole("button", { name: "Sobre Volatilidade com os pesos de hoje" })).toBeInTheDocument();
    expect(within(strip).queryByRole("button", { name: "Volatilidade com os pesos de hoje" })).toBeNull();
    expect(within(answer() as HTMLElement).getByRole("button", { name: "Ibovespa" })).toBeInTheDocument();
    // Cada linha no tempo apresenta o termo dela no subtítulo.
    const drawdown = await screen.findByRole("region", { name: /^A carteira está .* pico/ });
    expect(within(drawdown).getByRole("button", { name: "Queda desde o pico" })).toBeInTheDocument();
    const rolling = await screen.findByRole("region", { name: /^A volatilidade da carteira / });
    expect(within(rolling).getByRole("button", { name: "últimos 63 pregões" })).toBeInTheDocument();
  });

  it("o “como ler” da volatilidade diz o número num pregão comum, o que mede e a escala", async () => {
    serveRisk(sampleRisk());
    await openRisk();
    const strip = await screen.findByRole("region", { name: "Resumo do risco" });
    const reading = howToRead(strip);
    expect(reading.yours).toMatch(
      /^Num pregão comum de 12 meses, cada R\$\s100,00 da carteira subiu ou caiu cerca de R\$\s0,53; no Ibovespa, cerca de R\$\s1,13\.$/,
    );
    expect(reading.measures).toBe("O tamanho do sobe e desce do valor da carteira de um pregão para o outro, levado para o ano.");
    expect(reading.scale).toMatch(/Mede o tamanho da oscilação, não o sentido/);
  });

  it("troca a janela e pede de novo", async () => {
    serveRisk((window) => sampleRisk(window as Risk["window"]));
    const { user } = await openRisk();
    const group = screen.getByRole("group", { name: "Janela" });
    expect(within(group).getByRole("button", { name: "12 meses" })).toHaveAttribute("aria-pressed", "true");
    await user.click(within(group).getByRole("button", { name: "2 anos" }));
    await waitFor(() => expect(asked).toContain("/api/v1/risk?window=24m"));
    expect(within(group).getByRole("button", { name: "2 anos" })).toHaveAttribute("aria-pressed", "true");
    expect(await stat("Rentabilidade em 2 anos")).toBeInTheDocument();
    expect(asked[0]).toBe("/api/v1/risk?window=12m");
  });

  it("explica o que falta em vez de inventar número", async () => {
    const base = sampleRisk();
    if (!base.portfolio) throw new Error("fixture");
    serveRisk({
      ...base,
      portfolio: { ...base.portfolio, full_window: false, from: "2026-02-10", volatility_percent: null, return_percent: null, drawdown: null, returns: 12 },
      benchmark: null,
      model: null,
    });
    await openRisk();
    expect(await stat("Volatilidade")).toHaveTextContent("histórico curto: 12 pregões");
    expect(await stat("Volatilidade")).toHaveTextContent("a série começa em 10/02/2026");
    expect(await stat("Volatilidade")).toHaveTextContent("Ibovespa sem dado na janela");
    expect(await stat("Maior queda")).toHaveTextContent("—");
    expect(await stat("Volatilidade com os pesos de hoje")).toHaveTextContent("precisa de 60 pregões em comum");
    // Sem a volatilidade da carteira, nada de resposta inventada no topo nem de "O seu número".
    expect(answer()).toBeNull();
    const strip = await screen.findByRole("region", { name: "Resumo do risco" });
    const reading = howToRead(strip);
    expect(reading.yours).toBeNull();
    expect(reading.measures).not.toBeNull();
  });
});

describe("os pares que mais andam juntos", () => {
  it("são os maiores valores fora da diagonal, sem par sem número, do maior para o menor", () => {
    const ids = ["a", "b", "c"];
    const values = [
      [1, 0.4, null],
      [0.4, 1, 0.9],
      [null, 0.9, 1],
    ];
    expect(strongestPairs(ids, values, 5)).toEqual([
      { a: "b", b: "c", value: 0.9 },
      { a: "a", b: "b", value: 0.4 },
    ]);
    expect(strongestPairs(ids, values, 1)).toHaveLength(1);
    expect(strongestPairs([], [], 3)).toEqual([]);
  });
});

describe("textos do risco", () => {
  it("escreve a correlação com sinal e em palavras", () => {
    expect(formatCoefficient(0.714)).toBe("0,71");
    expect(formatCoefficient(-0.04)).toBe("−0,04");
    expect(formatCoefficient(0.001)).toBe("0,00");
    expect(formatCoefficient(1)).toBe("1");
    expect(formatCoefficient(-1)).toBe("−1");
    expect(describeCoefficient(0.1)).toBe("quase sem relação");
    expect(describeCoefficient(0.3)).toBe("andam juntos fracamente");
    expect(describeCoefficient(0.5)).toBe("andam juntos moderadamente");
    expect(describeCoefficient(-0.8)).toBe("andam em sentidos opostos fortemente");
  });

  it("escreve a volatilidade, as datas da queda e a janela", () => {
    expect(formatVolatility(21.43)).toBe("21,4% ao ano");
    const open = { depth_percent: -5, peak: "2026-03-04", trough: "2026-04-08", recovered: null };
    expect(drawdownDates(open)).toBe("de 04/03/2026 a 08/04/2026; ainda não recuperou");
    expect(drawdownShort({ ...open, recovered: "2026-05-21" })).toBe("04/03/26 a 08/04/26 · recuperou em 21/05/26");
    expect(shortDay("x")).toBe("x");
    expect(windowLabel("60m")).toBe("5 anos");
  });

  it("marcas redondas no eixo", () => {
    expect(niceTicks(0, 50, 4)).toEqual([0, 20, 40]);
    expect(niceTicks(0, 1, 4)).toEqual([0, 0.25, 0.5, 0.75, 1]);
    expect(niceTicks(-10, 30, 4)).toEqual([-10, 0, 10, 20, 30]);
    expect(niceTicks(5, 5)).toEqual([5]);
  });
});
