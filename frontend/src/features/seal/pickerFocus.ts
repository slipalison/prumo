import { pickerIdOf } from "./sealRowIds";

/** Leva às pílulas de uma linha, no meio da tela, com o foco na primeira. Salto seco: serve igual a quem pede menos movimento. */
export function goToPills(rowId: string): void {
  const pill = document.getElementById(pickerIdOf(rowId))?.querySelector("button");
  pill?.scrollIntoView?.({ behavior: "auto", block: "center" });
  pill?.focus({ preventScroll: true });
}

/** Quando o botão de tirar a nota some, o foco fica na pílula que passou a valer (a tracejada) ou, sem herança, na primeira do grupo. */
export function focusValidPill(pickerId: string): void {
  const picker = document.getElementById(pickerId);
  const pill = picker?.querySelector<HTMLElement>(".is-inherited") ?? picker?.querySelector("button");
  pill?.focus({ preventScroll: true });
}
