/*
 * O CUSIP, o código de 9 caracteres dos títulos americanos (docs/treasuries.md):
 * conferido aqui pelo dígito verificador antes de ir ao servidor, que confere
 * de novo (`domain::us_treasury::is_valid_cusip`).
 */

/** O valor de um caractere do CUSIP: dígito, letra (A = 10) e `*`, `@`, `#`. */
function cusipValue(char: string): number | null {
  if (/^\d$/.test(char)) return Number(char);
  if (/^[A-Z]$/.test(char)) return (char.codePointAt(0) ?? 0) - 55;
  const special: Record<string, number> = { "*": 36, "@": 37, "#": 38 };
  return special[char] ?? null;
}

/** O dígito verificador dos 8 primeiros caracteres ("Modulus 10 Double Add Double"). */
export function cusipCheckDigit(first8: string): number | null {
  if (first8.length !== 8) return null;
  let sum = 0;
  for (const [index, char] of [...first8].entries()) {
    let value = cusipValue(char);
    if (value === null) return null;
    if (index % 2 === 1) value *= 2;
    sum += Math.floor(value / 10) + (value % 10);
  }
  return (10 - (sum % 10)) % 10;
}

/** O que a pessoa digitou, sem espaços e em maiúsculas. */
export function cleanCusip(text: string): string {
  return text.replaceAll(/\s/g, "").toUpperCase();
}

export type CusipProblem = "length" | "characters" | "check_digit";

/** Por que o texto não é um CUSIP; `null` quando é. */
export function cusipProblem(text: string): CusipProblem | null {
  const cusip = cleanCusip(text);
  if (cusip.length !== 9) return "length";
  if (!/^[0-9A-Z*@#]{8}\d$/.test(cusip)) return "characters";
  return cusipCheckDigit(cusip.slice(0, 8)) === Number(cusip[8]) ? null : "check_digit";
}

export const CUSIP_PROBLEM_TEXT: Record<CusipProblem, string> = {
  length: "O CUSIP tem 9 caracteres.",
  characters: "Só letras, números e o dígito verificador no fim.",
  check_digit: "O dígito verificador não confere: confira o código no extrato da corretora.",
};

/** Se o texto é um CUSIP (9 caracteres com o dígito verificador certo). */
export function isCusip(text: string | null | undefined): boolean {
  return text !== null && text !== undefined && text.length === 9 && cusipProblem(text) === null;
}
