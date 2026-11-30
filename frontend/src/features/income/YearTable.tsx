import type { IncomeYear } from "../../api/incomeTypes";
import { MONTH_SHORT } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";

type YearTableProps = {
  years: IncomeYear[];
  /** O nome da tabela para o leitor de tela, com o que as escolhas do histórico dizem ("pela data com, brutos"). */
  caption: string;
};

/**
 * "Ano por mês", uma das vistas do histórico: o provento (recebido e a
 * receber) de cada mês de cada ano, em números, sem cor. Estreita (celular),
 * cada ano vira um bloco com os meses em grade e o nome do mês antes do valor
 * (`data-label`), sem rolagem lateral.
 */
export function YearTable({ years, caption }: Readonly<YearTableProps>) {
  const money = useMoney();
  return (
    <div className="income-table-wrap">
      <table className="income-table">
        <caption className="sr-only">{caption}</caption>
        <thead>
          <tr>
            <th scope="col">Ano</th>
            {MONTH_SHORT.map((month) => (
              <th key={month} scope="col">
                {month}
              </th>
            ))}
            <th scope="col">Total</th>
          </tr>
        </thead>
        <tbody>
          {years.map((row) => (
            <tr key={row.year}>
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
  );
}
