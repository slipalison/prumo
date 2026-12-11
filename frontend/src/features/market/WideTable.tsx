import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";

/** Como a tabela está na vista: a largura do que rola (0 quando cabe) e se há mais à esquerda ou à direita. */
type View = { width: number; start: boolean; end: boolean };

const FITS: View = { width: 0, start: false, end: false };

function sameView(a: View, b: View): boolean {
  return a.width === b.width && a.start === b.start && a.end === b.end;
}

/**
 * Acompanha o bloco que rola de lado (o `.data-table` com `data-scrolls`): a
 * largura, as bordas com mais coluna fora da vista, a barra de baixo no mesmo
 * lugar e as medidas que o cabeçalho preso usa (`--wide-h`, `--head-h`).
 */
function follow(block: HTMLElement, rail: RefObject<HTMLDivElement | null>, report: (view: View) => void): () => void {
  let last = FITS;
  const edges = () => {
    const max = block.scrollWidth - block.clientWidth;
    const next: View = max > 1 ? { width: block.scrollWidth, start: block.scrollLeft > 1, end: block.scrollLeft < max - 1 } : FITS;
    if (!sameView(next, last)) {
      last = next;
      report(next);
    }
    const bar = rail.current;
    if (bar && Math.abs(bar.scrollLeft - block.scrollLeft) > 1) bar.scrollLeft = block.scrollLeft;
  };
  const measure = () => {
    const head = block.querySelector("thead");
    block.style.setProperty("--wide-h", `${block.offsetHeight}px`);
    if (head) block.style.setProperty("--head-h", `${head.offsetHeight}px`);
    edges();
  };
  measure();
  block.addEventListener("scroll", edges, { passive: true });
  const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
  observer?.observe(block);
  const table = block.querySelector("table");
  if (table) observer?.observe(table);
  // Desligada do bloco, a moldura volta ao estado da tabela que cabe.
  return () => {
    observer?.disconnect();
    block.removeEventListener("scroll", edges);
    report(FITS);
  };
}

/**
 * A tabela larga demais para a janela (o Rastreador das ações abaixo de
 * 1920 px): rola de lado com o Ativo preso, e a rolagem se mostra sem
 * esconder coluna nenhuma (recolher conta como tirar).
 *
 * - **A borda avisa**: com coluna fora da vista à direita, a borda direita
 *   esmaece o que continua; depois de rolar, o Ativo preso ganha a sombra do
 *   que ficou para trás (`data-more-start`, `data-more-end`).
 * - **A barra fica ao alcance**: uma barra de rolagem presa ao pé da janela
 *   enquanto a tabela está na tela, ligada à rolagem do bloco nos dois
 *   sentidos. A barra do próprio bloco some (seriam duas). Roda com Shift,
 *   setas com o foco na tabela e arraste no toque continuam no bloco.
 *
 * A tabela que cabe não ganha nada disso.
 */
export function WideTable({ children }: Readonly<{ children: ReactNode }>) {
  const frame = useRef<HTMLDivElement>(null);
  const rail = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>(FITS);
  // O bloco só avisa quando a vista muda de fato (`follow` compara antes): sem laço de desenhos.
  const report = useCallback((next: View) => setView(next), []);
  const bound = useRef<{ block: HTMLElement; off: () => void } | null>(null);
  // O bloco é da `DataTable` (some e volta com a tabela vazia): a cada desenho, liga ao bloco de agora.
  useLayoutEffect(() => {
    const block = frame.current?.querySelector<HTMLElement>(".data-table") ?? null;
    // A barra que acabou de aparecer começa onde o bloco está.
    const bar = rail.current;
    if (bar && block && Math.abs(bar.scrollLeft - block.scrollLeft) > 1) bar.scrollLeft = block.scrollLeft;
    if ((bound.current?.block ?? null) === block) return;
    bound.current?.off();
    bound.current = block ? { block, off: follow(block, rail, report) } : null;
  });
  useEffect(
    () => () => {
      bound.current?.off();
      bound.current = null;
    },
    [],
  );
  const scrolls = view.width > 0;
  return (
    <div ref={frame} className="wide-table" data-more-start={view.start ? "" : undefined} data-more-end={view.end ? "" : undefined}>
      {children}
      {scrolls && (
        <div
          ref={rail}
          className="wide-table__rail"
          aria-hidden="true"
          tabIndex={-1}
          onScroll={(event) => {
            const block = bound.current?.block;
            const left = event.currentTarget.scrollLeft;
            if (block && Math.abs(block.scrollLeft - left) > 1) block.scrollLeft = left;
          }}
        >
          <div className="wide-table__track" style={{ width: view.width }} />
        </div>
      )}
    </div>
  );
}
