import type { ReactNode } from "react";

type PartErrorProps = {
  /** O que falhou, no fim da frase: "as altas e baixas", "os objetivos". */
  what: string;
  onRetry: () => void;
  /** Outro caminho, depois de "Tentar de novo". */
  children?: ReactNode;
};

/** Uma parte (ou uma tela) que não carregou: só ela diz isso, e o resto segue. */
export function PartError({ what, onRetry, children }: Readonly<PartErrorProps>) {
  return (
    <p className="part-error" role="alert">
      <span>Não consegui carregar {what} agora.</span>
      <button type="button" className="link-btn" onClick={onRetry}>
        Tentar de novo
      </button>
      {children}
    </p>
  );
}
