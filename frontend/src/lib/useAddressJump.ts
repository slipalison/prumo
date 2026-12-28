import { useEffect } from "react";
import { jumpToSection } from "./jumpTo";
import { hashQuery } from "./route";
import { isReturning } from "./historyEntry";

/**
 * Chegando por um link que aponta um pedaço da tela (`?secao=resultado`,
 * `?objetivo=o1`), o salto até ele quando o dado que o monta já chegou, com o
 * realinhamento enquanto os blocos de cima terminam de crescer. `toId` diz o
 * `id` do alvo a partir do valor do endereço; `null` quando ele não existe. O
 * Voltar não salta: devolve o ponto em que a pessoa estava.
 */
export function useAddressJump(param: string, toId: (value: string) => string | null, ready = true): void {
  const wanted = hashQuery(window.location.hash).get(param);
  const target = wanted === null ? null : toId(wanted);
  useEffect(() => {
    if (ready && target !== null && !isReturning()) jumpToSection(target);
  }, [ready, target]);
}
