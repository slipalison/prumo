import { screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { Risk } from "../../api/riskTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { heardIn, howToRead, openRisk, serveRisk } from "../../test/riskPages";
import { sampleRisk } from "../../test/riskHandlers";
import { resetRiskWindow } from "./riskWindow";

afterEach(resetRiskWindow);

const serve = serveRisk;
const open = () => openRisk("desempenho/risco");

const drawdownPanel = () => screen.findByRole("region", { name: /^A carteira está .* pico/ });
const rollingPanel = () => screen.findByRole("region", { name: /^A volatilidade da carteira / });

describe("Risco › queda desde o pico", () => {
  it("o título diz onde a carteira está; o subtítulo traz a maior queda e a referência", async () => {
    serve(sampleRisk());
    await open();
    const panel = await drawdownPanel();
    expect(within(panel).getByRole("heading", { level: 2 })).toHaveTextContent(
      "A carteira está 2,10% abaixo do pico de 12/10/2026",
    );
    // O termo é uma marca dentro da frase: a conta do nome acessível pode pôr um espaço depois dela.
    expect(panel).toHaveAccessibleDescription(
      /^Queda desde o pico ?: quanto o valor está abaixo do maior da janela, em %\. A maior queda em 12 meses foi de 6,85% e levou 56 pregões para voltar; a do Ibovespa, 12,40%, ainda não voltou\.$/,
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
  it("o título compara a volatilidade de hoje com a de 6 meses atrás; o subtítulo, com o Ibovespa", async () => {
    serve(sampleRisk());
    await open();
    const panel = await rollingPanel();
    expect(within(panel).getByRole("heading", { level: 2 }).textContent).toMatch(
      /^A volatilidade da carteira caiu de \d+,\d% para 8,0% ao ano em 6 meses$/,
    );
    expect(panel).toHaveAccessibleDescription(
      /^Volatilidade dos últimos 63 pregões ?, levada para o ano, em %; hoje a carteira oscila menos da metade do Ibovespa \(16,8%\)$/,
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
    await screen.findByRole("region", { name: /^A volatilidade da carteira caiu/ });
    await user.click(screen.getByRole("button", { name: "6 meses" }));
    const panel = await screen.findByRole("region", { name: "A volatilidade da carteira está em 8,0% ao ano" });
    expect(within(panel).getByRole("img")).toBeInTheDocument();
  });
});

describe("Risco › como ler a queda e a volatilidade móvel", () => {
  it("a queda em dinheiro de exemplo, com a do Ibovespa e a volta ao pico", async () => {
    serve(sampleRisk());
    await open();
    const reading = howToRead(await drawdownPanel());
    expect(reading.yours).toMatch(
      /^No pior momento de 12 meses, cada R\$\s100,00 que a carteira valia no pico valia R\$\s93,15 \(no Ibovespa, R\$\s87,60\); o valor voltou ao pico em 21\/05\/2026\.$/,
    );
    expect(reading.measures).toBe(
      "Em cada pregão, quanto o valor da carteira está abaixo do maior valor que já teve desde o começo da janela.",
    );
    expect(reading.scale).toMatch(/^0% é estar no pico/);
  });

  it("a ponta da volatilidade móvel num pregão comum, contra a de 6 meses atrás, e por que ela não é o número do topo", async () => {
    serve(sampleRisk());
    await open();
    const reading = howToRead(await rollingPanel());
    expect(reading.yours).toMatch(
      /^Nos últimos 63 pregões, cada R\$\s100,00 da carteira subiu ou caiu cerca de R\$\s0,50 num pregão comum; há 6 meses, cerca de R\$\s0,\d\d\.$/,
    );
    expect(reading.scale).toMatch(/o número do topo é a da janela inteira: por isso os dois não são iguais/);
  });

  it("sem série, o painel fica só com o que mede e como ler", async () => {
    serve({ ...sampleRisk(), drawdown_series: [], rolling_volatility: [] });
    await open();
    for (const name of ["Queda desde o pico em 12 meses", "Volatilidade dos últimos 63 pregões"]) {
      const reading = howToRead(await screen.findByRole("region", { name }));
      expect(reading.yours).toBeNull();
      expect(reading.measures).not.toBeNull();
      expect(reading.scale).not.toBeNull();
    }
  });

  it("com o olho fechado a leitura sai em percentual, sem R$ nenhum", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serve(sampleRisk());
    await open();
    const panels = [await drawdownPanel(), await rollingPanel(), await screen.findByRole("region", { name: "Resumo do risco" })];
    for (const panel of panels) {
      for (const text of heardIn(panel)) expect(text).not.toMatch(/R\$/);
    }
    expect(howToRead(panels[0] as HTMLElement).yours).toBe(
      "No pior momento de 12 meses, a carteira valia 6,85% menos que no pico (o Ibovespa, 12,40% menos); o valor voltou ao pico em 21/05/2026.",
    );
    expect(howToRead(panels[1] as HTMLElement).yours).toMatch(
      /^Nos últimos 63 pregões, a carteira subiu ou caiu cerca de 0,50% num pregão comum; há 6 meses, cerca de 0,\d\d%\.$/,
    );
    expect(howToRead(panels[2] as HTMLElement).yours).toBe(
      "Num pregão comum de 12 meses, a carteira subiu ou caiu cerca de 0,53%; o Ibovespa, cerca de 1,13%.",
    );
    expect(within(panels[0] as HTMLElement).getByRole("heading", { level: 2 })).toHaveTextContent("2,10% abaixo do pico");
  });

  it("as duas linhas abrem à vista, a queda antes da volatilidade, sem cor de bom ou ruim", async () => {
    serve(sampleRisk());
    await open();
    const drawdown = await drawdownPanel();
    const rolling = await rollingPanel();
    expect(Boolean(drawdown.compareDocumentPosition(rolling) & Node.DOCUMENT_POSITION_FOLLOWING)).toBe(true);
    for (const panel of [drawdown, rolling]) {
      expect(panel.querySelector("details")).toBeNull();
      expect(panel.querySelector("[hidden]")).toBeNull();
      expect(panel.innerHTML).not.toMatch(/--success|--danger|is-up|is-down|tone-/);
    }
  });
});
