import { useCallback, useState, type KeyboardEvent } from "react";

/** O foco veio do teclado? (Onde o seletor não existe, conta como sim.) */
function byKeyboard(element: Element): boolean {
  try {
    return element.matches(":focus-visible");
  } catch {
    return true;
  }
}

/**
 * O mês (ou intervalo) apontado num gráfico de barras da Renda, por ponteiro,
 * toque ou teclado (docs/design.md, "Efeitos de gráfico › Destaque").
 *
 * O desenho é uma parada só de Tab (as setas andam entre as barras, Home e End
 * vão às pontas, Esc sai), como o controle deslizante do `LineChart`: doze
 * barras não viram doze paradas. Ao receber o foco pelo teclado, acende a mais
 * recente (a última). O balão é só para quem vê; o leitor de tela tem a tabela
 * escondida de cada gráfico.
 */
export function useBarPointer(count: number) {
  const [active, setActive] = useState<number | null>(null);
  const clamp = useCallback((index: number) => Math.min(Math.max(index, 0), count - 1), [count]);

  const onKeyDown = (event: KeyboardEvent<Element>) => {
    if (count === 0) return;
    const from = active ?? count - 1;
    let next: number | null = null;
    if (event.key === "ArrowRight" || event.key === "ArrowUp") next = active === null ? from : clamp(from + 1);
    else if (event.key === "ArrowLeft" || event.key === "ArrowDown") next = active === null ? from : clamp(from - 1);
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = count - 1;
    else if (event.key === "Escape") {
      setActive(null);
      return;
    }
    if (next === null) return;
    event.preventDefault();
    setActive(next);
  };

  /** As propriedades do contêiner do desenho: foco por teclado e a saída do ponteiro. */
  const plotProps = {
    tabIndex: 0,
    onKeyDown,
    // Só o foco por teclado acende a barra (o clique já acende pelo ponteiro).
    onFocus: (event: { currentTarget: Element }) => {
      if (count > 0 && byKeyboard(event.currentTarget)) setActive((now) => now ?? count - 1);
    },
    onBlur: () => setActive(null),
    onPointerLeave: () => setActive(null),
  };

  return { active, setActive, plotProps };
}

/** Onde o balão de uma barra se ancora: à direita dela; da metade do desenho em diante, à esquerda (vira de lado sem cobrir a barra). */
export function barAnchor(x: number, barWidth: number, width: number): { left: number; flip: boolean } {
  const flip = (x + barWidth / 2) / width > 0.6;
  return { left: ((flip ? x : x + barWidth) / width) * 100, flip };
}
