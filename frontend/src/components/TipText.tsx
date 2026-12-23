import type { ReactNode } from "react";
import { InfoTip } from "./InfoTip";

type TipTextProps = {
  /** A frase inteira, com a última palavra colada no ⓘ. */
  text: string;
  /** O nome do botão: o que ele explica. */
  label: string;
  /** A explicação. */
  children: ReactNode;
};

/**
 * Uma frase corrida que termina num ⓘ. O botão é uma caixa atômica, e a linha
 * sempre pode quebrar antes dela: sem a cola, o ⓘ ia sozinho para baixo. Só a
 * última palavra vai com ele; o resto da frase quebra onde quiser.
 */
export function TipText({ text, label, children }: Readonly<TipTextProps>) {
  const cut = text.lastIndexOf(" ") + 1;
  return (
    <>
      {text.slice(0, cut)}
      <span className="term-glue">
        {text.slice(cut)}
        <InfoTip label={label}>{children}</InfoTip>
      </span>
    </>
  );
}
