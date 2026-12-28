import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { DURATION, EASE_IN_OUT } from "./motion";

/*
 * O deslize das linhas quando a pessoa reordena (FLIP, docs/design.md,
 * "Ordenar tabelas e listas › Movimento"): cada linha parte de onde estava e
 * vai à posição nova em 200 ms (`DURATION.base`, família "resposta", abaixo do
 * teto de 240 ms), com `EASE_IN_OUT` (move-se dentro da tela). Só `transform`,
 * pelo WAAPI: roda no compositor.
 *
 * A posição de partida é medida no gesto (o clique, a escolha, o sentido), antes
 * de o React trocar o DOM: `captureReorder(id)` é chamado pelo `useSort`. O dado
 * na ordem nova está no DOM no mesmo quadro do clique; o deslize é só desenho.
 *
 * Sem deslize: acima de 50 linhas, com `prefers-reduced-motion`, quando a ordem
 * muda sem gesto (preço ao vivo, filtro, a primeira chegada de um valor) e
 * quando a resposta do servidor demora mais de um segundo.
 */

/** Acima disto, as linhas trocam de lugar sem deslize (muita coisa andando ao mesmo tempo). */
export const GLIDE_MAX_ROWS = 50;
const GLIDE_WINDOW_MS = 1000;

const captures = new Map<string, Set<() => void>>();

/** Mede onde cada linha das listas da ordem `id` está agora: chamado antes de a ordem mudar. */
export function captureReorder(id: string): void {
  for (const capture of captures.get(id) ?? []) capture();
}

function reducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

type Box = { x: number; y: number };

/** As linhas da lista: os filhos diretos com `data-key`. */
function rowsOf(container: HTMLElement): HTMLElement[] {
  return [...container.children].filter((child): child is HTMLElement => child instanceof HTMLElement && child.dataset.key !== undefined);
}

function measure(container: HTMLElement): Map<string, Box> {
  const frame = container.getBoundingClientRect();
  const boxes = new Map<string, Box>();
  for (const row of rowsOf(container)) {
    const own = row.getBoundingClientRect();
    boxes.set(row.dataset.key ?? "", { x: own.left - frame.left, y: own.top - frame.top });
  }
  return boxes;
}

const EASING = `cubic-bezier(${EASE_IN_OUT.join(", ")})`;

/** Cada linha parte de onde estava (`from`) e vai ao lugar novo. */
function glideFrom(container: HTMLElement, from: ReadonlyMap<string, Box>): void {
  const now = measure(container);
  for (const row of rowsOf(container)) {
    const before = from.get(row.dataset.key ?? "");
    const after = now.get(row.dataset.key ?? "");
    if (!before || !after || typeof row.animate !== "function") continue;
    const dx = before.x - after.x;
    const dy = before.y - after.y;
    if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue;
    row.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }], { duration: DURATION.base * 1000, easing: EASING });
  }
}

/**
 * Liga o deslize a uma lista: `ref` é o pai direto das linhas (o `<tbody>`, o
 * `<ul>`), e cada linha leva `data-key`. `id` é o da ordem (`SortSpec.id`; vazio
 * desliga). `token` muda quando a lista na tela muda de ordem: as chaves na
 * ordem e a ordem mostrada, por exemplo `${orderKey(sort.displayed)}#${keys}`.
 */
export function useReorderGlide(ref: RefObject<HTMLElement | null>, id: string, token: string): void {
  const first = useRef<{ at: number; boxes: Map<string, Box> } | null>(null);

  useEffect(() => {
    if (!id) return undefined;
    const capture = () => {
      const container = ref.current;
      if (!container) return;
      const rows = rowsOf(container);
      first.current = rows.length > 0 && rows.length <= GLIDE_MAX_ROWS ? { at: Date.now(), boxes: measure(container) } : null;
    };
    const set = captures.get(id) ?? new Set();
    set.add(capture);
    captures.set(id, set);
    return () => {
      set.delete(capture);
      if (set.size === 0) captures.delete(id);
    };
  }, [id, ref]);

  useLayoutEffect(() => {
    const snapshot = first.current;
    first.current = null;
    const container = ref.current;
    if (!snapshot || !container || Date.now() - snapshot.at > GLIDE_WINDOW_MS || reducedMotion()) return;
    glideFrom(container, snapshot.boxes);
  }, [token, ref]);
}

/**
 * O deslize de um ranking curto que anda com o preço ao vivo (as altas e baixas
 * do Início). É a exceção à regra "sem gesto não desliza": são até cinco linhas
 * de altura igual, e a troca de lugar é a notícia. Ninguém avisa antes de a
 * ordem mudar, então a lista guarda onde cada linha está a cada desenho e parte
 * dali. Quem está lendo ou apontando não perde o alvo: `useSteadyRanking` segura
 * a ordem.
 */
export function useLiveGlide(ref: RefObject<HTMLElement | null>, token: string): void {
  const last = useRef<Map<string, Box>>(new Map());

  useLayoutEffect(() => {
    if (ref.current && !reducedMotion()) glideFrom(ref.current, last.current);
  }, [token, ref]);

  // Depois de cada desenho, e não só da troca: a janela pode ter mudado de largura entre uma e outra.
  useEffect(() => {
    if (ref.current) last.current = measure(ref.current);
  });
}
