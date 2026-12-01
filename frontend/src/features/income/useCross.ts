import { useState } from "react";
import { cx } from "../../lib/cx";

type Point = { row: string; col: number };

/**
 * O cruzamento apontado numa grade de consulta (o mapa de calor, os meses
 * típicos): a célula sob o ponteiro (ou o toque) acende a linha e a coluna
 * dela, e o resto recua a `--chart-dim` (docs/design.md, "Efeitos de gráfico ›
 * Destaque"). É só para quem vê: o leitor de tela anda pela `<table>`.
 */
export function useCross() {
  const [point, setPoint] = useState<Point | null>(null);
  return {
    /** Vai na tabela: liga o recuo enquanto há célula apontada, e o desliga ao sair. */
    table: {
      "data-pointing": point ? "" : undefined,
      onPointerLeave: () => setPoint(null),
    },
    /** Vai em cada célula de dado. */
    cell: (row: string, col: number) => ({
      onPointerEnter: () => setPoint({ row, col }),
      onPointerDown: () => setPoint({ row, col }),
    }),
    /** A classe da célula (ou do cabeçalho) que está na linha ou na coluna apontada. */
    mark: (row: string | null, col: number | null, className?: string) =>
      cx(className, point !== null && (point.row === row || point.col === col) && "is-cross"),
  };
}
