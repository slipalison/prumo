import { useState, type KeyboardEvent, type PointerEvent } from "react";

/**
 * O item apontado num gráfico de Carteira › Aportes, por ponteiro, toque ou
 * teclado. O desenho é só para quem vê (`aria-hidden`); quem anda pelo
 * teclado usa um controle deslizante invisível por cima dele (o do
 * `LineChart`): ← → andam, Home e End vão às pontas, Esc sai, e o leitor de
 * tela ouve o item em `aria-valuetext`. Uma parada de Tab por gráfico.
 */
export function useScrub(count: number, indexAt: (ratio: number) => number) {
  const [active, setActive] = useState<number | null>(null);
  const clamp = (index: number) => Math.min(Math.max(index, 0), Math.max(count - 1, 0));

  const point = (event: PointerEvent<HTMLElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || count === 0) return;
    setActive(clamp(indexAt(Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1))));
  };

  /** No contêiner do desenho: o ponteiro aponta; o toque mantém o balão depois de tirar o dedo. */
  const plotProps = {
    onPointerMove: point,
    onPointerDown: point,
    onPointerLeave: (event: PointerEvent<HTMLElement>) => {
      if (event.pointerType !== "touch") setActive(null);
    },
  };

  /** No `<input type="range">` (o tipo vai escrito no elemento, para o leitor de tela e para o lint). */
  const scrubProps = {
    className: "chart__scrub",
    min: 0,
    max: Math.max(count - 1, 0),
    step: 1,
    value: active ?? Math.max(count - 1, 0),
    onChange: (event: { currentTarget: HTMLInputElement }) => setActive(clamp(Number(event.currentTarget.value))),
    onFocus: () => setActive((now) => now ?? Math.max(count - 1, 0)),
    onBlur: () => setActive(null),
    onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => {
      if (event.key === "Escape") event.currentTarget.blur();
    },
  };

  return { active: active !== null && active < count ? active : null, setActive, plotProps, scrubProps };
}
