import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { sparklineSegments } from "../../lib/sparkline";
import { Sparkline } from "./Sparkline";

describe("Sparkline: o traço pequeno da série", () => {
  it("cinza na linha, a ponta em dourado, e nada para o leitor de tela", () => {
    const { container } = render(<Sparkline values={[1, 3, 2, 5]} />);
    const svg = container.querySelector("svg") as SVGElement;
    expect(svg).toHaveAttribute("aria-hidden", "true");
    expect(container.querySelector("polyline")).toHaveAttribute("stroke", "var(--series-context)");
    expect(container.querySelector("circle")).toHaveAttribute("fill", "var(--series-focus)");
  });

  it("o maior valor fica no alto e o menor embaixo; a ponta é o último ponto", () => {
    const [segment] = sparklineSegments([1, 5, 3]);
    expect(segment).toHaveLength(3);
    const [a, b, c] = (segment ?? []).map((p) => ({ x: p.x, y: p.y }));
    expect(b?.y ?? Infinity).toBeLessThan(c?.y ?? -Infinity);
    expect(c?.y ?? Infinity).toBeLessThan(a?.y ?? -Infinity);
    expect(c?.x ?? -Infinity).toBeGreaterThan(b?.x ?? Infinity);
  });

  it("mês sem dado quebra a linha em dois trechos, sem inventar o ponto", () => {
    const segments = sparklineSegments([1, 2, null, 4, 5]);
    expect(segments).toHaveLength(2);
    expect(segments[0]).toHaveLength(2);
    expect(segments[1]).toHaveLength(2);
  });

  it("série sem variação corre no meio; com a base, a escala a contém", () => {
    const flat = sparklineSegments([4, 4, 4])[0] as Array<{ y: number }>;
    expect(new Set(flat.map((p) => p.y)).size).toBe(1);
    // Sem a base, a série de quedas ocuparia a altura toda; com o zero, ela fica abaixo dele.
    const free = sparklineSegments([-2, -1, -3])[0] as Array<{ y: number }>;
    const based = sparklineSegments([-2, -1, -3], 0)[0] as Array<{ y: number }>;
    expect(Math.min(...free.map((p) => p.y))).toBeLessThan(Math.min(...based.map((p) => p.y)));
  });

  it("com menos de dois pontos não há traço (só o espaço reservado)", () => {
    expect(sparklineSegments([3])).toEqual([]);
    expect(sparklineSegments([null, 2, null])).toEqual([]);
    const { container } = render(<Sparkline values={[]} />);
    expect(container.querySelector("svg")).toBeNull();
    expect(container.querySelector(".sparkline--empty")).not.toBeNull();
  });
});
