import { render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useLiveGlide } from "./useReorderGlide";

const ROW = 44;

/** Uma lista curta cuja ordem muda sozinha, como as altas e baixas do Início. */
function Ranking({ order }: Readonly<{ order: readonly string[] }>) {
  const list = useRef<HTMLOListElement>(null);
  useLiveGlide(list, order.join(","));
  return (
    <ol ref={list}>
      {order.map((key) => (
        <li key={key} data-key={key}>
          {key}
        </li>
      ))}
    </ol>
  );
}

const realMatchMedia = window.matchMedia.bind(window);
const animate = vi.fn();

/** A posição de cada linha é a do lugar dela na lista: o happy-dom não faz layout. */
function rowBox(this: HTMLElement): DOMRect {
  const index = this.parentElement ? [...this.parentElement.children].indexOf(this) : 0;
  return { left: 0, top: this.dataset.key === undefined ? 0 : index * ROW } as DOMRect;
}

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(rowBox);
  HTMLElement.prototype.animate = animate;
});

afterEach(() => {
  vi.restoreAllMocks();
  animate.mockReset();
  window.matchMedia = realMatchMedia;
});

const starts = () => animate.mock.calls.map(([frames]) => (frames as Keyframe[])[0]?.transform);

describe("O deslize de um ranking ao vivo", () => {
  it("quem troca de lugar parte de onde estava; quem fica parado e quem entra não deslizam", () => {
    const { rerender } = render(<Ranking order={["a", "b", "c"]} />);
    expect(animate).not.toHaveBeenCalled();
    rerender(<Ranking order={["b", "a", "c"]} />);
    expect(starts()).toEqual([`translate(0px, ${ROW}px)`, `translate(0px, -${ROW}px)`]);
    animate.mockClear();
    rerender(<Ranking order={["b", "a", "d"]} />);
    expect(animate).not.toHaveBeenCalled();
  });

  it("com menos movimento, a ordem muda sem deslize", () => {
    window.matchMedia = (query: string) => ({ ...realMatchMedia(query), matches: query.includes("prefers-reduced-motion") });
    const { rerender } = render(<Ranking order={["a", "b"]} />);
    rerender(<Ranking order={["b", "a"]} />);
    expect(animate).not.toHaveBeenCalled();
  });
});
