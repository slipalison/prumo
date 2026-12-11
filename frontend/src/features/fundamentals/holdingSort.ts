import type { CountedStake, OutsideStake } from "../../api/fundamentalsHistoryTypes";
import type { SortSpec } from "../../lib/sort";

/*
 * As ordens do desconto de holding (docs/design.md, "Ordenar tabelas e
 * listas"; itens 8 e 64 da spec de ordenar). "Ações" e "Cotação" não ordenam:
 * listam ON e PN lado a lado, sem um número principal.
 */

/** Composição das participações listadas: abre como o servidor manda, do maior valor para o menor. */
export const HOLDING_SORT: SortSpec<CountedStake> = {
  id: "ativo.holding",
  defaultIs: { by: "value", dir: "desc" },
  fields: [
    { key: "name", label: "Participação", kind: "text", value: (stake) => stake.name },
    { key: "counted", label: "Participação contada", kind: "number", value: (stake) => stake.counted_percent },
    { key: "value", label: "Valor", kind: "number", value: (stake) => stake.value },
    { key: "weight", label: "Peso", kind: "number", value: (stake) => stake.weight },
  ],
};

/** Fora da conta: abre na ordem do informe da CVM. */
export const HOLDING_OUTSIDE_SORT: SortSpec<OutsideStake> = {
  id: "ativo.holding-fora",
  defaultLabel: "na ordem do informe",
  fields: [
    { key: "name", label: "Participação", kind: "text", value: (stake) => stake.name },
    { key: "declared", label: "Participação declarada", kind: "number", value: (stake) => stake.declared_percent },
  ],
};
