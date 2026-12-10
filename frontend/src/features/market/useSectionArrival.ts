import { useEffect } from "react";
import { jumpToSection } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { REFERENCES_SECTION_ID } from "./referencesText";

/** As seções a que um link de fora leva direto: os critérios ("Estudar") e as referências (o teto mudado pelo assistente). */
const ARRIVALS: ReadonlySet<string> = new Set(["seus-criterios", REFERENCES_SECTION_ID]);

/**
 * Chegando por "Estudar", pelo assistente (`?secao=seus-criterios`) ou pelo
 * link de um teto mudado via MCP (`?secao=referencias-de-preco`): o salto até
 * a seção e o realinhamento enquanto os blocos de cima (o cadastro e as
 * referências) terminam de chegar e mudam de altura.
 */
export function useSectionArrival(ready: boolean) {
  useEffect(() => {
    const target = hashQuery(window.location.hash).get("secao");
    if (ready && target && ARRIVALS.has(target)) jumpToSection(target);
  }, [ready]);
}
