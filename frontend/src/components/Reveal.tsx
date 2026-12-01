import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../lib/cx";
import { staggerIndex } from "../lib/motion";

type RevealProps = HTMLAttributes<HTMLElement> & {
  as?: "div" | "section" | "article" | "li" | "span";
  /** A posição na cascata de uma lista ou de uma grade de painéis (padrão: sem atraso). */
  index?: number;
  children: ReactNode;
};

/**
 * A entrada de um bloco (painel, cartão, item de lista): aparece subindo
 * 6 px em 200 ms, com 30 ms de atraso por posição na cascata (`index`).
 *
 * É CSS (`.m-enter`, `styles/base.css`), não `motion`: só `transform` e
 * `opacity`, sem custo de JavaScript por item, e o conteúdo já está no DOM no
 * primeiro quadro — o teste e o leitor de tela nunca esperam a animação.
 * Quem pede menos movimento recebe o bloco já no lugar.
 */
export function Reveal({ as: Tag = "div", index = 0, className, style, children, ...rest }: Readonly<RevealProps>) {
  return (
    <Tag className={cx("m-enter", className)} style={{ ...style, ...staggerIndex(index) }} {...rest}>
      {children}
    </Tag>
  );
}

type ViewSwapProps = {
  /** A visão (ou o período) de agora: quando muda, o conteúdo novo entra com transição. */
  view: string;
  className?: string;
  children: ReactNode;
};

/**
 * A troca de visão ou de período dentro de um painel (o `Segmented`, as
 * pílulas de período): em vez do corte seco, o conteúdo novo entra com um
 * fade e 4 px de subida em 200 ms, e os gráficos dele entram desenhando.
 *
 * O conteúdo antigo sai na hora (nada de esperar a saída: a troca responde em
 * um quadro) e o novo é montado de novo (`key`), o que dispara a entrada das
 * marcas do gráfico. A caixa é uma coluna flexível que cresce com o painel,
 * como o corpo dele (`.m-view`, `styles/base.css`).
 */
export function ViewSwap({ view, className, children }: Readonly<ViewSwapProps>) {
  return (
    <div key={view} className={cx("m-view", className)} data-view={view}>
      {children}
    </div>
  );
}
