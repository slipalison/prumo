import { useState } from "react";
import type { StrategiesResponse } from "../../api/strategyTypes";
import { LineChart, type ChartMark, type ChartSeries } from "../../components/chart/LineChart";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { formatMonth } from "../../lib/objectives";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { COPY } from "./strategyCopy";
import { pathName, sameParams, timeTitle } from "./strategyStory";

type Basis = "today" | "nominal";
const BASES: readonly SegmentedOption<Basis>[] = [
  { id: "today", label: "Reais de hoje" },
  { id: "nominal", label: "Reais da época" },
];

/**
 * 2.5 No tempo: o cenário base de cada caminho, mês a mês, na leitura
 * escolhida (reais de hoje primeiro). As linhas ficam em cinza de contexto com
 * o nome na ponta; a escolhida (sem escolhida, a da meta da carteira) vem em
 * dourado. A meta é a linha tracejada e o P marca o prazo.
 */
export function PathsTimeChart({ data }: Readonly<{ data: StrategiesResponse }>) {
  const money = useMoney();
  const [basis, setBasis] = useState<Basis>("today");
  const drawn = data.strategies.filter((e) => e.gap === null && e.curve.length > 1);
  if (drawn.length === 0) return null;

  const months = [...new Set(drawn.flatMap((e) => e.curve.map((p) => p.month)))].sort((a, b) => a.localeCompare(b));
  const focusId =
    (data.chosen && drawn.find((e) => sameParams(e.params, data.chosen as NonNullable<typeof data.chosen>))?.id) ??
    drawn.find((e) => e.params.kind === "balanced")?.id ??
    drawn[0]?.id;
  const perMonth = data.kind === "monthly_income";
  const series: ChartSeries[] = [
    ...drawn.map((e) => {
      const byMonth = new Map(e.curve.map((p) => [p.month, basis === "today" ? p.base_today : p.base]));
      return {
        key: e.id,
        label: pathName(e.params),
        color: e.id === focusId ? "var(--series-focus)" : "var(--series-context)",
        weight: e.id === focusId ? ("focus" as const) : ("context" as const),
        values: months.map((m) => byMonth.get(m) ?? null),
      };
    }),
    { key: "target", label: "Meta", color: "var(--chart-reference)", dash: "5 4", values: months.map(() => data.target) },
  ];
  const deadlineIndex = data.deadline ? months.indexOf(data.deadline) : -1;
  const marks: ChartMark[] = deadlineIndex >= 0 ? [{ key: "deadline", index: deadlineIndex, value: data.target, text: "P", color: "var(--chart-reference)" }] : [];
  const title = timeTitle(data, basis, money);

  return (
    <Panel
      className="paths-time"
      title={title}
      subtitle={
        <>
          {perMonth ? "Renda por mês" : "Valor"} do objetivo no cenário base de cada caminho, em <Term id="real-nominal">{basis === "today" ? "reais de hoje" : "reais da época"}</Term>
        </>
      }
      actions={<Segmented label="Leitura do valor no tempo" options={BASES} value={basis} onChange={setBasis} />}
    >
      <LineChart
        dates={months}
        series={series}
        format={(v) => (perMonth ? `${money.brl(v)} por mês` : money.brl(v))}
        formatTick={(v) => money.axis(v)}
        formatDate={formatMonth}
        label={title}
        fromZero
        marks={marks}
      />
      {/* A legenda com o nome inteiro de cada caminho: na ponta da linha ele não cabia ("D…"). */}
      <ul className="paths-time__legend" aria-label="Caminhos do gráfico, com o valor no fim">
        {series.map((s) => {
          const last = [...s.values].reverse().find((v): v is number => v !== null);
          return (
            <li key={s.key} className={cx("paths-time__key", s.weight === "focus" && "is-focus")}>
              <span className={cx("paths-time__swatch", s.dash && "is-dashed")} style={{ ["--swatch" as string]: s.color }} aria-hidden="true" />
              <span>{s.label}</span>
              {last !== undefined && <span className="paths-time__value">{perMonth ? `${money.brl(last)} por mês` : money.brl(last)}</span>}
            </li>
          );
        })}
      </ul>
      {deadlineIndex >= 0 && data.deadline && <p className="paths-time__mark">P: o seu prazo, {formatMonth(data.deadline)}.</p>}
      <HowToRead measures={COPY.time.measures} scale={COPY.time.scale} />
    </Panel>
  );
}
