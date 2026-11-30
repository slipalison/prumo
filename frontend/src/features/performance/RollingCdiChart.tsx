import { Legend } from "../../components/chart/Legend";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { StatStrip, type Stat } from "../../components/Layout";
import { signedPercentTick } from "../../lib/chartScale";
import { isoMonthLabel } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { direction, relationWord } from "../../lib/story";
import type { RollingWindow } from "./rollingCdi";

type RollingCdiChartProps = {
  windows: readonly RollingWindow[];
  /** O título-conclusão do painel: o resumo do leitor de tela começa por ele. */
  title: string;
};

/** "jan/2025 a dez/2025": os meses de uma janela. */
function windowSpan(w: RollingWindow): string {
  return `${isoMonthLabel(w.first)} a ${isoMonthLabel(w.end)}`;
}

/**
 * Rentabilidade em 12 meses móveis contra o CDI: uma linha com a diferença
 * composta de cada janela de 12 meses (terminada no fim de cada mês) para o
 * CDI da mesma janela. O zero é o CDI (azul, tracejado, com o nome na ponta);
 * a carteira é a linha da mensagem (dourado). Acima do zero, a janela rendeu
 * mais que o CDI; a palavra e o sinal dizem, sem cor de "bom". Em cima, a
 * última janela, a de maior e a de menor diferença. Recebe o dado pronto
 * (`rollingWindows`), para outra tela poder montá-lo de novo.
 */
export function RollingCdiChart({ windows, title }: Readonly<RollingCdiChartProps>) {
  if (windows.length < 2) {
    return (
      <p className="field__hint">
        A linha aparece com duas janelas de 12 meses: cada ponto é um fim de mês com 12 meses fechados antes dele (a
        série precisa de 14 meses).
      </p>
    );
  }
  const series: ChartSeries[] = [
    {
      key: "cdi",
      label: "CDI",
      color: "var(--series-cdi)",
      dash: "7 5",
      values: windows.map(() => 0),
    },
    {
      key: "portfolio",
      label: "Sua carteira",
      color: "var(--series-portfolio)",
      weight: "focus",
      values: windows.map((w) => w.excess),
    },
  ];
  const last = windows.at(-1) as RollingWindow;
  const values = windows.map((w) => `${isoMonthLabel(w.end)} ${formatSignedPercent(w.excess, 2)}`).join(", ");
  return (
    <div className="rolling-cdi">
      <StatStrip inset className="year-stats" items={rollingStats(windows)} />
      <LineChart
        dates={windows.map((w) => w.end)}
        series={series}
        format={(v) => formatSignedPercent(v, 2)}
        formatTick={signedPercentTick}
        zeroLine
        endLabels
        label={`${title}. Diferença composta da carteira para o CDI em cada janela de 12 meses, de ${isoMonthLabel(
          windows[0]?.end ?? last.end,
        )} a ${isoMonthLabel(last.end)}: ${values}.`}
      />
      {/* Painel estreito: os rótulos da ponta saem do desenho, e a legenda diz qual linha é qual. */}
      <div className="rolling-legend">
        <Legend
          items={[...series].reverse().map((s) => ({
            key: s.key,
            label: s.key === "cdi" ? "CDI (o zero)" : s.label,
            color: s.color,
            dash: s.dash,
            value: s.key === "cdi" ? undefined : formatSignedPercent(last.excess, 2),
          }))}
        />
      </div>
    </div>
  );
}

/** "acima do CDI" / "abaixo do CDI" / "igual ao CDI": o sentido escrito ao lado do número. */
function relation(excess: number): string {
  const dir = direction(excess);
  return dir === "flat" ? "igual ao CDI" : `${relationWord(dir)} do CDI`;
}

/** A última janela, a de maior e a de menor diferença para o CDI. */
function rollingStats(windows: readonly RollingWindow[]): Stat[] {
  const last = windows.at(-1) as RollingWindow;
  const best = windows.reduce((a, b) => (b.excess > a.excess ? b : a));
  const worst = windows.reduce((a, b) => (b.excess < a.excess ? b : a));
  const stat = (id: string, label: string, w: RollingWindow): Stat => ({
    id,
    label,
    value: formatSignedPercent(w.excess, 2),
    detail: `${relation(w.excess)}, ${windowSpan(w)}`,
    info: `De ${windowSpan(w)}, a carteira rendeu ${formatSignedPercent(w.portfolio, 2)} e o CDI ${formatSignedPercent(
      w.cdi,
      2,
    )}.`,
  });
  return [
    stat("last", "Última janela", last),
    stat("best", "Maior diferença", best),
    stat("worst", "Menor diferença", worst),
  ];
}
