import { cx } from "../../lib/cx";
import { Swatch } from "./Legend";

export type ChartTooltipRow = {
  key: string;
  label: string;
  /** O valor já formatado (e já mascarado, com o olho fechado). */
  value: string;
  /** A cor da marca (variável CSS de série, classe ou categoria); sem ela, a linha não leva traço. */
  color?: string;
  /** O tracejado da série, igual ao do desenho. */
  dash?: string;
  /** A série ou a barra apontada: a linha do balão em negrito. */
  active?: boolean;
};

type ChartTooltipProps = {
  /** O que a posição é: a data, o mês, o nome da barra. */
  title: string;
  rows: ChartTooltipRow[];
  /** Onde o balão se ancora, em % da largura do desenho. */
  left: number;
  /** Abre para a esquerda da âncora (padrão: quando ela passa de 60% da largura). */
  flip?: boolean;
  className?: string;
};

/**
 * O balão do ponteiro dos gráficos (docs/design.md, "Efeitos de gráfico"): o
 * título da posição e uma linha por série, com o mesmo traço do desenho e o
 * valor em algarismos tabulares. Segue a mira deslizando, vira de lado perto
 * da borda e nunca recebe o ponteiro. É só para quem vê (`aria-hidden`): os
 * mesmos números estão na tabela e no resumo do desenho.
 */
export function ChartTooltip({ title, rows, left, flip = left > 60, className }: Readonly<ChartTooltipProps>) {
  return (
    <div className={cx("chart__tooltip", flip && "is-left", className)} style={{ left: `${left}%` }} aria-hidden="true">
      <strong className="chart__tooltip-date">{title}</strong>
      {rows.map((row) => (
        <span key={row.key} className={cx("chart__tooltip-row", row.active && "is-active")}>
          {row.color ? <Swatch color={row.color} dash={row.dash} /> : <span />}
          <span>{row.label}</span>
          <strong>{row.value}</strong>
        </span>
      ))}
    </div>
  );
}
