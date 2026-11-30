// SUPOSIÇÃO (fatia C, IR por titular): `GET /api/v1/taxpayers` e
// `POST /api/v1/taxpayers`, rotas da pessoa. O titular "Eu" tem o id da pessoa
// e `is_self: true`; carteira de outro CPF apura à parte (resposta 4 do dono).

export type Taxpayer = {
  id: string;
  name: string;
  /** O titular "Eu": a carteira dele "conta no meu IR". */
  is_self: boolean;
};

export type TaxpayersResponse = { taxpayers: Taxpayer[] };

export type CreateTaxpayerRequest = { name: string };
