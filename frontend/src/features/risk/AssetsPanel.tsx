import type { AssetRisk, Risk, RiskMetrics } from "../../api/riskTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import { orderPhrase, type SortSpec } from "../../lib/sort";
import { useSort, useStableOrder } from "../../lib/useSort";
import { usePointedAsset } from "./pointedAsset";
import { drawdownDates, drawdownShort, windowLabel } from "./riskFormat";
import { ASSETS_HOW } from "./riskHowTo";
import { assetsReading, byWeight } from "./riskStory";

type Row =
  | { kind: "reference"; key: string; label: string; metrics: RiskMetrics | null }
  | { kind: "asset"; key: string; asset: AssetRisk };

/** Por que o ativo não tem número (ou tem só parte deles). */
function statusNote(asset: AssetRisk, risk: Risk): string | null {
  switch (asset.status) {
    case "no_series":
      return "Sem preço de mercado: na carteira de hoje, conta como se não oscilasse.";
    case "pays_along_the_way":
      return "Paga juros ou renda no caminho: o preço do Tesouro cai a cada pagamento e pareceria perda, então fica fora.";
    case "short":
      return `Histórico curto: ${asset.metrics?.returns ?? 0} pregões na janela (o mínimo é ${risk.limits.min_returns}).`;
    case "ok":
      return asset.metrics && !asset.metrics.full_window
        ? `Histórico desde ${isoDay(asset.metrics.from, true)}: fica fora da conta da carteira de hoje.`
        : null;
  }
}

function volatilityText(metrics: RiskMetrics | null): string {
  return metrics?.volatility_percent != null ? formatPercent(metrics.volatility_percent, 1) : "—";
}

function DrawdownCell({ metrics }: Readonly<{ metrics: RiskMetrics | null }>) {
  if (metrics?.return_percent == null) return <>—</>;
  if (!metrics.drawdown) return <>Sem queda</>;
  return (
    <span className="risk-dd" title={`Do pico ao fundo: ${drawdownDates(metrics.drawdown)}`}>
      <span>{formatSignedPercent(metrics.drawdown.depth_percent, 2)}</span>
      <span className="risk-dd__dates">{drawdownShort(metrics.drawdown)}</span>
    </span>
  );
}

const metricsOf = (row: Row) => (row.kind === "asset" ? row.asset.metrics : row.metrics);

/** O ativo da linha; `undefined` nas linhas de referência, que ficam no topo e não entram na ordem. */
const assetOf = (row: Row) => (row.kind === "asset" ? row.asset : undefined);

/**
 * A ordem da tabela por ativo (`risco.ativos`): o padrão é a parte do risco, a
 * pergunta da página, do maior para o menor; o empate fica pelo peso (a ordem
 * de entrada). A escolha antiga "Peso" do segmentado vira a ordem pelo peso.
 */
const ASSETS_SORT: SortSpec<Row> = {
  id: "risco.ativos",
  defaultIs: { by: "share", dir: "desc" },
  fields: [
    { key: "label", label: "Ativo", kind: "text", value: (row) => assetOf(row)?.label },
    { key: "share", label: "Parte do risco", kind: "number", value: (row) => assetOf(row)?.risk_share_percent },
    { key: "weight", label: "Peso", kind: "number", value: (row) => assetOf(row)?.weight_percent },
    { key: "volatility", label: "Volatilidade ao ano", kind: "number", value: (row) => metricsOf(row)?.volatility_percent },
    { key: "return", label: "Retorno", kind: "number", value: (row) => metricsOf(row)?.return_percent },
    { key: "drawdown", label: "Maior queda", kind: "number", value: (row) => metricsOf(row)?.drawdown?.depth_percent },
  ],
};

/** A classe da linha: a carteira e o Ibovespa de referência (o último deles fecha o bloco), o ativo sem número esmaecido. */
function rowClass(row: Row, lastReference: string, pointed: string | null): string | undefined {
  if (row.kind === "reference") return row.key === lastReference ? "risk-row--reference risk-row--last-reference" : "risk-row--reference";
  const classes = [row.asset.status === "ok" ? null : "risk-row--muted", row.key === pointed ? "is-pointed" : null].filter(Boolean);
  return classes.length > 0 ? classes.join(" ") : undefined;
}

/**
 * As colunas da tabela por ativo; `risk` traz os limites e o modelo da
 * carteira de hoje. Cada termo é marcado uma vez, no cabeçalho da coluna
 * ("Parte do risco" e "Maior queda" pelo próprio rótulo).
 */
function assetColumns(risk: Risk): DataColumn<Row>[] {
  return [
    {
      key: "label",
      sortBy: "label",
      label: "Ativo",
      rowHeader: true,
      cell: (row) => {
        if (row.kind === "reference") return <span className="risk-ref">{row.label}</span>;
        const note = statusNote(row.asset, risk);
        return (
          <span className="risk-asset">
            <span>{row.asset.label}</span>
            {note && <span className="risk-asset__note">{note}</span>}
          </span>
        );
      },
    },
    {
      key: "share",
      sortBy: "share",
      label: "Parte do risco",
      align: "end",
      cell: (row) => {
        if (row.kind === "reference") return row.key === "portfolio" && risk.model ? "100%" : "—";
        const share = row.asset.risk_share_percent;
        if (share === null) return "—";
        return (
          <span className="risk-share">
            <span className="risk-share__bar" aria-hidden="true">
              <span className="chart-grow-x" style={{ width: `${Math.min(Math.max(share, 0), 100)}%` }} />
            </span>
            {formatPercent(share, 1)}
          </span>
        );
      },
    },
    {
      key: "weight",
      sortBy: "weight",
      label: "Peso",
      align: "end",
      cell: (row) => (row.kind === "asset" ? formatPercent(row.asset.weight_percent, 1) : "—"),
    },
    {
      key: "volatility",
      sortBy: "volatility",
      label: "Volatilidade",
      header: <Term>Volatilidade ao ano</Term>,
      align: "end",
      cell: (row) => volatilityText(metricsOf(row)),
    },
    {
      key: "return",
      sortBy: "return",
      label: "Retorno",
      header: <Term id="rentabilidade">Retorno</Term>,
      align: "end",
      cell: (row) => {
        const value = metricsOf(row)?.return_percent;
        return value == null ? "—" : formatSignedPercent(value, 2);
      },
    },
    {
      key: "drawdown",
      sortBy: "drawdown",
      label: "Maior queda",
      align: "end",
      cell: (row) => <DrawdownCell metrics={metricsOf(row)} />,
    },
  ];
}

/**
 * A tabela por ativo, inteira: todos os ativos, com a carteira e o Ibovespa de
 * referência fixos no topo. A ordem padrão é a da parte do risco (a pergunta da
 * página); qualquer coluna ordena, e a escolha fica lembrada.
 */
export function AssetsPanel({ risk }: Readonly<{ risk: Risk }>) {
  const pointed = usePointedAsset();
  const sort = useSort(ASSETS_SORT, { count: risk.assets.length });
  // Entram pelo peso (a ordem da Carteira): é ele que desempata a parte do risco.
  const assetRows: Row[] = byWeight(risk.assets).map((asset) => ({ kind: "asset", key: asset.asset_id, asset }));
  const ordered = useStableOrder(assetRows, (row) => row.key, ASSETS_SORT, sort.state);
  const rows: Row[] = [
    { kind: "reference", key: "portfolio", label: "Sua carteira", metrics: risk.portfolio },
    ...(risk.benchmark ? [{ kind: "reference" as const, key: "benchmark", label: risk.benchmark.label, metrics: risk.benchmark }] : []),
    ...ordered,
  ];
  const lastReference = risk.benchmark ? "benchmark" : "portfolio";
  // A linha apontada, pela chave da linha (a ordem do DOM muda com a ordem da tabela; o DataTable não leva evento por linha).
  const pointRow = (target: EventTarget | null) => {
    const key = target instanceof Element ? target.closest<HTMLElement>("tbody tr[data-key]")?.dataset.key : undefined;
    pointed.set(key !== undefined && assetRows.some((row) => row.key === key) ? key : null);
  };
  return (
    <Panel
      title="Por ativo"
      subtitle={`${risk.assets.length} ativos, ${orderPhrase(ASSETS_SORT, sort.state)}`}
      flush
      info={
        <>
          Volatilidade, retorno e queda de cada ativo na janela, com os proventos e em reais. A parte do risco é quanto da
          oscilação da carteira de hoje vem de cada ativo: peso × o quanto ele anda com a carteira, dividido pela
          oscilação dela (as partes somam 100%; negativa quando o ativo anda contra o resto).
        </>
      }
      infoLabel="Como se calcula cada coluna"
    >
      <div className="risk-table__rows" onPointerOver={(event) => pointRow(event.target)} onPointerLeave={() => pointed.set(null)}>
        <DataTable
          className="risk-table"
          caption={`Risco por ativo em ${windowLabel(risk.window)}, com a carteira e o Ibovespa de referência no topo.`}
          columns={assetColumns(risk)}
          rows={rows}
          rowKey={(row) => row.key}
          sorting={sort}
          rowClassName={(row) => rowClass(row, lastReference, pointed.key)}
        />
      </div>
      <HowToRead
        className="risk-table__how"
        yours={assetsReading(risk.assets) ?? undefined}
        measures={ASSETS_HOW.measures}
        scale={ASSETS_HOW.scale}
      />
    </Panel>
  );
}
