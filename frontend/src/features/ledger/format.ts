/** Número para um campo de texto em pt-BR, sem separador de milhar ("1234,5"). */
export function numberText(value: number): string {
  return value.toLocaleString("pt-BR", { maximumFractionDigits: 8, useGrouping: false });
}
