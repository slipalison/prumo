import { request } from "./client";
import type {
  PortfolioTaxpayerRequest,
  PortfolioTaxpayerResponse,
  Taxpayer,
  TaxpayerRequest,
  TaxpayersResponse,
} from "./taxpayersTypes";

/** Titulares do IR: da pessoa, sem prefixo de carteira. */
export const taxpayersApi = {
  list: () => request<TaxpayersResponse>("GET", "/taxpayers"),
  create: (body: TaxpayerRequest) => request<Taxpayer>("POST", "/taxpayers", body),
  rename: (id: string, body: TaxpayerRequest) => request<Taxpayer>("PATCH", `/taxpayers/${encodeURIComponent(id)}`, body),
  remove: (id: string) => request<undefined>("DELETE", `/taxpayers/${encodeURIComponent(id)}`),
  /**
   * De quem é o IR da carteira `portfolioId` — a da linha em Ajustes, que não é
   * necessariamente a aberta: o prefixo vai explícito, não pelo `scoped`.
   */
  setPortfolioTaxpayer: (portfolioId: string, body: PortfolioTaxpayerRequest) =>
    request<PortfolioTaxpayerResponse>("PUT", `/portfolios/${encodeURIComponent(portfolioId)}/tax/taxpayer`, body),
};

export const taxpayersKeys = {
  all: ["taxpayers"] as const,
};
