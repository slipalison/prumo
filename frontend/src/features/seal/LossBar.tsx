import type { CSSProperties } from "react";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { lossAgainstMarket, lossText, type LossAxis } from "./stabilityStory";
import "./sealSettings.css";

/** A posição no eixo, de 0 a 1, para o CSS (`--at`). */
const at = (value: number, { top }: LossAxis): CSSProperties => ({ "--at": value / top }) as CSSProperties;

type LossBarProps = {
  loss: number;
  axis: LossAxis;
  /** Há ativo da pessoa no segmento: a barra dourada só reforça o que o código escreve. */
  own: boolean;
  /** A posição na lista, para a entrada em cascata. */
  index: number;
};

/**
 * A parte dos anos com prejuízo da operação de um segmento: a barra do zero, o
 * valor na ponta e as linhas da média da bolsa e da metade dela, que atravessam a
 * tabela inteira (seal: `.loss-bar__line` se prende à célula). O leitor de tela
 * ouve o valor e de que lado da média ele está.
 */
export function LossBar({ loss, axis, own, index }: Readonly<LossBarProps>) {
  return (
    <div className="loss-bar">
      <span className="sr-only">{lossAgainstMarket(loss, axis.market)}</span>
      <span className="loss-bar__line loss-bar__line--half" style={at(axis.market / 2, axis)} aria-hidden="true" />
      <span className="loss-bar__line" style={at(axis.market, axis)} aria-hidden="true" />
      <span className={cx("loss-bar__fill", "chart-grow-x", own && "is-own")} style={{ ...at(loss, axis), ...staggerIndex(index) }} aria-hidden="true" />
      <span className="loss-bar__value" style={at(loss, axis)} aria-hidden="true">
        {lossText(loss, axis.market)}
      </span>
    </div>
  );
}

/** As duas linhas pelo nome, no cabeçalho da coluna: "metade" termina na dela, "bolsa: 20,2%" começa na dela. */
export function LossScale({ axis }: Readonly<{ axis: LossAxis }>) {
  return (
    <span className="loss-scale">
      <span className="loss-scale__tick loss-scale__tick--half" style={at(axis.market / 2, axis)}>
        metade
      </span>
      <span className="loss-scale__tick" style={at(axis.market, axis)}>
        {" "}
        bolsa: {formatPercent(axis.market)}
      </span>
    </span>
  );
}
