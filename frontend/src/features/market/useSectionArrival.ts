import { useEffect } from "react";
import { jumpToSection } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { isReturning } from "../../lib/historyEntry";
import { MOVEMENT_SECTION_ID } from "../movement/movementLinks";
import { SEAL_SECTION_ID } from "../seal/sealLinks";
import { REFERENCES_SECTION_ID } from "./referencesText";

/**
 * As seções a que um link de fora leva direto, pelo nome que o link usa: os
 * critérios ("Estudar"), as referências (o teto mudado pelo assistente), o
 * movimento do preço (Movimentos e Carteira) e o Selo Prumo (Seguidos, Comparar
 * e as notas de um ativo).
 */
const ARRIVALS: Readonly<Record<string, string>> = {
  "seus-criterios": "seus-criterios",
  [REFERENCES_SECTION_ID]: REFERENCES_SECTION_ID,
  [MOVEMENT_SECTION_ID]: MOVEMENT_SECTION_ID,
  selo: SEAL_SECTION_ID,
};

/**
 * Chegando por "Estudar", pelo assistente (`?secao=seus-criterios`), pelo link
 * de um teto mudado via MCP (`?secao=referencias-de-preco`) ou pelo selo de uma
 * lista (`?secao=selo`): o salto até a seção e o realinhamento enquanto os
 * blocos de cima (o cadastro e as referências) terminam de chegar e mudam de
 * altura. O Voltar não salta: devolve o ponto em que a pessoa estava.
 */
export function useSectionArrival(ready: boolean) {
  useEffect(() => {
    const target = ARRIVALS[hashQuery(window.location.hash).get("secao") ?? ""];
    if (ready && target && !isReturning()) jumpToSection(target);
  }, [ready]);
}
