import { useEffect, useRef, useState, type ReactNode } from "react";
import { IconCheck } from "../../components/icons";
import { cx } from "../../lib/cx";

/** Quanto o "Copiado" fica no botão antes de voltar a "Copiar". */
const CONFIRM_MS = 1600;

type CopyButtonProps = {
  /** Leva o texto para a área de transferência; diz se deu certo (o aviso de erro é de quem copia). */
  onCopy: () => Promise<boolean>;
  /** O nome do botão: o campo e de quem é, nunca o valor. */
  label: string;
  className?: string;
  children: ReactNode;
};

/**
 * O "Copiar" que confirma no próprio lugar: quando a área de transferência
 * aceita, o rótulo cede a um visto por pouco mais de um segundo e volta. É o retorno que a pessoa vê onde o olho já está (o aviso
 * fica longe do campo); o leitor de tela continua ouvindo o aviso. A largura
 * do botão não muda, para a linha do campo não pular.
 */
export function CopyButton({ onCopy, label, className, children }: Readonly<CopyButtonProps>) {
  const [done, setDone] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const copy = async () => {
    if (!(await onCopy())) return;
    setDone(true);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setDone(false), CONFIRM_MS);
  };

  return (
    <button type="button" className={cx("link-btn", "copy-btn", className)} data-copied={done ? "" : undefined} aria-label={label} onClick={() => void copy()}>
      <span className="copy-btn__label">{children}</span>
      {done && (
        <span className="copy-btn__done" aria-hidden="true">
          <IconCheck width={16} height={16} />
        </span>
      )}
    </button>
  );
}
