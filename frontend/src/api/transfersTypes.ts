// Transferência entre carteiras (docs/api.md § `POST /api/v1/transfers`,
// resposta 1 do dono): `POST /portfolios/{origem}/transfers` ("Todas" é 422
// `portfolio_required`). O livro ganha `transfer_out` (origem) e `transfer_in`
// (destino) com o mesmo `transfer_id`, a quantidade e o custo médio por unidade
// em reais; não é venda no IR nem aporte/resgate em "Todas". Editar a data ou a
// quantidade de uma perna, ou apagá-la, mexe no par.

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
  /** A perna de entrada, no destino. */
  in: Transaction;
  /** O ativo no destino (criado com o cadastro da origem, se não existia). */
  to_asset_id: string;
  created_asset: boolean;
};
