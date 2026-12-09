import { useState } from "react";
import type { StrategiesResponse, StrategyBuy, StrategyEntry, YieldMark } from "../../api/strategyTypes";
import { ASSET_CLASSES } from "../../api/types";
import { Sparkline } from "../../components/chart/Sparkline";
import { HowToRead } from "../../components/HowToRead";
import { IconAlert, IconInfo } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { CLASS_META } from "../../lib/assetClasses";
import { formatDay, formatPercent } from "../../lib/format";
import { formatMonth } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { COPY } from "./strategyCopy";
import { baseGap, buyPaths, markText, markTone, notPayingBuy, notPayingLine, yieldsTitle, yieldsYours } from "./strategyStory";

type Order = "class" | "gap";
const ORDERS: readonly SegmentedOption<Order>[] = [
  { id: "class", label: "Por classe" },
  { id: "gap", label: "Pela diferença entre as bases" },
];
const WINDOWS = ["12 meses", "13–24", "25–36", "37–48", "49–60"] as const;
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
    <tr style={{ ["--row" as string]: index }}>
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
 * vira um cartão com as cinco janelas numa linha.
 */
export function YieldSources({ data }: Readonly<{ data: StrategiesResponse }>) {
  const money = useMoney();
  const [order, setOrder] = useViewChoice<Order>("estrategias.rendimento", ["class", "gap"], "class");
  const [showOthers, setShowOthers] = useState(false);
  // Objetivo de renda: quem não paga provento sai dos caminhos (decisão do dono 3) e vai para um grupo com nome e contagem.
  const income = data.kind === "monthly_income";
  const sorted = [...data.buys].sort((a, b) =>
    order === "class" ? classOrder(a) - classOrder(b) || a.symbol.localeCompare(b.symbol) : baseGap(b) - baseGap(a) || a.symbol.localeCompare(b.symbol),
  );
  const rows = income ? sorted.filter((b) => !notPayingBuy(b)) : sorted;
  const others = income ? sorted.filter(notPayingBuy) : [];
  const { sources } = data;
  const yours = yieldsYours(rows, money);

  return (
    <Panel
      className="yield-sources"
      flush
      title={yieldsTitle(rows)}
      subtitle={`Proventos por cota de hoje, com desdobramentos descontados, em janelas de 12 meses que terminam hoje (de ${formatMonth(sources.windows_from)} a ${formatMonth(sources.windows_to)}); rendimento líquido pelo imposto de ${sources.tax_year} sobre o preço de ${formatDay(sources.as_of)}.`}
      actions={<Segmented label="Ordem dos ativos" options={ORDERS} value={order} onChange={setOrder} />}
    >
      {rows.length === 0 && others.length === 0 ? (
        <p className="yield-sources__empty">Nenhum caminho põe dinheiro em ativo que paga proventos.</p>
      ) : (
        <div className="yield-sources__wrap">
          <table className="yield-table">
            <caption className="sr-only">De onde vem o rendimento de cada ativo, em R$ por cota, bruto</caption>
            <thead>
              <tr>
                <th scope="col">Ativo</th>
                <th scope="col">Classe</th>
                {WINDOWS.map((w) => (
                  <th key={w} scope="col" className="is-end yield-table__window">
                    {w}
                  </th>
                ))}
                <th scope="col" className="yield-table__spark">
                  <span className="sr-only">Traço das cinco janelas</span>
                </th>
                <th scope="col" className="is-end">
                  Média
                </th>
                <th scope="col" className="is-end">
                  Rendimento<span className="paths-table__pair">média · 12 meses</span>
                </th>
                <th scope="col">Marcas</th>
              </tr>
            </thead>
            <tbody>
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
