import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ChartTooltip } from "./ChartTooltip";
import { LineChart, type ChartSeries } from "./LineChart";

/*
 * Os efeitos do gráfico de linha (docs/design.md, "Efeitos de gráfico"): o
 * destaque da série apontada, a mira e o balão, o controle do teclado e o
 * redesenho por período. Nenhum teste depende de tempo: a animação é pulada
 * (`test/setup.ts`) e o estado final já está no DOM.
 */

const DATES = ["2026-01-30", "2026-02-27", "2026-03-31", "2026-04-30", "2026-05-29"];
const SERIES: ChartSeries[] = [
  { key: "portfolio", label: "Sua carteira", color: "var(--series-portfolio)", weight: "focus", values: [0, 2, 4, 6, 8] },
  { key: "cdi", label: "CDI", color: "var(--series-cdi)", dash: "6 4", values: [0, 1, 2, 3, 4] },
  { key: "ipca", label: "IPCA", color: "var(--series-context)", weight: "context", values: [0, 0.5, 1, null, null] },
];
const percent = (value: number) => `${value}%`;
/** A altura (px, num desenho de 220) do último valor da carteira: 8 numa escala de 0 a 10. */
const NEAR_PORTFOLIO = 51;

function chart(props: Partial<React.ComponentProps<typeof LineChart>> = {}) {
  return render(<LineChart dates={DATES} series={SERIES} format={percent} label="Rentabilidade" endLabels {...props} />);
}

/** O desenho com tamanho: o happy-dom não mede, então o teste diz a caixa. */
function sized(plot: HTMLElement) {
  vi.spyOn(plot, "getBoundingClientRect").mockReturnValue({
    left: 0, top: 0, width: 400, height: 220, right: 400, bottom: 220, x: 0, y: 0, toJSON: () => ({}),
  });
  return plot;
}

const group = (container: HTMLElement, key: string) => container.querySelector(`[data-series="${key}"]`);

afterEach(() => vi.restoreAllMocks());

describe("LineChart: destaque no ponteiro", () => {
  it("perto de uma linha, ela sobe e as outras recuam; o balão marca a mesma série", () => {
    const { container } = chart();
    const plot = sized(screen.getByTestId("chart-plot"));
    // No último ponto a carteira vale 8, perto do topo do desenho: o ponteiro em cima dela.
    fireEvent.pointerMove(plot, { clientX: 400, clientY: NEAR_PORTFOLIO });
    expect(group(container, "portfolio")).toHaveClass("is-active");
    expect(group(container, "cdi")).toHaveClass("is-dim");
    expect(group(container, "portfolio")?.querySelector(".chart__line")).toHaveAttribute("stroke-width", "4");
    expect(group(container, "cdi")?.querySelector(".chart__line")).toHaveAttribute("stroke-width", "2");
    const rows = [...container.querySelectorAll(".chart__tooltip-row")];
    expect(rows.map((row) => row.classList.contains("is-active"))).toEqual([true, false, false]);
    // O ponto de cada série sob a mira acompanha o estado.
    expect(container.querySelector(".chart__dot--hover.is-active")).not.toBeNull();
    expect(container.querySelectorAll(".chart__dot--hover.is-dim")).toHaveLength(1);
  });

  it("longe de todas as linhas, nenhuma é destacada: a mira e o balão bastam", () => {
    const { container } = chart();
    const plot = sized(screen.getByTestId("chart-plot"));
    // No primeiro ponto todas valem 0 (a base); o ponteiro está no topo do desenho.
    fireEvent.pointerMove(plot, { clientX: 0, clientY: 10 });
    expect(container.querySelector(".chart__series.is-active")).toBeNull();
    expect(container.querySelector(".chart__series.is-dim")).toBeNull();
    expect(container.querySelector(".chart__crosshair")).not.toBeNull();
    expect(container.querySelector(".chart__tooltip")).toHaveTextContent("30/01/2026");
  });

  it("sair do desenho (ou o toque cancelado) limpa a mira e o destaque", () => {
    const { container } = chart();
    const plot = sized(screen.getByTestId("chart-plot"));
    fireEvent.pointerMove(plot, { clientX: 400, clientY: NEAR_PORTFOLIO });
    fireEvent.pointerCancel(plot);
    expect(container.querySelector(".chart__tooltip")).toBeNull();
    expect(container.querySelector(".chart__series.is-active")).toBeNull();
    fireEvent.pointerDown(plot, { clientX: 400, clientY: NEAR_PORTFOLIO });
    expect(container.querySelector(".chart__tooltip")).not.toBeNull();
    fireEvent.pointerLeave(plot);
    expect(container.querySelector(".chart__tooltip")).toBeNull();
  });

  it("apontar o rótulo da ponta destaca a série dele", () => {
    const { container } = chart();
    const cdi = [...container.querySelectorAll(".chart__end")].find((end) => end.textContent?.includes("CDI"));
    expect(cdi).toBeDefined();
    fireEvent.pointerEnter(cdi as Element);
    expect(group(container, "cdi")).toHaveClass("is-active");
    expect(group(container, "portfolio")).toHaveClass("is-dim");
    expect(cdi).toHaveClass("is-active");
    fireEvent.pointerLeave(cdi as Element);
    expect(container.querySelector(".chart__series.is-dim")).toBeNull();
  });

  it("com uma série só não há o que destacar", () => {
    const { container } = chart({ series: [SERIES[0] as ChartSeries] });
    const plot = sized(screen.getByTestId("chart-plot"));
    fireEvent.pointerMove(plot, { clientX: 400, clientY: NEAR_PORTFOLIO });
    expect(container.querySelector(".chart__series.is-active")).toBeNull();
    expect(container.querySelector(".chart__tooltip")).toHaveTextContent("Sua carteira8%");
  });
});

describe("LineChart: teclado", () => {
  it("o desenho é um controle deslizante que diz a data e o valor de cada série", async () => {
    const user = userEvent.setup();
    const { container } = chart();
    const scrub = screen.getByRole("slider", { name: "Percorrer as datas do gráfico" });
    expect(scrub).toHaveAttribute("aria-valuetext", "29/05/2026: Sua carteira 8%; CDI 4%; IPCA —");
    // O foco abre a mira no último ponto; nada aparece antes dele.
    expect(container.querySelector(".chart__tooltip")).toBeNull();
    await user.tab();
    expect(scrub).toHaveFocus();
    expect(container.querySelector(".chart__tooltip")).toHaveTextContent("29/05/2026");
    // Andar pelas datas é do próprio controle (aqui, a mudança de valor que a seta produz).
    fireEvent.change(scrub, { target: { value: "2" } });
    expect(scrub).toHaveAttribute("aria-valuetext", "31/03/2026: Sua carteira 4%; CDI 2%; IPCA 1%");
    expect(container.querySelector(".chart__tooltip")).toHaveTextContent("31/03/2026");
  });

  it("↑ e ↓ escolhem a série em destaque e passam das pontas para nenhuma", async () => {
    const user = userEvent.setup();
    const { container } = chart();
    await user.tab();
    await user.keyboard("{ArrowDown}");
    expect(group(container, "portfolio")).toHaveClass("is-active");
    await user.keyboard("{ArrowDown}");
    expect(group(container, "cdi")).toHaveClass("is-active");
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(container.querySelector(".chart__series.is-active")).toBeNull();
    await user.keyboard("{ArrowUp}");
    expect(group(container, "ipca")).toHaveClass("is-active");
  });

  it("Esc e a saída do foco fecham a mira", async () => {
    const user = userEvent.setup();
    const { container } = chart();
    await user.tab();
    expect(container.querySelector(".chart__tooltip")).not.toBeNull();
    await user.keyboard("{Escape}");
    expect(container.querySelector(".chart__tooltip")).toBeNull();
    expect(screen.getByRole("slider")).not.toHaveFocus();
  });

  it("com uma série só, ↑ ↓ não destacam nada; com uma data só, não há o que percorrer", async () => {
    const user = userEvent.setup();
    const one = chart({ series: [SERIES[0] as ChartSeries] });
    await user.tab();
    await user.keyboard("{ArrowDown}");
    expect(one.container.querySelector(".chart__series.is-active")).toBeNull();
    one.unmount();
    render(<LineChart dates={["2026-01-30"]} series={[{ ...(SERIES[0] as ChartSeries), values: [5] }]} format={percent} label="Um ponto" />);
    expect(screen.queryByRole("slider")).toBeNull();
  });
});

describe("LineChart: entrada e troca de período", () => {
  it("cada série tem o seu recorte, e a linha sai dele", () => {
    const { container } = chart();
    const clips = [...container.querySelectorAll("clipPath")];
    expect(clips).toHaveLength(SERIES.length);
    for (const key of SERIES.map((line) => line.key)) {
      const clip = clips.find((item) => item.id.endsWith(`-clip-${key}`));
      expect(clip, key).toBeDefined();
      expect(group(container, key)?.getAttribute("clip-path")).toBe(`url(#${clip?.id})`);
    }
  });

  it("a chave da série vira um id de SVG válido", () => {
    const odd: ChartSeries = { key: "S&P 500.x", label: "S&P 500", color: "var(--series-context)", area: true, values: [1, 2, 3, 4, 5] };
    const { container } = chart({ series: [odd] });
    const clip = container.querySelector("clipPath");
    expect(clip?.id).toMatch(/-clip-S_P_500_x$/);
    expect(container.querySelector("linearGradient")?.id).toMatch(/-fill-S_P_500_x$/);
    expect(container.querySelector(".chart__area")?.getAttribute("fill")).toBe(`url(#${container.querySelector("linearGradient")?.id})`);
  });

  it("trocar de período redesenha (o retângulo do recorte é outro); ligar uma série não redesenha as que estavam", () => {
    const { container, rerender } = chart();
    const rectOf = (key: string) => container.querySelector(`clipPath[id$="-clip-${key}"] rect`);
    const before = rectOf("portfolio");
    // Uma série a menos: a da carteira continua com o mesmo retângulo.
    rerender(<LineChart dates={DATES} series={SERIES.slice(0, 2)} format={percent} label="Rentabilidade" endLabels />);
    expect(rectOf("portfolio")).toBe(before);
    // Outro período: o retângulo é montado de novo.
    rerender(<LineChart dates={DATES.slice(1)} series={SERIES.slice(0, 2).map((line) => ({ ...line, values: line.values.slice(1) }))} format={percent} label="Rentabilidade" endLabels />);
    expect(rectOf("portfolio")).not.toBe(before);
    expect(rectOf("portfolio")).not.toBeNull();
  });

  it("o rótulo da ponta se posiciona por transformação, na altura do último valor", () => {
    const { container } = chart();
    const ends = [...container.querySelectorAll<HTMLElement>(".chart__end")];
    expect(ends).toHaveLength(3);
    for (const end of ends) expect(end.style.transform).toMatch(/^translateY\(calc\(-?[\d.]+px - 50%\)\)$/);
  });
});

describe("ChartTooltip", () => {
  it("escreve o título, uma linha por série com o traço dela, e vira de lado perto da borda", () => {
    const { container, rerender } = render(
      <ChartTooltip
        title="nov/2026"
        left={30}
        rows={[
          { key: "a", label: "Recebido", value: "R$ 500,00", color: "var(--series-focus)", active: true },
          { key: "b", label: "Meta", value: "R$ 450,00" },
        ]}
      />,
    );
    const tip = container.querySelector<HTMLElement>(".chart__tooltip");
    expect(tip).toHaveAttribute("aria-hidden", "true");
    expect(tip).toHaveTextContent("nov/2026RecebidoR$ 500,00MetaR$ 450,00");
    expect(tip).not.toHaveClass("is-left");
    expect(tip?.style.left).toBe("30%");
    expect(container.querySelectorAll(".chart__tooltip-row.is-active")).toHaveLength(1);
    // Só a série com cor leva o traço.
    expect(container.querySelectorAll(".legend__swatch")).toHaveLength(1);
    rerender(<ChartTooltip title="nov/2026" left={80} rows={[]} className="extra" />);
    expect(container.querySelector(".chart__tooltip")).toHaveClass("is-left", "extra");
    rerender(<ChartTooltip title="nov/2026" left={80} flip={false} rows={[]} />);
    expect(container.querySelector(".chart__tooltip")).not.toHaveClass("is-left");
  });
});
