import type { StrategiesResponse, StrategyHeadline } from "../../api/strategyTypes";
import { IconCheck } from "../../components/icons";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import {
  deadlineLabel,
  deadlineText,
  headlineRows,
  monthsShort,
  monthsUntil,
  pairReason,
  pathFill,
  samePair,
  scaleOf,
  stripCaption,
  timeDetail,
  timeLabel,
  timeMain,
  valueDetail,
  valueLabel,
  type HeadlinePair,
  type HeadlineRow,
} from "./headlineStory";
import { pathName, sameParams } from "./strategyStory";

/*
 * A faixa de Valor e Tempo, no topo do quadro (design-engineer § 5): uma
 * linha por caminho com os dois números grandes e barras na mesma escala, na
 * cor do assunto do caminho (a carteira, a classe, listras nas várias). O
 * dourado fica com o dinheiro da ação principal: os números vão em `--text`.
 * As barras crescem do zero em cascata (até 240 ms); com menos movimento,
 * nascem prontas. A tabela de baixo continua inteira.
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

type Bar = { share: number; fill: string; range?: { from: number; to: number } | null };

/** O trilho com a barra (e o traço da faixa): decorativo, o número ao lado já diz. */
function StripBar({ share, fill, range }: Readonly<Bar>) {
  return (
    <span className="vt-bar" aria-hidden="true">
      <span className="vt-bar__fill" style={{ ["--share" as string]: share, ["--fill" as string]: fill }} />
      {range && <span className="vt-bar__range" style={{ ["--from" as string]: range.from, ["--to" as string]: range.to }} />}
    </span>
  );
}

type StripProps = { data: StrategiesResponse };

/** Valor e Tempo: a faixa por caminho (renda, valor numa classe) ou o par uma vez só (patrimônio). */
export function ValueTimeStrip({ data }: Readonly<StripProps>) {
  const pair = samePair(data);
  return pair ? <ValueTimePair data={data} pair={pair} /> : <ValueTimeRows data={data} />;
}

function ValueTimeRows({ data }: Readonly<StripProps>) {
  const money = useMoney();
  const rows = headlineRows(data);
  const deadline = deadlineLabel(data);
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
        <caption className="sr-only">Valor e Tempo de cada caminho</caption>
        <thead>
          <tr>
            <th scope="col">Caminho</th>
            <th scope="col" className="is-end">
              {valueLabel(data)}
            </th>
            <th scope="col" className="is-end">
              {timeLabel(data)}
            </th>
            {deadline && (
              <th scope="col" className="is-end">
                {deadline}
              </th>
            )}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, index) => {
            const chosen = data.chosen !== null && sameParams(row.entry.params, data.chosen);
            const fill = pathFill(row.entry.params);
            return (
              <tr key={row.entry.id} className={cx("vt-row", chosen && "is-chosen")} style={{ ["--row" as string]: index, ["--fill" as string]: fill }}>
                <th scope="row" className="vt-row__name">
                  <span className="vt-row__title">{pathName(row.entry.params)}</span>
                  {chosen && (
                    <span className="vt-row__chosen">
                      <IconCheck width={13} height={13} aria-hidden="true" /> Vem escolhida no Aportar
                    </span>
                  )}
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
                      <span className="vt-cell__number">{money.brl(row.capital)}</span>
                      <span className="vt-cell__detail">{valueDetail(row.entry, data, money)}</span>
                      <StripBar share={scaleOf(row.capital, maxCapital)} fill={fill} />
                    </td>
                    <td className="is-end vt-cell" data-label={timeLabel(data)}>
                      <span className="vt-cell__number">{timeMain(row.months)}</span>
                      <span className="vt-cell__detail">{timeDetail(row.headline, data)}</span>
                      <StripBar share={scaleOf(row.months, maxMonths)} fill={fill} range={scaledRange(forecastRange(row.headline), maxMonths)} />
                    </td>
                    {deadline && (
                      <td className="is-end vt-cell vt-cell--small" data-label={deadline}>
                        <span className="vt-cell__deadline">{deadlineText(row.entry, row.headline, money)}</span>
                      </td>
                    )}
                  </>
                )}
              </tr>
            );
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

/** Patrimônio: o par uma vez só, com o motivo escrito (decisão do dono 1). */
function ValueTimePair({ data, pair }: Readonly<StripProps & { pair: HeadlinePair }>) {
  const money = useMoney();
  const { headline } = pair;
  const deadline = deadlineLabel(data);
  const months = headline.time?.today.months ?? null;
  const entry = data.strategies.find((e) => e.headline === headline);
  return (
    <section className="vt vt--pair" aria-labelledby="estrategias-vt-title">
      <h3 id="estrategias-vt-title" className="vt__title">
        Valor e Tempo, iguais em todos os caminhos
      </h3>
      <dl className="vt-pair">
        <div className="vt-pair__item">
          <dt>{valueLabel(data)}</dt>
          <dd>
            <span className="vt-cell__number vt-cell__number--hero">{money.brl(headline.capital ?? 0)}</span>
            <span className="vt-cell__detail">à vista, em reais de hoje</span>
          </dd>
        </div>
        <div className="vt-pair__item">
          <dt>{timeLabel(data)}</dt>
          <dd>
            <span className="vt-cell__number vt-cell__number--hero">{months === null ? "não chega" : monthsShort(months)}</span>
            <span className="vt-cell__detail">
              {timeDetail(headline, data)} · aportando {money.brl(headline.monthly)} por mês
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
      <p className="vt__reason">{pairReason(data, pair.count)}</p>
    </section>
  );
}
