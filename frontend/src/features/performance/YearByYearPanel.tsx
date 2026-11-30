import { motion } from "motion/react";
import { useId, useState } from "react";
import type { BenchmarkCode, Performance, PerformanceYear } from "../../api/performanceTypes";
import { Panel, StatStrip, type Stat } from "../../components/Layout";
import { cx } from "../../lib/cx";
import { isoDay, MONTH_ABBR, MONTH_NAMES, monthLabel } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { direction } from "../../lib/story";
import { monthsTitle } from "./performanceStory";
import { useStoredChoice } from "./useStoredChoice";

type Mode = "year" | "accumulated";

/** Onde fica a visão escolhida da tabela (Ano ou Acumulado), neste navegador. */
export const YEAR_VIEW_KEY = "prumo.performance.year-view";

const MODES: Array<{ id: Mode; label: string }> = [
  { id: "year", label: "Ano" },
  { id: "accumulated", label: "Acumulado" },
];

/**
 * Ano a ano: a tabela mês × ano em dois modos — "Ano" (cada mês por si) e
 * "Acumulado" (desde o começo da série até o fim de cada mês) —, uma linha do
 * índice escolhido sob cada ano, nas mesmas janelas, e o resumo dos meses:
 * melhor, pior e quantos subiram e caíram. Em quantos meses a carteira ficou
 * acima do índice de "Comparar com" é o título do painel. Método em
 * docs/desempenho.md ("Ano a ano").
 */
export function YearByYearPanel({ perf }: Readonly<{ perf: Performance }>) {
  const [mode, setMode] = useStoredChoice<Mode>(YEAR_VIEW_KEY, ["year", "accumulated"], "year");
  const available = perf.benchmarks.map((b) => ({ code: b.code, label: b.label }));
  const [chosen, setChosen] = useState<BenchmarkCode | "none">("cdi");
  const compare = available.find((b) => b.code === chosen) ?? null;
  const selectId = useId();
  const knob = useId();
  const measured =
    mode === "year" ? "Rentabilidade de cada mês e do ano" : "Rentabilidade acumulada do começo da série ao fim de cada mês";
  return (
    <Panel
      className="year-panel"
      title={monthsTitle(perf, compare?.code ?? null)}
      subtitle={compare ? `${measured}, com o ${compare.label} nas mesmas janelas` : measured}
      info="Cada mês mede do último fechamento do mês anterior ao último do mês; o mês corrente vai até hoje. O índice da linha de baixo é medido nas mesmas janelas da carteira. Os meses acima do índice são os que a carteira rendeu mais que ele na mesma janela; mês em que o índice ainda não foi publicado não conta."
      infoLabel="Como se mede cada mês"
      actions={
        <div className="year-table__controls">
          <fieldset className="segmented" aria-label="Modo da tabela">
            {MODES.map((option) => (
              <button
                key={option.id}
                type="button"
                className={cx("segmented__option", mode === option.id && "is-active")}
                aria-pressed={mode === option.id}
                onClick={() => setMode(option.id)}
              >
                {mode === option.id && <motion.span layoutId={knob} className="segmented__knob" />}
                <span className="segmented__label">{option.label}</span>
              </button>
            ))}
          </fieldset>
          <label className="year-table__compare" htmlFor={selectId}>
            <span>Comparar com</span>
            <select
              id={selectId}
              className="text-input"
              value={compare?.code ?? "none"}
              onChange={(event) => setChosen(event.target.value as BenchmarkCode | "none")}
            >
              <option value="none">Nenhum</option>
              {available.map((b) => (
                <option key={b.code} value={b.code}>
                  {b.label}
                </option>
              ))}
            </select>
          </label>
        </div>
      }
    >
      {perf.years.length === 0 ? (
        <p className="field__hint">A tabela aparece quando um mês tiver dois fechamentos.</p>
      ) : (
        <>
          <StatStrip inset className="year-stats" items={monthStats(perf)} />
          <YearTable perf={perf} mode={mode} compare={compare} />
        </>
      )}
    </Panel>
  );
}

function monthStats(perf: Performance): Stat[] {
  const summary = perf.months_summary;
  const total = summary.positive + summary.negative + summary.flat;
  const items: Stat[] = [];
  if (summary.best) {
    items.push({
      id: "best",
      label: "Melhor mês",
      value: formatSignedPercent(summary.best.return_percent, 2),
      detail: monthLabel(summary.best.month, summary.best.year),
    });
  }
  if (summary.worst) {
    items.push({
      id: "worst",
      label: "Pior mês",
      value: formatSignedPercent(summary.worst.return_percent, 2),
      detail: monthLabel(summary.worst.month, summary.worst.year),
    });
  }
  const flatNote = summary.flat > 0 ? `, ${summary.flat} no zero` : "";
  items.push({
    id: "positive",
    label: "Meses positivos",
    value: `${summary.positive} de ${total}`,
    detail: `${summary.negative} ${summary.negative === 1 ? "negativo" : "negativos"}${flatNote}`,
  });
  return items;
}

type Compare = { code: BenchmarkCode; label: string } | null;

/** Mês a mês com duas casas; o acumulado, maior, com uma (cabe sem rolar de lado no iPad). */
function Cell({ value, digits }: Readonly<{ value: number | null | undefined; digits: number }>) {
  if (value === null || value === undefined) {
    return (
      <td>
        <span aria-hidden="true">—</span>
        <span className="sr-only">sem dado</span>
      </td>
    );
  }
  return <td className={`is-${direction(value)}`}>{formatSignedPercent(value, digits)}</td>;
}

function YearTable({ perf, mode, compare }: Readonly<{ perf: Performance; mode: Mode; compare: Compare }>) {
  const accumulated = mode === "accumulated";
  const newest = perf.years.at(-1);
  const index = compare && newest ? newest.benchmarks[compare.code] : undefined;
  const lastDay = perf.window?.to;
  const lagging = compare && index?.as_of && lastDay && index.as_of < lastDay ? index.as_of : null;
  return (
    <>
      {/* A rolagem lateral (celular) é do próprio navegador: o contêiner rolável recebe foco pelo teclado. */}
      <div className="month-table__scroll">
        <table className="month-table year-table">
          <caption className="sr-only">
            {accumulated
              ? "Rentabilidade acumulada da carteira desde o começo da série até o fim de cada mês"
              : "Rentabilidade da carteira em cada mês e no ano"}
            {compare ? `, com o ${compare.label} nas mesmas janelas` : ""}
          </caption>
          <thead>
            <tr>
              <th scope="col">Ano</th>
              {MONTH_ABBR.map((m, i) => (
                <th key={m} scope="col">
                  <abbr title={MONTH_NAMES[i]}>{m}</abbr>
                </th>
              ))}
              <th scope="col">{accumulated ? "Acumulado" : "No ano"}</th>
            </tr>
          </thead>
          <tbody>
            {[...perf.years].reverse().map((row) => (
              <YearRows key={row.year} row={row} accumulated={accumulated} compare={compare} />
            ))}
          </tbody>
        </table>
      </div>
      {lagging && compare && (
        <p className="field__hint year-table__note">
          {compare.label} publicado até {isoDay(lagging, true)}.
        </p>
      )}
    </>
  );
}

function YearRows({
  row,
  accumulated,
  compare,
}: Readonly<{ row: PerformanceYear; accumulated: boolean; compare: Compare }>) {
  const months = accumulated ? row.accumulated : row.months;
  const total = accumulated ? row.accumulated_percent : row.return_percent;
  const index = compare ? row.benchmarks[compare.code] : undefined;
  const digits = accumulated ? 1 : 2;
  return (
    <>
      <tr className={cx(compare && "year-table__portfolio")}>
        <th scope="row">{row.year}</th>
        {/* As colunas são os doze meses, fixos: o mês é a chave. */}
        {months.map((value, i) => (
          <Cell key={MONTH_ABBR[i]} value={value} digits={digits} />
        ))}
        <td className={cx("month-table__total", `is-${direction(total)}`)}>{formatSignedPercent(total, digits)}</td>
      </tr>
      {compare && (
        <tr className="year-table__index">
          <th scope="row">
            <span className="sr-only">{row.year}, </span>
            {compare.label}
          </th>
          {MONTH_ABBR.map((month, i) => (
            <Cell key={month} value={(accumulated ? index?.accumulated : index?.months)?.[i]} digits={digits} />
          ))}
          <Cell value={accumulated ? index?.accumulated_percent : index?.return_percent} digits={digits} />
        </tr>
      )}
    </>
  );
}
