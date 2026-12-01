import { useMemo, useState } from "react";
import { classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import type { Composition, CompositionNode } from "../../lib/composition";
import { formatPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { fitLabel, labelledIds, layoutSankey } from "../../lib/sankey";
import { pathOf } from "./sankeyPath";

const WIDTH = 760;
const HEIGHT = 340;
const HEADING = 22;
const NODE_WIDTH = 10;
const GAP = 5;
const LABEL_ROOM = 190;
/** Distância mínima, na mesma coluna, entre dois rótulos (o texto tem 12 px); o que não cabe fica para a tabela. */
const MIN_LABEL_SPACING = 15;

function fillOf(node: CompositionNode): string {
  return node.assetClass ? classColor(node.assetClass) : "var(--text-subtle)";
}

type SankeyProps = { composition: Composition; label: string };


/**
 * O diagrama de Sankey da composição: carteira → classe → setor → ativo, com a
 * altura de cada nó proporcional ao valor e a faixa na cor da classe. Os
 * rótulos (os que cabem) mostram nome e fatia (percentual, que não revela patrimônio); os
 * valores em reais estão na tabela que acompanha. É um desenho: quem lê o
 * leitor de tela é o `aria-label` e a tabela.
 *
 * Entra desenhando o fluxo: as faixas se revelam da esquerda para a direita
 * (recorte), coluna a coluna, e os blocos de cada coluna acendem quando a faixa
 * chega. Apontar (ou tocar) um bloco ou uma faixa destaca o caminho inteiro
 * dele — de onde o dinheiro vem até onde vai — e o resto recua.
 */
export function Sankey({ composition, label }: Readonly<SankeyProps>) {
  const [traced, setTraced] = useState<string | null>(null);
  const path = useMemo(() => (traced ? pathOf(composition.nodes, traced) : null), [composition.nodes, traced]);
  const layout = useMemo(
    () => layoutSankey(composition.nodes, { width: WIDTH, height: HEIGHT, nodeWidth: NODE_WIDTH, gap: GAP, labelRoom: LABEL_ROOM }),
    [composition],
  );
  const boxes = new Map(layout.boxes.map((box) => [box.id, box]));
  const nodes = new Map(composition.nodes.map((node) => [node.id, node]));
  const columnX = new Map<number, number>();
  for (const box of layout.boxes) {
    const node = nodes.get(box.id);
    if (node) columnX.set(node.column, box.x);
  }
  // Rótulo só onde cabe, para todas as colunas; o nome de quem fica sem está na tabela.
  const labeled = labelledIds(composition.nodes, layout.boxes, MIN_LABEL_SPACING);
  const lastColumn = composition.headings.length - 1;

  return (
    <svg // NOSONAR: diagrama em SVG; role="img" com aria-label é o que o nomeia, não há tag nativa equivalente
      className={cx("sankey", path && "is-tracing")}
      onPointerLeave={() => setTraced(null)}
      viewBox={`0 0 ${WIDTH} ${HEIGHT + HEADING}`}
      role="img"
      aria-label={label}
      preserveAspectRatio="xMidYMid meet"
    >
      {composition.headings.map((heading, column) => (
        <text key={heading} className="sankey__heading" x={columnX.get(column) ?? 0} y={12}>
          {heading}
        </text>
      ))}
      <g transform={`translate(0 ${HEADING})`}>
        {layout.links.map((link) => {
          const node = nodes.get(link.to);
          // A faixa aparece com a coluna aonde chega: o fluxo entra da esquerda para a direita.
          return node ? (
            <path
              key={link.id}
              className={cx("sankey__link chart-draw", path?.has(link.to) && "is-path")}
              d={link.path}
              style={{ fill: fillOf(node), ...staggerIndex(node.column * 2 - 1) }}
              onPointerEnter={() => setTraced(link.to)}
            />
          ) : null;
        })}
        {composition.nodes.map((node) => {
          const box = boxes.get(node.id);
          if (!box) return null;
          const shown = labeled.has(node.id);
          // O rótulo não passa da faixa até a próxima coluna (ou da reserva à direita da última).
          const room = (node.column === lastColumn ? LABEL_ROOM : layout.step - NODE_WIDTH) - 12;
          const percent = formatPercent(node.percent);
          const fit = fitLabel(node.label, percent, room);
          return (
            <g
              key={node.id}
              className={cx("sankey__group chart-fade", path?.has(node.id) && "is-path")}
              style={staggerIndex(node.column * 2)}
              onPointerEnter={() => setTraced(node.id)}
            >
              <rect className="sankey__node" x={box.x} y={box.y} width={box.width} height={Math.max(box.height, 1)} rx={2} style={{ fill: fillOf(node) }} />
              {shown && (
                <text className="sankey__label" x={box.x + box.width + 6} y={box.y + box.height / 2} dominantBaseline="central">
                  <title>{`${node.label} ${percent}`}</title>
                  {fit.text}
                  <tspan className="sankey__percent"> {percent}</tspan>
                </text>
              )}
            </g>
          );
        })}
      </g>
    </svg>
  );
}
