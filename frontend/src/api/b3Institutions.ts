import { request } from "./client";
import type { B3InstitutionRequest, B3InstitutionsResponse } from "./b3InstitutionsTypes";

/** As ligações corretora → carteira são da pessoa: sem prefixo de carteira. */
export const b3InstitutionsApi = {
  list: () => request<B3InstitutionsResponse>("GET", "/imports/b3/institutions"),
  save: (body: B3InstitutionRequest) => request<B3InstitutionsResponse>("PUT", "/imports/b3/institutions", body),
};

export const b3InstitutionsKeys = {
  all: ["b3-institutions"] as const,
};
