import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { staggerIndex } from "../lib/motion";
import { Donut } from "./Donut";
import { Panel } from "./Layout";
import { Reveal, ViewSwap } from "./Reveal";
import { Segmented } from "./Segmented";
import { ChartSkeleton, RowsSkeleton, ScreenSkeleton, Skeleton } from "./Skeleton";
import { Sparkline } from "./chart/Sparkline";

/*
 * As primitivas de movimento da interface (docs/design.md, "Movimento"). O
 * que se testa é o contrato que o CSS lê — a classe, a posição na cascata, o
 * atributo que recomeça a animação — e que o conteúdo já está no DOM sem
 * esperar tempo nenhum.
 */

describe("Reveal", () => {
  it("marca o bloco para entrar e diz a posição na cascata", () => {
    render(
      <Reveal as="li" index={3} className="row" style={{ color: "red" }} data-testid="row">
        conteúdo
      </Reveal>,
    );
    const row = screen.getByTestId("row");
    expect(row.tagName).toBe("LI");
    expect(row).toHaveClass("m-enter", "row");
    expect(row.style.getPropertyValue("--i")).toBe("3");
    expect(row.style.color).toBe("red");
    // O conteúdo está lá no primeiro quadro: nada espera a animação.
    expect(row).toHaveTextContent("conteúdo");
  });

  it("sem posição, entra sem atraso", () => {
    render(<Reveal data-testid="block">x</Reveal>);
    expect(screen.getByTestId("block").tagName).toBe("DIV");
    expect(screen.getByTestId("block").style.getPropertyValue("--i")).toBe("0");
    expect(staggerIndex(7)).toEqual({ "--i": 7 });
  });
});

describe("ViewSwap", () => {
  it("monta o conteúdo de novo quando a visão muda, para ele entrar com transição", () => {
    const { container, rerender } = render(
      <ViewSwap view="bars" className="extra">
        <span>barras</span>
      </ViewSwap>,
    );
    const first = container.querySelector(".m-view");
    expect(first).toHaveClass("extra");
    expect(first).toHaveAttribute("data-view", "bars");
    rerender(
      <ViewSwap view="bars">
        <span>barras de novo</span>
      </ViewSwap>,
    );
    expect(container.querySelector(".m-view")).toBe(first);
    rerender(
      <ViewSwap view="donut">
        <span>rosca</span>
      </ViewSwap>,
    );
    expect(container.querySelector(".m-view")).not.toBe(first);
    expect(container.querySelector(".m-view")).toHaveTextContent("rosca");
  });
});

type View = "bars" | "donut";

function SwitchingPanel() {
  const [view, setView] = useState<View>("bars");
  return (
    <Panel
      title="Quem pagou"
      actions={
        <Segmented<View>
          label="Visão"
          options={[
            { id: "bars", label: "Barras" },
            { id: "donut", label: "Rosca" },
          ]}
          value={view}
          onChange={setView}
        />
      }
    >
      <input aria-label="Filtro" defaultValue="" />
      <p>{view === "bars" ? "as barras" : "a rosca"}</p>
    </Panel>
  );
}

describe("troca de visão no painel", () => {
  it("o corpo do painel reentra a cada troca do segmentado, sem remontar o conteúdo", async () => {
    const user = userEvent.setup();
    const { container } = render(<SwitchingPanel />);
    const body = container.querySelector(".panel__body");
    // Na montagem não há troca: o corpo não leva o atributo.
    expect(body).not.toHaveAttribute("data-swap");
    await user.type(screen.getByRole("textbox", { name: "Filtro" }), "abc");
    await user.click(screen.getByRole("button", { name: "Rosca" }));
    expect(screen.getByText("a rosca")).toBeInTheDocument();
    expect(body).toHaveAttribute("data-swap", "a");
    await user.click(screen.getByRole("button", { name: "Barras" }));
    expect(body).toHaveAttribute("data-swap", "b");
    await user.click(screen.getByRole("button", { name: "Rosca" }));
    expect(body).toHaveAttribute("data-swap", "a");
    // O mesmo corpo e o mesmo campo: o que a pessoa digitou continua lá.
    expect(container.querySelector(".panel__body")).toBe(body);
    expect(screen.getByRole("textbox", { name: "Filtro" })).toHaveValue("abc");
  });

  it("clicar na opção já escolhida não dispara a transição", async () => {
    const user = userEvent.setup();
    const { container } = render(<SwitchingPanel />);
    await user.click(screen.getByRole("button", { name: "Barras" }));
    expect(container.querySelector(".panel__body")).not.toHaveAttribute("data-swap");
  });

  it("fora de um painel, o segmentado só troca a escolha", async () => {
    const user = userEvent.setup();
    function Lone() {
      const [view, setView] = useState<View>("bars");
      return (
        <Segmented<View>
          label="Visão"
          options={[
            { id: "bars", label: "Barras" },
            { id: "donut", label: "Rosca" },
          ]}
          value={view}
          onChange={setView}
        />
      );
    }
    render(<Lone />);
    await user.click(screen.getByRole("button", { name: "Rosca" }));
    expect(screen.getByRole("button", { name: "Rosca" })).toHaveAttribute("aria-pressed", "true");
  });
});

describe("esqueletos", () => {
  it("o bloco guarda a altura e o raio do que vem e fica fora do leitor de tela", () => {
    const { container } = render(<Skeleton height={40} width="50%" radius={12} />);
    const block = container.querySelector<HTMLElement>(".skeleton");
    expect(block).toHaveAttribute("aria-hidden", "true");
    expect(block?.style.height).toBe("40px");
    expect(block?.style.width).toBe("50%");
    expect(block?.style.borderRadius).toBe("12px");
  });

  it("o esqueleto de gráfico tem a altura do desenho, nome para o leitor de tela e barras em cascata", () => {
    const { container } = render(<ChartSkeleton height={260} label="Carregando a rentabilidade" />);
    const chart = screen.getByRole("status", { name: "Carregando a rentabilidade" });
    expect(chart.style.height).toBe("260px");
    const bars = [...container.querySelectorAll<HTMLElement>(".chart-skeleton__bar")];
    expect(bars).toHaveLength(12);
    expect(bars.map((bar) => bar.style.getPropertyValue("--i"))).toEqual(bars.map((_, index) => String(index)));
    expect(bars.every((bar) => bar.getAttribute("aria-hidden") === "true")).toBe(true);
  });

  it("os padrões: gráfico de 220 px, lista de cinco linhas, e a tela inteira", () => {
    const { container } = render(
      <>
        <ChartSkeleton />
        <RowsSkeleton />
        <ScreenSkeleton />
      </>,
    );
    expect(screen.getByRole("status", { name: "Carregando o gráfico" }).style.height).toBe("220px");
    expect(screen.getByRole("status", { name: "Carregando a lista" })).toBeInTheDocument();
    expect(screen.getByRole("status", { name: "Carregando" })).toBeInTheDocument();
    expect(container.querySelectorAll(".rows-skeleton__row")).toHaveLength(5);
  });

  it("a lista guarda quantas linhas se pedir", () => {
    const { container } = render(<RowsSkeleton rows={3} label="Carregando os proventos" />);
    expect(screen.getByRole("status", { name: "Carregando os proventos" })).toBeInTheDocument();
    expect(container.querySelectorAll(".rows-skeleton__row")).toHaveLength(3);
  });
});

describe("efeitos da rosca e do traço pequeno", () => {
  const SEGMENTS = [
    { key: "a", value: 60, color: "red", label: "A" },
    { key: "b", value: 40, color: "blue", label: "B" },
  ];

  it("a rosca entra por uma máscara que varre, e as fatias são marcas que respondem ao ponteiro", () => {
    const { container } = render(<Donut label="Por classe" segments={SEGMENTS} thickness={20} />);
    const mask = container.querySelector("mask");
    expect(mask).not.toBeNull();
    const marks = container.querySelector(".chart-marks");
    expect(marks?.getAttribute("mask")).toBe(`url(#${mask?.id})`);
    expect(container.querySelectorAll(".donut__arc.chart-mark")).toHaveLength(2);
    // A espessura vai para o CSS, que engrossa a fatia apontada.
    expect(container.querySelector<HTMLElement>(".donut")?.style.getPropertyValue("--donut-thickness")).toBe("20px");
    expect(container.querySelector(".donut__arc.is-active")).toBeNull();
  });

  it("quem está ao lado da rosca aponta uma fatia por `active`", () => {
    const { container, rerender } = render(<Donut label="Por classe" segments={SEGMENTS} active="b" />);
    expect(container.querySelector('[data-segment="b"]')).toHaveClass("is-active");
    expect(container.querySelector('[data-segment="a"]')).not.toHaveClass("is-active");
    rerender(<Donut label="Por classe" segments={SEGMENTS} active={null} />);
    expect(container.querySelector(".donut__arc.is-active")).toBeNull();
  });

  it("o traço pequeno entra desenhando", () => {
    const { container } = render(<Sparkline values={[1, 2, 3]} />);
    expect(container.querySelector("svg")).toHaveClass("sparkline", "chart-draw");
  });
});
