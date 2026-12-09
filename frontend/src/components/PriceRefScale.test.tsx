import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { placeLabels, scaleMax } from "../lib/refScale";
import { DividendWindows } from "../features/market/DividendWindows";
import { PriceRefScale } from "./PriceRefScale";

const marks = [
  { id: "bazin", label: "Bazin", value: 35.53, text: "R$ 35,53" },
  { id: "graham", label: "Graham", value: 44.73, text: "R$ 44,73" },
];

describe("a geometria da régua", () => {
  it("a escala parte do zero e fecha num número redondo acima de tudo", () => {
    expect(scaleMax(42, [35.53, 44.73])).toBe(50);
    expect(scaleMax(null, [109.82, 103.53])).toBe(125);
    // A referência da ponta não encosta no fim do trilho.
    expect(scaleMax(54, [99.33])).toBeGreaterThan(99.33 * 1.04);
  });

  it("rótulos que se encostam sobem para a segunda faixa; os que cabem ficam na primeira", () => {
    const apart = placeLabels(400, [
      { id: "a", x: 80, width: 90 },
      { id: "b", x: 300, width: 90 },
    ]);
    expect(apart.lanes).toBe(1);
    const close = placeLabels(400, [
      { id: "a", x: 345, width: 110 },
      { id: "b", x: 366, width: 90 },
    ]);
    expect(close.lanes).toBe(2);
    expect(close.left.b?.lane).toBe(1);
    // Preso dentro da largura: o da ponta não vaza.
    expect((close.left.b?.left ?? 0) + 90).toBeLessThanOrEqual(400);
  });
});

describe("PriceRefScale", () => {
  it("desenha a barra até o preço, um traço por referência e o resumo para o leitor de tela", () => {
    const { container } = render(<PriceRefScale price={42} priceText="R$ 42,00" marks={marks} ariaLabel="Hoje R$ 42,00: resumo" />);
    expect(screen.getByRole("img", { name: "Hoje R$ 42,00: resumo" })).toBeInTheDocument();
    const fill = container.querySelector<HTMLElement>(".price-ref-scale__fill");
    expect(fill?.style.width).toBe("84%");
    const markers = [...container.querySelectorAll<HTMLElement>(".price-ref-scale__marker")].map((marker) => marker.style.left);
    expect(markers).toEqual(["71.06%", "89.46%"]);
    expect(container.textContent).toContain("Hoje R$ 42,00");
    expect(container.textContent).toContain("Bazin R$ 35,53");
  });

  it("sem preço de hoje: sem barra e sem Hoje, com a frase no lugar; os traços ficam", () => {
    const { container } = render(
      <PriceRefScale price={null} priceText="" marks={marks} ariaLabel="sem preço" noPriceText="Sem preço de hoje para comparar" />,
    );
    expect(container.querySelector(".price-ref-scale__fill")).toBeNull();
    expect(container.textContent).not.toContain("Hoje");
    expect(container.textContent).toContain("Sem preço de hoje para comparar");
    expect(container.querySelectorAll(".price-ref-scale__marker")).toHaveLength(2);
  });

  it("o ponteiro sobre um traço avisa quem está apontado; os outros apagam pelo atributo", () => {
    const onPoint = vi.fn();
    const { container, rerender } = render(<PriceRefScale price={42} priceText="R$ 42,00" marks={marks} ariaLabel="x" onPoint={onPoint} />);
    const marker = container.querySelector<HTMLElement>('.price-ref-scale__marker[data-ref="graham"]');
    marker?.dispatchEvent(new PointerEvent("pointerover", { bubbles: true }));
    expect(onPoint).toHaveBeenCalledWith("graham");
    rerender(<PriceRefScale price={42} priceText="R$ 42,00" marks={marks} ariaLabel="x" pointed="graham" onPoint={onPoint} />);
    expect(container.querySelector(".price-ref-scale")).toHaveAttribute("data-pointing");
    expect(container.querySelector('.price-ref-scale__marker[data-ref="graham"]')).toHaveAttribute("data-pointed");
    expect(container.querySelector('.price-ref-scale__marker[data-ref="bazin"]')).not.toHaveAttribute("data-pointed");
  });
});

describe("as cinco janelas do Bazin", () => {
  const amount = (value: number) => value.toLocaleString("pt-BR", { minimumFractionDigits: 2 });
  const windows = [
    { from: "2025-12-31", to: "2026-12-31", amount: 2.4 },
    { from: "2024-12-31", to: "2025-12-31", amount: 0 },
    { from: "2023-12-31", to: "2024-12-31", amount: 2.1 },
    { from: "2022-12-31", to: "2023-12-31", amount: null },
    { from: "2021-12-31", to: "2022-12-31", amount: null },
  ];

  it("da mais velha para a mais nova, com o nome curto, a unidade na legenda e a média rotulada", () => {
    const { container } = render(<DividendWindows windows={windows} average={1.5} unit="R$" amount={amount} hidden={false} />);
    const axis = [...container.querySelectorAll(".div-bars__axis span")].map((span) => span.textContent);
    expect(axis).toEqual(["dez/22", "dez/23", "dez/24", "dez/25", "dez/26"]);
    expect(container.textContent).toContain("Cada barra: 12 meses até o mês indicado, em R$ por ação.");
    expect(container.querySelector(".div-bars__avg-label")?.textContent).toBe("média R$ 1,50");
    expect(screen.getByRole("img", { name: /12 meses até dez\/2026: R\$ 2,40.*média R\$ 1,50\.$/ })).toBeInTheDocument();
  });

  it("zero é um valor (toco sólido); sem histórico é outra coisa (toco tracejado e a frase)", () => {
    const { container } = render(<DividendWindows windows={windows} average={1.5} unit="R$" amount={amount} hidden={false} />);
    const bars = [...container.querySelectorAll<HTMLElement>(".div-bars__bar")];
    expect(bars.filter((bar) => bar.dataset.empty !== undefined)).toHaveLength(2);
    expect(bars.filter((bar) => bar.dataset.zero !== undefined)).toHaveLength(1);
    expect(container.querySelectorAll(".div-bars__value--none")).toHaveLength(2);
    expect(container.textContent).toContain("0,00");
  });

  it("com o olho fechado, os valores viram a máscara e a forma fica", () => {
    const { container } = render(<DividendWindows windows={windows} average={1.5} unit="R$" amount={amount} hidden />);
    expect(container.textContent).not.toContain("2,40");
    expect(container.textContent).toContain("••••");
    expect(container.querySelectorAll(".div-bars__bar")).toHaveLength(5);
  });
});
