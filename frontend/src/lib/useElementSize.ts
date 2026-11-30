import { useEffect, useRef, useState } from "react";

/**
 * O tamanho em pixels do elemento: o gráfico se desenha na escala real e o
 * texto não estica. Começa em `fallback` (e fica nele onde não há medida, como
 * no teste); depois vale o do elemento.
 */
export function useElementSize(fallback: { width: number; height: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState(fallback);
  useEffect(() => {
    const node = ref.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      const width = Math.round(entry?.contentRect.width ?? 0);
      const height = Math.round(entry?.contentRect.height ?? 0);
      if (width > 0 && height > 0) setSize({ width, height });
      else if (width > 0) setSize((current) => ({ ...current, width }));
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  return { ref, ...size };
}

/** Só a largura: o gráfico de barras desenha na largura do painel e tem altura própria. */
export function useWidth(fallback: number) {
  const { ref, width } = useElementSize({ width: fallback, height: 0 });
  return { ref, width };
}
