/*
 * Datas e meses na tela, em pt-BR (docs/design.md, "Gráficos e números"):
 * `25/11`, `25/11/2026`, `nov/2026`. O dia chega do servidor como `AAAA-MM-DD`
 * (dia de Brasília) e é lido como texto, sem passar por fuso.
 */

/** Os meses, curtos e em minúscula: eixo, rótulo e frase (`nov/2026`). */
export const MONTH_SHORT = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"] as const;

/** Os meses com inicial maiúscula: cabeçalho de coluna de tabela (`Nov`). */
export const MONTH_ABBR = ["Jan", "Fev", "Mar", "Abr", "Mai", "Jun", "Jul", "Ago", "Set", "Out", "Nov", "Dez"] as const;

/** Os meses por extenso, para frase e leitor de tela (`novembro`). */
export const MONTH_NAMES = [
  "janeiro",
  "fevereiro",
  "março",
  "abril",
  "maio",
  "junho",
  "julho",
  "agosto",
  "setembro",
  "outubro",
  "novembro",
  "dezembro",
] as const;

/** `2026-11-25` → `25/11` (ou `25/11/2026`). Texto que não é data volta como veio. */
export function isoDay(iso: string, withYear = false): string {
  const [year, month, day] = iso.split("-");
  if (!year || !month || !day) return iso;
  return withYear ? `${day}/${month}/${year}` : `${day}/${month}`;
}

/** As duas datas caem em anos diferentes: aí "05/03" sozinho fica ambíguo e a data leva o ano. */
export function spansYears(first: string | undefined, last: string | undefined): boolean {
  if (!first || !last) return false;
  return first.slice(0, 4) !== last.slice(0, 4);
}

/** `3, 2025` → `mar/2025`. */
export function monthLabel(month: number, year: number): string {
  return `${MONTH_SHORT[month - 1] ?? month}/${year}`;
}

/** `2026-11` (ou `2026-11-25`) → `nov/2026`. */
export function isoMonthLabel(iso: string): string {
  const [year, month] = iso.split("-");
  const index = Number(month);
  if (!year || !Number.isInteger(index) || index < 1 || index > 12) return iso;
  return monthLabel(index, Number(year));
}
