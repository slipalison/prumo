import type { TreasuryCoupon } from "../../api/usTreasuryTypes";
import type { SortSpec } from "../../lib/sort";

/*
 * A ordem dos cupons dos próximos 12 meses (docs/design.md, "Ordenar tabelas
 * e listas"; item 72 da spec de ordenar): abre pelo pagamento mais próximo.
 * O valor em reais depende do câmbio de hoje: ordena-se pelo dólar.
 */
export const COUPONS_SORT: SortSpec<TreasuryCoupon> = {
  id: "ativo.cupons",
  defaultIs: { by: "pay_date", dir: "asc" },
  fields: [
    { key: "pay_date", label: "Pagamento", kind: "date", when: "future", value: (coupon) => coupon.pay_date },
    { key: "total_usd", label: "Valor em dólar", kind: "number", value: (coupon) => coupon.total_usd },
  ],
};
