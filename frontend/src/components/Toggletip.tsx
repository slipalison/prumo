import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { cx } from "../lib/cx";
import { DURATION, EASE_IN } from "../lib/motion";
import { EDGE, oppositeSide, placeBubble, type ToggletipAlign, type ToggletipPlacement } from "../lib/placeBubble";

export type { ToggletipAlign, ToggletipPlacement };

/**
 * O balão vai para a camada de topo do navegador (`popover`) quando ela existe:
 * ali nenhum `overflow` de tabela, painel ou folha o corta, e o `backdrop-filter`
 * do vidro não prende a posição. Sem a camada de topo (navegador antigo, jsdom),
 * o balão fica no fluxo, posicionado em CSS, como antes.
 */
function hasTopLayer() {
  return typeof HTMLElement !== "undefined" && typeof HTMLElement.prototype.showPopover === "function";
}

function prefersReducedMotion() {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * A saída do balão: o balão de verdade fecha e esvazia na hora (a região de
 * status some do DOM, como o leitor de tela espera), e uma cópia muda, fora da
 * árvore de acessibilidade, some no lugar dele em 90 ms. Quem pede menos
 * movimento não ganha a cópia.
 */
function fadeOut(content: DocumentFragment, className: string, box: { left: number; top: number; width: number }, rise: number) {
  if (prefersReducedMotion() || typeof document.body.animate !== "function") return;
  const ghost = document.createElement("div");
  ghost.className = `${className} toggletip__ghost`;
  ghost.setAttribute("aria-hidden", "true");
  ghost.style.left = `${box.left}px`;
  ghost.style.top = `${box.top}px`;
  ghost.style.width = `${box.width}px`;
  ghost.append(content);
  document.body.append(ghost);
  const leaving = ghost.animate([{ opacity: 1 }, { opacity: 0, translate: `0 ${rise}px` }], {
    duration: DURATION.instant * 1000,
    easing: `cubic-bezier(${EASE_IN.join(", ")})`,
    fill: "forwards",
  });
  const remove = () => ghost.remove();
  leaving.onfinish = remove;
  leaving.oncancel = remove;
}

/** Quanto deslocar o balão no fluxo para ele não passar da borda da janela (0 se já cabe). */
function edgeShift(rect: DOMRect, viewportWidth: number): number {
  if (rect.left < EDGE) return EDGE - rect.left;
  if (rect.right > viewportWidth - EDGE) return viewportWidth - EDGE - rect.right;
  return 0;
}

type ToggletipProps = {
  /**
   * O nome acessível do gatilho: o que ele é, já com o veredito (não só a cor).
   * Sem ele, o nome é o texto do próprio gatilho (o termo do glossário, `Term`).
   */
  label?: string;
  /** A explicação que abre. */
  content: ReactNode;
  /** O que aparece no gatilho (um chip, um ícone). */
  children: ReactNode;
  className?: string;
  /** De que lado abre; vira para o outro se não couber na janela. */
  placement?: ToggletipPlacement;
  align?: ToggletipAlign;
};

/**
 * Explicação curta que abre no toque ou clique (iPad e celular), no foco do
 * teclado e ao passar o mouse; fecha com Esc, ao sair do foco ou tocando fora.
 * Aberta por toque/clique, fica aberta ao tirar o mouse. O texto entra numa
 * região de status (`<output>`, papel `status`), que o leitor de tela lê quando
 * abre (o padrão "toggletip"), e some do DOM quando fecha.
 *
 * O balão fica no DOM junto do gatilho (a ordem de leitura é a da tela) e,
 * aberto, se desloca para não passar da borda da janela; sem espaço em cima,
 * abre embaixo. Quando usar: docs/layout.md, "Tooltip, recolher ou folha".
 */
export function Toggletip({ label, content, children, className, placement = "top", align = "center" }: Readonly<ToggletipProps>) {
  const [open, setOpen] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [fit, setFit] = useState<{ shift: number; flipped: boolean }>({ shift: 0, flipped: false });
  const [topLayer] = useState(hasTopLayer);
  const root = useRef<HTMLSpanElement>(null);
  const bubble = useRef<HTMLOutputElement>(null);
  const bubbleId = useId();

  useEffect(() => {
    if (!open) return;
    const close = () => {
      setOpen(false);
      setPinned(false);
    };
    const away = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) close();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", escape);
    };
  }, [open]);

  // Aberto, mede o balão e o empurra para dentro da janela. Na camada de topo
  // posiciona-se por inteiro (e de novo a cada rolagem); no fluxo, só desloca.
  useLayoutEffect(() => {
    const element = bubble.current;
    if (!open || !element) {
      // Fechado e já no lugar: devolve o mesmo objeto, e o React não desenha de
      // novo (numa tabela de 50 linhas com três balões cada, são 150 renders a menos).
      setFit((previous) => (previous.shift === 0 && !previous.flipped ? previous : { shift: 0, flipped: false }));
      return;
    }
    if (topLayer) {
      // O que a saída precisa: o gatilho, a última posição e uma cópia do conteúdo.
      const trigger = root.current;
      let last = { left: 0, top: 0, width: 0, below: false };
      const place = () => {
        const triggerBox = root.current?.getBoundingClientRect();
        if (!triggerBox) return;
        const anchorBox = (root.current?.offsetParent ?? root.current)?.getBoundingClientRect() ?? triggerBox;
        // Mede o balão já na camada de topo, na largura natural (ou na do bloco, no `stretch`).
        element.style.width = align === "stretch" ? `${anchorBox.width}px` : "";
        const at = placeBubble(triggerBox, anchorBox, element.getBoundingClientRect(), align, placement, {
          width: document.documentElement.clientWidth,
          height: document.documentElement.clientHeight,
        });
        element.style.left = `${Math.round(at.left)}px`;
        element.style.top = `${Math.round(at.top)}px`;
        last = { left: Math.round(at.left), top: Math.round(at.top), width: element.getBoundingClientRect().width, below: at.top > triggerBox.top };
        setFit((previous) => (previous.flipped === at.flipped ? previous : { shift: 0, flipped: at.flipped }));
      };
      element.showPopover();
      place();
      const snapshot = document.createDocumentFragment();
      element.childNodes.forEach((node) => snapshot.append(node.cloneNode(true)));
      window.addEventListener("resize", place);
      window.addEventListener("scroll", place, true);
      return () => {
        window.removeEventListener("resize", place);
        window.removeEventListener("scroll", place, true);
        // Fechou com o gatilho ainda na tela (não foi a tela que saiu): a cópia some no lugar.
        if (trigger?.isConnected && last.width > 0) fadeOut(snapshot, element.className, last, last.below ? -2 : 2);
        try {
          element.hidePopover();
        } catch {
          // Já fechado: o navegador esconde o popover sozinho ao tirá-lo do DOM.
        }
        element.style.left = "";
        element.style.top = "";
        element.style.width = "";
      };
    }
    const rect = element.getBoundingClientRect();
    if (rect.width === 0) return;
    const width = document.documentElement.clientWidth;
    const shift = edgeShift(rect, width);
    const flipped =
      placement === "top" ? rect.top < EDGE : rect.bottom > document.documentElement.clientHeight - EDGE;
    setFit({ shift: Math.round(shift), flipped });
  }, [open, placement, align, topLayer]);

  const side = fit.flipped ? oppositeSide(placement) : placement;

  return (
    <span
      ref={root}
      className="toggletip"
      data-placement={side}
      data-align={align}
      onMouseEnter={() => setOpen(true)}
      onMouseLeave={() => {
        if (!pinned) setOpen(false);
      }}
    >
      <button
        type="button"
        className={cx("toggletip__trigger", className)}
        aria-label={label}
        aria-expanded={open}
        aria-controls={bubbleId}
        onClick={() => {
          const next = !(open && pinned);
          setOpen(next);
          setPinned(next);
        }}
        onFocus={() => setOpen(true)}
        onBlur={(event) => {
          if (!root.current?.contains(event.relatedTarget)) {
            setOpen(false);
            setPinned(false);
          }
        }}
      >
        {children}
      </button>
      <output
        ref={bubble}
        id={bubbleId}
        className="toggletip__bubble"
        popover={topLayer ? "manual" : undefined}
        style={fit.shift === 0 ? undefined : ({ "--tip-shift": `${fit.shift}px` } as CSSProperties)}
      >
        {open ? content : null}
      </output>
    </span>
  );
}
