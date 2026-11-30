import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { formatPercent, formatSignedPoints } from "../lib/format";
import { createMoney } from "../lib/money";
import { Delta } from "./Delta";

const pct = (v: number) => formatPercent(v, 2);

describe("Delta: número com comparação e direção", () => {
  it("diz quanto, para que lado e contra o quê; a seta é só desenho", () => {
    const { container } = render(<Delta value={-0.65} format={pct} reference="do CDI" note="(96% do CDI)" />);
    const delta = container.querySelector(".delta") as HTMLElement;
    expect(delta).toHaveTextContent("▼0,65% abaixo do CDI (96% do CDI)");
    expect(delta).toHaveClass("delta--bad");
    expect(delta.querySelector(".delta__arrow")).toHaveAttribute("aria-hidden", "true");
  });

  it("o tom segue o lado bom: subir é bom por padrão; para custo, descer é bom", () => {
    render(
      <>
        <Delta value={1.2} format={pct} reference="do CDI" />
        <Delta value={1.2} format={pct} reference="de outubro" better="down" />
      </>,
    );
    expect(screen.getByText(/acima do CDI/)).toHaveClass("delta--good");
    expect(screen.getByText(/acima de outubro/)).toHaveClass("delta--bad");
  });

  it("distância da meta não tem lado: o tom é neutro e o texto diz tudo", () => {
    render(<Delta value={34.8} format={(v) => formatSignedPoints(v).replace("+", "")} reference="da meta" better="none" />);
    expect(screen.getByText(/34,8 p\.p\. acima da meta/)).toHaveClass("delta--neutral");
  });

  it("sem diferença, a frase de igual; sem como comparar, nada ou o texto do que falta", () => {
    const { container, rerender } = render(<Delta value={0.001} format={pct} reference="do CDI" />);
    expect(container).toHaveTextContent("no mesmo nível do CDI");
    expect(container.querySelector(".delta__arrow")).toBeNull();
    rerender(<Delta value={0} format={pct} reference="do CDI" equal="igual ao CDI" />);
    expect(container).toHaveTextContent("igual ao CDI");
    rerender(<Delta value={null} format={pct} reference="do CDI" />);
    expect(container).toBeEmptyDOMElement();
    rerender(<Delta value={null} format={pct} reference="do CDI" missing="CDI ainda sem dado" />);
    expect(container).toHaveTextContent("CDI ainda sem dado");
  });

  it("com o olho fechado (valor em reais), só a máscara: sem seta, sem sentido e sem cor", () => {
    const money = createMoney(true);
    const { container } = render(<Delta value={-120} format={money.brl} reference="de outubro" hidden />);
    const delta = container.querySelector(".delta") as HTMLElement;
    expect(delta).toHaveTextContent(/^R\$ ••••$/);
    expect(delta).toHaveClass("delta--neutral");
    expect(delta.querySelector(".delta__arrow")).toBeNull();
  });
});
