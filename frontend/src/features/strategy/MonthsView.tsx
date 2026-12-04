import type { StrategiesResponse } from "../../api/strategyTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { cx } from "../../lib/cx";
import { MONTH_SHORT } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { COPY } from "./strategyCopy";
import { monthsPathLine, monthsReaching, monthsTitle } from "./strategyStory";

type Strip = { key: string; title: string; months: number[] };

/** Os meses abaixo da meta, com nome e valor: a cor e a listra nunca vão sozinhas. */
function belowLine(months: readonly number[], target: number, brl: (v: number) => string): string {
  const below = months.map((v, i) => ({ v, i })).filter(({ v }) => v < target - 0.005);
  if (below.length === 0) return "Todos os meses chegam à meta.";
  const label = ({ v, i }: { v: number; i: number }) => `${MONTH_SHORT[i]} ${brl(v)}`;
  return `Abaixo da meta: ${below.map(label).join(" · ")}`;
}

/**
 * 2.4 Mês a mês (só na renda): 12 barras por faixa, todas na mesma escala; a
 * primeira é a carteira de hoje e as outras, depois do capital de cada
 * caminho. O traço é a meta; mês abaixo dela tem a barra listrada e o valor
 * escrito embaixo.
 */
export function MonthsView({ data }: Readonly<{ data: StrategiesResponse }>) {
  const money = useMoney();
  const today = data.months_today;
  if (!today) return null;
  const strips: Strip[] = [
    { key: "today", title: `Hoje: ${monthsReaching(today, data.target).reaching} de 12 meses`, months: today },
    ...data.strategies.filter((e) => e.months_after).map((e) => ({ key: e.id, title: monthsPathLine(e, data.target, money), months: e.months_after as number[] })),
  ];
  const top = Math.max(data.target, ...strips.flatMap((s) => s.months)) * 1.1 || 1;
  const targetAt = `${(1 - data.target / top) * 100}%`;
  const closing = data.strategies.filter((e) => !e.months_after);

  return (
    <Panel className="months-view" title={monthsTitle(today, data.target, money)} subtitle="Renda de cada mês do calendário pela média de até 5 anos, hoje e com o capital de cada caminho">
      <ul className="months-view__grid">
        {strips.map((strip, stripIndex) => (
          <li key={strip.key} className="months-strip">
            <h3 className="months-strip__title">{strip.title}</h3>
            <div className="months-strip__plot" role="img" aria-label={`${strip.title}. ${belowLine(strip.months, data.target, money.brl)}`}>
              <span className="months-strip__target" style={{ top: targetAt }} aria-hidden="true" />
              {strip.months.map((value, i) => (
                <span key={MONTH_SHORT[i]} className="months-strip__col" aria-hidden="true">
                  <span
                    className={cx("months-strip__bar chart-grow-y", value < data.target - 0.005 && "is-below")}
                    style={{ height: `${Math.max((value / top) * 100, 1)}%`, ["--i" as string]: stripIndex + i / 4 }}
                  />
                </span>
              ))}
            </div>
            <div className="months-strip__months" aria-hidden="true">
              {MONTH_SHORT.map((m) => (
                <span key={m}>{m.charAt(0)}</span>
              ))}
            </div>
            <p className="months-strip__below">{belowLine(strip.months, data.target, money.brl)}</p>
          </li>
        ))}
      </ul>
      {closing.length > 0 && (
        <p className="months-view__left">
          Sem faixa, porque não fecham a conta: {closing.map((e) => monthsPathLine(e, data.target, money)).join("; ")}.
        </p>
      )}
      <HowToRead measures={COPY.months.measures} scale={COPY.months.scale} />
    </Panel>
  );
}
