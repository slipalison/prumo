import type { Performance } from "../../api/performanceTypes";
import { excessOver } from "../../lib/story";

/*
 * Rentabilidade em 12 meses móveis contra o CDI (docs/desempenho.md, "12
 * meses móveis"): para cada fim de mês com 12 meses fechados antes, a
 * rentabilidade da carteira na janela e a do CDI na mesma janela, e a
 * diferença composta entre as duas (a mesma `excessOver` do topo da tela).
 *
 * Sai da tabela mês × ano que `GET /performance` já manda: cada mês mede do
 * último fechamento do mês anterior ao último do mês, e o CDI vem nas mesmas
 * janelas, então 12 meses seguidos compostos são a janela de 12 meses.
 */

/** Uma janela de 12 meses terminada no fim de um mês. */
export type RollingWindow = {
  /** O primeiro mês da janela, `AAAA-MM`. */
  first: string;
  /** O último dia da janela, `AAAA-MM-DD` (o fim do último mês). */
  end: string;
  /** Rentabilidade da carteira na janela, em %. */
  portfolio: number;
  /** O CDI na mesma janela, em %. */
  cdi: number;
  /** Quanto a carteira rendeu acima (+) ou abaixo (−) do CDI, de forma composta, em %. */
  excess: number;
};

/** Quantas janelas a série precisa para o título tirar uma conclusão (24 meses de série). */
export const ROLLING_MIN_WINDOWS = 12;

type MonthCell = { key: string; year: number; month: number; ret: number; cdi: number | null };

const pad = (n: number) => String(n).padStart(2, "0");

/** O último dia do mês (`month` de 1 a 12), `AAAA-MM-DD`. */
function monthEnd(year: number, month: number): string {
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return `${year}-${pad(month)}-${pad(last)}`;
}

/** Os meses da série, em ordem, com o CDI da mesma janela (`null` sem dado publicado). */
function cells(perf: Performance): MonthCell[] {
  return perf.years.flatMap((year) =>
    year.months.flatMap((ret, index) =>
      ret === null
        ? []
        : [
            {
              key: `${year.year}-${pad(index + 1)}`,
              year: year.year,
              month: index + 1,
              ret,
              cdi: year.benchmarks.cdi?.months[index] ?? null,
            },
          ],
    ),
  );
}

const compound = (values: readonly number[]) => (values.reduce((acc, v) => acc * (1 + v / 100), 1) - 1) * 100;

/**
 * As janelas de 12 meses da série, da mais antiga para a mais nova. O primeiro
 * mês da série começa na primeira foto (é parcial) e não abre janela; o mês
 * corrente só fecha uma quando a série chega ao último dia dele. Janela com um
 * mês sem CDI publicado fica de fora (nunca vira zero).
 */
export function rollingWindows(perf: Performance): RollingWindow[] {
  const lastDay = perf.window?.to ?? perf.points.at(-1)?.date;
  if (!lastDay) return [];
  const months = cells(perf);
  const windows: RollingWindow[] = [];
  for (let end = 12; end < months.length; end++) {
    const last = months[end];
    if (!last) continue;
    const closed = end < months.length - 1 || monthEnd(last.year, last.month) <= lastDay;
    if (!closed) continue;
    const span = months.slice(end - 11, end + 1);
    const cdi = span.map((m) => m.cdi);
    if (cdi.some((v) => v === null)) continue;
    const portfolio = compound(span.map((m) => m.ret));
    const index = compound(cdi as number[]);
    windows.push({
      first: span[0]?.key ?? last.key,
      end: monthEnd(last.year, last.month),
      portfolio,
      cdi: index,
      excess: excessOver(portfolio, index) ?? 0,
    });
  }
  return windows;
}
