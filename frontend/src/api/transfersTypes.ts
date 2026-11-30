// SUPOSIÇÃO (fatia A, transferência entre carteiras, resposta 1 do dono):
// `POST /api/v1/portfolios/{origem}/transfers`, por carteira (a origem é a do
// prefixo; "Todas" é 422 `portfolio_required`). O livro ganha
// `transfer_out` (origem) e `transfer_in` (destino) com o mesmo `transfer_id`,
// a quantidade e o custo médio por unidade em reais; não é venda no IR nem
// aporte/resgate em "Todas".

import type { Transaction } from "./ledgerTypes";

export type TransferRequest = {
  /** O ativo na carteira de origem. */
  asset_id: string;
  to_portfolio_id: string;
  quantity: number;
  /** `AAAA-MM-DD`. */
  trade_date: string;
};

export type TransferResponse = {
  transfer_id: string;
  /** A perna de saída, na origem. */
  out: Transaction;
  /** A perna de entrada, no destino (o ativo é criado lá se não existia). */
  in: Transaction;
};
