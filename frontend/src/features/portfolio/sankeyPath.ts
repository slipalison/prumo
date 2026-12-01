import type { CompositionNode } from "../../lib/composition";

/** O caminho de um nó: ele, de onde vem (até a carteira) e tudo o que sai dele. */
export function pathOf(nodes: readonly CompositionNode[], id: string): Set<string> {
  const byId = new Map(nodes.map((node) => [node.id, node]));
  const path = new Set<string>();
  for (let at = byId.get(id); at; at = at.parent ? byId.get(at.parent) : undefined) path.add(at.id);
  const below = [id];
  while (below.length > 0) {
    const parent = below.pop();
    for (const node of nodes) {
      if (node.parent === parent && !path.has(node.id)) {
        path.add(node.id);
        below.push(node.id);
      }
    }
  }
  return path;
}
