import type { UseQueryResult } from "@tanstack/react-query";
import { useId } from "react";
import { ApiError } from "../../api/client";
import type { ContributionRow, NeedResponse, Objective, SensitivityRow } from "../../api/objectivesTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { formatMonth, objectiveName, shortDate } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { sortRows } from "../../lib/sort";
import { useSort } from "../../lib/useSort";
import { DeadlineField } from "./DeadlineField";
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
import { contributionSortSpec, rateSortSpec } from "./needSort";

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
  onSave: (month: string) => void;
};

/** Os três cenários em reais de hoje, com a leitura da época no base. */
function ScenarioList({ data }: Readonly<{ data: NeedResponse }>) {
  const money = useMoney();
  const rows = scenarioRows(data, money);
  if (rows.length === 0) return null;
  return (
    <dl className="objective-premises objective-band__scenarios" aria-label={`Aporte por mês para o prazo nos três cenários: ${formatMonth(data.deadline)}`}>
      {rows.map((row) => (
        <div key={row.id} className="objective-premises__row">
          <dt>{row.label}</dt>
          <dd>{row.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** O que o `/need` respondeu para o prazo: sem prazo, prazo guardado que passou, o título e os cenários. */
function NeedAnswer({ data, today }: Readonly<{ data: NeedResponse; today: string }>) {
  const money = useMoney();
  const title = needText(data, money);
  return (
    <>
      {!data.deadline && (
        <p className="objective-band__hint">Sem prazo escolhido. Escolha um mês no campo acima para ver quanto aportar por mês para chegar lá.</p>
      )}
      {data.deadline_passed && (
        <output className="objective-band__hint">
          O prazo guardado, {formatMonth(data.deadline)}, já passou. Escolha um mês depois de {formatMonth(today)}.
        </output>
      )}
      {title && <h4 className="objective-band__title">{title}</h4>}
      <ScenarioList data={data} />
    </>
  );
}

/**
 * "Para chegar no prazo": o campo do prazo (o mesmo de Estratégias: trocar o
 * mês recalcula sem guardar; guardar é um toque a mais), o aporte que o prazo
 * pede no cenário base contra o das premissas e os três cenários em reais de
 * hoje, com a leitura da época no base.
 */
export function DeadlineBlock({ objective, need, draft, onDraft, today, saving, onSave }: Readonly<DeadlineProps>) {
  const kicker = useId();
  const serverError = pastDeadline(need.error) ? `Escolha um mês depois de ${formatMonth(today)}.` : null;
  const fieldError = (draft === null ? null : deadlineError(draft, today)) ?? serverError;
  const data = fieldError ? undefined : need.data;

  return (
    <section className="objective-band__block objective-band__deadline" aria-labelledby={kicker}>
      <p id={kicker} className="objective-band__kicker">
        Para chegar no prazo
      </p>
      <DeadlineField
        saved={objective.target_date}
        draft={draft}
        onDraft={onDraft}
        onSave={onSave}
        saving={saving}
        today={today}
        objectiveName={objectiveName(objective)}
        error={serverError}
      />
      {!fieldError && need.isError && <NeedFailure need={need} />}
      {!fieldError && need.isPending && <Skeleton height={120} radius={14} />}
      {data && <NeedAnswer data={data} today={today} />}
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

/** A data com o aporte das premissas, no "Ordenar por": o nome da coluna sem o valor (nada do controle leva R$). */
const etaField = (income: boolean) => (income ? "Previsão com o aporte de hoje" : "Chega com o aporte de hoje");

/**
 * As duas tabelas "e se" de um objetivo. Cada uma ordena por qualquer coluna,
 * e a ordem vale em todas as faixas (o mesmo `id`): um "Ordenar por" por
 * tabela, junto dela, porque as faixas são longas e o controle de uma ficaria
 * longe das outras.
 */
function WhatIfTables({ data, income, perMonth, money }: Readonly<TablesProps>) {
  const deadline = data.deadline && !data.deadline_passed ? formatMonth(data.deadline) : null;
  const { lever, rows } = data.sensitivity;
  const contribution = money.brl(data.assumptions.monthly_contribution);
  const rateLabel = lever === "real_return" ? "Rentabilidade real ao ano" : "Rendimento do dinheiro novo ao ano";

  const rateColumns = rateColumnsOf({ rateLabel, income, deadline, contribution, money });
  const contributionColumns = contributionColumnsOf(money, income);
  const rateSpec = rateSortSpec({ rate: rateLabel, capital: income, required: deadline ? `Aporte por mês para ${deadline}` : null, eta: etaField(income) });
  const contributionSpec = contributionSortSpec(income ? "Previsão (base)" : "Chega em (base)");
  const rateSort = useSort(rateSpec, { count: rows.length });
  const contributionSort = useSort(contributionSpec, { count: data.months_by_contribution.length });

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
          rows={sortRows(rows, rateSpec, rateSort.state)}
          rowKey={(row) => String(row.rate_percent)}
          stack={income}
          sorting={rateSort}
        />
      </Panel>
      <Panel
        compact
        spotlight={false}
        titleAs="h4"
        title={contributionTitle(data.months_by_contribution, income)}
        subtitle="Cenário base, com as outras premissas iguais e a meta em reais de hoje"
        className="objective-whatif"
      >
        <DataTable
          caption="Se o aporte for outro"
          columns={contributionColumns}
          rows={sortRows(data.months_by_contribution, contributionSpec, contributionSort.state)}
          rowKey={(row) => String(row.factor)}
          stack={false}
          sorting={contributionSort}
        />
      </Panel>
    </div>
  );
}

/** A linha da premissa em negrito em todas as colunas (nunca só cor). */
type RateColumnsArgs = {
  rateLabel: string;
  income: boolean;
  deadline: string | null;
  contribution: string;
  money: TablesProps["money"];
};

/** As colunas da tabela "se a taxa for outra": a taxa, o capital (renda), o aporte para o prazo e a data. */
function rateColumnsOf({ rateLabel, income, deadline, contribution, money }: RateColumnsArgs): DataColumn<SensitivityRow>[] {
  const columns: DataColumn<SensitivityRow>[] = [
    {
      key: "rate",
      sortBy: "rate",
      label: rateLabel,
      rowHeader: true,
      cell: (row) => (row.premise ? <strong>{rateText(row.rate_percent)} (sua premissa)</strong> : rateText(row.rate_percent)),
    },
  ];
  if (income) {
    columns.push({
      key: "capital",
      sortBy: "capital",
      label: "Capital à vista para a meta",
      align: "end",
      cell: (row) => <Bold on={row.premise}>{row.capital === null ? "sem conta" : money.brl(row.capital)}</Bold>,
    });
  }
  if (deadline) {
    columns.push({
      key: "required",
      sortBy: "required",
      label: `Aporte por mês para ${deadline}`,
      align: "end",
      cell: (row) => <Bold on={row.premise}>{row.required_contribution ? requiredValue(row.required_contribution, money) : "sem conta"}</Bold>,
    });
  }
  columns.push({
    key: "eta",
    sortBy: "eta",
    // Na renda, a data é previsão: a coluna diz (revisão do designer, C1).
    label: income ? "Previsão com o aporte de hoje" : `Chega com ${contribution} por mês`,
    align: "end",
    cell: (row) => <Bold on={row.premise}>{shortDate(row.eta)}</Bold>,
  });
  return columns;
}

/** As colunas da tabela "se o aporte for outro"; na renda, a data é a da previsão, com o nome. */
function contributionColumnsOf(money: TablesProps["money"], income: boolean): DataColumn<ContributionRow>[] {
  return [
    {
      key: "amount",
      sortBy: "amount",
      label: "Aporte por mês",
      rowHeader: true,
      cell: (row) => {
        const text = `${money.brl(row.monthly_contribution)} (${factorLabel(row.factor)})`;
        return row.factor === 1 ? <strong>{text}</strong> : text;
      },
    },
    { key: "eta", sortBy: "eta", label: income ? "Previsão (base)" : "Chega em (base)", align: "end", cell: (row) => <Bold on={row.factor === 1}>{shortDate(row.eta)}</Bold> },
  ];
}

function Bold({ on, children }: Readonly<{ on: boolean; children: string }>) {
  return on ? <strong>{children}</strong> : <>{children}</>;
}
