import type { CSSProperties } from "react";
import { formatPercent } from "../../lib/format";

/** Uma fração entre 0 e 1; o que não é número fica em 0. */
const clamp01 = (value: number) => (Number.isFinite(value) ? Math.min(Math.max(value, 0), 1) : 0);

const fraction = (value: number): CSSProperties => ({ ["--p" as string]: clamp01(value) });

/**
 * A barra de quanto da meta a pessoa já tem, sob os números do resultado. A
 * mesma conta do "X% da meta" que o número já diz, desenhada: ela só ajuda o
 * olho (`aria-hidden`). Cresce da esquerda ao abrir a página e vai ao valor
 * novo com transição curta quando uma premissa muda (CSS, `clip-path`: sem
 * JavaScript por quadro e sem esticar a ponta arredondada).
 */
export function CoverageMeter({ covered }: Readonly<{ covered: number }>) {
  return (
    <div className="calc-meter" style={fraction(covered)} aria-hidden="true">
      <span className="calc-meter__fill" />
    </div>
  );
}

type SplitMeterProps = {
  /** O que a pessoa pôs, em reais (já com o valor sem máscara: só a proporção vai para o desenho). */
  put: number;
  /** O total (o saldo). */
  total: number;
};

/**
 * A composição do saldo dos juros compostos: o quanto veio do que a pessoa pôs
 * (neutro) e o quanto os juros somaram (dourado, que é dinheiro). A legenda
 * traz só a proporção, nunca um valor em reais: com o olho fechado não há o
 * que mascarar, e o desenho continua dizendo a mesma coisa.
 */
export function SplitMeter({ put, total }: Readonly<SplitMeterProps>) {
  const share = total > 0 ? clamp01(put / total) : 0;
  const interest = total > 0 ? 1 - share : 0;
  const putText = formatPercent(share * 100, 0);
  const interestText = formatPercent(interest * 100, 0);
  return (
    <figure className="calc-split" style={fraction(share)}>
      <div className="calc-meter calc-meter--split" role="img" aria-label={`Do saldo, ${putText} é o que você pôs e ${interestText} são os juros`}>
        <span className="calc-meter__fill calc-meter__fill--put" />
      </div>
      <figcaption className="calc-split__legend" aria-hidden="true">
        <span>Você pôs {putText}</span>
        <span className="calc-split__interest">Juros {interestText}</span>
      </figcaption>
    </figure>
  );
}
