import { errorMessage } from "../../api/client";
import { usePerformanceAttribution } from "../../api/performance";
import type { AssetAttribution, Attribution, PerformancePeriod } from "../../api/performanceTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { CLASS_META } from "../../lib/assetClasses";
import { isoDay, spansYears } from "../../lib/dates";
import { formatPercent, formatSignedPercent, formatSignedPoints } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { sortRows, type SortSpec } from "../../lib/sort";
import { useSort } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { assetBars, partialNote, type BarRow, type Range } from "./attributionRows";
import { ATTRIBUTION_HOW } from "./performanceHowTo";
import { attributionReading, attributionTitle, TITLE_NEGATIVE_PP, type ContributionLine } from "./performanceStory";

type View = "classes" | "assets";

/** O painel no `useViewChoice`: Por classe (a principal) ou Por ativo. */
const ATTRIBUTION_VIEW = "desempenho.atribuicao";

const VIEWS: ReadonlyArray<{ id: View; label: string }> = [
  { id: "classes", label: "Por classe" },
  { id: "assets", label: "Por ativo" },
];

const INFO =
  "Quanto cada classe (ou ativo) fez da rentabilidade da carteira no período, em pontos percentuais: a cada dia, o peso que tinha na véspera vezes o que rendeu no dia, com os proventos que pagou. Os dias se encadeiam pelo quanto a carteira já tinha crescido, então as linhas somam exatamente a rentabilidade da carteira pelo método de cotas, a mesma do gráfico contra o CDI. Ativo vendido no meio conta pelos dias em que esteve; o provento pago depois da venda entra na contribuição dele. O peso médio é o de cada dia do período; a rentabilidade, a do ativo nos dias em que teve dinheiro. É fato sobre o período, não indicação de compra ou venda.";

/**
 * De onde veio o retorno: a contribuição de cada classe (ou de cada ativo)
 * para a rentabilidade da carteira no período da tela (docs/desempenho.md,
 * "De onde veio o retorno"). O título diz quem mais trouxe e quem mais tirou;
 * as barras divergem do zero, cinza, a do título em dourado, e a última linha
 * é a carteira (a soma fecha). "Por ativo" traz os que mais trouxeram e os
 * que mais tiraram, os outros somados, e a tabela inteira aberta embaixo.
 */
export function AttributionPanel({ period }: Readonly<{ period: PerformancePeriod }>) {
  const money = useMoney();
  const query = usePerformanceAttribution(period);
  const [view, setView] = useViewChoice<View>(ATTRIBUTION_VIEW, ["classes", "assets"], "classes");
  const data = query.data;
  const range = data?.window;
  const lines = data ? linesOf(data, view) : [];
  const title = data
    ? attributionTitle(lines, data.total_pp, period, data.window, TITLE_NEGATIVE_PP[view])
    : "De onde veio a rentabilidade";
  const who = view === "classes" ? "cada classe" : "cada ativo";
  return (
    <Panel
      className="attribution-card"
      title={title}
      subtitle={
        <>
          <Term id="atribuicao">Contribuição</Term> de {who} para a rentabilidade da carteira, em{" "}
          <Term id="pp">pontos percentuais</Term>
          {range && `, de ${isoDay(range.from, true)} a ${isoDay(range.to, true)}`}
        </>
      }
      info={INFO}
      infoLabel="Como se calcula a contribuição"
      actions={<Segmented label="Visão da contribuição" options={VIEWS} value={view} onChange={setView} />}
    >
      {query.isPending && <Skeleton height={180} radius={14} />}
      {query.isError && (
        <div className="perf-classes__error" role="alert">
          <p className="field__hint">Não consegui carregar a contribuição: {errorMessage(query.error)}</p>
          <button type="button" className="chip" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </div>
      )}
      {data && <AttributionView data={data} view={view} title={title} />}
      <HowToRead
        yours={(data && attributionReading(lines, data.total_pp, period, data.window, money)) ?? undefined}
        measures={ATTRIBUTION_HOW.measures}
        scale={ATTRIBUTION_HOW.scale}
      />
    </Panel>
  );
}

/** As linhas do título, com o nome que a tela mostra. */
function linesOf(data: Attribution, view: View): ContributionLine[] {
  if (view === "classes") {
    return data.classes.map((c) => ({ label: CLASS_META[c.asset_class].label, contribution: c.contribution_pp }));
  }
  return data.assets.map((a) => ({ label: a.label, contribution: a.contribution_pp }));
}

type AttributionViewProps = {
  data: Attribution;
  view: View;
  /** O título-conclusão: o resumo das barras para o leitor de tela começa por ele. */
  title: string;
};

/** O corpo do painel, pelo dado pronto: outra tela pode montá-lo de novo. */
export function AttributionView({ data, view, title }: Readonly<AttributionViewProps>) {
  const range = data.window;
  if (!range || data.total_pp === null || (data.classes.length === 0 && data.assets.length === 0)) {
    return <p className="field__hint">A contribuição aparece com dois fechamentos no período.</p>;
  }
  const withYear = spansYears(range.from, range.to);
  if (view === "classes") {
    const rows: BarRow[] = data.classes.map((c) => ({
      key: c.asset_class,
      label: CLASS_META[c.asset_class].label,
      value: c.contribution_pp,
      share: c,
      note: partialNote(c, range, withYear),
    }));
    return <ContributionBars rows={rows} total={data.total_pp} title={title} details />;
  }
  return (
    <div className="attribution-assets">
      <ContributionBars rows={assetBars(data.assets, range, withYear)} total={data.total_pp} title={title} />
      <AssetTable assets={data.assets} range={range} withYear={withYear} />
    </div>
  );
}

type ContributionBarsProps = {
  rows: readonly BarRow[];
  /** A rentabilidade da carteira, em %: a última linha, a soma das outras. */
  total: number;
  title: string;
  /** Mostra o peso médio e a rentabilidade ao lado de cada barra (por classe). */
  details?: boolean;
};

/**
 * Barras divergentes a partir do zero, em p.p.: cinza, a linha do título em
 * dourado (a que mais trouxe, ou a que mais tirou quando a carteira caiu), o
 * valor escrito na ponta; a última é a carteira, contornada (é a soma, não uma
 * parte). A cor e o lado da barra nunca são a única pista: o valor vai escrito
 * com o sinal, e o leitor de tela ouve a lista.
 */
export function ContributionBars({ rows, total, title, details = false }: Readonly<ContributionBarsProps>) {
  const values = [...rows.map((r) => r.value), total];
  const low = Math.min(0, ...values);
  const high = Math.max(0, ...values);
  const span = high - low || 1;
  const at = (value: number) => ((value - low) / span) * 100;
  const zero = at(0);
  const lead = focusOf(rows, total);
  const bar = (value: number, index: number, className: string) => {
    const left = Math.min(at(value), zero);
    const width = Math.abs(at(value) - zero);
    return (
      <span className="contrib-bars__track" aria-hidden="true">
        <span className="contrib-bars__zero" />
        {width > 0 && (
          // Cresce a partir do zero: da esquerda quando somou, da direita quando tirou.
          <span
            className={`${className} chart-grow-x${value < 0 ? " chart-grow-x--end" : ""}`}
            style={{ left: `${left}%`, width: `${width}%`, ...staggerIndex(index) }}
          />
        )}
      </span>
    );
  };
  return (
    <div className={`contrib-bars${details ? " has-details" : ""}`} style={{ ["--contrib-zero" as string]: `${zero}%` }}>
      {details && (
        <div className="contrib-bars__head" aria-hidden="true">
          <span />
          <span />
          <span>Contribuição</span>
          <span>Peso médio</span>
          <span>Rentabilidade</span>
        </div>
      )}
      {/* `.chart-marks`: a linha apontada (ponteiro, toque) fica e as outras recuam, com o nome e o número legíveis. */}
      <ul className="contrib-bars__list chart-marks" aria-label={`${title}. Contribuição de cada linha, em pontos percentuais`}>
        {rows.map((row, index) => (
          <li
            key={row.key}
            className={`contrib-bars__row chart-mark${row.key === lead ? " is-focus" : ""}${row.rest ? " is-rest" : ""}`}
          >
            <span className="contrib-bars__name">
              {row.label}
              {row.note && <span className="contrib-bars__note">{row.note}</span>}
            </span>
            {bar(row.value, index, "contrib-bars__bar")}
            <span className="contrib-bars__value">{formatSignedPoints(row.value, 2)}</span>
            {details && row.share && (
              <>
                <span className="contrib-bars__detail">
                  <span className="contrib-bars__detail-label">peso médio </span>
                  {formatPercent(row.share.average_weight_percent, 1)}
                </span>
                <span className="contrib-bars__detail">
                  <span className="contrib-bars__detail-label">rendeu </span>
                  {row.share.return_percent === null ? "—" : formatSignedPercent(row.share.return_percent, 2)}
                </span>
              </>
            )}
          </li>
        ))}
        <li className="contrib-bars__row chart-mark is-total">
          <span className="contrib-bars__name">Sua carteira</span>
          {bar(total, rows.length, "contrib-bars__bar is-total")}
          <span className="contrib-bars__value">{formatSignedPoints(total, 2)}</span>
          {details && (
            <>
              <span className="contrib-bars__detail">
                <span className="contrib-bars__detail-label">peso </span>
                {formatPercent(100, 1)}
              </span>
              <span className="contrib-bars__detail">
                <span className="contrib-bars__detail-label">rendeu </span>
                {formatSignedPercent(total, 2)}
              </span>
            </>
          )}
        </li>
      </ul>
    </div>
  );
}

/** A linha do título: a que mais trouxe; na queda, a que mais tirou. */
function focusOf(rows: readonly BarRow[], total: number): string | null {
  const real = rows.filter((r) => !r.rest);
  const [first] = real;
  if (!first) return null;
  const pick = total < 0
    ? real.reduce((a, b) => (b.value < a.value ? b : a), first)
    : real.reduce((a, b) => (b.value > a.value ? b : a), first);
  if (total < 0 ? pick.value >= 0 : pick.value <= 0) return null;
  return pick.key;
}

/**
 * A ordem da tabela por ativo (docs/design.md, "Ordenar tabelas e listas"):
 * por padrão, da maior contribuição para a menor, como as barras.
 */
const ASSET_SORT: SortSpec<AssetAttribution> = {
  id: "desempenho.atribuicao.ativos",
  defaultIs: { by: "contribution", dir: "desc" },
  fields: [
    { key: "label", label: "Ativo", kind: "text", value: (row) => row.label },
    { key: "contribution", label: "Contribuição", kind: "number", value: (row) => row.contribution_pp },
    { key: "weight", label: "Peso médio", kind: "number", value: (row) => row.average_weight_percent },
    { key: "return", label: "Rentabilidade", kind: "number", value: (row) => row.return_percent },
  ],
};

/** A tabela inteira, por ativo: da maior contribuição para a menor, ou na ordem escolhida. */
function AssetTable({
  assets,
  range,
  withYear,
}: Readonly<{ assets: readonly AssetAttribution[]; range: Range; withYear: boolean }>) {
  const sort = useSort(ASSET_SORT, { count: assets.length });
  // A entrada já na ordem padrão: é ela que desempata.
  const byContribution = [...assets].sort((a, b) => b.contribution_pp - a.contribution_pp);
  const rows = sortRows(byContribution, ASSET_SORT, sort.state);
  return (
    <DataTable
      caption="Contribuição, peso médio e rentabilidade de cada ativo no período"
      columns={assetColumns(range, withYear)}
      rows={rows}
      rowKey={(row) => row.asset_id}
      className="attribution-table"
      empty="Nenhum ativo teve patrimônio no período."
      sorting={sort}
    />
  );
}

/** As colunas da tabela por ativo. */
function assetColumns(range: Range, withYear: boolean): DataColumn<AssetAttribution>[] {
  return [
    {
      key: "asset",
      label: "Ativo",
      rowHeader: true,
      sortBy: "label",
      cell: (row) => {
        const note = partialNote(row, range, withYear);
        return (
          <span className="perf-classes__name">
            {row.label}
            <span className="perf-classes__note">
              {CLASS_META[row.asset_class].label}
              {note && ` · ${note}`}
            </span>
          </span>
        );
      },
    },
    {
      key: "contribution",
      label: "Contribuição",
      align: "end",
      sortBy: "contribution",
      cell: (row) => <strong className="perf-classes__return">{formatSignedPoints(row.contribution_pp, 2)}</strong>,
    },
    {
      key: "weight",
      label: "Peso médio",
      align: "end",
      sortBy: "weight",
      cell: (row) => formatPercent(row.average_weight_percent, 1),
    },
    {
      key: "return",
      label: "Rentabilidade",
      align: "end",
      sortBy: "return",
      cell: (row) =>
        row.return_percent === null ? (
          <span className="perf-classes__missing">sem dia com dinheiro</span>
        ) : (
          formatSignedPercent(row.return_percent, 2)
        ),
    },
  ];
}
