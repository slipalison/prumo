import type { PlanItem } from "../../api/types";
import { ASSET_CLASSES } from "../../lib/assetClasses";
import { assetName } from "../../lib/rating";
import type { SortSpec } from "../../lib/sort";

/**
 * A ordem dos cartões do plano (docs/design.md, "Ordenar tabelas e listas"):
 * por padrão, a do plano (a que o servidor manda). O valor é o do plano, não o
 * marcado: marcar uma compra não move o cartão. A folha "Registrar aporte"
 * segue esta mesma ordem (o mesmo `id`), sem controle próprio.
 */
export const PLAN_SORT: SortSpec<PlanItem> = {
  id: "aportar.plano",
  defaultLabel: "na ordem do plano",
  fields: [
    { key: "name", label: "Ativo", kind: "text", value: (item) => assetName(item) },
    {
      key: "class",
      label: "Classe",
      kind: "ordinal",
      rank: ASSET_CLASSES,
      value: (item) => item.asset_class,
      phrases: ["Na ordem das classes", "Na ordem inversa das classes"],
    },
    { key: "value", label: "Valor", kind: "number", value: (item) => item.value },
    { key: "income", label: "Renda estimada por mês", kind: "number", value: (item) => item.estimated_monthly_income },
  ],
};
