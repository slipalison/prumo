import { useId, useRef, useState, type ReactNode } from "react";
import { TermText } from "../../components/TermText";
import type { BenchmarkCode, Performance, PerformanceYear } from "../../api/performanceTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel, StatStrip, type Stat } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { SortBar } from "../../components/SortBar";
import { SortCaption } from "../../components/SortCaption";
import { SortTh } from "../../components/SortTh";
import { Term } from "../../components/Term";
import { cx } from "../../lib/cx";
import { isoDay, MONTH_ABBR, MONTH_NAMES, monthLabel } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { orderKey, sortRows, type SortSpec } from "../../lib/sort";
import { direction } from "../../lib/story";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { useViewChoice, VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { ROLLING_HOW } from "./performanceHowTo";
import { monthsTitle, rollingRange, rollingReading, rollingTitle } from "./performanceStory";
import { RollingCdiChart } from "./RollingCdiChart";
import { rollingWindows } from "./rollingCdi";

type Mode = "year" | "accumulated" | "rolling";

/** O painel no `useViewChoice`: a visão escolhida da tabela (Ano ou Acumulado). */
const YEAR_VIEW = "desempenho.ano-a-ano";

/** Onde essa escolha fica guardada neste navegador. */
export const YEAR_VIEW_KEY = VIEW_CHOICE_PREFIX + YEAR_VIEW;

// Os nomes levam "(visão)": "Ano" e "Acumulado" são também os cabeçalhos que ordenam a tabela, e
// "12 meses móveis" é o termo do subtítulo. O botão do cabeçalho fica com o nome da coluna (§ 2.9).
const MODES: ReadonlyArray<{ id: Mode; label: string; name: string }> = [
  { id: "year", label: "Ano", name: "Ano (visão)" },
  { id: "accumulated", label: "Acumulado", name: "Acumulado (visão)" },
  { id: "rolling", label: "12 meses móveis", name: "12 meses móveis (visão)" },
];

const TABLE_INFO =
  "Cada mês mede do último fechamento do mês anterior ao último do mês; o mês corrente vai até hoje. O índice da linha de baixo é medido nas mesmas janelas da carteira. Os meses acima do índice são os que a carteira rendeu mais que ele na mesma janela; mês em que o índice ainda não foi publicado não conta.";

const ROLLING_INFO =
  "Cada ponto é uma janela de 12 meses fechados, terminada no fim de um mês: a rentabilidade da carteira na janela contra a do CDI na mesma janela, pela diferença composta (a mesma do topo da tela). O primeiro mês da série começa no meio e não abre janela, e o mês corrente entra quando fecha. A conclusão aparece com 12 janelas (24 meses de série): com menos, um ano bom pesaria demais.";

/**
 * Ano a ano: a tabela mês × ano em dois modos — "Ano" (cada mês por si) e
 * "Acumulado" (desde o começo da série até o fim de cada mês) —, uma linha do
 * índice escolhido sob cada ano, nas mesmas janelas, e o resumo dos meses:
 * melhor, pior e quantos subiram e caíram. Em quantos meses a carteira ficou
 * acima do índice de "Comparar com" é o título do painel. Método em
 * docs/desempenho.md ("Ano a ano").
 */
export function YearByYearPanel({ perf }: Readonly<{ perf: Performance }>) {
  const [mode, setMode] = useViewChoice<Mode>(YEAR_VIEW, ["year", "accumulated", "rolling"], "year");
  const rolling = mode === "rolling";
  const windows = rolling ? rollingWindows(perf) : [];
  const available = perf.benchmarks.map((b) => ({ code: b.code, label: b.label }));
  const [chosen, setChosen] = useState<BenchmarkCode | "none">("cdi");
  const compare = available.find((b) => b.code === chosen) ?? null;
  const selectId = useId();
  const measured =
    mode === "year" ? "Rentabilidade de cada mês e do ano" : "Rentabilidade acumulada do começo da série ao fim de cada mês";
  const title = rolling ? rollingTitle(windows) : monthsTitle(perf, compare?.code ?? null);
  // O índice da comparação (CDI, IPCA, Ibovespa, IFIX) leva a marca no subtítulo.
  let subtitle: ReactNode = compare ? <TermText>{`${measured}, com o ${compare.label} nas mesmas janelas`}</TermText> : measured;
  if (rolling) {
    subtitle = (
      <>
        Rentabilidade em <Term id="movel">12 meses móveis</Term> contra o <Term id="cdi">CDI</Term> da mesma janela (diferença composta, em %), a cada
        fim de mês{rollingRange(windows)}
      </>
    );
  }
  let body = (
    <>
      <RollingCdiChart windows={windows} title={title} />
      <HowToRead yours={rollingReading(windows) ?? undefined} measures={ROLLING_HOW.measures} scale={ROLLING_HOW.scale} />
    </>
  );
  if (!rolling) {
    body =
      perf.years.length === 0 ? (
        <p className="field__hint">A tabela aparece quando um mês tiver dois fechamentos.</p>
      ) : (
        <>
          <StatStrip inset className="year-stats" items={monthStats(perf)} />
          <YearTable perf={perf} mode={mode} compare={compare} />
        </>
      );
  }
  return (
    <Panel
      className="year-panel"
      title={title}
      subtitle={subtitle}
      info={rolling ? ROLLING_INFO : TABLE_INFO}
      infoLabel={rolling ? "Como se mede cada janela de 12 meses" : "Como se mede cada mês"}
      actions={
        <div className="year-table__controls">
          <Segmented label="Visão do ano a ano" options={MODES} value={mode} onChange={setMode} />
          {!rolling && (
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
          )}
        </div>
      }
    >
      {body}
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

/**
 * A ordem dos anos (docs/design.md, "Ordenar tabelas e listas"): por padrão,
 * do mais novo para o mais velho; ou pelo total do ano (No ano ou Acumulado,
 * conforme a visão). Os meses não ordenam. A linha do índice anda com a da
 * carteira: o par é uma unidade.
 */
function yearSortSpec(accumulated: boolean): SortSpec<PerformanceYear> {
  return {
    id: "desempenho.ano-a-ano",
    defaultIs: { by: "year", dir: "desc" },
    fields: [
      { key: "year", label: "Ano", kind: "ordinal", first: "desc", phrases: ["Do mais velho ao mais novo", "Do mais novo ao mais velho"], value: (row) => row.year },
      {
        key: "total",
        label: accumulated ? "Acumulado" : "No ano",
        kind: "number",
        value: (row) => (accumulated ? row.accumulated_percent : row.return_percent),
      },
    ],
  };
}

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

/** A legenda da tabela do ano a ano: o que cada célula mede e, com a comparação, o índice nas mesmas janelas. */
function yearTableCaption(accumulated: boolean, compare: Compare): string {
  const measured = accumulated
    ? "Rentabilidade acumulada da carteira desde o começo da série até o fim de cada mês"
    : "Rentabilidade da carteira em cada mês e no ano";
  const index = compare ? `, com o ${compare.label} nas mesmas janelas` : "";
  return `${measured}${index}.`;
}

function YearTable({
  perf,
  mode,
  compare,
}: Readonly<{ perf: Performance; mode: Exclude<Mode, "rolling">; compare: Compare }>) {
  const accumulated = mode === "accumulated";
  const newest = perf.years.at(-1);
  const index = compare && newest ? newest.benchmarks[compare.code] : undefined;
  const lastDay = perf.window?.to;
  const lagging = compare && index?.as_of && lastDay && index.as_of < lastDay ? index.as_of : null;
  const spec = yearSortSpec(accumulated);
  const sort = useSort(spec, { count: perf.years.length });
  // A entrada na ordem padrão (do mais novo para o mais velho): é ela que desempata.
  const rows = sortRows([...perf.years].reverse(), spec, sort.state);
  const body = useRef<HTMLTableSectionElement>(null);
  useReorderGlide(body, sort.enabled ? spec.id : "", `${orderKey(sort.state)}#${rows.map((row) => row.year).join(",")}`);
  const totalLabel = accumulated ? "Acumulado" : "No ano";
  return (
    <>
      <SortBar sort={sort} className="year-table__sort" />
      {/* A rolagem lateral (celular) é do próprio navegador: o contêiner rolável recebe foco pelo teclado. */}
      <div className="month-table__scroll">
        <table className="month-table year-table">
          <SortCaption sort={sort}>{yearTableCaption(accumulated, compare)}</SortCaption>
          <thead>
            <tr>
              <SortTh sort={sort} by="year" label="Ano" />
              {MONTH_ABBR.map((m, i) => (
                <th key={m} scope="col">
                  <abbr title={MONTH_NAMES[i]}>{m}</abbr>
                </th>
              ))}
              <SortTh sort={sort} by="total" label={totalLabel} />
            </tr>
          </thead>
          <tbody ref={body}>
            {rows.map((row) => (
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
      <tr data-key={String(row.year)} className={cx(compare && "year-table__portfolio")}>
        <th scope="row">{row.year}</th>
        {/* As colunas são os doze meses, fixos: o mês é a chave. */}
        {months.map((value, i) => (
          <Cell key={MONTH_ABBR[i]} value={value} digits={digits} />
        ))}
        <td className={cx("month-table__total", `is-${direction(total)}`)}>{formatSignedPercent(total, digits)}</td>
      </tr>
      {compare && (
        <tr data-key={`${row.year}:index`} className="year-table__index">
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
