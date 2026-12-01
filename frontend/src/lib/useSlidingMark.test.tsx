import { render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NavBar } from "../components/NavBar";
import { useMediaQuery } from "./useMediaQuery";
import { useSlidingMark } from "./useSlidingMark";

vi.mock("../app/portfolioScope", () => ({
  usePortfolioScope: () => ({ portfolios: [], selection: null, select: () => undefined }),
}));

/** Uma lista de três itens, com a marca no de agora; cada item mede 100 px de largura, um ao lado do outro. */
function Tabs({ current, group = "" }: Readonly<{ current: number; group?: string }>) {
  const mark = useSlidingMark(String(current), group);
  return (
    <ul>
      {[0, 1, 2].map((index) => (
        <li key={index} data-index={index}>
          {index === current && <span ref={mark} className="mark" data-index={index} />}
        </li>
      ))}
    </ul>
  );
}

function box(left: number, width: number): DOMRect {
  return { left, top: 0, width, height: 2, right: left + width, bottom: 2, x: left, y: 0, toJSON: () => ({}) };
}

function stubLayout() {
  const animate = vi.fn<(frames: Keyframe[], options: KeyframeAnimationOptions) => void>();
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this.tagName === "UL") return box(0, 300);
    const index = Number(this.dataset.index ?? 0);
    return box(index * 100, 80 + index * 10);
  });
  Object.defineProperty(HTMLElement.prototype, "animate", { configurable: true, writable: true, value: animate });
  return animate;
}

function stubReducedMotion(reduce: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: reduce && query.includes("reduced-motion"),
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  delete (HTMLElement.prototype as { animate?: unknown }).animate;
});

describe("useSlidingMark", () => {
  it("a marca nova parte do lugar e do tamanho da antiga (FLIP, só transform)", () => {
    const animate = stubLayout();
    stubReducedMotion(false);
    const { rerender } = render(<Tabs current={0} />);
    expect(animate).not.toHaveBeenCalled();
    rerender(<Tabs current={2} />);
    expect(animate).toHaveBeenCalledTimes(1);
    expect(animate).toHaveBeenCalledWith([{ transform: "translate(-200px, 0px) scale(0.8, 1)" }, { transform: "none" }], expect.objectContaining({ duration: 280 }));
  });

  it("com menos movimento, salta", () => {
    const animate = stubLayout();
    stubReducedMotion(true);
    const { rerender } = render(<Tabs current={0} />);
    rerender(<Tabs current={1} />);
    expect(animate).not.toHaveBeenCalled();
  });

  it("trocar de grupo (outra área) não desliza", () => {
    const animate = stubLayout();
    stubReducedMotion(false);
    const { rerender } = render(<Tabs current={0} group="planejar" />);
    rerender(<Tabs current={1} group="mercado" />);
    expect(animate).not.toHaveBeenCalled();
  });
});

describe("useMediaQuery", () => {
  function Probe({ query }: Readonly<{ query: string }>) {
    return <output>{useMediaQuery(query, true) ? "sim" : "não"}</output>;
  }

  it("sem matchMedia vale o padrão; com ele, a resposta da janela", () => {
    const { container, unmount } = render(<Probe query="(min-width: 960px)" />);
    expect(container.textContent).toBe("sim");
    unmount();
    stubReducedMotion(false);
    expect(render(<Probe query="(min-width: 960px)" />).container.textContent).toBe("não");
  });
});

describe("NavBar: em qual item mora a placa", () => {
  it("no trilho, na área de agora, com o fio", () => {
    const { container } = render(<NavBar area="mercado" />);
    const plate = container.querySelector(".nav__indicator");
    expect(plate?.closest("a")?.textContent).toBe("Mercado");
    expect(plate).not.toHaveClass("nav__indicator--beyond");
  });

  it("no celular, numa área fora da barra, em “Tudo”, sem o fio e sem aria-current", () => {
    stubReducedMotion(false);
    const { container } = render(<NavBar area="mercado" />);
    const plate = container.querySelector(".nav__indicator");
    const all = plate?.closest("a");
    expect(all?.textContent).toBe("Tudo");
    expect(all).toHaveClass("is-marked");
    expect(all).not.toHaveAttribute("aria-current");
    expect(plate).toHaveClass("nav__indicator--beyond");
  });
});
