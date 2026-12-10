import { useEffect } from "react";
import { jumpToSection } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";

/**
 * Chegando por "Estudar" ou pelo assistente (`?secao=seus-criterios`): além do
 * salto da própria seção, o realinhamento enquanto os blocos de cima (o
 * cadastro e as referências) terminam de chegar e mudam de altura.
 */
export function useCriteriaArrival(ready: boolean) {
  useEffect(() => {
    if (ready && hashQuery(window.location.hash).get("secao") === "seus-criterios") jumpToSection("seus-criterios");
  }, [ready]);
}
