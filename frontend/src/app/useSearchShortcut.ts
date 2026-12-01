import { useEffect } from "react";
import { requestSearchFocus, SEARCH_FIELD_SELECTOR } from "../lib/navSearch";
import { navigate } from "../lib/route";
import { openModal } from "../lib/useFocusOnMount";
import { ALL_AREA_ID } from "./routes";

/**
 * Quem está digitando num campo de texto não disparou o atalho: a barra é
 * texto. Campo só de números (o valor do aporte, que tem o foco ao abrir o
 * app) não aceita barra: nele a barra continua sendo o atalho, senão ele não
 * funcionaria na tela de abertura.
 */
function typing(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target instanceof HTMLInputElement && ["numeric", "decimal"].includes(target.inputMode)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

/**
 * O atalho da busca de funções: `/` (fora de um campo) ou Ctrl/⌘ + K abrem
 * "Tudo" com o foco na busca, de qualquer tela. Com uma folha aberta o atalho
 * não vale: a folha prende o foco.
 */
export function useSearchShortcut(): void {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const command = (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k";
      const slash = event.key === "/" && !event.ctrlKey && !event.metaKey && !event.altKey && !typing(event.target);
      if (!command && !slash) return;
      if (openModal()) return;
      event.preventDefault();
      const field = document.querySelector<HTMLElement>(SEARCH_FIELD_SELECTOR);
      if (field) {
        field.focus();
        return;
      }
      requestSearchFocus();
      navigate(ALL_AREA_ID);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);
}
