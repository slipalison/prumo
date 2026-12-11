import type { AssetAttention } from "../../api/analysisTypes";
import { ASSET_CLASSES } from "../../lib/assetClasses";
import type { SortSpec } from "../../lib/sort";

/*
 * A ordem dos pontos de atenção (docs/design.md, "Ordenar tabelas e listas";
 * item 56 da spec de ordenar): abre como o servidor manda, do maior valor na
 * carteira para o menor. "Pontos" conta quantos avisos o ativo tem; não diz
 * qual é pior.
 */
export const ATTENTION_SORT: SortSpec<AssetAttention> = {
  id: "analise.atencao",
  defaultLabel: "do maior valor na carteira para o menor",
  fields: [
    { key: "label", label: "Ativo", kind: "text", value: (item) => item.label },
    {
      key: "class",
      label: "Classe",
      kind: "ordinal",
      rank: ASSET_CLASSES,
      phrases: ["Na ordem das classes", "Na ordem inversa das classes"],
      value: (item) => item.asset_class,
    },
    { key: "points", label: "Pontos", kind: "number", value: (item) => item.points.length },
  ],
};
