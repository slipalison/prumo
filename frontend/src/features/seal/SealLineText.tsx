import { useRef, type ReactElement, type ReactNode } from "react";
import { GRADE_TEXT } from "./sealText";
import type { SealLine } from "./useSealFlow";

type SealLineTextProps = {
  line: SealLine | undefined;
  /** O que a linha diz em repouso (a nota que falta, a herdada, a exceção); some enquanto há resultado a mostrar. */
  children?: ReactNode;
  /**
   * O caminho que continua à vista depois de gravar uma nota por cima de outra da
   * pessoa: ali o Desfazer volta à nota dela, e não à calculada. Entra no lugar do
   * "antes: X", para a linha não quebrar.
   */
  extra?: ReactNode;
  /** A frase de quando gravou, no lugar de "Gravado · antes: X" (a que mexe em muitas notas de uma vez). */
  saved?: string;
};

const OWN_BEFORE: ReadonlySet<string> = new Set(Object.values(GRADE_TEXT));

/**
 * A linha de baixo de um controle do selo: o resultado da gravação com o
 * Desfazer, ou o texto de repouso. O lugar dela está sempre guardado: nada
 * abaixo desce no toque, e quem dá várias notas em seguida não erra o alvo.
 */
export function SealLineText({ line, extra, saved, children }: Readonly<SealLineTextProps>) {
  const ref = useRef<HTMLParagraphElement>(null);
  // O botão some com o próprio toque: o foco fica na linha, e o teclado continua dali.
  const press = (run: () => void) => () => {
    ref.current?.focus({ preventScroll: true });
    run();
  };
  const result = resultOf(line, press, { extra, saved });
  return (
    <p ref={ref} tabIndex={-1} className="seal-line">
      {result}
      {/* Desfeito: a linha voltou ao que era, e volta a dizer o que dizia. */}
      {(!result || line?.kind === "undone") && children}
    </p>
  );
}

function resultOf(line: SealLine | undefined, press: (run: () => void) => () => void, { extra, saved }: Pick<SealLineTextProps, "extra" | "saved">): ReactElement | null {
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
  const over = Boolean(extra) && OWN_BEFORE.has(line.before);
  return (
    <>
      <span className="seal-line__part">{saved ?? (over ? "Gravado ·" : `Gravado · antes: ${line.before} ·`)}</span>
      <button type="button" className="link-btn seal-line__action" onClick={press(line.undo)}>
        Desfazer
      </button>
      {over && (
        <>
          <span className="seal-line__part">·</span>
          {extra}
        </>
      )}
    </>
  );
}
