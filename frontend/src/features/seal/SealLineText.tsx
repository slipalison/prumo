import { useRef, type ReactElement, type ReactNode } from "react";
import type { SealLine } from "./useSealFlow";

type SealLineTextProps = {
  line: SealLine | undefined;
  /** O que a linha diz em repouso (a nota que falta, a herdada, a exceção); some enquanto há resultado a mostrar. */
  children?: ReactNode;
};

/**
 * A linha de baixo de um controle do selo: o resultado da gravação com o
 * Desfazer, ou o texto de repouso. O lugar dela está sempre guardado: nada
 * abaixo desce no toque, e quem dá várias notas em seguida não erra o alvo.
 */
export function SealLineText({ line, children }: Readonly<SealLineTextProps>) {
  const ref = useRef<HTMLParagraphElement>(null);
  // O botão some com o próprio toque: o foco fica na linha, e o teclado continua dali.
  const press = (run: () => void) => () => {
    ref.current?.focus({ preventScroll: true });
    run();
  };
  const result = resultOf(line, press);
  return (
    <p ref={ref} tabIndex={-1} className="seal-line">
      {result}
      {/* Desfeito: a linha voltou ao que era, e volta a dizer o que dizia. */}
      {(!result || line?.kind === "undone") && children}
    </p>
  );
}

function resultOf(line: SealLine | undefined, press: (run: () => void) => () => void): ReactElement | null {
  if (!line) return null;
  if (line.kind === "saving") return line.slow ? <span className="seal-line__part">Gravando…</span> : null;
  if (line.kind === "undone") return <span className="seal-line__part">Desfeito.</span>;
  if (line.kind === "failed") {
    return (
      <>
        <span className="seal-line__part seal-line__part--failed">{line.message}</span>
        {line.retry && (
          <button type="button" className="link-btn seal-line__action" onClick={press(line.retry)}>
            Tentar de novo
          </button>
        )}
      </>
    );
  }
  return (
    <>
      <span className="seal-line__part">Gravado · antes: {line.before} ·</span>
      <button type="button" className="link-btn seal-line__action" onClick={press(line.undo)}>
        Desfazer
      </button>
    </>
  );
}
