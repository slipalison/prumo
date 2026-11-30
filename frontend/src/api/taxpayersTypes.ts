// Titulares do IR (docs/api.md § "IR por titular"). Rotas da pessoa:
// `GET`/`POST /taxpayers`, `PATCH`/`DELETE /taxpayers/{id}`; o titular de uma
// carteira é `PUT /portfolios/{pid}/tax/taxpayer`. O "Eu" tem o id da pessoa e
// `is_self: true`; carteira de outro CPF apura à parte (resposta 4 do dono).

export type Taxpayer = {
  id: string;
  name: string;
  /** O titular "Eu": a carteira dele "conta no meu IR". */
  is_self: boolean;
};

/** Na lista, cada titular vem com as carteiras dele (arquivadas inclusive). */
export type TaxpayerWithPortfolios = Taxpayer & { portfolio_ids: string[] };

export type TaxpayersResponse = { taxpayers: TaxpayerWithPortfolios[] };

export type TaxpayerRequest = { name: string };

/** `null` tira a carteira do IR. */
export type PortfolioTaxpayerRequest = { taxpayer_id: string | null };

export type PortfolioTaxpayerResponse = { portfolio_id: string; taxpayer: Taxpayer | null };
