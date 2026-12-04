import type { UseQueryResult } from "@tanstack/react-query";
import { useId } from "react";
import { ApiError } from "../../api/client";
import type { ContributionRow, NeedResponse, Objective, SensitivityRow } from "../../api/objectivesTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { formatMonth, shortDate } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import {
  contributionTitle,
  deadlineError,
  factorLabel,
  needText,
  rateText,
  requiredValue,
  scenarioRows,
  sensitivityTitle,
} from "./needStory";

type NeedQuery = UseQueryResult<NeedResponse>;

/** O 422 do prazo no passado: a tela diz o mês, como na validação do campo. */
function pastDeadline(error: unknown): boolean {
  return error instanceof ApiError && error.code === "deadline_in_the_past";
}

/** A falha do `/need`: só o prazo e o "e se" dizem, o resto da faixa segue. */
function NeedFailure({ need }: Readonly<{ need: NeedQuery }>) {
  return (
    <div className="objective-band__failure" role="alert">
      <p>Não consegui calcular o aporte para o prazo agora.</p>
      <MagneticButton variant="ghost" magnetic={false} onClick={() => void need.refetch()}>
        Tentar de novo
      </MagneticButton>
    </div>
  );
}

type DeadlineProps = {
  objective: Objective;
  need: NeedQuery;
  /** O mês "só para ver"; `null` segue o guardado. */
  draft: string | null;
  onDraft: (month: string | null) => void;
  /** O mês de hoje, `AAAA-MM`. */
  today: string;
  saving: boolean;
  onSave: (month: string | null) => void;
};

/**
 * "Para chegar no prazo": o campo do prazo (trocar o mês recalcula sem
 * guardar; guardar é um toque a mais), o aporte que o prazo pede no cenário
 * base contra o das premissas e os três cenários em reais de hoje, com a
 * leitura da época no base.
 */
export function DeadlineBlock({ objective, need, draft, onDraft, today, saving, onSave }: Readonly<DeadlineProps>) {
  const money = useMoney();
  const ids = { kicker: useId(), field: useId(), status: useId() };
  const saved = objective.target_date;
  const shown = draft ?? saved ?? "";
  const looking = draft !== null && draft !== saved;
  const fieldError =
    (draft === null ? null : deadlineError(draft, today)) ?? (pastDeadline(need.error) ? `Escolha um mês depois de ${formatMonth(today)}.` : null);
  const data = fieldError ? undefined : need.data;
  const title = data ? needText(data, money) : null;
  const rows = data ? scenarioRows(data, money) : [];

  return (
    <section className="objective-band__block objective-band__deadline" aria-labelledby={ids.kicker}>
      <p id={ids.kicker} className="objective-band__kicker">
        Para chegar no prazo
      </p>
      <div className="field objective-band__field">
        <label htmlFor={ids.field} className="field__label">
          Prazo
        </label>
        <input
          id={ids.field}
          type="month"
          className="text-input"
          value={shown}
          aria-invalid={fieldError ? true : undefined}
          aria-describedby={ids.status}
          onChange={(event) => onDraft(event.currentTarget.value === "" ? null : event.currentTarget.value)}
        />
        <div id={ids.status} className="objective-band__status">
          {fieldError ? (
            <span className="rule-row__error" role="alert">
              {fieldError}
            </span>
          ) : looking ? (
            <>
              <span className="objective-band__look">só para ver</span>
              <button type="button" className="link-btn" disabled={saving} onClick={() => onSave(draft)}>
                Guardar este prazo
              </button>
              <button type="button" className="link-btn" onClick={() => onDraft(null)}>
                {saved ? `Voltar a ${formatMonth(saved)}` : "Tirar o prazo"}
              </button>
            </>
          ) : (
            saved && <span className="objective-band__saved">guardado</span>
          )}
        </div>
      </div>

      {!fieldError && need.isError && <NeedFailure need={need} />}
      {!fieldError && need.isPending && <Skeleton height={120} radius={14} />}
      {data && !data.deadline && (
        <p className="objective-band__hint">
          Sem prazo escolhido. Escolha um mês no campo acima para ver quanto aportar por mês para chegar lá.
        </p>
      )}
      {data?.deadline_passed && (
        <p className="objective-band__hint" role="status">
          O prazo guardado, {formatMonth(data.deadline)}, já passou. Escolha um mês depois de {formatMonth(today)}.
        </p>
      )}
      {title && <h4 className="objective-band__title">{title}</h4>}
      {rows.length > 0 && (
        <dl className="objective-premises objective-band__scenarios" aria-label={`Aporte por mês para o prazo nos três cenários: ${data ? formatMonth(data.deadline) : ""}`}>
          {rows.map((row) => (
            <div key={row.id} className="objective-premises__row">
              <dt>{row.label}</dt>
              <dd>{row.value}</dd>
            </div>
          ))}
        </dl>
      )}
    </section>
  );
}

/** As tabelas "e se" de um objetivo, nas duas visões lado a lado. */
export function WhatIfBlock({ objective, need }: Readonly<{ objective: Objective; need: NeedQuery }>) {
  const money = useMoney();
  const kicker = useId();
  const data = need.data;
  const income = objective.kind === "monthly_income";
  const perMonth = income ? " por mês" : "";

  return (
    <section className="objective-band__whatif" aria-labelledby={kicker}>
      <p id={kicker} className="objective-band__kicker">
        E se as premissas forem outras?
      </p>
      {need.isError && !pastDeadline(need.error) && <NeedFailure need={need} />}
      {need.isPending && <Skeleton height={180} radius={14} />}
      {data && <WhatIfTables data={data} income={income} perMonth={perMonth} money={money} />}
    </section>
  );
}

type TablesProps = { data: NeedResponse; income: boolean; perMonth: string; money: ReturnType<typeof useMoney> };

function WhatIfTables({ data, income, perMonth, money }: Readonly<TablesProps>) {
  const deadline = data.deadline && !data.deadline_passed ? formatMonth(data.deadline) : null;
  const { lever, rows } = data.sensitivity;
  const contribution = money.brl(data.assumptions.monthly_contribution);
  const rateLabel = lever === "real_return" ? "Rentabilidade real ao ano" : "Rendimento do dinheiro novo ao ano";

  const rateColumns: DataColumn<SensitivityRow>[] = [
    {
      key: "rate",
      label: rateLabel,
      rowHeader: true,
      cell: (row) => (row.premise ? <strong>{rateText(row.rate_percent)} (sua premissa)</strong> : rateText(row.rate_percent)),
    },
  ];
  if (income) {
    rateColumns.push({
      key: "capital",
      label: "Capital à vista para a meta",
      align: "end",
      cell: (row) => <Bold on={row.premise}>{row.capital === null ? "sem conta" : money.brl(row.capital)}</Bold>,
    });
  }
  if (deadline) {
    rateColumns.push({
      key: "required",
      label: `Aporte por mês para ${deadline}`,
      align: "end",
      cell: (row) => <Bold on={row.premise}>{row.required_contribution ? requiredValue(row.required_contribution, money) : "—"}</Bold>,
    });
  }
  rateColumns.push({
    key: "eta",
    label: income ? "Chega com o aporte de hoje" : `Chega com ${contribution} por mês`,
    align: "end",
    cell: (row) => <Bold on={row.premise}>{shortDate(row.eta)}</Bold>,
  });

  const contributionColumns: DataColumn<ContributionRow>[] = [
    {
      key: "amount",
      label: "Aporte por mês",
      rowHeader: true,
      cell: (row) => {
        const text = `${money.brl(row.monthly_contribution)} (${factorLabel(row.factor)})`;
        return row.factor === 1 ? <strong>{text}</strong> : text;
      },
    },
    { key: "eta", label: "Chega em (base)", align: "end", cell: (row) => <Bold on={row.factor === 1}>{shortDate(row.eta)}</Bold> },
  ];

  return (
    <div className="objective-band__tables">
      <Panel
        compact
        spotlight={false}
        titleAs="h4"
        title={sensitivityTitle(lever, rows)}
        subtitle={
          <>
            <Term id="sensibilidade">Sensibilidade</Term>{" "}
            {lever === "real_return" ? "à rentabilidade" : "ao rendimento do dinheiro novo"}, com as outras premissas iguais e a
            meta em reais de hoje{perMonth}
          </>
        }
        className="objective-whatif"
      >
        <DataTable
          caption={lever === "real_return" ? "Se a rentabilidade for outra" : "Se o rendimento for outro"}
          columns={rateColumns}
          rows={rows}
          rowKey={(row) => String(row.rate_percent)}
          stack={income}
        />
      </Panel>
      <Panel
        compact
        spotlight={false}
        titleAs="h4"
        title={contributionTitle(data.months_by_contribution)}
        subtitle="Cenário base, com as outras premissas iguais e a meta em reais de hoje"
        className="objective-whatif"
      >
        <DataTable
          caption="Se o aporte for outro"
          columns={contributionColumns}
          rows={data.months_by_contribution}
          rowKey={(row) => String(row.factor)}
          stack={false}
        />
      </Panel>
    </div>
  );
}

/** A linha da premissa em negrito em todas as colunas (nunca só cor). */
function Bold({ on, children }: Readonly<{ on: boolean; children: string }>) {
  return on ? <strong>{children}</strong> : <>{children}</>;
}
