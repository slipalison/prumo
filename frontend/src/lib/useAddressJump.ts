import { useEffect } from "react";
import { jumpToSection } from "./jumpTo";
import { hashQuery } from "./route";

/**
 * Chegando por um link que aponta um pedaço da tela (`?secao=resultado`,
 * `?objetivo=o1`), o salto até ele quando o dado que o monta já chegou, com o
 * realinhamento enquanto os blocos de cima terminam de crescer. `toId` diz o
 * `id` do alvo a partir do valor do endereço; `null` quando ele não existe.
 */
export function useAddressJump(param: string, toId: (value: string) => string | null, ready = true): void {
  const wanted = hashQuery(window.location.hash).get(param);
  const target = wanted === null ? null : toId(wanted);
  useEffect(() => {
    if (ready && target !== null) jumpToSection(target);
  }, [ready, target]);
}
