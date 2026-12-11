import { useRef } from "react";
import type { StrategiesResponse, StrategyEntry, StrategyHeadline } from "../../api/strategyTypes";
import { IconCheck } from "../../components/icons";
import { SortHeader } from "../../components/SortHeader";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderSentence, SORT_HEADERS_HINT } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { ariaSortFor, type SortControl } from "../../lib/useSort";
import {
  basketOutsideLine,
  deadlineLabel,
  deadlineText,
  headlineRows,
  monthsShort,
  monthsUntil,
  pairOutside,
  pairReason,
  pairValueDetail,
  pathFill,
  samePair,
  scaleOf,
  stripCaption,
  timeDetail,
  timeLabel,
  timeMain,
  valueDetail,
  valueLabel,
  valueMain,
  type HeadlinePair,
  type HeadlineRow,
} from "./headlineStory";
import { basketPageHref, contributeHref } from "./rulerStory";
import { pathName, sameParams } from "./strategyStory";

/*
 * A faixa de Valor e Tempo, no topo do quadro (design-engineer § 5): uma
 * linha por caminho com os dois números grandes e barras na mesma escala, na
 * cor do assunto do caminho (a carteira, a classe, listras nas várias). O
 * dourado fica com o dinheiro da ação principal: os números vão em `--text`.
 * As barras crescem do zero em cascata (até 250 ms); com menos movimento,
 * nascem prontas. A tabela de baixo continua inteira.
 *
 * Embaixo da barra do Tempo, fora do preenchimento (contraste contra o fundo,
 * não contra a cor da barra): no valor, o traço da faixa da previsão, do
 * otimista ao pessimista; na renda, onde a barra é o recebido, uma marca só
 * no mês da previsão dos ativos (duas bases, cada uma com o nome na legenda).
 */

type Range = { from: number; to: number } | null;

/** A faixa da previsão em meses a partir de hoje; o pessimista que não chega em 100 anos leva o traço até o fim. */
function forecastRange(headline: StrategyHeadline): Range {
  const today = headline.time?.today;
  if (!today?.from) return null;
  const from = today.months + monthsUntil(today.date, today.from);
  const to = today.to ? today.months + monthsUntil(today.date, today.to) : Number.POSITIVE_INFINITY;
  return to > from ? { from, to } : null;
}

/** O mês da previsão dos ativos, em meses a partir de hoje (a marca embaixo da barra do recebido). */
function forecastMonth(headline: StrategyHeadline): number | null {
  const months = headline.time?.today.months ?? null;
  return months !== null && months > 0 ? months : null;
}

type Bar = { share: number; fill: string; range?: Range; mark?: number | null };

/** O trilho com a barra e, embaixo, o traço da faixa ou a marca da previsão: decorativo, o número ao lado já diz. */
function StripBar({ share, fill, range, mark }: Readonly<Bar>) {
  return (
    <span className={cx("vt-bar", (range || mark !== undefined) && "vt-bar--marked")} aria-hidden="true">
      <span className="vt-bar__fill" style={{ ["--share" as string]: share, ["--fill" as string]: fill }} />
      {range && <span className="vt-bar__range" style={{ ["--from" as string]: range.from, ["--to" as string]: range.to }} />}
      {mark !== undefined && mark !== null && <span className="vt-bar__mark" style={{ ["--at" as string]: mark }} />}
    </span>
  );
}

type StripProps = {
  /** Os caminhos na ordem do quadro (uma ordem só para as duas tabelas). */
  data: StrategiesResponse;
  /** A ordem do quadro: os cabeçalhos daqui mudam a mesma. Sem ela, só os nomes. */
  sort?: SortControl<StrategyEntry>;
};

/** Valor e Tempo: a faixa por caminho, ou o par uma vez só quando todo caminho que fecha pede o mesmo (patrimônio, renda já coberta). */
export function ValueTimeStrip({ data, sort }: Readonly<StripProps>) {
  const pair = samePair(data);
  return pair ? <ValueTimePair data={data} pair={pair} /> : <ValueTimeRows data={data} sort={sort} />;
}

/** A barra do Tempo de uma linha: na renda, o recebido com a marca da previsão; no valor, a previsão com a faixa. */
function timeBar(row: Extract<HeadlineRow, { headline: StrategyHeadline }>, data: StrategiesResponse, maxMonths: number, fill: string) {
  const share = scaleOf(row.months, maxMonths);
  if (data.kind === "monthly_income") {
    const mark = forecastMonth(row.headline);
    return <StripBar share={share} fill={fill} mark={mark === null ? null : scaleOf(mark, maxMonths)} />;
  }
  return <StripBar share={share} fill={fill} range={scaledRange(forecastRange(row.headline), maxMonths)} />;
}

function ValueTimeRows({ data, sort }: Readonly<StripProps>) {
  const money = useMoney();
  const rows = headlineRows(data);
  const body = useRef<HTMLTableSectionElement>(null);
  const sorted = sort?.enabled ? sort : undefined;
  useReorderGlide(body, sorted ? sorted.spec.id : "", `${orderKey(sorted?.state ?? null)}#${rows.map((row) => row.entry.id).join(",")}`);
  const deadline = deadlineLabel(data);
  const columns = deadline ? 4 : 3;
  const closing = rows.filter((r): r is Extract<HeadlineRow, { headline: StrategyHeadline }> => "headline" in r);
  const maxCapital = Math.max(0, ...closing.map((r) => r.capital));
  // A escala do Tempo é a dos números grandes; a ponta pessimista que passa dela fica no fim do trilho.
  const maxMonths = Math.max(0, ...closing.map((r) => r.months ?? 0));
  return (
    <section className="vt" aria-labelledby="estrategias-vt-title">
      <h3 id="estrategias-vt-title" className="vt__title">
        Valor e Tempo de cada caminho
      </h3>
      <p className="vt__caption">{stripCaption(data, money)}</p>
      <table className={cx("vt-table", deadline && "vt-table--deadline")}>
        <caption className="sr-only">
          Valor e Tempo de cada caminho
          {sorted && ` ${orderSentence(sorted.spec, sorted.state)} ${SORT_HEADERS_HINT}`}
        </caption>
        <thead>
          <tr>
            <th scope="col" aria-sort={ariaSortFor(sorted, "path")}>
              {sorted ? <SortHeader sort={sorted} by="path" label="Caminho" markTerms={false} /> : "Caminho"}
            </th>
            <th scope="col" className="is-end" aria-sort={ariaSortFor(sorted, "capital")}>
              {sorted ? <SortHeader sort={sorted} by="capital" label={valueLabel(data)} markTerms={false} align="end" /> : valueLabel(data)}
            </th>
            <th scope="col" className="is-end" aria-sort={ariaSortFor(sorted, "time")}>
              {sorted ? <SortHeader sort={sorted} by="time" label={timeLabel(data)} markTerms={false} align="end" /> : timeLabel(data)}
            </th>
            {deadline && (
              <th scope="col" className="is-end">
                {deadline}
              </th>
            )}
          </tr>
        </thead>
        <tbody ref={body}>
          {rows.map((row, index) => {
            const chosen = data.chosen !== null && sameParams(row.entry.params, data.chosen);
            const fill = pathFill(row.entry.params);
            const basket = "headline" in row ? row.headline.basket : undefined;
            const outside = basketOutsideLine(basket);
            return [
              <tr
                key={row.entry.id}
                data-key={row.entry.id}
                className={cx("vt-row", chosen && "is-chosen")}
                style={{ ["--row" as string]: index, ["--fill" as string]: fill }}
              >
                <th scope="row" className="vt-row__name">
                  <span className="vt-row__label">
                    <span className="vt-row__title">{pathName(row.entry.params)}</span>
                    {chosen && (
                      <span className="vt-row__chosen">
                        <IconCheck width={13} height={13} aria-hidden="true" /> Vem escolhida no Aportar
                        {row.entry.gap === null && (
                          <>
                            {" · "}
                            <a className="vt-row__go" href={contributeHref(data.objective_id, row.entry.params)}>
                              Aportar por este caminho
                            </a>
                          </>
                        )}
                      </span>
                    )}
                  </span>
                </th>
                {"reason" in row ? (
                  <>
                    <td className="vt-row__reason" colSpan={2}>
                      {row.reason}
                    </td>
                    {deadline && <td className="is-end vt-row__none">sem conta</td>}
                  </>
                ) : (
                  <>
                    <td className="is-end vt-cell" data-label={valueLabel(data)}>
                      <span className="vt-cell__number">{valueMain(row.capital, money)}</span>
                      <StripBar share={scaleOf(row.capital, maxCapital)} fill={fill} />
                      <span className="vt-cell__detail">{valueDetail(row.entry, data, money)}</span>
                    </td>
                    <td className="is-end vt-cell" data-label={timeLabel(data)}>
                      <span className="vt-cell__number">{timeMain(row.months)}</span>
                      {timeBar(row, data, maxMonths, fill)}
                      <span className="vt-cell__detail">{timeDetail(row.headline, data)}</span>
                    </td>
                    {deadline && (
                      <td className="is-end vt-cell vt-cell--small" data-label={deadline}>
                        <span className="vt-cell__deadline">{deadlineText(row.entry, row.headline, money)}</span>
                      </td>
                    )}
                  </>
                )}
              </tr>,
              outside && basket && (
                <tr key={`${row.entry.id}:fora`} data-key={`${row.entry.id}:fora`} className="vt-note">
                  <td colSpan={columns}>
                    {outside}{" "}
                    <a className="vt-note__link" href={basketPageHref(data.objective_id, basket.classes)}>
                      Ver a cesta
                    </a>
                  </td>
                </tr>
              ),
            ];
          })}
        </tbody>
      </table>
    </section>
  );
}

/** A faixa na escala do trilho (frações de 0 a 1). */
function scaledRange(range: Range, max: number): Range {
  if (!range || max <= 0) return null;
  return { from: scaleOf(range.from, max), to: scaleOf(range.to, max) };
}

/** O Tempo do par: na renda, pelo recebido (o aporte não o muda quando a previsão já cobre); no valor, aportando o de hoje. */
function pairTime(data: StrategiesResponse, headline: StrategyHeadline): number | null {
  return data.kind === "monthly_income" ? (headline.received?.months ?? null) : (headline.time?.today.months ?? null);
}

/** O par uma vez só, com o motivo escrito (decisão do dono 1) e os caminhos que ficaram fora da conta. */
function ValueTimePair({ data, pair }: Readonly<StripProps & { pair: HeadlinePair }>) {
  const money = useMoney();
  const { headline } = pair;
  const deadline = deadlineLabel(data);
  const months = pairTime(data, headline);
  const entry = data.strategies.find((e) => e.headline === headline);
  const pace = headline.basis === "value" ? ` · aportando ${money.brl(headline.monthly)} por mês` : "";
  const outside = pairOutside(data);
  return (
    <section className="vt vt--pair" aria-labelledby="estrategias-vt-title">
      <h3 id="estrategias-vt-title" className="vt__title">
        Valor e Tempo, iguais em todos os caminhos
      </h3>
      <dl className="vt-pair">
        <div className="vt-pair__item">
          <dt>{valueLabel(data)}</dt>
          <dd>
            <span className="vt-cell__number vt-cell__number--hero">{valueMain(headline.capital ?? 0, money)}</span>
            <span className="vt-cell__detail">{pairValueDetail(headline)}</span>
          </dd>
        </div>
        <div className="vt-pair__item">
          <dt>{timeLabel(data)}</dt>
          <dd>
            <span className="vt-cell__number vt-cell__number--hero">{months === null ? "não chega" : monthsShort(months)}</span>
            <span className="vt-cell__detail">
              {timeDetail(headline, data)}
              {pace}
            </span>
          </dd>
        </div>
        {deadline && entry && (
          <div className="vt-pair__item vt-pair__item--small">
            <dt>{deadline}</dt>
            <dd>
              <span className="vt-cell__deadline">{deadlineText(entry, headline, money)}</span>
            </dd>
          </div>
        )}
      </dl>
      <p className="vt__reason">{pairReason(data, pair.count, headline)}</p>
      {outside && <p className="vt__outside">{outside}</p>}
    </section>
  );
}
