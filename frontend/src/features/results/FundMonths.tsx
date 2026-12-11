import type { FundResults } from "../../api/resultsTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { isoMonthLabel } from "../../lib/dates";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useSort, useStableOrder } from "../../lib/useSort";
import { GAP_TEXT } from "../fundamentals/fundamentalsText";
import { Missing } from "../fundamentals/Missing";
import { MiniBars } from "./MiniBars";
import { FUNDS_SORT } from "./resultsSort";
import { averageOf, monthSeries, type SeriesMonth } from "./resultsText";

export type FundEntry = { assetId: string; symbol: string; fund: FundResults };

const yieldText = (value: number) => formatPercent(value * 100, 2);

/** O rendimento do mês em texto, ou por que não há número ("sem informe", erro de preenchimento). */
function yieldOf(month: SeriesMonth): string {
  if (!month.filed) return "sem informe";
  const value = month.dividend_yield.value;
  if (value !== null) return yieldText(value);
  return month.dividend_yield.gap ? `sem número, ${GAP_TEXT[month.dividend_yield.gap]}` : "sem número";
}

function columns(money: Money): DataColumn<FundEntry>[] {
  return [
    {
      key: "fund",
      label: "Fundo",
      rowHeader: true,
      sortBy: "symbol",
      cell: (row) => (
        <span className="results__who">
          <span className="results__symbol">{row.symbol}</span>
          <span className="results__name">{row.fund.name}</span>
        </span>
      ),
    },
    {
      key: "month",
      label: "Informe",
      sortBy: "month",
      cell: (row) => {
        const last = row.fund.months.at(-1);
        return last ? isoMonthLabel(last.reference_date) : "sem informe";
      },
    },
    {
      key: "yield",
      label: "Rendimento do mês",
      align: "end",
      sortBy: "yield",
      cell: (row) => {
        const last = row.fund.months.at(-1);
        if (!last) return <Missing gap="not_reported" />;
        return last.dividend_yield.value === null ? <Missing gap={last.dividend_yield.gap} /> : yieldText(last.dividend_yield.value);
      },
    },
    {
      key: "average",
      label: "Média do período",
      align: "end",
      wideOnly: true,
      sortBy: "average",
      cell: (row) => {
        const mean = averageOf(row.fund.months.map((m) => m.dividend_yield.value));
        return mean === null ? <Missing gap="not_reported" /> : yieldText(mean);
      },
    },
    {
      key: "nav",
      label: "Valor patrimonial por cota",
      align: "end",
      sortBy: "nav",
      cell: (row) => {
        const last = row.fund.months.at(-1);
        if (!last) return <Missing gap="not_reported" />;
        return last.nav_per_share.value === null ? <Missing gap={last.nav_per_share.gap} /> : money.brl(last.nav_per_share.value);
      },
    },
    {
      key: "series",
      label: "Rendimento mês a mês",
      cell: (row) => {
        const series = monthSeries(row.fund.months);
        return (
          <MiniBars
            highlightLast
            label={`Rendimento do mês sobre o valor patrimonial, ${series
              .map((m) => `${isoMonthLabel(m.reference_date)}: ${yieldOf(m)}`)
              .join("; ")}`}
            bars={series.map((m) => ({
              key: m.reference_date,
              label: isoMonthLabel(m.reference_date),
              value: m.dividend_yield.value,
              title: `${isoMonthLabel(m.reference_date)}: ${yieldOf(m)}`,
            }))}
          />
        );
      },
    },
  ];
}

/**
 * Os FIIs da carteira mês a mês, pelo informe mensal da CVM: o rendimento do
 * mês sobre o valor patrimonial da cota (como o fundo informou) e o valor
 * patrimonial. O informe não traz o resultado do fundo nem o rendimento em
 * reais: a tela diz isso no ⓘ do painel.
 */
export function FundMonths({ funds }: Readonly<{ funds: FundEntry[] }>) {
  const money = useMoney();
  const sort = useSort(FUNDS_SORT, { count: funds.length });
  const rows = useStableOrder(funds, (row) => row.assetId, FUNDS_SORT, sort.state);
  return (
    <DataTable
      caption="FIIs mês a mês, pelo informe mensal da CVM"
      columns={columns(money)}
      rows={rows}
      rowKey={(row) => row.assetId}
      sorting={sort}
      className="results__funds"
    />
  );
}
