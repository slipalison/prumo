import type { ReactNode } from "react";
import { cx } from "../lib/cx";
import { IconExternal } from "./icons";

type ExternalLinkProps = { href: string; className?: string; children: ReactNode };

/**
 * Link para fora do Prumo (o site da empresa): abre em outra aba, sem passar
 * quem abriu (`noopener noreferrer`), com o sinal de saída depois do texto (em
 * tom apagado: é aviso, não chamariz) e o "(abre em outra aba)" para o leitor
 * de tela. O endereço vem guardado do servidor; o navegador só navega, então a
 * CSP não muda.
 */
export function ExternalLink({ href, className, children }: Readonly<ExternalLinkProps>) {
  return (
    <a className={cx("ext-link", className)} href={href} target="_blank" rel="noopener noreferrer">
      <span className="ext-link__text">{children}</span>
      <IconExternal width={14} height={14} aria-hidden="true" />
      <span className="sr-only"> (abre em outra aba)</span>
    </a>
  );
}
