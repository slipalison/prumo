import { errorMessage } from "../../api/client";
import { usePerformanceClasses } from "../../api/performance";
import type { ClassPerformance, ClassesPerformance, PerformancePeriod } from "../../api/performanceTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Delta } from "../../components/Delta";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { ASSET_CLASSES, CLASS_META } from "../../lib/assetClasses";
import { isoDay, spansYears } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { sortRows, type SortSpec } from "../../lib/sort";
import { excessOver } from "../../lib/story";
import { useSort } from "../../lib/useSort";
import { classesTitle } from "./performanceStory";

const INFO =
  "Cada classe pelo mesmo método de cotas da carteira, como se fosse uma carteira só dela: o aporte não conta como ganho e os proventos contam como retorno. O peso é a parte do patrimônio no fim do período. O índice da classe é medido na mesma janela (IFIX para FIIs, Ibovespa para Ações Nacionais, CDI para Renda Fixa, S&P 500 em reais para Ações Internacionais e REITs, Bitcoin em reais para Criptomoedas), e a diferença é composta, como a do CDI no topo da tela. Os índices de fora vão em reais pelo dólar do dia, como a classe: o câmbio entra nos dois. Renda Fixa Internacional ainda não tem um índice no Prumo.";

/**
 * Por classe: que classe rendeu mais ou menos que o índice dela no período da
 * tela (docs/desempenho.md, "Por classe"). O título conta quantas bateram o
 * índice; cada linha traz o peso, a rentabilidade e a diferença contra o
 * índice (`Delta`, que leva o tom: a rentabilidade sozinha fica sem cor).
 */
export function ClassReturnsPanel({ period }: Readonly<{ period: PerformancePeriod }>) {
  const query = usePerformanceClasses(period);
  const data = query.data;
  const range = data?.window;
  return (
    <Panel
      className="classes-card"
      title={data ? classesTitle(data, period) : "Por classe"}
      subtitle={
        range
          ? `Rentabilidade de cada classe e do índice dela, de ${isoDay(range.from, true)} a ${isoDay(range.to, true)}`
          : undefined
      }
      info={INFO}
      infoLabel="Como se calcula o desempenho por classe"
    >
      {query.isPending && <Skeleton height={160} radius={14} />}
      {query.isError && (
        <div className="perf-classes__error" role="alert">
          <p className="field__hint">Não consegui carregar as classes: {errorMessage(query.error)}</p>
          <button type="button" className="chip" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </div>
      )}
      {data && <ClassTable data={data} />}
    </Panel>
  );
}

/** A diferença contra o índice da classe, pela mesma conta da célula; sem índice ou sem dado, sem número. */
function versusOf(row: ClassPerformance): number | null {
  const index = row.benchmark?.return_percent;
  return index === null || index === undefined ? null : excessOver(row.return_percent, index);
}

/**
 * A ordem da tabela por classe (docs/design.md, "Ordenar tabelas e listas"):
 * por padrão, do maior peso para o menor (o que mais pesa no resultado vem
 * primeiro); a classe ordena na ordem das classes do Prumo.
 */
const CLASS_SORT: SortSpec<ClassPerformance> = {
  id: "desempenho.classes",
  defaultIs: { by: "weight", dir: "desc" },
  fields: [
    {
      key: "class",
      label: "Classe",
      kind: "ordinal",
      rank: ASSET_CLASSES,
      value: (row) => row.asset_class,
      phrases: ["Na ordem das classes", "Na ordem inversa das classes"],
    },
    { key: "weight", label: "Peso", kind: "number", value: (row) => row.weight_percent },
    { key: "return", label: "Rentabilidade", kind: "number", value: (row) => row.return_percent },
    { key: "versus", label: "Contra o índice", kind: "number", value: versusOf },
    { key: "value", label: "Patrimônio", kind: "number", value: (row) => row.market_value },
  ],
};

function ClassTable({ data }: Readonly<{ data: ClassesPerformance }>) {
  const money = useMoney();
  const range = data.window;
  const withYear = spansYears(range?.from, range?.to);
  const sort = useSort(CLASS_SORT, { count: data.classes.length });
  // A entrada na ordem padrão (do maior peso para o menor): é ela que desempata.
  const byWeight = [...data.classes].sort((a, b) => b.weight_percent - a.weight_percent);
  const rows = sortRows(byWeight, CLASS_SORT, sort.state);
  return (
    <DataTable
      caption="Peso, rentabilidade e diferença contra o índice de cada classe no período"
      columns={columns(money, range, withYear)}
      rows={rows}
      rowKey={(row) => row.asset_class}
      className="perf-classes"
      empty="Nenhuma classe teve patrimônio no período."
      sorting={sort}
    />
  );
}

/** Quando a classe não mede o período inteiro: entrou ou zerou no meio dele. */
function partialNote(row: ClassPerformance, range: ClassesPerformance["window"], withYear: boolean): string | null {
  if (row.full_window || !range) return null;
  if (row.from > range.from) return `desde ${isoDay(row.from, withYear)}`;
  if (row.to < range.to) return `até ${isoDay(row.to, withYear)}`;
  return null;
}

/** A diferença contra o índice da classe, com o índice entre parênteses; sem índice (ou sem dado), dito em texto. */
function VersusIndex({ row }: Readonly<{ row: ClassPerformance }>) {
  const index = row.benchmark;
  if (!index) return <span className="perf-classes__missing">sem índice de referência</span>;
  if (index.return_percent === null) {
    return <span className="perf-classes__missing">{index.label} sem dado no período</span>;
  }
  return (
    <Delta
      className="perf-classes__delta"
      value={excessOver(row.return_percent, index.return_percent)}
      format={(v) => formatPercent(v, 2)}
      reference={`do ${index.label}`}
      equal={`igual ao ${index.label}`}
      note={`(${formatSignedPercent(index.return_percent, 2)})`}
    />
  );
}

function columns(
  money: Money,
  range: ClassesPerformance["window"],
  withYear: boolean,
): DataColumn<ClassPerformance>[] {
  return [
    {
      key: "class",
      label: "Classe",
      sortBy: "class",
      rowHeader: true,
      cell: (row) => {
        const note = partialNote(row, range, withYear);
        return (
          <span className="perf-classes__name">
            {CLASS_META[row.asset_class].label}
            {note && <span className="perf-classes__note">{note}</span>}
          </span>
        );
      },
    },
    {
      key: "weight",
      label: "Peso",
      sortBy: "weight",
      align: "end",
      cell: (row) => (
        <span className="perf-classes__weight">
          <span className="perf-classes__bar" aria-hidden="true">
            <span className="chart-grow-x" style={{ width: `${Math.min(Math.max(row.weight_percent, 0), 100)}%` }} />
          </span>
          {formatPercent(row.weight_percent, 1)}
        </span>
      ),
    },
    {
      key: "return",
      label: "Rentabilidade",
      sortBy: "return",
      align: "end",
      cell: (row) => <strong className="perf-classes__return">{formatSignedPercent(row.return_percent, 2)}</strong>,
    },
    {
      key: "versus",
      label: "Contra o índice",
      sortBy: "versus",
      cell: (row) => <VersusIndex row={row} />,
    },
    {
      key: "value",
      label: "Patrimônio",
      sortBy: "value",
      align: "end",
      wideOnly: true,
      cell: (row) => money.brl(row.market_value),
    },
  ];
}
