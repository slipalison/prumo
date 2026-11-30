import { request } from "./client";
import type { CreateTaxpayerRequest, Taxpayer, TaxpayersResponse } from "./taxpayersTypes";

/** Titulares do IR: da pessoa, sem prefixo de carteira. */
export const taxpayersApi = {
  list: () => request<TaxpayersResponse>("GET", "/taxpayers"),
  create: (body: CreateTaxpayerRequest) => request<Taxpayer>("POST", "/taxpayers", body),
};

export const taxpayersKeys = {
  all: ["taxpayers"] as const,
};
