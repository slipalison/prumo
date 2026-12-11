import { useId } from "react";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Grid, Panel, StatStrip } from "../../components/Layout";
import { CountUp } from "../../components/CountUp";
import { MoneyInput } from "../../components/MoneyInput";
import { Term } from "../../components/Term";
import { incomeByYield, incomeNeed } from "../../lib/calculators";
import { formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { sortRows, type SortSpec } from "../../lib/sort";
import { useSort } from "../../lib/useSort";
import { incomeProgress, incomeTitle } from "./calculatorsStory";
import { DecimalField } from "./Fields";
import { CoverageMeter } from "./ResultMeter";
import { useEditable } from "./useEditable";

type Prefill = {
  /** O patrimônio de hoje. */
  current: number;
  /** O rendimento líquido da carteira de hoje, em % ao ano (`null` sem proventos). */
  portfolioYield: number | null;
};

/** O rendimento de partida quando a carteira ainda não tem um medido. */
const DEFAULT_YIELD = 8;
const COMPARED_YIELDS = [4, 6, 8, 10, 12];

/** Uma linha da tabela: o rendimento, o patrimônio que ele pede e quanto falta do de hoje (a mesma conta da célula). */
type Row = { yieldPercent: number; required: number; missing: number };

/**
 * A ordem da tabela "a mesma renda a outros rendimentos" (`calc.renda-rendimentos`):
 * do menor rendimento para o maior, como a conta lê; qualquer coluna ordena.
 */
const YIELDS_SORT: SortSpec<Row> = {
  id: "calc.renda-rendimentos",
  defaultIs: { by: "yield", dir: "asc" },
  fields: [
    { key: "yield", label: "Rendimento ao ano", kind: "number", first: "asc", value: (row) => row.yieldPercent },
    { key: "required", label: "Patrimônio necessário", kind: "number", value: (row) => row.required },
    { key: "missing", label: "Falta do que você tem", kind: "number", value: (row) => row.missing },
  ],
};

/**
 * Renda com proventos: quanto patrimônio paga R$ X por mês a um rendimento que
 * a pessoa escolhe (proventos de 12 meses ÷ patrimônio). O rendimento é
 * premissa dela: o Prumo não diz qual é o "certo", e mostra a mesma conta em
 * alguns outros lado a lado.
 */
export function IncomeCalculator({ prefill }: Readonly<{ prefill: Prefill }>) {
  const money = useMoney();
  const ids = { income: useId(), current: useId() };
  const [income, setIncome] = useEditable(5000);
  const [current, setCurrent] = useEditable(prefill.current);
  const [yieldPercent, setYield] = useEditable(prefill.portfolioYield ? Math.round(prefill.portfolioYield * 10) / 10 : DEFAULT_YIELD);

  const need = incomeNeed(income, yieldPercent, current);
  const compared: Row[] = incomeByYield(income, [...new Set([...COMPARED_YIELDS, yieldPercent])].sort((a, b) => a - b)).map((row) => ({
    ...row,
    missing: Math.max(0, row.required - current),
  }));
  const sort = useSort(YIELDS_SORT, { count: compared.length });
  const columns: DataColumn<Row>[] = [
    { key: "yield", sortBy: "yield", label: "Rendimento ao ano", rowHeader: true, cell: (row) => formatPercent(row.yieldPercent) },
    { key: "required", sortBy: "required", label: "Patrimônio necessário", align: "end", cell: (row) => money.brl(row.required) },
    { key: "missing", sortBy: "missing", label: "Falta do que você tem", align: "end", cell: (row) => money.brl(row.missing) },
  ];

  return (
    <Grid cols="main-aside" alignStart className="calc-grid">
      <Panel
        title={incomeTitle(income, yieldPercent, need, money)}
        subtitle={
          <>
            Pelo <Term id="rendimento-proventos">rendimento em proventos</Term> que você escolher; ele muda de ano para ano
          </>
        }
        info="Patrimônio necessário = renda por mês × 12 ÷ rendimento ao ano. O rendimento é o que o patrimônio paga em proventos (já líquido, se você quiser a renda líquida). Provento não é garantido: a empresa ou o fundo pode pagar menos, ou mais."
        infoLabel="Como a conta é feita"
        className="calc-result"
      >
        {need && (
          <>
            <StatStrip
              inset
              items={[
                { label: "Patrimônio necessário", value: <CountUp value={need.required} />, tone: "gold" },
                { label: "Você tem", value: <CountUp value={current} />, detail: `${formatPercent(need.covered * 100, 0)} da renda` },
                { label: "Falta", value: <CountUp value={need.missing} /> },
              ]}
            />
            <CoverageMeter covered={need.covered} />
            <p>{incomeProgress(need, money)}</p>
          </>
        )}
        <DataTable
          caption="A mesma renda a outros rendimentos"
          columns={columns}
          rows={sortRows(compared, YIELDS_SORT, sort.state)}
          rowKey={(row) => String(row.yieldPercent)}
          sorting={sort}
        />
      </Panel>
      <Panel title="Premissas" subtitle="Troque à vontade; o resultado acompanha" compact>
        <div className="calc-form">
          <MoneyInput id={ids.income} label="Renda que quer por mês" value={income} onChange={setIncome} />
          <DecimalField
            label="Rendimento em proventos"
            value={yieldPercent}
            onChange={setYield}
            suffix="% ao ano"
            min={0.1}
            max={50}
            hint={
              prefill.portfolioYield
                ? `Você escolhe. O rendimento líquido da sua carteira hoje é de ${formatPercent(prefill.portfolioYield)} ao ano.`
                : "Você escolhe: proventos de 12 meses ÷ patrimônio."
            }
          />
          <MoneyInput id={ids.current} label="Patrimônio de hoje" value={current} onChange={setCurrent} />
        </div>
      </Panel>
    </Grid>
  );
}
