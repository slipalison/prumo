import { useRef } from "react";
import { errorMessage } from "../../api/client";
import { useTypicalMonths } from "../../api/typicalMonths";
import type { TypicalAsset } from "../../api/typicalMonthsTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { SortHeader } from "../../components/SortHeader";
import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";
import { useCross } from "./useCross";
import { MONTH_SHORT } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderSentence, sortRows, SORT_HEADERS_HINT, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { ariaSortFor, useSort } from "../../lib/useSort";
import { isUsual, monthDetail, ratioText, typicalLevel, TYPICAL_LEVELS } from "../../lib/typicalMonths";
import { TypicalMonthsNotes } from "./TypicalMonthsNotes";
import { TermText } from "../../components/TermText";
import { calendarTitle, CALENDAR_SUBTITLE, TYPICAL_MEASURES, TYPICAL_SCALE, typicalReading, usualCounts, withHistory } from "./typicalMonthsStory";
import "./typicalMonths.css";

/** Do ativo que mais meses costuma pagar ao que menos; no empate, pelo símbolo. */
function byRegularity(assets: readonly TypicalAsset[]): TypicalAsset[] {
  const usual = (asset: TypicalAsset) => asset.months.filter(isUsual).length;
  return [...assets].sort((a, b) => usual(b) - usual(a) || a.symbol.localeCompare(b.symbol));
}

/**
 * A ordem das linhas: o padrão é quem paga em mais meses primeiro; a outra, o
 * ativo de A a Z. Os meses são o eixo e não ordenam; o total ("Costumam
 * pagar") fica sempre no fim.
 */
const TYPICAL_SORT: SortSpec<TypicalAsset> = {
  id: "renda.meses-tipicos",
  defaultLabel: "quem paga em mais meses primeiro",
  fields: [{ key: "symbol", label: "Ativo", kind: "text", value: (asset) => asset.symbol }],
};

const INFO = (
  <>
    Em cada mês, quantos dos últimos 5 anos fechados o ativo teve data com (4/5: pagou em 4 dos 5 anos); cor mais forte, mais anos. O ponto no canto
    marca o mês em que ele também pagou nos últimos 12 meses, o ritmo de agora. A última linha conta quantos ativos costumam pagar em cada mês
    (pagaram em pelo menos metade dos anos que o histórico alcança). O mês é o da data com, e o dinheiro costuma cair em seguida; a fonte (histórico
    de dividendos do Yahoo, o mesmo da estimativa) não traz a data de pagamento e não separa JCP de dividendo. Ativo com menos de 5 anos conta só os
    anos que tem. É o que aconteceu, não promessa do que vai acontecer.
  </>
);

/**
 * O calendário típico da carteira: para cada ativo que paga, em quais meses ele
 * costuma ter data com, do histórico dos últimos 5 anos (não só do que a pessoa
 * recebeu). Uma `<table>` de verdade, com o número escrito em cada célula (a cor só
 * reforça) e, embaixo, quantos ativos costumam pagar em cada mês. Estreita
 * (celular), cada ativo vira um bloco com os meses em grade, sem rolagem lateral.
 */
export function TypicalMonthsPanel() {
  const query = useTypicalMonths();
  const money = useMoney();
  const cross = useCross();
  const listed = query.data ? withHistory(query.data.assets) : [];
  const sort = useSort(TYPICAL_SORT, { count: listed.length });
  const ok = sortRows(byRegularity(listed), TYPICAL_SORT, sort.state);
  const body = useRef<HTMLTableSectionElement>(null);
  useReorderGlide(body, sort.enabled ? TYPICAL_SORT.id : "", `${orderKey(sort.state)}#${ok.map((asset) => asset.symbol).join(",")}`);
  if (query.isPending) return <Skeleton height={180} radius={22} />;
  if (query.isError) {
    return (
      <Panel title="Meses em que os ativos costumam pagar">
        <p className="field__hint">Não consegui carregar o histórico de proventos dos ativos: {errorMessage(query.error)}</p>
      </Panel>
    );
  }
  const assets = query.data.assets;
  if (assets.length === 0) return null;
  const counts = usualCounts(assets);
  const title = calendarTitle(assets);

  return (
    <Panel title={title} subtitle={<TermText text={CALENDAR_SUBTITLE} marks={[{ word: "data com", id: "data-com" }]} />} info={INFO} infoLabel="Como ler o calendário típico" className="typical">
      {ok.length > 0 && (
        <div className="typical__wrap">
          <SortBar sort={sort} />
          <table className="typical__table" {...cross.table}>
            <caption className="sr-only">
              {`${title}. Em quantos dos últimos 5 anos cada ativo teve data com em cada mês`}
              {sort.enabled && ` ${orderSentence(TYPICAL_SORT, sort.state)} ${SORT_HEADERS_HINT}`}
            </caption>
            <thead>
              <tr>
                <th scope="col" aria-sort={ariaSortFor(sort, "symbol")}>
                  <SortHeader sort={sort} by="symbol" label="Ativo" markTerms={false} />
                </th>
                {MONTH_SHORT.map((month, index) => (
                  <th key={month} scope="col" className={cross.mark(null, index)}>
                    {month}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody ref={body}>
              {ok.map((asset) => (
                <tr key={asset.symbol} data-key={asset.symbol}>
                  <th scope="row" className={cross.mark(asset.symbol, null)}>
                    {asset.symbol}
                  </th>
                  {asset.months.map((month) => {
                    const detail = monthDetail(month, money);
                    const short = MONTH_SHORT[month.month - 1] ?? "";
                    return (
                      <td
                        key={month.month}
                        data-label={short}
                        // As células acendem mês a mês (a cascata é por coluna, como no mapa de calor).
                        className={cross.mark(
                          asset.symbol,
                          month.month - 1,
                          cx("typical__cell", "chart-fade", `typical-${typicalLevel(month)}`, month.paid_last_12m && "is-recent"),
                        )}
                        style={staggerIndex(month.month - 1)}
                        title={detail}
                        {...cross.cell(asset.symbol, month.month - 1)}
                      >
                        <span aria-hidden="true">{ratioText(month)}</span>
                        <span className="sr-only">{detail}</span>
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr>
                <th scope="row">Costumam pagar</th>
                {counts.map((count, index) => (
                  <td key={MONTH_SHORT[index]} data-label={MONTH_SHORT[index]} className={cross.mark(null, index, "typical__count")}>
                    <span aria-hidden="true">{count === 0 ? "–" : count}</span>
                    <span className="sr-only">{`${count} ${count === 1 ? "ativo costuma" : "ativos costumam"} pagar`}</span>
                  </td>
                ))}
              </tr>
            </tfoot>
          </table>
          <div className="typical__key">
            <span className="typical__scale" aria-hidden="true">
              menos anos
              {Array.from({ length: TYPICAL_LEVELS }, (_, index) => (
                <span key={index} className={`typical__swatch typical-${index + 1}`} />
              ))}
              mais anos
            </span>
            <span>
              <span className="typical__dot" aria-hidden="true" /> pagou também nos últimos 12 meses
            </span>
            <span>Mês da data com; é o histórico, não promessa.</span>
          </div>
        </div>
      )}
      <TypicalMonthsNotes assets={assets} />
      <HowToRead measures={TYPICAL_MEASURES} scale={TYPICAL_SCALE} yours={typicalReading(assets)} />
    </Panel>
  );
}
