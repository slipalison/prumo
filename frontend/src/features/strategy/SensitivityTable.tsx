import { useRef } from "react";
import type { StrategiesResponse, StrategySensitivityRow } from "../../api/strategyTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { SortBar } from "../../components/SortBar";
import { SortHeader } from "../../components/SortHeader";
import { Term } from "../../components/Term";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { formatMonth } from "../../lib/objectives";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderSentence, sortRows, SORT_HEADERS_HINT, type SortField, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { ariaSortFor, useSort } from "../../lib/useSort";
import { etaMonths, TIME_PHRASES } from "../objectives/needSort";
import { COPY } from "./strategyCopy";
import { etaShort, pathName, requiredText, sensitivityTitle } from "./strategyStory";

/** O aporte por mês de uma linha: sem prazo, sem conta (nenhum aporte chega) ou o valor. */
function requiredCell(row: StrategySensitivityRow, deadline: string | null, money: Money): string {
  if (!deadline) return "sem prazo";
  return requiredText(row.required_contribution, null, money);
}

const rateText = (row: StrategySensitivityRow) => formatPercent(row.rate_percent, Number.isInteger(row.rate_percent) ? 0 : 2);

const rowKey = (row: StrategySensitivityRow) => `${row.rate_percent}-${row.path_id ?? ""}`;

/**
 * A ordem da tabela (`estrategias.e-se`): da menor taxa para a maior, como a
 * conta lê. O aporte para o prazo só ordena com prazo (sem ele, a coluna diz
 * "sem prazo" em todas as linhas); a data, pelos meses até a meta.
 */
function sensitivitySpec(rateLabel: string, income: boolean, deadline: string | null): SortSpec<StrategySensitivityRow> {
  const fields: SortField<StrategySensitivityRow>[] = [{ key: "rate", label: rateLabel, kind: "number", first: "asc", value: (row) => row.rate_percent }];
  if (income) fields.push({ key: "capital", label: "Capital à vista para a meta", kind: "number", value: (row) => row.capital });
  if (deadline) fields.push({ key: "required", label: `Aporte por mês para ${deadline}`, kind: "number", value: (row) => row.required_contribution });
  // O nome da coluna leva o aporte em reais; no "Ordenar por", sem o valor (nada do controle leva R$).
  fields.push({ key: "eta", label: "Chega com o aporte de hoje", kind: "number", first: "asc", phrases: TIME_PHRASES, value: (row) => etaMonths(row.eta) });
  return { id: "estrategias.e-se", defaultIs: { by: "rate", dir: "asc" }, fields };
}

/**
 * 2.6 E se o rendimento (renda) ou a rentabilidade (patrimônio, classe) for
 * outro: a linha de cada caminho (ou a premissa) move-se com a ordem da
 * tabela, marcada com o nome e em negrito, nunca só pela cor. Qualquer coluna
 * ordena; o padrão é da menor taxa para a maior.
 */
export function SensitivityTable({ data }: Readonly<{ data: StrategiesResponse }>) {
  const money = useMoney();
  const body = useRef<HTMLTableSectionElement>(null);
  const income = data.kind === "monthly_income";
  const deadline = data.deadline && !data.deadline_passed ? formatMonth(data.deadline) : null;
  const rateLabel = income ? "Rendimento do dinheiro novo" : "Rentabilidade real ao ano";
  const spec = sensitivitySpec(rateLabel, income, deadline);
  const sort = useSort(spec, { count: data.sensitivity.length });
  // A ordem de entrada é a padrão (da menor taxa para a maior): é ela que desempata.
  const byRate = [...data.sensitivity].sort((a, b) => a.rate_percent - b.rate_percent);
  const rows = sortRows(byRate, spec, sort.state);
  useReorderGlide(body, sort.enabled ? spec.id : "", `${orderKey(sort.state)}#${rows.map(rowKey).join(",")}`);
  if (data.sensitivity.length === 0) return null;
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
      title={sensitivityTitle(byRate, data.kind, money) ?? "E se as premissas forem outras?"}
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
      <div className="data-table-block">
        <SortBar sort={sort} />
        <div className="sensitivity__wrap">
          <table className="sensitivity-table">
            <caption className="sr-only">
              E se {income ? "o rendimento" : "a rentabilidade"} for outro
              {sort.enabled && ` ${orderSentence(spec, sort.state)} ${SORT_HEADERS_HINT}`}
            </caption>
            <thead>
              <tr>
                <th scope="col" aria-sort={ariaSortFor(sort, "rate")}>
                  <SortHeader sort={sort} by="rate" label={rateLabel} markTerms={false} />
                </th>
                {income && (
                  <th scope="col" className="is-end" aria-sort={ariaSortFor(sort, "capital")}>
                    <SortHeader sort={sort} by="capital" label="Capital à vista para a meta" markTerms={false} align="end" />
                  </th>
                )}
                <th scope="col" className="is-end" aria-sort={ariaSortFor(sort, "required")}>
                  <SortHeader sort={sort} by="required" label={deadline ? `Aporte por mês para ${deadline}` : "Aporte por mês para o prazo"} markTerms={false} align="end" />
                </th>
                <th scope="col" className="is-end" aria-sort={ariaSortFor(sort, "eta")}>
                  <SortHeader sort={sort} by="eta" label={`Chega com ${money.brl(data.monthly_contribution)} por mês`} markTerms={false} align="end" />
                </th>
              </tr>
            </thead>
            <tbody ref={body}>
              {rows.map((row) => {
                const name = nameOf(row);
                return (
                  <tr key={rowKey(row)} data-key={rowKey(row)} className={cx(name && "is-marked")}>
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
