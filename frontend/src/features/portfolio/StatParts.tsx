import type { ReactNode } from "react";
import { IconArrowRight } from "../../components/icons";
import { Skeleton } from "../../components/Skeleton";

type StatLabelProps = {
  /** Para onde o rótulo leva; sem ele (a Carteira, que já é o lugar), é só texto. */
  href?: string;
  /** O ⓘ do número: irmão do link, nunca dentro dele. */
  tip?: ReactNode;
  children: ReactNode;
};

/** O rótulo de um número do resumo. O cartão inteiro não é link porque tem o ⓘ (e o botão de atualizar) dentro. */
export function StatLabel({ href, tip, children }: Readonly<StatLabelProps>) {
  return (
    <span className="stat-card__label">
      {href ? (
        <a className="stat-card__link" href={href}>
          <span className="stat-card__link-text">{children}</span>
          <IconArrowRight width={13} height={13} />
        </a>
      ) : (
        children
      )}
      {tip}
    </span>
  );
}

const LINES = [70, 54];

/** O número e as linhas dele enquanto não chegam, na altura final: o resumo não pula quando o dado entra. */
export function StatWaiting({ label, lines = 1 }: Readonly<{ label: string; lines?: 1 | 2 }>) {
  return (
    <output className="stat-card__waiting" aria-label={label}>
      <span className="stat-card__value">
        <Skeleton height="1.2em" width="6.5ch" radius={8} />
      </span>
      {LINES.slice(0, lines).map((width) => (
        <span key={width} className="stat-card__detail stat-card__detail--waiting">
          <Skeleton height="1em" width={`${width}%`} radius={6} />
        </span>
      ))}
    </output>
  );
}

/** O número que não existe agora: o travessão, o motivo e, quando foi falha, o caminho para tentar de novo. */
export function StatMissing({ reason, onRetry }: Readonly<{ reason: string; onRetry?: () => void }>) {
  return (
    <>
      <strong className="stat-card__value">—</strong>
      <span className="stat-card__detail">
        {reason}
        {onRetry && (
          <>
            {" "}
            <button type="button" className="stat-card__retry" onClick={onRetry}>
              Tentar de novo
            </button>
          </>
        )}
      </span>
    </>
  );
}
