import { useId, type ReactNode } from "react";
import { useViewSwapHost, ViewSwapProvider } from "../../components/viewSwap";
import { cx } from "../../lib/cx";
import "./movement.css";

/** O nível dos títulos: na folha do ativo, onde a seção já é um `h3`, um abaixo. */
export type HeadingTag = "h3" | "h4";

type MovementBlockProps = {
  title: ReactNode;
  titleAs?: HeadingTag;
  subtitle?: ReactNode;
  /** O seletor de visão do bloco. */
  actions?: ReactNode;
  className?: string;
  children: ReactNode;
};

/**
 * Um bloco da seção do movimento: o título é a conclusão (`h3`; `h4` na folha), e quem separa
 * do vizinho é o espaço e um fio, não outra caixa. A troca de visão reentra só
 * o corpo deste bloco, não a seção inteira.
 */
export function MovementBlock({ title, titleAs: Title = "h3", subtitle, actions, className, children }: Readonly<MovementBlockProps>) {
  const titleId = useId();
  const { phase, trigger } = useViewSwapHost();
  return (
    <ViewSwapProvider value={trigger}>
      <section className={cx("movement-block", className)} aria-labelledby={titleId}>
        <div className="movement-block__head">
          <div className="movement-block__titles">
            <Title id={titleId} className="movement-block__title">
              {title}
            </Title>
            {subtitle && <p className="movement-block__subtitle">{subtitle}</p>}
          </div>
          {actions && <div className="movement-block__actions">{actions}</div>}
        </div>
        <div className="movement-block__body panel__body" data-swap={phase}>
          {children}
        </div>
      </section>
    </ViewSwapProvider>
  );
}
