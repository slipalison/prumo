import { request } from "./client";
import type { Seal, SealPatch, SealSettings, SealsPage } from "./sealTypes";

/*
 * O Selo Prumo (docs/selo.md, "API"): rotas da pessoa, sem o prefixo de
 * carteira. Os símbolos vão no corpo, nunca na URL: a carteira não entra em log
 * de endereço.
 */

/** Quantos símbolos cabem num pedido de selos. */
export const SEALS_BATCH = 200;

export const sealApi = {
  settings: () => request<SealSettings>("GET", "/seal/settings"),
  change: (patch: SealPatch) => request<SealSettings>("PATCH", "/seal/settings", patch),
  one: (symbol: string) => request<Seal>("GET", `/seals/${encodeURIComponent(symbol)}`),
  many: (symbols: readonly string[]) => request<SealsPage>("POST", "/seals", { symbols }),
};
