/** As duas visões das ações nos Ajustes: por setor, para dar a nota; lado a lado, para comparar os segmentos. */
export const STOCK_VIEWS = ["sectors", "compare"] as const;
export type StockView = (typeof STOCK_VIEWS)[number];
