/*
 * Os tokens de movimento do app, num lugar só (docs/design.md, "Movimento").
 * O CSS tem os mesmos números em `styles/tokens.css` (`--dur-*`, `--ease-*`,
 * `--stagger`, `--chart-dur-*`); um teste confere que os dois lados não se
 * separam.
 *
 * Duas famílias, com tetos diferentes:
 *
 * - **Resposta** (`DURATION`, `SPRING`): o que acontece porque a pessoa agiu —
 *   pressionar, abrir uma folha, trocar de tela ou de visão. Nada passa de
 *   ~300 ms.
 * - **Entrada de gráfico** (`CHART`): a linha que se desenha, a barra que
 *   cresce do zero, a rosca que varre. É o momento expressivo da tela e dura
 *   até ~0,5 s (0,6 s com a cascata), em curva que desacelera: a maior parte
 *   do desenho já está posta na primeira metade. O dado em si (número, tabela,
 *   resumo do leitor de tela) está na tela desde o primeiro quadro.
 *
 * Ficam de fora só o que é ambiente ou identidade — o fundo que deriva, o
 * prumo que balança enquanto calcula, o brilho do esqueleto, o pulso do "Ao
 * vivo" e o lampejo do preço (que diz o sentido por 1,6 s).
 *
 * Quem pede menos movimento no sistema recebe menos: `MotionConfig
 * reducedMotion="user"` (Providers) segura transformações, a regra global de
 * `base.css` zera animação e transição do CSS, e `useEntrance`
 * (`lib/useEntrance.ts`) faz nascer no estado final o que o `motion` anima por
 * atributo (largura, traço, recorte), que o `MotionConfig` não cobre.
 */

import type { CSSProperties } from "react";

/** Durações de resposta, em segundos (a unidade do `motion`). */
export const DURATION = {
  /** Toque e pressão: a resposta tem de parecer instantânea. */
  instant: 0.09,
  /** Hover, cor, toggletip, troca de aba, destaque no gráfico. */
  fast: 0.14,
  /** Entrada e saída de tela, folha, cartão e visão. */
  base: 0.2,
  /** Valor que muda de lugar: barras, roscas e linhas até o número novo. */
  slow: 0.28,
} as const;

/** Saída rápida e pouso suave: a curva padrão de tudo que entra. */
export const EASE_OUT = [0.22, 1, 0.36, 1] as const;
/** Para o que sai de cena: acelera e some. */
export const EASE_IN = [0.4, 0, 1, 1] as const;
/** Para o que se move dentro da tela, de um lugar a outro. */
export const EASE_IN_OUT = [0.65, 0, 0.35, 1] as const;

/**
 * Molas. Todas quase criticamente amortecidas (sem quicar à toa) e assentando
 * em até ~0,35 s; a de valor é a mais lenta, porque o olho acompanha o número.
 */
export const SPRING = {
  /** Botões de alternância, indicador da navegação, nota que vira. */
  snappy: { type: "spring", stiffness: 520, damping: 40 },
  /** Folhas, avisos, cartões que entram. */
  enter: { type: "spring", stiffness: 420, damping: 36 },
  /** Barras, roscas, contadores e marcas de gráfico até o valor novo. */
  value: { type: "spring", stiffness: 190, damping: 27 },
  /** O botão principal que puxa na direção do cursor (`useSpring`, sem `type`). */
  magnet: { stiffness: 320, damping: 24 },
} as const;

/** Intervalo entre itens de uma lista que entra em cascata. */
export const STAGGER = 0.03;
/** Quantos itens esperam na cascata: do nono em diante entram juntos (240 ms no total). */
export const STAGGER_MAX = 8;

/** O atraso do item `index` de uma cascata, com teto; `base` soma um atraso anterior. */
export function staggerDelay(index: number, base = 0): number {
  return base + Math.min(Math.max(index, 0), STAGGER_MAX) * STAGGER;
}

/**
 * A posição na cascata para as entradas em CSS (`.m-enter`, `.chart-grow-*`,
 * `.chart-pop`, `.chart-fade`): vai no `style` do elemento e o CSS a lê em
 * `--i`, com o mesmo teto (`--stagger-max`).
 */
export function staggerIndex(index: number): CSSProperties {
  return { ["--i" as string]: index };
}

/** Entrada de gráfico, em segundos: os mesmos números de `--chart-dur-*`. */
export const CHART = {
  /** A linha que se desenha e a rosca que varre. */
  draw: 0.48,
  /** A barra que cresce do zero. */
  grow: 0.36,
  /** A bolha e a célula que surgem. */
  pop: 0.28,
} as const;

/** A transição de quem entra desenhando (linha, rosca): `i` é a posição na cascata. */
export function chartDraw(index = 0) {
  return { duration: CHART.draw, ease: EASE_OUT, delay: staggerDelay(index) } as const;
}

/** A transição da barra que cresce do zero: `i` é a posição na cascata. */
export function chartGrow(index = 0, base = 0) {
  return { duration: CHART.grow, ease: EASE_OUT, delay: staggerDelay(index, base) } as const;
}

/** A entrada padrão de um bloco: aparece subindo 6 px. */
export const enterUp = {
  initial: { opacity: 0, y: 6 },
  animate: { opacity: 1, y: 0 },
  transition: { duration: DURATION.base, ease: EASE_OUT },
} as const;

/** O item `index` de uma lista que entra em cascata: a mesma entrada do bloco, com o atraso da posição. */
export function listItem(index: number) {
  return {
    initial: enterUp.initial,
    animate: enterUp.animate,
    transition: { ...enterUp.transition, delay: staggerDelay(index) },
  } as const;
}

/**
 * A troca de tela: a nova monta no quadro do clique e entra subindo 6 px; a
 * antiga sai na hora, sem animação de saída (esperar a saída deixava a tela
 * vazia: a troca tem de parecer imediata).
 */
export const screenTransition = {
  initial: { opacity: 0, y: 6 },
  animate: { opacity: 1, y: 0, transition: { duration: DURATION.base, ease: EASE_OUT } },
} as const;

/** A folha: sobe 48 px com mola; sai pelo mesmo caminho, mais rápido. */
export const sheetMotion = {
  initial: { y: 48, opacity: 0, scale: 0.98 },
  animate: { y: 0, opacity: 1, scale: 1, transition: SPRING.enter },
  exit: { y: 32, opacity: 0, scale: 0.98, transition: { duration: DURATION.fast, ease: EASE_IN } },
} as const;

/** O que flutua perto de quem abriu (menu, lista de opções, aviso): cresce de 0,97 a partir do gatilho. */
export const popoverMotion = {
  initial: { opacity: 0, y: -4, scale: 0.97 },
  animate: { opacity: 1, y: 0, scale: 1, transition: { duration: DURATION.fast, ease: EASE_OUT } },
  exit: { opacity: 0, y: -2, scale: 0.98, transition: { duration: DURATION.instant, ease: EASE_IN } },
} as const;

/** O aviso (toast): sobe do canto e some para baixo. */
export const toastMotion = {
  initial: { opacity: 0, y: 16, scale: 0.96 },
  animate: { opacity: 1, y: 0, scale: 1, transition: SPRING.enter },
  exit: { opacity: 0, y: 8, scale: 0.98, transition: { duration: DURATION.fast, ease: EASE_IN } },
} as const;
