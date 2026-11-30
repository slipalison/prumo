import { request } from "./client";
import type {
  CreatePortfolioRequest,
  PortfolioSummary,
  PortfoliosResponse,
  UpdatePortfolioRequest,
} from "./portfoliosTypes";

/** As carteiras são da pessoa: nenhuma destas rotas leva o prefixo de carteira. */
export const portfoliosApi = {
  list: () => request<PortfoliosResponse>("GET", "/portfolios"),
  create: (body: CreatePortfolioRequest) => request<PortfolioSummary>("POST", "/portfolios", body),
  update: (id: string, body: UpdatePortfolioRequest) =>
    request<PortfolioSummary>("PATCH", `/portfolios/${encodeURIComponent(id)}`, body),
};

export const portfoliosKeys = {
  all: ["portfolios"] as const,
};
