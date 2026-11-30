// Espelho do JSON de `GET /income/typical-months` (docs/api.md, § Renda › Meses em
// que o ativo costuma pagar).

import type { AssetClass } from "./types";

/**
 * Como está o histórico de um ativo: `ok` (pagou nos últimos 5 anos), `no_payments`
 * (buscado, e não pagou), `pending` (ainda não chegou: o servidor busca em segundo
 * plano) ou `unsupported` (classe que não paga provento pela fonte).
 */
export type TypicalStatus = "ok" | "no_payments" | "pending" | "unsupported";

export type TypicalMonth = {
  /** De 1 (janeiro) a 12. */
  month: number;
  /** Em quantas vezes que esse mês apareceu na janela houve pagamento. */
  years_paid: number;
  /** Quantas vezes esse mês apareceu na janela observada (até 5). */
  years_observed: number;
  /** O que o mês costuma pagar por cota, em reais, bruto; `null` sem pagamento. */
  typical: number | null;
  /** O dia do mês da data com, o do meio dos pagamentos. */
  typical_day: number | null;
  /** A data com mais recente desse mês, `AAAA-MM-DD`. */
  last_record_date: string | null;
  /** Houve pagamento nesse mês de calendário nos últimos 12 meses fechados. */
  paid_last_12m: boolean;
};

export type TypicalCadence = {
  /** Meses com pagamento nos últimos 12 meses fechados. */
  recent_months: number;
  /** A média de meses com pagamento por ano nos anos completos anteriores. */
  earlier_months: number | null;
  /** Os dois diferem em 3 meses ou mais (mensal para semestral). */
  changed: boolean;
};

export type TypicalAsset = {
  symbol: string;
  /** O ativo da carteira, na consulta da carteira. */
  asset_id: string | null;
  status: TypicalStatus;
  /** Quantos meses fechados (até 60) o histórico cobre; só com `ok`. */
  history_months: number | null;
  payments: number | null;
  /** Janeiro a dezembro; vazio sem `ok`. */
  months: TypicalMonth[];
  cadence: TypicalCadence | null;
};

export type TypicalMonths = {
  today: string;
  /** Quantos meses fechados antes de hoje a conta olha (60). */
  window_months: number;
  assets: TypicalAsset[];
};

/** Um ativo qualquer, na carteira ou não: o símbolo e de que classe ele é. */
export type TypicalTarget = {
  symbol: string;
  assetClass: AssetClass;
  /** ETF e BDR negociados na B3. */
  listedOnB3?: boolean;
};
