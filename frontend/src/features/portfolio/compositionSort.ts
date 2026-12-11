import { useState } from "react";
import { NO_SECTOR, NO_SEGMENT, type CompositionNode } from "../../lib/composition";
import { orderKey, sortRows, type SortSpec, type SortState } from "../../lib/sort";

/*
 * A ordem de Carteira › Composição › Tabela (docs/design.md, "Ordenar tabelas
 * e listas"). A tabela é uma árvore (classe › setor › ativo): a ordem vale
 * entre irmãos, dentro de cada pai, e cada filho vem logo depois do pai, com o
 * recuo dele. "Outros" e "Sem setor"/"Sem segmento" ficam no fim do seu nível,
 * fora da ordem: são o resto, não um item que se compara.
 */

/** A ordem da tabela: por padrão, do maior valor para o menor em cada nível (`byValueThenLabel`). */
export const COMPOSITION_SORT: SortSpec<CompositionNode> = {
  id: "carteira.composicao",
  defaultIs: { by: "value", dir: "desc" },
  fields: [
    { key: "label", label: "Item", kind: "text", value: (node) => node.label },
    { key: "value", label: "Valor", kind: "number", value: (node) => node.value },
    { key: "percent", label: "Da carteira", kind: "number", value: (node) => node.percent },
  ],
};

/** O resto do nível: fica no fim dele, em qualquer ordem. */
export function isRest(node: CompositionNode): boolean {
  return node.kind === "others" || node.label === NO_SECTOR || node.label === NO_SEGMENT;
}

/**
 * A árvore na ordem pedida, achatada como a tabela a desenha: cada nó seguido
 * dos filhos dele. `nodes` chega na ordem padrão (a de `buildComposition`),
 * que desempata. Nó cujo pai não está na lista (a raiz, que a tabela não
 * mostra) é do primeiro nível.
 */
export function sortTree(nodes: readonly CompositionNode[], spec: SortSpec<CompositionNode>, state: SortState): CompositionNode[] {
  const present = new Set(nodes.map((node) => node.id));
  const children = new Map<string, CompositionNode[]>();
  const top: CompositionNode[] = [];
  for (const node of nodes) {
    if (node.parent !== null && present.has(node.parent)) {
      const siblings = children.get(node.parent) ?? [];
      siblings.push(node);
      children.set(node.parent, siblings);
    } else {
      top.push(node);
    }
  }
  const out: CompositionNode[] = [];
  const walk = (level: readonly CompositionNode[]) => {
    const ordered = [...sortRows(level.filter((node) => !isRest(node)), spec, state), ...level.filter(isRest)];
    for (const node of ordered) {
      out.push(node);
      walk(children.get(node.id) ?? []);
    }
  };
  walk(top);
  return out;
}

type Kept = { order: string; keySet: string; keys: readonly string[] };

const keySetOf = (nodes: readonly CompositionNode[]) => nodes.map((node) => node.id).sort().join("\u0001");

/**
 * A árvore na ordem, estável (§ 2.10 da spec): a ordem só é refeita quando a
 * pessoa escolhe outra ordem ou quando entra ou sai um item (outro nível, ativo
 * novo). O preço ao vivo muda o valor de um ativo sem mover a linha.
 *
 * É o `useStableOrder` das peças de ordenação para uma árvore: aquele ordena a
 * lista inteira de uma vez, e aqui a ordem vale entre irmãos.
 */
export function useStableTree(nodes: readonly CompositionNode[], spec: SortSpec<CompositionNode>, state: SortState): CompositionNode[] {
  const order = orderKey(state);
  const keySet = keySetOf(nodes);
  const compute = (): Kept => ({ order, keySet, keys: sortTree(nodes, spec, state).map((node) => node.id) });
  const [kept, setKept] = useState<Kept>(compute);
  let current = kept;
  if (kept.order !== order || kept.keySet !== keySet) {
    current = compute();
    // O padrão "guardar do render anterior" do React: refaz o render antes de pintar.
    setKept(current);
  }
  const byId = new Map(nodes.map((node) => [node.id, node]));
  return current.keys.flatMap((key) => {
    const node = byId.get(key);
    return node === undefined ? [] : [node];
  });
}
