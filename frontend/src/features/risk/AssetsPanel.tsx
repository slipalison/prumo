import type { AssetRisk, Risk, RiskMetrics } from "../../api/riskTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import { useViewChoice } from "../../lib/viewChoice";
import { usePointedAsset } from "./pointedAsset";
import { drawdownDates, drawdownShort, windowLabel } from "./riskFormat";
import { ASSETS_HOW } from "./riskHowTo";
import { assetsReading, byRiskShare, byWeight } from "./riskStory";

/** A ordem da tabela por ativo: pela parte do risco (a pergunta da página) ou pelo peso (como na Carteira). */
type TableOrder = "risco" | "peso";
const TABLE_ORDERS: ReadonlyArray<{ id: TableOrder; label: string }> = [
  { id: "risco", label: "Parte do risco" },
  { id: "peso", label: "Peso" },
];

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
      label: "Peso",
      align: "end",
      cell: (row) => (row.kind === "asset" ? formatPercent(row.asset.weight_percent, 1) : "—"),
    },
    {
      key: "volatility",
      label: "Volatilidade",
      header: <Term>Volatilidade ao ano</Term>,
      align: "end",
      cell: (row) => volatilityText(metricsOf(row)),
    },
    {
      key: "return",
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
      label: "Maior queda",
      align: "end",
      cell: (row) => <DrawdownCell metrics={metricsOf(row)} />,
    },
  ];
}

/**
 * A tabela por ativo, inteira: todos os ativos, com a carteira e o Ibovespa de
 * referência no topo. A ordem principal é a da parte do risco (a pergunta da
 * página); a outra, a do peso, é a da Carteira.
 */
export function AssetsPanel({ risk }: Readonly<{ risk: Risk }>) {
  const [order, setOrder] = useViewChoice<TableOrder>("risco.por-ativo", ["risco", "peso"], "risco");
  const pointed = usePointedAsset();
  const assets = order === "risco" ? byRiskShare(risk.assets) : byWeight(risk.assets);
  const rows: Row[] = [
    { kind: "reference", key: "portfolio", label: "Sua carteira", metrics: risk.portfolio },
    ...(risk.benchmark ? [{ kind: "reference" as const, key: "benchmark", label: risk.benchmark.label, metrics: risk.benchmark }] : []),
    ...assets.map((asset) => ({ kind: "asset" as const, key: asset.asset_id, asset })),
  ];
  const sorted = order === "risco" ? "da maior parte do risco para a menor" : "do maior peso para o menor";
  const lastReference = risk.benchmark ? "benchmark" : "portfolio";
  // A linha apontada, pela ordem das linhas do corpo da tabela (o DataTable não leva evento por linha).
  const pointRow = (target: EventTarget | null) => {
    const tr = target instanceof Element ? target.closest("tbody tr") : null;
    const index = tr?.parentElement ? [...tr.parentElement.children].indexOf(tr) : -1;
    const row = rows[index];
    pointed.set(row?.kind === "asset" ? row.key : null);
  };
  return (
    <Panel
      title="Por ativo"
      subtitle={`${risk.assets.length} ativos, ${sorted}`}
      flush
      info={
        <>
          Volatilidade, retorno e queda de cada ativo na janela, com os proventos e em reais. A parte do risco é quanto da
          oscilação da carteira de hoje vem de cada ativo: peso × o quanto ele anda com a carteira, dividido pela
          oscilação dela (as partes somam 100%; negativa quando o ativo anda contra o resto).
        </>
      }
      infoLabel="Como se calcula cada coluna"
      actions={<Segmented label="Ordem da tabela" options={TABLE_ORDERS} value={order} onChange={setOrder} />}
    >
      <div className="risk-table__rows" onPointerOver={(event) => pointRow(event.target)} onPointerLeave={() => pointed.set(null)}>
        <DataTable
          className="risk-table"
          caption={`Risco por ativo em ${windowLabel(risk.window)}, ${sorted}, com a carteira e o Ibovespa de referência`}
          columns={assetColumns(risk)}
          rows={rows}
          rowKey={(row) => row.key}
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
