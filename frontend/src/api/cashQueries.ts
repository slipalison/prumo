import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { cashApi } from "./cash";
import type { ListOrder } from "./client";

export const cashKeys = {
  all: ["cash"] as const,
};

/**
 * "De onde vem esse caixa": os movimentos recentes na ordem escolhida, pedidos
 * só com o detalhe aberto. O saldo continua em `useCash`, sem parâmetros. Trocar
 * de ordem deixa a lista anterior na tela até a nova chegar.
 */
export function useCashMovements(order: ListOrder, enabled: boolean) {
  return useQuery({
    queryKey: [...cashKeys.all, "recent", order.sort, order.direction] as const,
    queryFn: () => cashApi.ordered(order),
    placeholderData: keepPreviousData,
    retry: false,
    enabled,
  });
}

/** O caixa da pessoa, para o campo do aporte oferecer o saldo. */
export function useCash() {
  return useQuery({ queryKey: cashKeys.all, queryFn: cashApi.cash, retry: false });
}
