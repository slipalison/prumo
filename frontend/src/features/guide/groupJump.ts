import { useEffect } from "react";
import { hashQuery, useHash } from "../../lib/route";

/** A âncora do título de um grupo na página (o mapa de "Tudo" e o Glossário). */
export const groupAnchor = (id: string) => `grupo-${id}`;

/** Traz o grupo à vista e põe o foco no título dele (o leitor de tela lê onde chegou). */
export function jumpToGroup(id: string): void {
  const target = document.getElementById(groupAnchor(id));
  target?.scrollIntoView({ block: "start" });
  target?.focus({ preventScroll: true });
}

/**
 * O grupo pedido no endereço (`?grupo=<id>`) vem à vista ao abrir a página e
 * quando o endereço muda: é o que faz do índice um link de verdade, que se
 * copia e se abre de fora (o `?termo=` do Glossário funciona do mesmo jeito).
 */
export function useGroupJump(): string | null {
  const wanted = hashQuery(useHash()).get("grupo");
  useEffect(() => {
    if (wanted) jumpToGroup(wanted);
  }, [wanted]);
  return wanted;
}
