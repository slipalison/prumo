import { useRef, useState } from "react";
import type { StrategiesResponse, StrategyBuy, StrategyEntry, YieldMark } from "../../api/strategyTypes";
import { ASSET_CLASSES } from "../../api/types";
import { Sparkline } from "../../components/chart/Sparkline";
import { HowToRead } from "../../components/HowToRead";
import { IconAlert, IconInfo } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { SortBar } from "../../components/SortBar";
import { SortHeader } from "../../components/SortHeader";
import { Term } from "../../components/Term";
import { CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatDay, formatPercent } from "../../lib/format";
import { formatMonth } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderSentence, sortRows, SORT_HEADERS_HINT, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { ariaSortFor, useSort, type SortControl } from "../../lib/useSort";
import { COPY } from "./strategyCopy";
import { baseGap, buyPaths, markText, markTone, notPayingBuy, notPayingLine, yieldsTitle, yieldsYours } from "./strategyStory";

const WINDOWS = ["12 meses", "13–24", "25–36", "37–48", "49–60"] as const;
const WINDOW_KEYS = ["w12", "w24", "w36", "w48", "w60"] as const;
const perShare = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/** `1,10`, `0,00` ou "—" (janela sem dado ≠ janela sem pagamento: o leitor de tela ouve a diferença). */
function WindowValue({ value }: Readonly<{ value: number | null }>) {
  if (value === null) return <span aria-label={COPY.yields.noData}>—</span>;
  return <>{perShare.format(value)}</>;
}

function Mark({ mark }: Readonly<{ mark: YieldMark }>) {
  const money = useMoney();
  const tone = markTone(mark);
  return (
    <li className={`yield-mark yield-mark--${tone}`}>
      {tone === "info" || tone === "up" ? <IconInfo width={13} height={13} aria-hidden="true" /> : <IconAlert width={13} height={13} aria-hidden="true" />}
      {markText(mark, money)}
    </li>
  );
}

const classOrder = (buy: StrategyBuy) => ASSET_CLASSES.indexOf(buy.asset_class);

/**
 * A ordem da tabela (`estrategias.rendimento`): o padrão é por classe, com o
 * símbolo desempatando (a ordem de entrada). A diferença entre as bases (a
 * antiga "Ordem dos ativos") e o rendimento de 12 meses ordenam só pelo
 * "Ordenar por": não têm coluna própria. O traço e as marcas não ordenam.
 */
const YIELDS_SORT: SortSpec<StrategyBuy> = {
  id: "estrategias.rendimento",
  defaultIs: { by: "class", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (buy) => buy.symbol },
    { key: "class", label: "Classe", kind: "ordinal", phrases: ["Na ordem das classes", "Na ordem inversa das classes"], value: classOrder },
    ...WINDOW_KEYS.map((key, i) => ({ key, label: WINDOWS[i] ?? key, kind: "number" as const, value: (buy: StrategyBuy) => buy.windows[i] ?? null })),
    { key: "average", label: "Média", kind: "number", value: (buy) => buy.average },
    { key: "yield", label: "Rendimento, média", kind: "number", value: (buy) => buy.yield_percent },
    { key: "yield_12m", label: "Rendimento, 12 meses", kind: "number", value: (buy) => buy.yield_12m_percent },
    {
      key: "base_gap",
      label: "Diferença entre as bases",
      kind: "number",
      value: (buy) => (buy.yield_percent === null || buy.yield_12m_percent === null ? null : baseGap(buy)),
    },
  ],
};

/** O `<th>` que ordena da tabela. */
function Th({ sort, by, label, end = false, className, sub }: Readonly<{ sort: SortControl<StrategyBuy>; by: string; label: string; end?: boolean; className?: string; sub?: string }>) {
  return (
    <th scope="col" className={cx(end && "is-end", className)} aria-sort={ariaSortFor(sort, by)}>
      <SortHeader sort={sort} by={by} label={label} markTerms={false} align={end ? "end" : "start"} sub={sub} />
    </th>
  );
}

/** Ativo, classe, as cinco janelas, o traço, a média, o rendimento e as marcas. */
const COLUMNS = 11;

/** Por que não há média: nunca pagou, paga há menos de um ano (conta os 12 meses) ou o histórico não tem janela inteira. */
function noAverageText(buy: StrategyBuy): string {
  if (buy.marks.some((m) => m.code === "never_paid")) return "não pagou";
  if (buy.marks.some((m) => m.code === "insufficient_history")) return "menos de 1 ano";
  return "sem janela inteira";
}

type YieldRowProps = { buy: StrategyBuy; index: number; entries: readonly StrategyEntry[] };

/** Uma linha da tabela: as janelas em números e num traço, a média, as duas bases e as marcas. */
function YieldRow({ buy, index, entries }: Readonly<YieldRowProps>) {
  return (
    <tr style={{ ["--row" as string]: index }} data-key={buy.symbol}>
      <th scope="row" className="yield-table__asset">
        <span className="yield-table__symbol">{buy.symbol}</span>
        <span className="yield-table__paths">{buyPaths(buy, entries)}</span>
      </th>
      <td data-label="Classe">{CLASS_META[buy.asset_class].label}</td>
      {buy.windows.map((value, i) => (
        <td key={WINDOWS[i]} data-label={WINDOWS[i]} className="is-end yield-table__window">
          <WindowValue value={value} />
        </td>
      ))}
      <td className="yield-table__line" data-label="Janelas, da mais nova à mais velha">
        {buy.windows.map((value, i) => (
          <span key={WINDOWS[i]}>
            {i > 0 && " · "}
            <WindowValue value={value} />
          </span>
        ))}
      </td>
      <td className="yield-table__spark">
        <Sparkline values={[...buy.windows].reverse()} baseline={0} />
      </td>
      <td data-label="Média" className="is-end">
        {buy.average === null ? (
          noAverageText(buy)
        ) : (
          <>
            <span className="paths-table__top">{perShare.format(buy.average)}</span>
            <span className="paths-table__bottom">
              de {buy.average_years} {buy.average_years === 1 ? "ano" : "anos"}
            </span>
          </>
        )}
      </td>
      <td data-label="Rendimento (média · 12 meses)" className="is-end">
        <span className="paths-table__top">{buy.yield_percent === null ? "—" : formatPercent(buy.yield_percent, 2)}</span>
        <span className="paths-table__bottom">{buy.yield_12m_percent === null ? "—" : formatPercent(buy.yield_12m_percent, 2)}</span>
      </td>
      <td data-label="Marcas">
        {buy.marks.length > 0 ? (
          <ul className="yield-marks">
            {buy.marks.map((mark) => (
              <Mark key={mark.code} mark={mark} />
            ))}
          </ul>
        ) : (
          <span className="muted">nenhuma</span>
        )}
      </td>
    </tr>
  );
}

/**
 * 2.3 De onde vem o rendimento: por ativo que algum caminho recebe, as cinco
 * janelas de 12 meses em números e num traço, a média, as duas bases e as
 * marcas com o tamanho escrito. A tabela vai inteira; no celular, cada ativo
 * vira um cartão com as cinco janelas numa linha. Qualquer coluna de dado
 * ordena; o grupo dos que não pagam proventos continua grupo, na mesma ordem.
 */
export function YieldSources({ data }: Readonly<{ data: StrategiesResponse }>) {
  const money = useMoney();
  const body = useRef<HTMLTableSectionElement>(null);
  const [showOthers, setShowOthers] = useState(false);
  const sort = useSort(YIELDS_SORT, { count: data.buys.length });
  // Objetivo de renda: quem não paga provento sai dos caminhos (decisão do dono 3) e vai para um grupo com nome e contagem.
  const income = data.kind === "monthly_income";
  // A entrada já vem na ordem padrão (classe, depois o símbolo): é ela que desempata.
  const byClass = [...data.buys].sort((a, b) => classOrder(a) - classOrder(b) || a.symbol.localeCompare(b.symbol));
  const sorted = sortRows(byClass, YIELDS_SORT, sort.state);
  const rows = income ? sorted.filter((b) => !notPayingBuy(b)) : sorted;
  const others = income ? sorted.filter(notPayingBuy) : [];
  const { sources } = data;
  const yours = yieldsYours(rows, money);
  useReorderGlide(body, sort.enabled ? YIELDS_SORT.id : "", `${orderKey(sort.state)}#${rows.map((b) => b.symbol).join(",")}`);

  return (
    <Panel
      className="yield-sources"
      flush
      title={yieldsTitle(rows)}
      subtitle={`Proventos por cota de hoje, com desdobramentos descontados, em janelas de 12 meses que terminam hoje (de ${formatMonth(sources.windows_from)} a ${formatMonth(sources.windows_to)}); rendimento líquido pelo imposto de ${sources.tax_year} sobre o preço de ${formatDay(sources.as_of)}.`}
    >
      {rows.length === 0 && others.length === 0 ? (
        <p className="yield-sources__empty">Nenhum caminho põe dinheiro em ativo que paga proventos.</p>
      ) : (
        <div className="data-table-block">
          <SortBar sort={sort} />
          <div className="yield-sources__wrap">
            <table className="yield-table">
              <caption className="sr-only">
                De onde vem o rendimento de cada ativo, em R$ por cota, bruto
                {sort.enabled && ` ${orderSentence(YIELDS_SORT, sort.state)} ${SORT_HEADERS_HINT}`}
              </caption>
              <thead>
                <tr>
                  <Th sort={sort} by="symbol" label="Ativo" />
                  <Th sort={sort} by="class" label="Classe" />
                  {WINDOWS.map((w, i) => (
                    <Th key={w} sort={sort} by={WINDOW_KEYS[i] ?? w} label={w} end className="yield-table__window" />
                  ))}
                  <th scope="col" className="yield-table__spark">
                    <span className="sr-only">Traço das cinco janelas</span>
                  </th>
                  <Th sort={sort} by="average" label="Média" end />
                  <Th sort={sort} by="yield" label="Rendimento" end sub="média · 12 meses" />
                  <th scope="col">Marcas</th>
                </tr>
              </thead>
              <tbody ref={body}>
                {rows.map((buy, index) => (
                  <YieldRow key={buy.symbol} buy={buy} index={index} entries={data.strategies} />
                ))}
              </tbody>
              {others.length > 0 && (
                <tbody className="yield-table__group">
                  <tr className="yield-table__group-head">
                    <th scope="rowgroup" colSpan={COLUMNS}>
                      <span>{notPayingLine(others)}</span>{" "}
                      <button type="button" className="link-btn" aria-expanded={showOthers} onClick={() => setShowOthers((v) => !v)}>
                        {showOthers ? "esconder" : "ver"}
                      </button>
                    </th>
                  </tr>
                  {showOthers && others.map((buy, index) => <YieldRow key={buy.symbol} buy={buy} index={index} entries={data.strategies} />)}
                </tbody>
              )}
            </table>
          </div>
        </div>
      )}
      <div className="yield-sources__how">
        <HowToRead
          measures={
            <>
              {COPY.yields.measures} A base do título é a <Term id="media-5-anos">média de até 5 anos</Term>.
            </>
          }
          scale={COPY.yields.scale}
          yours={yours ?? undefined}
        />
      </div>
    </Panel>
  );
}
