import type { ReactNode } from "react";
import "./seal.css";

type CellPairProps = {
  /** O que se lê primeiro: a nota, a contagem. */
  lead: string;
  /** Embaixo, menor e mais apagado: de quem ela é, o que a contagem faz. */
  detail: string;
  /** A frase inteira, para o leitor de tela ("Instável, calculada"). */
  spoken: string;
  icon?: ReactNode;
};

/**
 * Uma célula em duas linhas escolhidas, no ritmo da do nome do ativo: a quebra é
 * sempre no mesmo lugar, e não onde a largura da coluna mandar.
 */
export function CellPair({ lead, detail, spoken, icon }: Readonly<CellPairProps>) {
  return (
    <span className="cell-pair">
      {icon}
      <span className="sr-only">{spoken}</span>
      <span className="cell-pair__words" aria-hidden="true">
        {lead}
        <span className="cell-pair__detail">{detail}</span>
      </span>
    </span>
  );
}
