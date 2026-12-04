import type { StrategiesResponse, StrategySensitivityRow } from "../../api/strategyTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { formatMonth } from "../../lib/objectives";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { COPY } from "./strategyCopy";
import { etaShort, pathName, requiredText, sensitivityTitle } from "./strategyStory";

/** O aporte por mês de uma linha: sem prazo, sem conta (nenhum aporte chega) ou o valor. */
function requiredCell(row: StrategySensitivityRow, deadline: string | null, money: Money): string {
  if (!deadline) return "sem prazo";
  return requiredText(row.required_contribution, null, money);
}

const rateText = (row: StrategySensitivityRow) => formatPercent(row.rate_percent, Number.isInteger(row.rate_percent) ? 0 : 2);

/**
 * 2.6 E se o rendimento (renda) ou a rentabilidade (patrimônio, classe) for
 * outro: a linha de cada caminho (ou a premissa) fica na ordem da tabela,
 * marcada com o nome e em negrito, nunca só pela cor.
 */
export function SensitivityTable({ data }: Readonly<{ data: StrategiesResponse }>) {
  const money = useMoney();
  if (data.sensitivity.length === 0) return null;
  const income = data.kind === "monthly_income";
  const deadline = data.deadline && !data.deadline_passed ? formatMonth(data.deadline) : null;
  const rows = [...data.sensitivity].sort((a, b) => a.rate_percent - b.rate_percent);
  const nameOf = (row: StrategySensitivityRow) => {
    if (row.premise) return "sua premissa";
    const entry = row.path_id ? data.strategies.find((e) => e.id === row.path_id) : undefined;
    return entry ? pathName(entry.params) : null;
  };
  const dateOf = (row: StrategySensitivityRow) => {
    if (!row.eta) return "—";
    return row.eta.state === "eta" && row.eta.month ? formatMonth(row.eta.month) : etaShort(row.eta);
  };

  return (
    <Panel
      className="sensitivity"
      flush
      title={sensitivityTitle(rows, data.kind, money) ?? "E se as premissas forem outras?"}
      subtitle={
        income ? (
          <>
            O mesmo objetivo com outros rendimentos do <Term id="dinheiro-novo">dinheiro novo</Term>, ao ano
          </>
        ) : (
          "O mesmo objetivo com outras rentabilidades acima da inflação, ao ano"
        )
      }
    >
      <div className="sensitivity__wrap">
        <table className="sensitivity-table">
          <caption className="sr-only">E se {income ? "o rendimento" : "a rentabilidade"} for outro</caption>
          <thead>
            <tr>
              <th scope="col">{income ? "Rendimento do dinheiro novo" : "Rentabilidade real ao ano"}</th>
              {income && (
                <th scope="col" className="is-end">
                  Capital à vista para a meta
                </th>
              )}
              <th scope="col" className="is-end">
                {deadline ? `Aporte por mês para ${deadline}` : "Aporte por mês para o prazo"}
              </th>
              <th scope="col" className="is-end">
                Chega com {money.brl(data.monthly_contribution)} por mês
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => {
              const name = nameOf(row);
              return (
                <tr key={`${row.rate_percent}-${row.path_id ?? ""}`} className={cx(name && "is-marked")}>
                  <th scope="row">
                    {rateText(row)}
                    {name && <span className="sensitivity-table__name"> · {name}</span>}
                  </th>
                  {income && (
                    <td className="is-end" data-label="Capital à vista para a meta">
                      {row.capital === null ? "—" : money.brl(row.capital)}
                    </td>
                  )}
                  <td className="is-end" data-label="Aporte por mês">
                    {requiredCell(row, deadline, money)}
                  </td>
                  <td className="is-end" data-label="Chega em">
                    {dateOf(row)}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div className="sensitivity__how">
        <HowToRead
          measures={income ? COPY.sensitivity.measuresIncome : COPY.sensitivity.measuresValue}
          scale={income ? COPY.sensitivity.scaleIncome : COPY.sensitivity.scaleValue}
        />
      </div>
    </Panel>
  );
}
