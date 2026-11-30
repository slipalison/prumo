import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Diversification, Risk } from "../../api/riskTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp } from "../../test/render";
import { sampleDiversification, sampleRisk } from "../../test/riskHandlers";
import { server } from "../../test/server";

/** Os caminhos pedidos ao servidor falso, na ordem. */
let asked: string[] = [];

function serve(risk: Risk | ((window: string) => Risk), diversification: Diversification | "error" = sampleDiversification()) {
  asked = [];
  server.use(
    http.get("/api/v1/risk", ({ request }) => {
      const url = new URL(request.url);
      asked.push(url.pathname + url.search);
      const window = url.searchParams.get("window") ?? "12m";
      return HttpResponse.json(typeof risk === "function" ? risk(window) : risk);
    }),
    http.get("/api/v1/risk/diversification", ({ request }) => {
      asked.push(new URL(request.url).pathname);
      return diversification === "error"
        ? HttpResponse.json({ code: "internal", title: "Erro", detail: "A conta falhou." }, { status: 500 })
        : HttpResponse.json(diversification);
    }),
  );
}

async function open() {
  const rendered = renderApp("desempenho/risco");
  await screen.findByRole("heading", { name: "Sua carteira oscila mais que o Ibovespa?" });
  return rendered;
}

const drawdownPanel = () => screen.findByRole("region", { name: /^A carteira está .* pico/ });
const rollingPanel = () => screen.findByRole("region", { name: /^A oscilação da carteira / });

describe("Risco › queda desde o pico", () => {
  it("o título diz onde a carteira está; o subtítulo traz a maior queda e a referência", async () => {
    serve(sampleRisk());
    await open();
    const panel = await drawdownPanel();
    expect(within(panel).getByRole("heading", { level: 2 })).toHaveTextContent(
      "A carteira está 2,10% abaixo do pico de 12/10/2026",
    );
    expect(panel).toHaveAccessibleDescription(
      "Queda desde o maior valor da janela, em %. A maior queda em 12 meses foi de 6,85% e levou 56 pregões para voltar; a do Ibovespa, 12,40%, ainda não voltou.",
    );
    // O desenho começa pela conclusão e traz os dois valores de hoje.
    const chart = within(panel).getByRole("img");
    expect(chart.getAttribute("aria-label")).toMatch(
      /^A carteira está 2,10% abaixo do pico de 12\/10\/2026\. .*carteira −2,10%, Ibovespa −8,40%\.$/,
    );
  });

  it("a maior queda leva três marcas numeradas, escritas com a data", async () => {
    serve(sampleRisk());
    await open();
    const panel = await drawdownPanel();
    const marks = within(panel).getByRole("list", { name: "A maior queda em 12 meses" });
    const items = within(marks).getAllByRole("listitem");
    expect(items.map((li) => li.textContent)).toEqual([
      "1Pico04/03/2026",
      "2Fundo08/04/2026, −6,85%",
      "3Volta ao pico21/05/2026",
    ]);
    // As bolinhas do desenho levam os mesmos números (só para quem vê).
    const dots = [...panel.querySelectorAll(".chart__mark")];
    expect(dots.map((d) => d.textContent)).toEqual(["1", "2", "3"]);
    expect(dots.every((d) => d.getAttribute("aria-hidden") === "true")).toBe(true);
  });

  it("queda que ainda não voltou diz isso e fica sem a terceira marca", async () => {
    const risk = sampleRisk();
    if (!risk.portfolio?.drawdown) throw new Error("fixture");
    serve({ ...risk, portfolio: { ...risk.portfolio, drawdown: { ...risk.portfolio.drawdown, recovered: null } } });
    await open();
    const panel = await drawdownPanel();
    const marks = within(panel).getByRole("list", { name: "A maior queda em 12 meses" });
    expect(within(marks).getByText("Ainda não voltou ao pico")).toBeInTheDocument();
    expect(panel.querySelectorAll(".chart__mark")).toHaveLength(2);
  });

  it("no pico, o título diz quando foi renovado", async () => {
    const risk = sampleRisk();
    const last = risk.drawdown_series.length - 1;
    serve({
      ...risk,
      drawdown_series: risk.drawdown_series.map((p, i) => (i === last ? { ...p, portfolio: 0 } : p)),
    });
    await open();
    const panel = await drawdownPanel();
    expect(within(panel).getByRole("heading", { level: 2 })).toHaveTextContent(
      "A carteira está no pico, renovado em 26/11/2026",
    );
  });

  it("sem série, o estado vazio diz do que precisa", async () => {
    serve({ ...sampleRisk(), drawdown_series: [] });
    await open();
    const panel = await screen.findByRole("region", { name: "Queda desde o pico em 12 meses" });
    expect(within(panel).getByText(/pelo menos 20 pregões na janela/)).toBeInTheDocument();
    expect(within(panel).queryByRole("img")).toBeNull();
  });

  it("carteira nova: só o Ibovespa no desenho, sem marcas inventadas", async () => {
    const risk = sampleRisk();
    serve({
      ...risk,
      portfolio: null,
      drawdown_series: risk.drawdown_series.map((p) => ({ ...p, portfolio: null })),
    });
    await open();
    const panel = await screen.findByRole("region", { name: "Queda desde o pico em 12 meses" });
    expect(within(panel).getByRole("img")).toBeInTheDocument();
    expect(panel.querySelectorAll(".chart__mark")).toHaveLength(0);
    expect(within(panel).queryByRole("list", { name: /A maior queda/ })).toBeNull();
  });
});

describe("Risco › volatilidade móvel", () => {
  it("o título compara a oscilação de hoje com a de 6 meses atrás; o subtítulo, com o Ibovespa", async () => {
    serve(sampleRisk());
    await open();
    const panel = await rollingPanel();
    expect(within(panel).getByRole("heading", { level: 2 }).textContent).toMatch(
      /^A oscilação da carteira caiu de \d+,\d% para 8,0% ao ano em 6 meses$/,
    );
    expect(panel).toHaveAccessibleDescription(
      "Volatilidade dos últimos 63 pregões, levada para o ano, em %; hoje a carteira oscila menos da metade do Ibovespa (16,8%)",
    );
    const chart = within(panel).getByRole("img");
    expect(chart.getAttribute("aria-label")).toContain("Sua carteira 8,0% ao ano");
    expect(chart.getAttribute("aria-label")).toContain("Ibovespa 16,8% ao ano");
    // O rótulo direto na ponta de cada linha.
    expect(within(panel).getByTestId("chart-ends")).toHaveTextContent("Sua carteira8,0%");
  });

  it("série curta: estado vazio honesto com o motivo, sem linha", async () => {
    serve({ ...sampleRisk(), rolling_volatility: [] });
    await open();
    const panel = await screen.findByRole("region", { name: "Volatilidade dos últimos 63 pregões" });
    expect(within(panel).getByText(/precisa de 63 pregões de série dentro da janela de 12 meses/)).toBeInTheDocument();
    expect(within(panel).queryByRole("img")).toBeNull();
  });

  it("carteira sem 63 pregões: aparece só o Ibovespa, dizendo por quê", async () => {
    const risk = sampleRisk();
    serve({ ...risk, rolling_volatility: risk.rolling_volatility.map((p) => ({ ...p, portfolio: null })) });
    await open();
    const panel = await screen.findByRole("region", { name: "Volatilidade dos últimos 63 pregões" });
    expect(within(panel).getByRole("img")).toBeInTheDocument();
    expect(within(panel).getByText(/A carteira ainda não tem 63 pregões de série na janela/)).toBeInTheDocument();
  });

  it("na janela de 6 meses a linha é mais curta e o título diz só a de hoje", async () => {
    serve((window) => sampleRisk(window as Risk["window"]));
    const { user } = await open();
    await screen.findByRole("region", { name: /^A oscilação da carteira caiu/ });
    await user.click(screen.getByRole("button", { name: "6 meses" }));
    const panel = await screen.findByRole("region", { name: "A oscilação da carteira está em 8,0% ao ano" });
    expect(within(panel).getByRole("img")).toBeInTheDocument();
  });
});

describe("Risco › diversificação", () => {
  it("a média por janela, a escolhida em destaque, e os pares opostos", async () => {
    serve(sampleRisk());
    await open();
    const data = sampleDiversification();
    const at = (id: string) => data.windows.find((w) => w.window === id)?.average ?? 0;
    const text = (value: number) => value.toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    const panel = await screen.findByRole("region", {
      name: `Em média, os pares andam juntos ${text(at("12m"))} em 12 meses; em 5 anos, ${text(at("60m"))}`,
    });
    const rows = within(within(panel).getByRole("list", { name: "Correlação média por janela" })).getAllByRole("listitem");
    expect(rows.map((r) => r.querySelector(".risk-avg__label")?.textContent)).toEqual([
      "6 meses",
      "12 meses",
      "2 anos",
      "3 anos",
      "5 anos",
    ]);
    // Só a janela do topo da tela está marcada.
    expect(rows.filter((r) => r.getAttribute("aria-current") === "true")).toHaveLength(1);
    expect(rows[1]).toHaveAttribute("aria-current", "true");
    expect(rows[1]).toHaveTextContent("7 ativos, 21 pares");
    // Nenhuma janela abre recolhida.
    expect(panel.querySelector("details")).toBeNull();

    const lowest = data.windows[1]?.lowest_pairs ?? [];
    const opposite = await screen.findByRole("region", { name: /par que mais anda em sentido oposto|Nenhum par anda em sentido oposto/ });
    const pairs = within(within(opposite).getByRole("list")).getAllByRole("listitem");
    expect(pairs).toHaveLength(lowest.length);
    expect(pairs[0]).toHaveTextContent(`${lowest[0]?.a_label} e ${lowest[0]?.b_label}`);
  });

  it("trocar a janela do topo muda o destaque e os pares, sem pedir de novo a diversificação", async () => {
    serve((window) => sampleRisk(window as Risk["window"]));
    const { user } = await open();
    await screen.findByRole("list", { name: "Correlação média por janela" });
    await user.click(screen.getByRole("button", { name: "5 anos" }));
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: /^Em média, os pares andam juntos .* em 5 anos; em 12 meses, / })).toBeInTheDocument(),
    );
    const rows = within(screen.getByRole("list", { name: "Correlação média por janela" })).getAllByRole("listitem");
    expect(rows[4]).toHaveAttribute("aria-current", "true");
    expect(asked.filter((path) => path === "/api/v1/risk/diversification")).toHaveLength(1);
    expect(asked).toContain("/api/v1/risk?window=60m");
  });

  it("sem par com pregões bastantes, diz do que precisa", async () => {
    const data = sampleDiversification();
    serve(sampleRisk(), {
      ...data,
      windows: data.windows.map((w) => ({ ...w, average: null, assets: 1, pairs: 0, lowest_pairs: [] })),
    });
    await open();
    const panel = await screen.findByRole("region", { name: "A correlação média dos pares, por janela" });
    expect(within(panel).getByText(/dois ativos que tenham pelo menos 60 pregões em comum/)).toBeInTheDocument();
    const opposite = screen.getByRole("region", { name: "Os pares que mais andam em sentido oposto" });
    expect(within(opposite).getByText(/dois ativos que tenham pelo menos 60 pregões em comum/)).toBeInTheDocument();
  });

  it("par sem relação: o título diz que nenhum anda em sentido oposto e o menor valor", async () => {
    const data = sampleDiversification();
    serve(sampleRisk(), {
      ...data,
      windows: data.windows.map((w) => ({
        ...w,
        lowest_pairs: w.lowest_pairs.map((p, i) => ({ ...p, value: 0.02 + i / 10 })),
      })),
    });
    await open();
    await screen.findByRole("region", { name: "Nenhum par anda em sentido oposto: o menor valor é 0,02" });
  });

  it("erro do servidor: diz e deixa tentar de novo, sem derrubar o resto da tela", async () => {
    serve(sampleRisk(), "error");
    const { user } = await open();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByRole("heading", { name: "Não consegui carregar a diversificação" })).toBeInTheDocument();
    // A matriz e a tabela por ativo seguem na tela.
    expect(await screen.findByRole("region", { name: "Por ativo" })).toBeInTheDocument();
    server.use(http.get("/api/v1/risk/diversification", () => HttpResponse.json(sampleDiversification())));
    await user.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await screen.findByRole("list", { name: "Correlação média por janela" });
  });
});

describe("Risco › as visões novas", () => {
  it("abrem à vista, na ordem: queda e volatilidade, risco × retorno, diversificação, matriz", async () => {
    serve(sampleRisk());
    await open();
    const drawdown = await drawdownPanel();
    const rolling = await rollingPanel();
    const bubble = await screen.findByRole("region", { name: /^A carteira oscilou 8,4% ao ano/ });
    const average = await screen.findByRole("region", { name: /^Em média, os pares/ });
    const matrix = await screen.findByRole("region", { name: "Correlação entre os ativos" });
    const follows = (a: HTMLElement, b: HTMLElement) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(follows(drawdown, rolling)).toBe(true);
    expect(follows(rolling, bubble)).toBe(true);
    expect(follows(bubble, average)).toBe(true);
    expect(follows(average, matrix)).toBe(true);
    for (const panel of [drawdown, rolling, average]) {
      expect(panel.querySelector("details")).toBeNull();
      expect(panel.querySelector("[hidden]")).toBeNull();
    }
  });

  it("com o olho fechado não há valor em reais em nenhuma delas, e os percentuais continuam", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serve(sampleRisk());
    await open();
    await screen.findByRole("list", { name: "Correlação média por janela" });
    const panels = [await drawdownPanel(), await rollingPanel(), await screen.findByRole("region", { name: /^Em média, os pares/ })];
    for (const panel of panels) {
      const heard = [panel.textContent ?? ""];
      for (const element of panel.querySelectorAll("*")) {
        for (const attribute of ["aria-label", "title", "alt"]) {
          const value = element.getAttribute(attribute);
          if (value) heard.push(value);
        }
      }
      for (const text of heard) expect(text).not.toMatch(/R\$/);
    }
    expect(within(panels[0] as HTMLElement).getByRole("heading", { level: 2 })).toHaveTextContent("2,10% abaixo do pico");
  });

  it("nenhuma das visões usa cor de bom ou ruim: o sinal e a palavra dizem", async () => {
    serve(sampleRisk());
    await open();
    const panels = [await drawdownPanel(), await rollingPanel(), await screen.findByRole("region", { name: /^Em média, os pares/ })];
    for (const panel of panels) {
      expect(panel.innerHTML).not.toMatch(/--success|--danger|is-up|is-down|tone-/);
    }
  });
});
