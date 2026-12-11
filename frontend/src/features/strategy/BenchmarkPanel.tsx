import { useId, useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import { useBenchmarkSheet } from "../../api/benchmarkQueries";
import type { BenchmarkBreakEven, BenchmarkHistoryRow, BenchmarkObjective, BenchmarkWindow } from "../../api/benchmarkTypes";
import { GlassCard } from "../../components/GlassCard";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { Term } from "../../components/Term";
import { cx } from "../../lib/cx";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent, parseDecimal } from "../../lib/format";
import { signedMoney, type Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderSentence, sortRows, SORT_HEADERS_HINT, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort, type SortControl } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { BenchmarkWindowsTable } from "../objectives/BenchmarkBand";
import { SortTh } from "../objectives/SortTh";
import { windowField } from "../objectives/windowSort";
import {
  addMonths,
  BASE_TEXT,
  breakEvenEquation,
  breakEvenGap,
  breakEvenText,
  breakEvenTitle,
  historyAbove,
  historyGap,
  historySpread,
  historyTitle,
  historyYours,
  netCdi,
  objectiveTarget,
  rowStateText,
  scoreboardTitle,
  scoreYours,
  shadowCell,
  shadowTitle,
  windowLabel,
} from "../objectives/benchmarkStory";
import "../objectives/benchmark.css";

/** Uma posição de 4 a 96 numa régua de `min` a `max` (a folga das pontas guarda o ponto e o número). */
function position(value: number, min: number, max: number): number {
  return max === min ? 50 : 4 + ((value - min) / (max - min)) * 92;
}

const PLACAR_VIEWS = ["chart", "table"] as const;
type PlacarView = (typeof PLACAR_VIEWS)[number];
const HISTORY_VIEWS = ["index", "window"] as const;
type HistoryView = (typeof HISTORY_VIEWS)[number];

/** Uma linha dos halteres: a carteira e o alvo na régua comum; sem placar, a frase. */
function DumbbellRow({ objective, w, min, max }: Readonly<{ objective: BenchmarkObjective; w: BenchmarkWindow; min: number; max: number }>) {
  const main = w.window === objective.main_window;
  const label = (
    <span className="dumbbell__label">
      {windowLabel(w.window)}
      {main && " (principal)"}
    </span>
  );
  if (w.state !== "scored" || w.portfolio_return_percent === null || w.target_return_percent === null) {
    return (
      <li className="dumbbell__row">
        {label}
        <p className="dumbbell__state">{rowStateText(objective, w)}</p>
      </li>
    );
  }
  const p = position(w.portfolio_return_percent, min, max);
  const t = position(w.target_return_percent, min, max);
  return (
    <li className="dumbbell__row">
      {label}
      <div className="dumbbell__track" role="img" aria-label={`${windowLabel(w.window)}: carteira ${formatSignedPercent(w.portfolio_return_percent, 2)}, alvo ${formatSignedPercent(w.target_return_percent, 2)}`}>
        <span className="dumbbell__axis" />
        <span className="dumbbell__zero" style={{ left: `${position(0, min, max)}%` }} />
        <span className="dumbbell__gap" style={{ left: `${Math.min(p, t)}%`, width: `${Math.abs(p - t)}%` }} />
        <span className="dumbbell__dot dumbbell__dot--target" style={{ left: `${t}%` }} />
        <span className="dumbbell__dot dumbbell__dot--portfolio" style={{ left: `${p}%` }} />
        <span className="dumbbell__value dumbbell__value--portfolio" style={{ left: `${Math.min(Math.max(p, 8), 92)}%` }}>
          {formatSignedPercent(w.portfolio_return_percent, 2)}
        </span>
        <span className="dumbbell__value dumbbell__value--target" style={{ left: `${Math.min(Math.max(t, 8), 92)}%` }}>
          {formatSignedPercent(w.target_return_percent, 2)}
        </span>
      </div>
    </li>
  );
}

/** a. O placar por janela: halteres, ou a tabela das seis janelas. */
function ScoreboardPanel({ objective }: Readonly<{ objective: BenchmarkObjective }>) {
  const money = useMoney();
  const [view, setView] = useViewChoice<PlacarView>("strategies.benchmark.placar", PLACAR_VIEWS, "chart");
  const scored = objective.windows.filter((w) => w.state === "scored");
  const values = scored.flatMap((w) => [w.portfolio_return_percent ?? 0, w.target_return_percent ?? 0]);
  const min = Math.min(0, ...values);
  const max = Math.max(0, ...values);
  const main = objective.windows.find((w) => w.window === objective.main_window);
  const net = objective.index_code === "cdi" && main ? netCdi(main) : null;
  return (
    <Panel
      title={scoreboardTitle(objective)}
      subtitle={BASE_TEXT}
      info="Excesso = (1 + carteira) ÷ (1 + alvo) − 1; ao ano, (1 + excesso)^(365 ÷ dias) − 1, só em janela de mais de 365 dias. A carteira é a cota (TWR), bruta do IR sobre ganho não vendido; o CDI é o bruto do Banco Central; o IPCA, do IBGE pelo Banco Central, com a data. Fora da conta: o IR na venda, custos fora do livro e o futuro."
      actions={
        <Segmented<PlacarView>
          label="Visão do placar"
          options={[
            { id: "chart", label: "Gráfico" },
            { id: "table", label: "Tabela" },
          ]}
          value={view}
          onChange={setView}
        />
      }
    >
      {net && (
        <p className="benchmark-net">
          Com o <Term id="cdi">CDI</Term> líquido de 15% (o que um título de mais de dois anos deixa), o alvo {windowLabel(objective.main_window).toLowerCase()} seria{" "}
          {formatSignedPercent(net.target, 2)} e o excesso, {formatSignedPercent(net.excess, 2)}. O alvo do objetivo não muda.
        </p>
      )}
      {view === "chart" ? (
        <>
          <ul className="dumbbell" aria-label={`Carteira e ${objectiveTarget(objective)} por janela`}>
            {objective.windows.map((w) => (
              <DumbbellRow key={w.window} objective={objective} w={w} min={min} max={max} />
            ))}
          </ul>
          <p className="dumbbell__legend">
            <span className="dumbbell__key">
              <span className="dumbbell__dot dumbbell__dot--portfolio" /> Carteira (em cima)
            </span>
            <span className="dumbbell__key">
              <span className="dumbbell__dot dumbbell__dot--target" /> {objectiveTarget(objective)} (embaixo)
            </span>
            <span>O traço em pé é o zero.</span>
          </p>
        </>
      ) : (
        <BenchmarkWindowsTable objective={objective} />
      )}
      <HowToRead
        yours={scoreYours(objective, money) ?? undefined}
        measures="Quanto a carteira rendeu contra a régua em cada janela, pela variação da cota."
        scale="Carteira à direita do alvo: rendeu mais na janela; à esquerda, menos. Janelas discordam: cada uma conta outra história."
      />
    </Panel>
  );
}

/** Uma barra divergente: a diferença da sombra, a partir do zero; olho fechado, sem tamanho nem lado. */
function DivergingRow({ objective, w, scale, money }: Readonly<{ objective: BenchmarkObjective; w: BenchmarkWindow; scale: number; money: Money }>) {
  const main = w.window === objective.main_window;
  const label = (
    <span className="dumbbell__label">
      {windowLabel(w.window)}
      {main && " (principal)"}
    </span>
  );
  const diff = w.shadow?.difference ?? null;
  if (w.state !== "scored" || !w.shadow || diff === null || money.hidden) {
    const text = w.state === "scored" ? shadowCell(w, money) : rowStateText(objective, w);
    return (
      <li className="diverging__row">
        {label}
        <span className="diverging__value diverging__value--plain">{text}</span>
      </li>
    );
  }
  const up = diff >= 0;
  const width = scale > 0 ? (Math.abs(diff) / scale) * 50 : 0;
  return (
    <li className="diverging__row diverging__row--bar">
      {label}
      <span className="diverging__track" aria-hidden="true">
        <span className="diverging__zero" />
        <span className={cx("diverging__bar", up ? "diverging__bar--up" : "diverging__bar--down")} style={{ width: `${width}%` }} />
      </span>
      <span className="diverging__value">{signedMoney(money, diff)}</span>
    </li>
  );
}

/** A frase da ordem na legenda da tabela própria, como a `DataTable` escreve. */
function OrderCaption<T>({ sort }: Readonly<{ sort: SortControl<T> }>) {
  if (!sort.enabled) return null;
  return <span className="sr-only">{` ${orderSentence(sort.spec, sort.state)} ${SORT_HEADERS_HINT}`}</span>;
}

/** A ordem da tabela da carteira-sombra (`estrategias.sombra`): padrão, da janela mais curta à mais longa. */
function shadowSpec(objective: BenchmarkObjective): SortSpec<BenchmarkWindow> {
  return {
    id: "estrategias.sombra",
    defaultIs: { by: "window", dir: "asc" },
    fields: [
      windowField(objective),
      { key: "start", label: "Patrimônio na base", kind: "number", value: (w) => w.shadow?.start_value ?? null },
      { key: "shadow", label: "Carteira-sombra hoje", kind: "number", value: (w) => w.shadow?.value ?? null },
      { key: "market", label: "Patrimônio hoje", kind: "number", value: (w) => w.shadow?.market_value ?? null },
    ],
  };
}

/** b. Em reais: a carteira contra a carteira-sombra, por janela. */
function ShadowPanel({ objective }: Readonly<{ objective: BenchmarkObjective }>) {
  const money = useMoney();
  const body = useRef<HTMLTableSectionElement>(null);
  const diffs = objective.windows.map((w) => Math.abs(w.shadow?.difference ?? 0));
  const scale = Math.max(0, ...diffs);
  const main = objective.windows.find((w) => w.window === objective.main_window);
  const s = main?.state === "scored" ? main.shadow : null;
  const yours =
    s && !s.exhausted_on && !money.hidden
      ? `Os seus aportes, rendendo ${objectiveTarget(objective)}, somariam ${money.brl(s.value)} hoje; a carteira vale ${money.brl(s.market_value)}.`
      : undefined;
  const scored = objective.windows.filter((w) => w.state === "scored" && w.shadow && !w.shadow.exhausted_on);
  const spec = shadowSpec(objective);
  const sort = useSort(spec, { count: scored.length });
  const rows = sortRows(scored, spec, sort.state);
  useReorderGlide(body, sort.enabled ? spec.id : "", `${orderKey(sort.state)}#${rows.map((w) => w.window).join(",")}`);
  return (
    <Panel
      title={shadowTitle(objective, money)}
      subtitle={<>A carteira contra a <Term id="carteira-sombra">carteira-sombra</Term>: os mesmos aportes e retiradas, rendendo {objectiveTarget(objective)}</>}
      info="Sombra: começa no patrimônio da base da janela e, a cada dia, rende o alvo do dia e recebe os mesmos aportes e retiradas (menos os proventos) da cota, os mesmos do “aplicado” do gráfico de patrimônio. Diferença = patrimônio no fim − sombra."
    >
      <ul className="diverging" aria-label={`Diferença em reais por janela: ${objectiveTarget(objective)}`}>
        {objective.windows.map((w) => (
          <DivergingRow key={w.window} objective={objective} w={w} scale={scale} money={money} />
        ))}
      </ul>
      {rows.length > 0 && (
        <div className="data-table-block">
          <SortBar sort={sort} />
          <div className="data-table data-table--stack benchmark-table__wrap">
            <table className="data-table__table benchmark-table">
              <caption className="sr-only">
                Patrimônio na base, carteira-sombra e patrimônio hoje, por janela
                <OrderCaption sort={sort} />
              </caption>
              <thead>
                <tr>
                  <SortTh sort={sort} by="window" label="Janela" />
                  <SortTh sort={sort} by="start" label="Patrimônio na base" end />
                  <SortTh sort={sort} by="shadow" label="Carteira-sombra hoje" end />
                  <SortTh sort={sort} by="market" label="Patrimônio hoje" end />
                </tr>
              </thead>
              <tbody ref={body}>
                {rows.map((w) => (
                  <tr key={w.window} data-key={w.window} className={cx(w.window === objective.main_window && "is-marked")}>
                    <th scope="row">
                      {windowLabel(w.window)}
                      {w.from && <span className="benchmark-table__asof"> desde {isoDay(w.from, true)}</span>}
                    </th>
                    <td className="is-end" data-label="Na base">
                      {money.brl(w.shadow?.start_value ?? 0)}
                    </td>
                    <td className="is-end" data-label="Sombra hoje">
                      {money.brl(w.shadow?.value ?? 0)}
                    </td>
                    <td className="is-end" data-label="Patrimônio hoje">
                      {money.brl(w.shadow?.market_value ?? 0)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
      <HowToRead
        yours={yours}
        measures="O que você teria se cada aporte e retirada tivesse rendido a régua desde o começo da janela."
        scale="À direita do zero, a carteira tem mais que a sombra; à esquerda, menos."
      />
    </Panel>
  );
}

type RateFieldProps = { cdi12m: number | null; ofCdi: number | null; onChange: (ofCdi: number | null) => void };

/** A taxa da Renda Fixa da conta, em % do CDI, "só para ver": recalcula ao sair do campo, não grava. */
function RateField({ cdi12m, ofCdi, onChange }: Readonly<RateFieldProps>) {
  const id = useId();
  const [text, setText] = useState(ofCdi === null ? "100" : String(ofCdi).replace(".", ","));
  const [error, setError] = useState<string | null>(null);
  const commit = () => {
    const value = parseDecimal(text);
    if (value === null || value < 0 || value > 300) {
      setError("Use entre 0% e 300% do CDI.");
      return;
    }
    setError(null);
    onChange(value === 100 ? null : value);
  };
  return (
    <div className="benchmark-rate">
      <div className="field">
        <label htmlFor={id} className="field__label">
          Taxa da Renda Fixa
        </label>
        <div className="benchmark-form__value">
          <input
            id={id}
            className="text-input"
            inputMode="decimal"
            value={text}
            disabled={cdi12m === null}
            aria-invalid={error ? true : undefined}
            aria-describedby={`${id}-hint`}
            onChange={(event) => setText(event.target.value)}
            onBlur={commit}
            onKeyDown={(event) => {
              if (event.key === "Enter") commit();
            }}
          />
          <span className="benchmark-form__suffix">% do CDI</span>
        </div>
        {error ? (
          <span id={`${id}-hint`} className="rule-row__error" role="alert">
            {error}
          </span>
        ) : (
          <span id={`${id}-hint`} className="field__hint">
            O padrão é 100% do CDI pelo Focus. Use a taxa que a sua Renda Fixa paga, se souber.
          </span>
        )}
      </div>
      {ofCdi !== null && (
        <MagneticButton
          variant="ghost"
          magnetic={false}
          onClick={() => {
            setText("100");
            setError(null);
            onChange(null);
          }}
        >
          Voltar ao padrão
        </MagneticButton>
      )}
    </div>
  );
}

/** A janela tem conta para frente: a linha de números (a outra é a frase do motivo). */
const withCatchUp = (w: BenchmarkWindow) => w.state === "scored" && w.catch_up_12m_percent !== null && w.from !== null && w.to !== null;

/** A ordem do retorno para empatar (`estrategias.empatar`): padrão, da janela mais curta à mais longa. */
function catchUpSpec(objective: BenchmarkObjective): SortSpec<BenchmarkWindow> {
  return {
    id: "estrategias.empatar",
    defaultIs: { by: "window", dir: "asc" },
    fields: [
      windowField(objective),
      { key: "from", label: "Período até daqui a 12 meses", kind: "date", first: "asc", value: (w) => (withCatchUp(w) ? w.from : null) },
      { key: "catch_up", label: "Precisa render nos próximos 12 meses", kind: "number", value: (w) => (withCatchUp(w) ? w.catch_up_12m_percent : null) },
    ],
  };
}

/** A linha de retorno para empatar de uma janela. */
function CatchUpRow({ objective, w }: Readonly<{ objective: BenchmarkObjective; w: BenchmarkWindow }>) {
  const label = <th scope="row">{windowLabel(w.window)}</th>;
  if (w.state !== "scored" || w.catch_up_12m_percent === null || !w.from || !w.to) {
    return (
      <tr data-key={w.window}>
        {label}
        <td colSpan={2} className="benchmark-table__state">
          {w.state === "scored" ? "Sem conta para frente nesta janela." : rowStateText(objective, w)}
        </td>
      </tr>
    );
  }
  return (
    <tr className={cx(w.window === objective.main_window && "is-marked")} data-key={w.window}>
      {label}
      <td data-label="Período">
        {isoDay(w.from, true)} a {isoDay(addMonths(w.to, 12), true)}
      </td>
      <td className="is-end" data-label="Precisa render nos próximos 12 meses">
        {formatSignedPercent(w.catch_up_12m_percent, 2)}
      </td>
    </tr>
  );
}

/** As duas fatias da conta: Renda Fixa e o resto, nomeadas. */
function StackBar({ b }: Readonly<{ b: BenchmarkBreakEven }>) {
  const fixed = Math.min(Math.max(b.fixed_share_percent, 0), 100);
  return (
    <div className="stack-bar" role="img" aria-label={`Renda Fixa ${formatPercent(fixed, 1)}, o resto ${formatPercent(100 - fixed, 1)}`}>
      {fixed > 0 && (
        <span className="stack-bar__part stack-bar__part--fixed" style={{ width: `${fixed}%` }}>
          Renda Fixa {formatPercent(fixed, 1)}
        </span>
      )}
      {fixed < 100 && (
        <span className="stack-bar__part stack-bar__part--rest" style={{ width: `${100 - fixed}%` }}>
          O resto {formatPercent(100 - fixed, 1)}
        </span>
      )}
    </div>
  );
}

type ForwardProps = { objective: BenchmarkObjective; breakEven: BenchmarkBreakEven; cdi12m: number | null; ofCdi: number | null; onRate: (ofCdi: number | null) => void; surveyDate: string | null };

/** O retorno para empatar por janela (CDI e IPCA): qualquer coluna ordena; a janela sem conta vai para o fim. */
function CatchUpTable({ objective }: Readonly<{ objective: BenchmarkObjective }>) {
  const body = useRef<HTMLTableSectionElement>(null);
  const spec = catchUpSpec(objective);
  const sort = useSort(spec, { count: objective.windows.length });
  const rows = sortRows(objective.windows, spec, sort.state);
  useReorderGlide(body, sort.enabled ? spec.id : "", `${orderKey(sort.state)}#${rows.map((w) => w.window).join(",")}`);
  return (
    <div className="data-table-block">
      <SortBar sort={sort} />
      <div className="data-table data-table--stack benchmark-table__wrap">
        <table className="data-table__table benchmark-table">
          <caption className="data-table__caption">
            Retorno para empatar, por janela
            <OrderCaption sort={sort} />
          </caption>
          <thead>
            <tr>
              <SortTh sort={sort} by="window" label="Janela" />
              <SortTh sort={sort} by="from" label="Período até daqui a 12 meses" />
              <SortTh sort={sort} by="catch_up" label="Precisa render nos próximos 12 meses" end />
            </tr>
          </thead>
          <tbody ref={body}>
            {rows.map((w) => (
              <CatchUpRow key={w.window} objective={objective} w={w} />
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

/** c. Daqui para frente: a taxa da Renda Fixa, a conta de empate e o retorno para empatar por janela. */
function ForwardPanel({ objective, breakEven, cdi12m, ofCdi, onRate, surveyDate }: Readonly<ForwardProps>) {
  const gap = breakEvenGap(objective, breakEven);
  const equation = breakEvenEquation(objective, breakEven);
  const hasCatchUp = objective.index_code === "cdi" || objective.index_code === "ipca";
  const rest = breakEven.rest_needed_percent;
  const premise = surveyDate ? `Focus de ${isoDay(surveyDate, true)}` : "o Focus mais recente";
  return (
    <Panel
      title={breakEvenTitle(objective, breakEven, cdi12m)}
      subtitle={<><Term id="conta-empate">Conta de empate</Term> e <Term id="retorno-empatar">retorno para empatar</Term>, nos próximos 12 meses</>}
      info={`Premissas: ${premise}; a taxa da Renda Fixa (padrão 100% do CDI, ou a sua); a fatia em Renda Fixa de hoje, só a classe Renda Fixa (Treasuries, a Renda Fixa Internacional, ficam no resto: a taxa em CDI não serve para título em dólar). O resto = (alvo − fatia × taxa) ÷ (1 − fatia). Fora da conta: IR, custos, a Renda Fixa não render a taxa e o futuro das outras classes.`}
    >
      {!gap && <RateField cdi12m={cdi12m} ofCdi={ofCdi} onChange={onRate} />}
      <p className="benchmark-band__forward">{breakEvenText(objective, breakEven, cdi12m)}</p>
      {equation && <p className="benchmark-equation">{equation}</p>}
      {!gap && <StackBar b={breakEven} />}
      {hasCatchUp && <CatchUpTable objective={objective} />}
      <HowToRead
        yours={!gap && rest !== null ? `De cada R$ 100,00 fora da Renda Fixa, a conta pede R$ ${formatPercent(100 + rest, 2).replace("%", "")} daqui a 12 meses.` : undefined}
        measures="Quanto o resto (tudo fora da classe Renda Fixa, Treasuries incluídos) teria de render para a carteira igualar a régua em 12 meses."
        scale="Mais Renda Fixa ou taxa maior nela muda o que sobra para o resto. É aritmética sobre premissas, não uma previsão."
      />
    </Panel>
  );
}

/** O desenho da faixa mín–máx, com a mediana e o zero. */
function RangeGlyph({ row, min, max }: Readonly<{ row: BenchmarkHistoryRow; min: number; max: number }>) {
  if (row.min_percent === null || row.max_percent === null || row.median_percent === null) return null;
  const at = (v: number) => `${position(v, min, max)}%`;
  return (
    <span className="range-glyph" aria-hidden="true">
      <span className="range-glyph__zero" style={{ left: at(0) }} />
      <span className="range-glyph__line" style={{ left: at(row.min_percent), width: `${position(row.max_percent, min, max) - position(row.min_percent, min, max)}%` }} />
      <span className="range-glyph__median" style={{ left: at(row.median_percent) }} />
    </span>
  );
}

/** A linha tem janela inteira: sem ela (a frase do motivo), os números são nulos e vão para o fim. */
const historyValue = (pick: (row: BenchmarkHistoryRow) => number | null) => (row: BenchmarkHistoryRow) => (historyGap(row) ? null : pick(row));

/**
 * A ordem da frequência histórica (`estrategias.frequencia`). Agrupar (por
 * índice ou por janela) é estrutura e fica; a ordem vale dentro de cada grupo.
 * O padrão é a ordem do grupo, a fixa de hoje.
 */
const HISTORY_SORT: SortSpec<BenchmarkHistoryRow> = {
  id: "estrategias.frequencia",
  defaultLabel: "na ordem do grupo",
  fields: [
    { key: "label", label: "Índice", kind: "text", value: (row) => row.label },
    { key: "months", label: "Janela", kind: "number", first: "asc", value: (row) => row.months },
    { key: "since", label: "Desde", kind: "date", value: (row) => row.since },
    { key: "windows", label: "Janelas", kind: "number", value: historyValue((row) => row.windows) },
    { key: "above", label: "Acima do alvo", kind: "number", value: historyValue((row) => row.above) },
    { key: "median", label: "Excesso ao ano (mediana)", kind: "number", value: historyValue((row) => row.median_percent) },
  ],
};

const historyKey = (row: BenchmarkHistoryRow) => `${row.other}-${row.months}`;

/** As linhas em grupos seguidos (o índice, ou a janela), cada grupo na ordem escolhida. */
function inGroups(rows: readonly BenchmarkHistoryRow[], groupOf: (row: BenchmarkHistoryRow) => string, sort: SortControl<BenchmarkHistoryRow>): BenchmarkHistoryRow[] {
  const groups: BenchmarkHistoryRow[][] = [];
  for (const row of rows) {
    const last = groups.at(-1);
    if (last && groupOf(last[0] as BenchmarkHistoryRow) === groupOf(row)) last.push(row);
    else groups.push([row]);
  }
  return groups.flatMap((group) => sortRows(group, HISTORY_SORT, sort.state));
}

/** d. Os índices no passado: a frequência histórica, em grupos fixos; dentro de cada um, a ordem escolhida. */
function HistoryPanel({ objective, rows }: Readonly<{ objective: BenchmarkObjective; rows: readonly BenchmarkHistoryRow[] }>) {
  const [view, setView] = useViewChoice<HistoryView>("strategies.benchmark.history", HISTORY_VIEWS, "index");
  const body = useRef<HTMLTableSectionElement>(null);
  const sort = useSort(HISTORY_SORT, { count: rows.length });
  const grouped = view === "index" ? rows : [...rows].sort((a, b) => a.months - b.months);
  const values = rows.flatMap((r) => [r.min_percent, r.max_percent]).filter((v): v is number => v !== null);
  const min = Math.min(0, ...values);
  const max = Math.max(0, ...values);
  const groupOf = (row: BenchmarkHistoryRow) => (view === "index" ? row.other : String(row.months));
  const ordered = inGroups(grouped, groupOf, sort);
  useReorderGlide(body, sort.enabled ? HISTORY_SORT.id : "", `${view}#${orderKey(sort.state)}#${ordered.map(historyKey).join(",")}`);
  return (
    <Panel
      title={historyTitle(objective, rows)}
      subtitle={<><Term id="janela-movel">Janelas móveis</Term> de 12, 36 e 60 meses, mês a mês, contra {objectiveTarget(objective)}</>}
      info="Fontes: CDI e IPCA do Banco Central, Ibovespa do Yahoo, IFIX das estatísticas da B3, desde 2011; S&P 500 do Yahoo convertido pelo dólar do dia, desde quando há preço guardado. Índices sem custo, sem IR e sem a diferença de quem os replica."
      actions={
        <Segmented<HistoryView>
          label="Agrupar a frequência"
          options={[
            { id: "index", label: "Por índice" },
            { id: "window", label: "Por janela" },
          ]}
          value={view}
          onChange={setView}
        />
      }
    >
      <p className="benchmark-fact">Fato sobre índices, não sobre ativos nem sobre a sua carteira. O que aconteceu nessas janelas não diz o que vai acontecer.</p>
      <div className="data-table-block">
        <SortBar sort={sort} />
        <div className="data-table data-table--stack benchmark-table__wrap">
          <table className="data-table__table benchmark-table history-table">
            <caption className="sr-only">
              Frequência histórica dos outros índices contra {objectiveTarget(objective)}
              <OrderCaption sort={sort} />
            </caption>
            <thead>
              <tr>
                <SortTh sort={sort} by="label" label="Índice" />
                <SortTh sort={sort} by="months" label="Janela" />
                <SortTh sort={sort} by="since" label="Desde" />
                <SortTh sort={sort} by="windows" label="Janelas" end />
                <SortTh sort={sort} by="above" label="Acima do alvo" end />
                <SortTh sort={sort} by="median" label="Excesso ao ano: mín · mediana · máx" end />
                <th scope="col">Faixa</th>
              </tr>
            </thead>
            <tbody ref={body}>
              {ordered.map((row, i) => {
                const gap = historyGap(row);
                const start = i > 0 && groupOf(ordered[i - 1] as BenchmarkHistoryRow) !== groupOf(row);
                return (
                  <tr key={historyKey(row)} data-key={historyKey(row)} className={cx(start && "is-group-start")}>
                    <th scope="row">{row.label}</th>
                    <td data-label="Janela">{row.months} meses</td>
                    <td data-label="Desde">{row.since ? isoDay(row.since, true) : "—"}</td>
                    {gap ? (
                      <td colSpan={4} className="benchmark-table__state">
                        {gap}
                      </td>
                    ) : (
                      <>
                        <td className="is-end" data-label="Janelas">
                          {row.windows}
                        </td>
                        <td className="is-end" data-label="Acima do alvo">
                          {historyAbove(row)}
                        </td>
                        <td className="is-end" data-label="Mín · mediana · máx">
                          {historySpread(row)}
                        </td>
                        <td data-label="Faixa">
                          <RangeGlyph row={row} min={min} max={max} />
                        </td>
                      </>
                    )}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
      <HowToRead
        yours={historyYours(objective, rows) ?? undefined}
        measures="Em quantas janelas do mesmo tamanho, desde 2011, cada índice rendeu mais que a régua."
        scale="Muitas vezes acima não quer dizer sempre; a faixa vai do menor ao maior excesso de cada índice. Janelas longas se sobrepõem e não são independentes."
      />
    </Panel>
  );
}

type BenchmarkPanelProps = { objective: BenchmarkObjective; cdi12m: number | null; surveyDate: string | null };

/**
 * A visão 8, "Ganhar do índice" (telas-e § 4), quando o objetivo escolhido em
 * Estratégias é de índice: o placar por janela, a carteira contra a sombra, a
 * conta para frente e a frequência histórica dos outros índices. A folha do
 * objetivo (`GET /benchmark-objectives/{id}`) traz a frequência e refaz a
 * conta de empate com a taxa da Renda Fixa pedida.
 */
export function BenchmarkPanel({ objective, cdi12m, surveyDate }: Readonly<BenchmarkPanelProps>) {
  const [ofCdi, setOfCdi] = useState<number | null>(null);
  const rate = ofCdi !== null && cdi12m !== null ? Math.round(((ofCdi / 100) * cdi12m) * 10_000) / 10_000 : null;
  const sheet = useBenchmarkSheet(objective.id, rate);
  const data = sheet.data ?? objective;
  return (
    <div className="benchmark-views" aria-busy={sheet.isFetching || undefined}>
      <ScoreboardPanel objective={data} />
      <ShadowPanel objective={data} />
      <ForwardPanel objective={data} breakEven={data.break_even} cdi12m={cdi12m} ofCdi={ofCdi} onRate={setOfCdi} surveyDate={surveyDate} />
      {sheet.isPending && <Skeleton height={320} radius={22} />}
      {sheet.isError && !sheet.data && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar a frequência histórica</h2>
          <p className="state-card__text">{errorMessage(sheet.error)}</p>
          <MagneticButton onClick={() => void sheet.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {data.history && <HistoryPanel objective={data} rows={data.history} />}
    </div>
  );
}
