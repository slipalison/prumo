import { request, type ListOrder } from "./client";
import { scoped } from "./scope";
import type { Cash } from "./cashTypes";

export const cashApi = {
  cash: () => request<Cash>("GET", scoped("/cash")),
  /** O caixa com os movimentos recentes na ordem pedida (só `recent` muda; o servidor ordena antes do teto de 30). */
  ordered: (order: ListOrder) => request<Cash>("GET", `${scoped("/cash")}?${new URLSearchParams(order).toString()}`),
};
