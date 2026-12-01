import { useMemo } from "react";
import type { AssetRisk, Risk } from "../../api/riskTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { ASSET_CLASSES, CLASS_META, classColor } from "../../lib/assetClasses";
import { formatSignedPercent } from "../../lib/format";
import { useViewChoice } from "../../lib/viewChoice";
import { BubbleChart, type Bubble, type BubbleKey } from "./BubbleChart";
import { formatVolatility, windowLabel } from "./riskFormat";
import { RISK_RETURN_HOW } from "./riskHowTo";
import { usePointedAsset } from "./pointedAsset";
import { plottedAssets, riskReturnReading, riskReturnTitle } from "./riskStory";

/** Quantos ativos entram nas maiores partes do risco (e levam o nome na visão "Destaques"). */
export const HIGHLIGHTS = 5;

/**
 * As visões do risco × retorno (docs/design.md, "Mais de uma visão do mesmo
 * dado"): todos os ativos com o nome e a cor da classe (a principal: a pessoa
 * quer ver cada ativo), ou só os destaques, em cinza, para a leitura limpa.
 */
type ChartView = "todos" | "destaques";
const CHART_VIEWS: ReadonlyArray<{ id: ChartView; label: string }> = [
  { id: "todos", label: "Todos" },
  { id: "destaques", label: "Destaques" },
];

type RiskReturnPanelProps = {
  risk: Risk;
  /** Os ativos com a maior parte do risco: os que levam o nome na visão "Destaques". */
  top: readonly AssetRisk[];
};

/**
 * Risco × retorno, na página "de onde vem o risco". O título conta quantos
 * ativos oscilaram mais que a carteira inteira. Duas visões, no seletor do
 * painel: **Todos** (a principal) dá a cada ativo o nome e a cor da classe
 * dele, e o Ibovespa vira contexto (cinza), porque o assunto passa a ser os
 * ativos; **Destaques** deixa os ativos em cinza, com o nome só nos cinco com
 * a maior parte do risco (os mesmos do painel ao lado), e o Ibovespa na cor
 * dele. A carteira é sempre o losango dourado.
 */
export function RiskReturnPanel({ risk, top }: Readonly<RiskReturnPanelProps>) {
  const [view, setView] = useViewChoice<ChartView>("risco.risco-retorno", ["todos", "destaques"], "todos");
  const all = view === "todos";
  const pointed = usePointedAsset();
  const plotted = useMemo(() => plottedAssets(risk.assets), [risk.assets]);
  // As bolhas só mudam com o dado e a visão: apontar uma (aqui, nas partes do risco ou na tabela) não refaz o arranjo dos nomes.
  const bubbles = useMemo(() => bubblesOf(risk, plotted, top, all), [risk, plotted, top, all]);
  const assetCount = plotted.length;
  const present = new Set(plotted.map((a) => a.asset_class));
  const colorKey: BubbleKey[] = ASSET_CLASSES.filter((c) => present.has(c)).map((c) => ({
    key: c,
    label: CLASS_META[c].label,
    color: classColor(c),
  }));
  const title = riskReturnTitle(risk);
  const span = windowLabel(risk.window);
  const label = `${title}. Risco × retorno em ${span}: ${bubbles
    .map((x) => `${x.label}, volatilidade ${formatVolatility(x.x)}, retorno ${formatSignedPercent(x.y, 2)}`)
    .join("; ")}.`;
  return (
    <Panel
      title={title}
      subtitle={
        <>
          <Term>Volatilidade</Term> ao ano × <Term id="rentabilidade">retorno</Term> em {span}; cada círculo é um ativo, e a área é
          o peso; {all ? "a cor é a classe" : `com nome, os ${HIGHLIGHTS} com a maior parte do risco`}
        </>
      }
      info="Cada círculo é um ativo: mais à direita, mais ele oscilou; mais acima, mais rendeu na janela (com proventos, em reais); a área é o peso na carteira. A carteira (losango) e o Ibovespa (quadrado) ficam de referência. Em Todos, cada ativo leva o nome (com um fio quando não cabe ao lado) e a cor da classe; em Destaques, só os cinco com a maior parte do risco levam o nome. Os números de todos estão na tabela por ativo."
      infoLabel="Como se monta o risco × retorno"
      actions={assetCount > 0 ? <Segmented label="Ativos no gráfico" options={CHART_VIEWS} value={view} onChange={setView} /> : undefined}
    >
      {assetCount === 0 ? (
        <p className="field__hint">
          O gráfico aparece com um ativo que tenha pelo menos {risk.limits.min_returns} pregões de preço na janela.
        </p>
      ) : (
        <>
          <p className="bubble-chart__axis-name" aria-hidden="true">
            ↑ Retorno em {span}
          </p>
          <BubbleChart
            bubbles={bubbles}
            label={label}
            allNames={all}
            colorKey={all ? colorKey : undefined}
            pointed={pointed.key}
            onPoint={pointed.set}
          />
        </>
      )}
      <HowToRead
        yours={riskReturnReading(risk) ?? undefined}
        measures={RISK_RETURN_HOW.measures}
        scale={RISK_RETURN_HOW.scale}
      />
    </Panel>
  );
}

/** As bolhas do desenho: cada ativo (com a cor da classe em "Todos"), a carteira e o Ibovespa. */
function bubblesOf(risk: Risk, plotted: ReturnType<typeof plottedAssets>, top: readonly AssetRisk[], all: boolean): Bubble[] {
  const named = new Set(top.map((asset) => asset.asset_id));
  const bubbles: Bubble[] = plotted.map((a) => ({
    key: a.asset_id,
    label: a.label,
    x: a.volatility,
    y: a.return,
    weight: a.weight_percent,
    kind: "asset" as const,
    ...(all ? { color: classColor(a.asset_class) } : { named: named.has(a.asset_id) }),
  }));
  const p = risk.portfolio;
  if (p?.volatility_percent != null && p.return_percent != null) {
    bubbles.push({ key: "portfolio", label: "Sua carteira", x: p.volatility_percent, y: p.return_percent, kind: "portfolio" });
  }
  const b = risk.benchmark;
  if (b?.volatility_percent != null && b.return_percent != null) {
    bubbles.push({
      key: "benchmark",
      label: b.label,
      x: b.volatility_percent,
      y: b.return_percent,
      kind: "benchmark",
      // Com os ativos coloridos, o Ibovespa é contexto: cinza, com o nome.
      ...(all ? { color: "var(--series-context)" } : {}),
    });
  }
  return bubbles;
}
