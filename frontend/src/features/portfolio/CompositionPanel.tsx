import { useMemo, useState } from "react";
import type { Asset } from "../../api/types";
import { AssetLink } from "../../components/AssetLink";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { GlassCard } from "../../components/GlassCard";
import { InfoTip } from "../../components/InfoTip";
import { ViewSwap } from "../../components/Reveal";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { CLASS_META, classColor } from "../../lib/assetClasses";
import { buildComposition, LEVEL_LABEL, leavesByClass, type CompositionLevel, type CompositionNode } from "../../lib/composition";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useWidth } from "../../lib/useElementSize";
import { useSort, useStableOrder } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { COMPOSITION_SORT, sortTree } from "./compositionSort";
import { compositionTitle } from "./portfolioStory";
import { Sankey } from "./Sankey";
import { useNarrow } from "./useNarrow";
import "./panel.css";

const LEVELS: CompositionLevel[] = ["sector", "segment", "asset"];
type View = "diagram" | "bars" | "table";
const VIEWS: readonly SegmentedOption<View>[] = [
  { id: "diagram", label: "Diagrama" },
  { id: "bars", label: "Barras" },
  { id: "table", label: "Tabela" },
];
/** No celular o diagrama não cabe: ficam as barras e a tabela. */
const NARROW_VIEWS = VIEWS.filter((option) => option.id !== "diagram");

/** A cor de cada fatia nas barras: as dos setores da Carteira, e um tom neutro para "Outros" e "Sem …". */
function sliceColor(node: CompositionNode, index: number): string {
  if (node.kind === "others") return "var(--cat-other)";
  if (node.label.startsWith("Sem ")) return "var(--cat-none)";
  return `var(--cat-${(index % 7) + 1})`;
}

/** Uma barra empilhada por classe: a largura é a fatia dentro da classe, e a legenda escreve cada nome e fatia. */
function StackedBars({ nodes, headings }: Readonly<{ nodes: CompositionNode[]; headings: string[] }>) {
  const groups = leavesByClass({ total: 0, headings, nodes });
  const lastHeading = headings.at(-1)?.toLowerCase() ?? "";
  return (
    <ul className="stacked-bars">
      {groups.map(({ node, leaves }, row) => (
        <StackedClass key={node.id} node={node} leaves={leaves} row={row} lastHeading={lastHeading} />
      ))}
    </ul>
  );
}

type StackedClassProps = { node: CompositionNode; leaves: CompositionNode[]; row: number; lastHeading: string };

/**
 * A barra de uma classe: as fatias crescem da esquerda, em cascata pela linha,
 * e a legenda aponta a fatia (o item sob o ponteiro destaca a dele e as outras
 * recuam). A barra é desenho; o nome e a fatia estão escritos na legenda, e no
 * nível de ativo o item é o link dele.
 */
function StackedClass({ node, leaves, row, lastHeading }: Readonly<StackedClassProps>) {
  const [active, setActive] = useState<string | null>(null);
  return (
    <li className="stacked-bars__class" style={{ ["--class-color" as string]: classColor(node.assetClass ?? "br_stocks") }}>
      <div className="stacked-bars__head">
        <span className="stacked-bars__name">
          <span className="dot" style={{ background: "var(--class-color)" }} aria-hidden="true" />
          {node.label}
        </span>
        <span className="stacked-bars__share">{formatPercent(node.percent)} da carteira</span>
      </div>
      <div className="stacked-bars__bar chart-marks" aria-hidden="true">
        {leaves.map((leaf, index) => (
          <span
            key={leaf.id}
            className={cx("stacked-bars__slice chart-grow-x chart-mark", active === leaf.id && "is-active")}
            style={{ width: `${(leaf.value / node.value) * 100}%`, background: sliceColor(leaf, index), ...staggerIndex(row + index) }}
          />
        ))}
      </div>
      <ul className="sector-legend stacked-bars__legend" aria-label={`${node.label} por ${lastHeading}`} onPointerLeave={() => setActive(null)}>
        {leaves.map((leaf, index) => (
          <li
            key={leaf.id}
            className={cx("sector-legend__item", leaf.asset && "asset-link-row", active === leaf.id && "is-active")}
            onPointerEnter={() => setActive(leaf.id)}
          >
            <span className="sector-legend__dot" style={{ background: sliceColor(leaf, index) }} aria-hidden="true" />
            <span className="sector-legend__name">{leaf.asset ? <AssetLink asset={leaf.asset} /> : leaf.label}</span>
            <span className="sector-legend__value">{formatPercent((leaf.value / node.value) * 100)}</span>
          </li>
        ))}
      </ul>
    </li>
  );
}

/** Abaixo desta largura de painel o diagrama fica apertado (texto minúsculo): só as barras. */
const MIN_DIAGRAM_WIDTH = 600;

/** As colunas da tabela da composição, com os valores pelos formatadores que respeitam o olho fechado. */
function compositionColumns(money: Money, headings: string[]): Array<DataColumn<CompositionNode>> {
  return [
    { key: "label", label: "Item", rowHeader: true, sortBy: "label", cell: (n) => <span className={cx("composition-item", `composition-item--${n.column}`)}>{n.asset ? <AssetLink asset={n.asset} /> : n.label}</span> },
    { key: "level", label: "Nível", cell: (n) => headings[n.column] ?? "" },
    { key: "class", label: "Classe", wideOnly: true, cell: (n) => (n.assetClass ? CLASS_META[n.assetClass].label : "") },
    { key: "value", label: "Valor", align: "end", sortBy: "value", cell: (n) => money.brl(n.value) },
    { key: "percent", label: "Da carteira", align: "end", sortBy: "percent", cell: (n) => formatPercent(n.percent) },
  ];
}

/**
 * A tabela da composição: a árvore classe › setor › ativo, com a ordem entre
 * irmãos (o recuo fica) e "Outros" e "Sem …" no fim de cada nível. Só monta na
 * visão "Tabela", e o "Ordenar por" vem com ela.
 */
function CompositionTable({ rows, columns }: Readonly<{ rows: CompositionNode[]; columns: Array<DataColumn<CompositionNode>> }>) {
  const sort = useSort(COMPOSITION_SORT, { count: rows.length });
  // O preço ao vivo muda o valor de um ativo sem mover a linha (§ 2.10); a ordem vale entre irmãos.
  const ordered = useStableOrder(rows, (node) => node.id, COMPOSITION_SORT, sort.state, { arrange: sortTree });
  return <DataTable caption="Composição da carteira: valor e fatia de cada item" columns={columns} rows={ordered} rowKey={(n) => n.id} sorting={sort} />;
}

/**
 * Composição da carteira, aberta no alto de Carteira › Composição: o diagrama
 * de Sankey (carteira → classe → setor → ativo) com o seletor do último nível,
 * as barras empilhadas e a tabela com cada valor, três visões do mesmo dado no
 * seletor de visão, com a escolha lembrada. No celular o diagrama sai (pede
 * largura) e ficam as barras e a tabela. O título conta o maior item do último
 * nível; a tabela passa pelos formatadores que respeitam o olho fechado.
 */
export function CompositionPanel({ assets }: Readonly<{ assets: Asset[] }>) {
  const money = useMoney();
  // 0 enquanto não mede (sem `ResizeObserver`): o diagrama fica, e a largura decide depois.
  const { ref, width } = useWidth(0);
  const narrow = useNarrow() || (width > 0 && width < MIN_DIAGRAM_WIDTH);
  const [level, setLevel] = useState<CompositionLevel>("asset");
  const [chosen, setChosen] = useViewChoice<View>("carteira.composicao", ["diagram", "bars", "table"], "diagram");
  const view: View = narrow && chosen === "diagram" ? "bars" : chosen;

  const full = useMemo(() => buildComposition(assets, level, false), [assets, level]);
  const collapsed = useMemo(() => buildComposition(assets, level, true), [assets, level]);

  const rows = full.nodes.filter((n) => n.column > 0);
  const columns = compositionColumns(money, full.headings);

  const classes = full.nodes.filter((n) => n.kind === "class");
  const summary = classes.map((c) => `${c.label} ${formatPercent(c.percent)}`).join(", ");
  const title = compositionTitle(full.nodes) ?? "Composição da carteira";

  return (
    <GlassCard as="section" className="panel panel--compact composition" aria-label="Composição da carteira">
      <div ref={ref} className="composition__inner">
        <header className="panel__head composition__head">
          <h2 className="panel__title">{title}</h2>
          <InfoTip label="Sobre a composição">
            De onde vem o patrimônio: da carteira para as classes, de cada classe para os setores (em FIIs, o tipo do fundo) e, se
            quiser, até o ativo. A altura de cada bloco é a fatia do valor. Setor e segmento vêm de fonte pública (B3 nas ações, CVM
            nos FIIs); o que ela não classificou aparece como “Sem setor”. É um retrato de hoje, não uma recomendação de alocação.
          </InfoTip>
          <div className="panel__actions composition__controls">
            <fieldset className="chips" aria-label="Último nível">
              {LEVELS.map((id) => (
                <button key={id} type="button" className={cx("chip chip--quick", level === id && "is-active")} aria-pressed={level === id} onClick={() => setLevel(id)}>
                  {LEVEL_LABEL[id]}
                </button>
              ))}
            </fieldset>
            <Segmented label="Ver a composição como" options={narrow ? NARROW_VIEWS : VIEWS} value={view} onChange={setChosen} />
          </div>
        </header>
        <p className="panel__subtitle">{full.headings.join(" → ")}; a altura de cada bloco é a parte do valor</p>
        {full.nodes.length === 0 ? (
          <p className="field__hint">
            Sem ativo com valor ainda: a composição aparece quando houver posição. <a href="#/carteira">Cadastre em Posições</a>.
          </p>
        ) : (
          // Fora de um `Panel`, a troca de visão e de nível pede o `ViewSwap`: o
          // conteúdo novo entra (fade e 4 px) e o diagrama desenha de novo.
          <ViewSwap view={`${view}-${level}`}>
            {view === "diagram" && (
              <Sankey composition={collapsed} label={`${title}. Composição da carteira até ${LEVEL_LABEL[level].toLowerCase()}: ${summary}`} />
            )}
            {view === "bars" && <StackedBars nodes={full.nodes} headings={full.headings} />}
            {view === "table" && (
              <CompositionTable rows={rows} columns={columns} />
            )}
          </ViewSwap>
        )}
      </div>
    </GlassCard>
  );
}
