import { Legend } from "../../components/chart/Legend";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { isoMonthLabel } from "../../lib/dates";
import type { RollingPoint } from "../../lib/incomeRolling";
import { useMoney } from "../../lib/privacy";

type IncomeRollingProps = {
  /** A soma de 12 meses de cada mês, do mais velho ao de hoje (`rollingTwelve`). */
  points: RollingPoint[];
  /** A meta de renda por mês; o gráfico traça a meta × 12. */
  monthlyGoal: number | null;
  /** O título do painel: o resumo do leitor de tela começa por ele. */
  title: string;
  /** O que as escolhas de cima dizem (pela data de pagamento, líquidos), para o nome da tabela. */
  context: string;
};

/**
 * "12 meses móveis": a renda de 12 meses (o que entrou no mês e nos 11
 * anteriores) mês a mês, em dourado, com a meta × 12 tracejada em cinza. Tira a
 * sazonalidade que as barras mostram (o mês do JCP, o semestre dos FIIs) e deixa
 * a pergunta "a renda está crescendo, e quando chega à meta?". O nome e o valor
 * de cada linha ficam na ponta; num painel estreito, numa legenda embaixo.
 */
export function IncomeRolling({ points, monthlyGoal, title, context }: Readonly<IncomeRollingProps>) {
  const money = useMoney();
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last) return null;
  const yearlyGoal = monthlyGoal && monthlyGoal > 0 ? monthlyGoal * 12 : null;
  const series: ChartSeries[] = [];
  if (yearlyGoal !== null) {
    series.push({
      key: "goal",
      label: "Meta por ano",
      color: "var(--chart-reference)",
      dash: "6 5",
      weight: "context",
      values: points.map(() => yearlyGoal),
    });
  }
  series.push({
    key: "rolling",
    label: "Renda de 12 meses",
    color: "var(--series-focus)",
    weight: "focus",
    values: points.map((p) => p.total),
  });
  const caption = `Renda de 12 meses até cada mês, ${context}`;
  return (
    <div className="income-rolling">
      <LineChart
        dates={points.map((p) => `${p.month}-01`)}
        series={series}
        format={money.compact}
        formatTick={money.axis}
        formatDate={isoMonthLabel}
        fromZero
        endLabels
        label={`${title}. De ${isoMonthLabel(first.month)} a ${isoMonthLabel(last.month)}: ${money.brl(last.total)} nos 12 meses até ${isoMonthLabel(last.month)}.`}
      />
      {/* Painel estreito: os rótulos da ponta saem do desenho, e a legenda traz o nome e o valor. */}
      <div className="income-rolling__legend">
        <Legend
          items={[...series].reverse().map((s) => ({
            key: s.key,
            label: s.label,
            color: s.color,
            ...(s.dash ? { dash: s.dash } : {}),
            value: money.compact(s.key === "goal" ? (yearlyGoal ?? 0) : last.total),
          }))}
        />
      </div>
      <div className="sr-only">
        <table>
          <caption>{caption}</caption>
          <thead>
            <tr>
              <th scope="col">Mês</th>
              <th scope="col">Recebido nos 12 meses até o mês</th>
            </tr>
          </thead>
          <tbody>
            {points.map((p) => (
              <tr key={p.month}>
                <th scope="row">{isoMonthLabel(p.month)}</th>
                <td>{money.brl(p.total)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
