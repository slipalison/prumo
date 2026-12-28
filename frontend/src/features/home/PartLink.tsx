import type { ReactNode } from "react";
import { IconArrowRight } from "../../components/icons";

type PartLinkProps = {
  href: string;
  /** O nome inteiro para quem ouve a tela, quando o texto se repete ("Ver todas", três vezes). */
  label?: string;
  children: ReactNode;
};

/** O caminho de um bloco do Início para a tela inteira do assunto. */
export function PartLink({ href, label, children }: Readonly<PartLinkProps>) {
  return (
    <a className="link-btn home-link" href={href} aria-label={label}>
      {children}
      <IconArrowRight width={15} height={15} />
    </a>
  );
}
