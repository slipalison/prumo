import { cx } from "../../lib/cx";
import { formatSignedPercent } from "../../lib/format";
import { dayDirection, type Direction } from "../../lib/panel";
import { DeltaArrow } from "./DeltaArrow";
import "./panel.css";

/** O sentido da variação escrito para o leitor de tela, antes do número. */
const SPOKEN_DIRECTION: Record<Direction, string> = {
  above: "alta de ",
  below: "baixa de ",
  equal: "sem variação, ",
};

type DayChangeProps = {
  percent: number;
  direction?: Direction;
  /** Quantas casas: uma na lista da Carteira, duas nas altas e baixas do Início. */
  digits?: number;
  className?: string;
};

/**
 * A variação do dia, igual em "Altas e baixas de hoje" e na coluna "No dia"
 * da lista de ativos: a seta (`DeltaArrow`, nunca os glifos ▲ ▼, que são do
 * preço que acabou de andar), o sentido em palavras para o leitor de tela e o
 * percentual com sinal. A tinta de alta ou de baixa só reforça: seta, sinal e
 * palavra dizem o sentido. Percentual, sem R$: fica com o olho fechado.
 */
export function DayChange({ percent, direction, digits = 1, className }: Readonly<DayChangeProps>) {
  const kind = direction ?? dayDirection(percent, digits);
  return (
    <span className={cx("day-change", `day-change--${kind}`, className)}>
      <DeltaArrow direction={kind} />
      <span className="sr-only">{SPOKEN_DIRECTION[kind]}</span>
      {formatSignedPercent(percent, digits)}
    </span>
  );
}
