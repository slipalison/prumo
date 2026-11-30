import type { Figure } from "./fundamentalsTypes";

/**
 * `GET /api/v1/funds/{symbol}/properties` (docs/api.md § Imóveis do FII): o que
 * o FII declara de cada imóvel no informe trimestral da CVM, e a vacância
 * física do fundo trimestre a trimestre. Os números vêm como o fundo declarou;
 * o que não é possível (vacância negativa, área zero) vem `null`.
 */

/** O que o imóvel é no informe: o único com vacância é o "para renda acabado". */
export type PropertyKind = "rental" | "rental_construction" | "sale" | "sale_construction" | "land";

/**
 * - `ok`: o informe mais novo lista imóveis;
 * - `no_properties`: o informe existe e não lista nenhum;
 * - `no_quarterly_report`: achei o fundo, e ele não está nos informes lidos;
 * - `unknown_fund`: nem a B3 nem o informe mensal dizem qual é o fundo do código.
 */
export type FundPropertiesStatus = "ok" | "no_properties" | "no_quarterly_report" | "unknown_fund";

/** O tipo do fundo pelo balanço do informe mensal (o `sector` do FII). */
export type FundKind = "brick" | "paper" | "hybrid" | "fund_of_funds";

export type FundProperty = {
  kind: PropertyKind;
  /** Como o fundo escreveu (caixa alta, abreviação): a tela deixa legível, sem mudar o dado. */
  name: string;
  address: string;
  /** A sigla do estado lida do endereço; `null` quando o endereço não diz. */
  state: string | null;
  /** m², só quando o fundo informa um valor positivo. */
  area: number | null;
  /** Frações de 0 a 1, só nos imóveis para renda acabados. */
  vacancy: number | null;
  delinquency: number | null;
  /** A parte da receita do fundo que vem do imóvel. */
  revenue_share: number | null;
};

export type VacancyPoint = {
  reference_date: string;
  vacancy: Figure;
  /** Imóveis que entraram na média (a vacância é ponderada pela área). */
  properties: number;
};

export type FundProperties = {
  symbol: string;
  status: FundPropertiesStatus;
  fund_type: FundKind | null;
  /** O informe trimestral que a lista mostra (o mais novo do fundo). */
  reference_date: string | null;
  /** O trimestre mais novo que algum fundo entregou; depois de `reference_date`, o deste fundo ainda não chegou. */
  newest_reference_date: string | null;
  synced_at: string | null;
  /** A soma das partes da receita dos imóveis (0 a 1), ou o porquê de não dar para usá-las. */
  revenue: Figure;
  properties: FundProperty[];
  vacancy_history: VacancyPoint[];
};
