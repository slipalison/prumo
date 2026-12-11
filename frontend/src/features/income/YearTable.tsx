import { useRef } from "react";
import type { IncomeYear } from "../../api/incomeTypes";
import { SortBar } from "../../components/SortBar";
import { SortHeader } from "../../components/SortHeader";
import { MONTH_SHORT } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderSentence, sortRows, SORT_HEADERS_HINT, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { ariaSortFor, useSort } from "../../lib/useSort";

type YearTableProps = {
  years: IncomeYear[];
  /** O nome da tabela para o leitor de tela, com o que as escolhas do histórico dizem ("pela data com, brutos"). */
  caption: string;
};

/**
 * A ordem dos anos: o padrão é a do servidor, do mais recente ao mais antigo.
 * Os meses não ordenam: são o eixo de tempo dentro do ano, não um atributo
 * para comparar entre linhas (doze setas a mais numa grade densa).
 */
const YEARS_SORT: SortSpec<IncomeYear> = {
  id: "renda.ano-por-mes",
  defaultIs: { by: "year", dir: "desc" },
  fields: [
    { key: "year", label: "Ano", kind: "ordinal", value: (row) => row.year, phrases: ["Mais antigo primeiro", "Mais recente primeiro"] },
    { key: "total", label: "Total", kind: "number", value: (row) => row.total },
  ],
};

/**
 * "Ano por mês", uma das vistas do histórico: o provento (recebido e a
 * receber) de cada mês de cada ano, em números, sem cor. Estreita (celular),
 * cada ano vira um bloco com os meses em grade e o nome do mês antes do valor
 * (`data-label`), sem rolagem lateral. Ordena por Ano e por Total, com o
 * "Ordenar por" acima (à vista também no celular, onde o cabeçalho some).
 */
export function YearTable({ years, caption }: Readonly<YearTableProps>) {
  const money = useMoney();
  const sort = useSort(YEARS_SORT, { count: years.length });
  const rows = sortRows(years, YEARS_SORT, sort.state);
  const body = useRef<HTMLTableSectionElement>(null);
  useReorderGlide(body, sort.enabled ? YEARS_SORT.id : "", `${orderKey(sort.state)}#${rows.map((row) => row.year).join(",")}`);
  return (
    <div className="income-table-block">
      <SortBar sort={sort} />
      <div className="income-table-wrap">
        <table className="income-table">
          <caption className="sr-only">
            {caption}
            {sort.enabled && ` ${orderSentence(YEARS_SORT, sort.state)} ${SORT_HEADERS_HINT}`}
          </caption>
          <thead>
            <tr>
              <th scope="col" aria-sort={ariaSortFor(sort, "year")}>
                <SortHeader sort={sort} by="year" label="Ano" markTerms={false} />
              </th>
              {MONTH_SHORT.map((month) => (
                <th key={month} scope="col">
                  {month}
                </th>
              ))}
              <th scope="col" aria-sort={ariaSortFor(sort, "total")}>
                <SortHeader sort={sort} by="total" label="Total" markTerms={false} align="end" />
              </th>
            </tr>
          </thead>
          <tbody ref={body}>
            {rows.map((row) => (
              <tr key={row.year} data-key={row.year}>
                <th scope="row">{row.year}</th>
                {row.months.map((value, index) => (
                  <td key={MONTH_SHORT[index]} data-label={MONTH_SHORT[index]} className={value === 0 ? "is-empty" : undefined}>
                    {value === 0 ? "–" : money.brl(value)}
                  </td>
                ))}
                <td className="income-table__total" data-label="Total">
                  {money.brl(row.total)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
