import { useId } from "react";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Grid, Panel, StatStrip } from "../../components/Layout";
import { MoneyInput } from "../../components/MoneyInput";
import { CountUp } from "../../components/CountUp";
import { Term } from "../../components/Term";
import { futureValue, monthsToTarget, yearByYear, type YearRow } from "../../lib/calculators";
import { useMoney } from "../../lib/privacy";
import { sortRows, type SortSpec } from "../../lib/sort";
import { useSort } from "../../lib/useSort";
import { compoundTitle } from "./calculatorsStory";
import { DecimalField } from "./Fields";
import { SplitMeter } from "./ResultMeter";
import { useEditable } from "./useEditable";

type Prefill = { initial: number; monthly: number };

const MAX_YEARS = 60;

/** Os anos que a tabela mostra: todos até 15; depois, de 5 em 5 e o último. */
function shownYears(rows: YearRow[]): YearRow[] {
  if (rows.length <= 15) return rows;
  return rows.filter((row) => row.year % 5 === 0 || row.year === rows.length);
}

/**
 * A ordem da tabela ano a ano (`calc.juros-compostos`): do primeiro ano ao
 * último, como a conta corre; qualquer coluna ordena o que a tabela mostra.
 */
const YEARS_SORT: SortSpec<YearRow> = {
  id: "calc.juros-compostos",
  defaultIs: { by: "year", dir: "asc" },
  fields: [
    { key: "year", label: "Ano", kind: "ordinal", value: (row) => row.year, phrases: ["Do primeiro ano ao último", "Do último ano ao primeiro"] },
    { key: "invested", label: "Você pôs", kind: "number", value: (row) => row.invested },
    { key: "interest", label: "Juros", kind: "number", value: (row) => row.interest },
    { key: "balance", label: "Saldo", kind: "number", value: (row) => row.balance },
  ],
};

/**
 * Juros compostos: quanto tempo até um valor, ou quanto vira em N anos, com
 * o que a pessoa já tem, o que aporta por mês e a taxa que ela escolher. A conta
 * é um cenário com as premissas à vista, não uma promessa.
 */
export function CompoundCalculator({ prefill }: Readonly<{ prefill: Prefill }>) {
  const money = useMoney();
  const ids = { initial: useId(), monthly: useId(), target: useId() };
  const [initial, setInitial] = useEditable(prefill.initial);
  const [monthly, setMonthly] = useEditable(prefill.monthly);
  const [target, setTarget] = useEditable(0);
  const [rate, setRate] = useEditable(8);
  const [years, setYears] = useEditable(20);

  const input = { initial, monthly, annualRate: rate };
  const horizon = Math.min(Math.max(Math.round(years), 1), MAX_YEARS);
  const months = target > 0 ? monthsToTarget(input, target) : null;
  const balance = futureValue(input, horizon * 12);
  // A ordem vale sobre os anos que a tabela mostra (de 5 em 5 depois de 15). As
  // premissas mudam todos os números de uma vez: a ordem acompanha (não é dado ao vivo).
  const shown = shownYears(yearByYear(input, horizon));
  const sort = useSort(YEARS_SORT, { count: shown.length });
  const invested = initial + monthly * horizon * 12;

  const columns: DataColumn<YearRow>[] = [
    { key: "year", sortBy: "year", label: "Ano", rowHeader: true, cell: (row) => `${row.year}º ano` },
    { key: "invested", sortBy: "invested", label: "Você pôs", align: "end", cell: (row) => money.brl(row.invested) },
    { key: "interest", sortBy: "interest", label: "Juros", align: "end", cell: (row) => money.brl(row.interest) },
    { key: "balance", sortBy: "balance", label: "Saldo", align: "end", cell: (row) => money.brl(row.balance) },
  ];

  return (
    <Grid cols="main-aside" alignStart className="calc-grid">
      <Panel
        title={compoundTitle({ target, months, horizonYears: horizon, balance }, money)}
        subtitle={
          <>
            Com <Term id="juros-compostos" trailing=",">juros compostos</Term> sobre as premissas ao lado; o aporte entra no fim de cada mês
          </>
        }
        info="Saldo = o que você já tem rendendo à taxa escolhida, mais cada aporte mensal rendendo desde o mês em que entra. A taxa anual vira uma taxa mensal equivalente. Sem imposto, taxa nem inflação: se você usar uma taxa acima da inflação, o saldo está em reais de hoje."
        infoLabel="Como a conta é feita"
        className="calc-result"
      >
        <StatStrip
          inset
          items={[
            { label: `Saldo em ${horizon} ${horizon === 1 ? "ano" : "anos"}`, value: <CountUp value={balance} />, tone: "gold" },
            { label: "Você pôs", value: <CountUp value={invested} />, detail: "o que já tinha mais os aportes" },
            { label: "Juros", value: <CountUp value={balance - invested} />, detail: "o que a taxa somou" },
          ]}
        />
        <SplitMeter put={invested} total={balance} />
        <DataTable
          caption="O saldo ano a ano"
          columns={columns}
          rows={sortRows(shown, YEARS_SORT, sort.state)}
          rowKey={(row) => String(row.year)}
          sorting={sort}
        />
      </Panel>
      <Panel title="Premissas" subtitle="Troque à vontade; o resultado acompanha" compact>
        <div className="calc-form">
          <MoneyInput id={ids.initial} label="O que você já tem" value={initial} onChange={setInitial} />
          <MoneyInput id={ids.monthly} label="Aporte por mês" value={monthly} onChange={setMonthly} />
          <DecimalField
            label="Taxa ao ano"
            value={rate}
            onChange={setRate}
            suffix="% ao ano"
            min={-50}
            max={100}
            hint="Efetiva, a que você escolher. Use a taxa acima da inflação para ler em reais de hoje."
          />
          <MoneyInput id={ids.target} label="Valor que quer alcançar (opcional)" value={target} onChange={setTarget} />
          <DecimalField label="Horizonte" value={years} onChange={setYears} suffix="anos" digits={0} min={1} max={MAX_YEARS} />
        </div>
      </Panel>
    </Grid>
  );
}
