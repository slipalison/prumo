import { plural } from "./format";

/**
 * A frase da barra de salvar: o que falta para o botão valer. Diz o motivo do
 * botão apagado (nada mudou, ou há campo a corrigir) em vez de deixá-lo mudo.
 */
export function saveBarStatus(changes: number, invalid: number): string {
  if (invalid > 0) return `Corrija ${invalid} ${plural(invalid, ["campo", "campos"])} para salvar.`;
  if (changes === 0) return "Nenhuma mudança por salvar.";
  return `${changes} ${plural(changes, ["mudança", "mudanças"])} por salvar.`;
}
