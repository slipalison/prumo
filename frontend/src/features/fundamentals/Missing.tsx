import type { FundamentalsGap } from "../../api/fundamentalsTypes";
import { InfoTip } from "../../components/InfoTip";
import { GAP_TEXT, isNotApplicable } from "./fundamentalsText";

/**
 * O lugar de um número que não há. Indicador que não se aplica (banco,
 * seguradora, holding) diz "não se aplica" escrito; o resto é "—". Nos dois, o
 * motivo vai no `title` e para o leitor de tela. Nunca um zero.
 *
 * Com `name` (o número de um bloco de indicadores, não a célula de uma tabela
 * longa), o motivo também fica num ⓘ ao lado, que abre no toque e no teclado:
 * o `title` só aparece no cursor.
 */
export function Missing({ gap, name }: Readonly<{ gap: FundamentalsGap | null; name?: string }>) {
  const text = gap ? GAP_TEXT[gap] : "sem número";
  const tip = name ? (
    <InfoTip label={`Por que ${name} está sem número`} align="start">
      {text.charAt(0).toUpperCase()}
      {text.slice(1)}.
    </InfoTip>
  ) : null;
  if (isNotApplicable(gap)) {
    return (
      <span className="not-applicable">
        <span aria-hidden="true" title={text}>
          não se aplica
        </span>
        <span className="sr-only">{text}</span>
        {tip}
      </span>
    );
  }
  return (
    <>
      <span aria-hidden="true" title={text}>
        —
      </span>
      <span className="sr-only">{text}</span>
      {tip}
    </>
  );
}
