import { useRef, useState, type ReactNode } from "react";
import { cx } from "../lib/cx";
import { useNearViewport } from "../lib/useNearViewport";
import { Skeleton } from "./Skeleton";

type NearViewportProps = {
  /** A âncora da seção (o índice "Nesta página" leva até ela antes mesmo de ela montar). */
  id?: string;
  /** A altura típica da seção pronta (px): o lugar fica reservado e a página não pula quando ela monta. */
  height: number;
  /** Só observa quando a primeira tela já chegou: a seção de baixo não disputa a fila com o topo. */
  ready?: boolean;
  className?: string;
  children: ReactNode;
};

/**
 * Uma seção que só monta perto da tela (`useNearViewport`): até lá, um bloco
 * apagado na altura típica guarda o lugar. Montar é o que pede o dado, então a
 * página abre com os pedidos da primeira tela e o resto chega com a rolagem;
 * os gráficos de baixo passam a entrar desenhando quando aparecem.
 *
 * Com `id`, é a âncora da seção: levar o foco até ela (o índice "Nesta
 * página", `jumpTo`) monta na hora, sem esperar a rolagem.
 */
export function NearViewport({ id, height, ready = true, className, children }: Readonly<NearViewportProps>) {
  const ref = useRef<HTMLDivElement>(null);
  const near = useNearViewport(ref, { enabled: ready });
  const [asked, setAsked] = useState(false);
  const shown = near || asked;
  return (
    <div
      ref={ref}
      id={id}
      tabIndex={id ? -1 : undefined}
      className={cx("near-viewport", className)}
      data-pending={shown ? undefined : ""}
      onFocus={() => setAsked(true)}
    >
      {shown ? children : <Skeleton height={height} radius={22} />}
    </div>
  );
}
