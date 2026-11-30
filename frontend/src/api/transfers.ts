import { request } from "./client";
import { scoped } from "./scope";
import type { TransferRequest, TransferResponse } from "./transfersTypes";

export const transfersApi = {
  /** Sai da carteira de agora (o prefixo) para `to_portfolio_id`. */
  create: (body: TransferRequest) => request<TransferResponse>("POST", scoped("/transfers"), body),
};
