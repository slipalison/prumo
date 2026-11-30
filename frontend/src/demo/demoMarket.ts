import { http, HttpResponse, type HttpHandler } from "msw";
import type { AssetFundamentals } from "../api/fundamentalsTypes";
import { sampleRates } from "../test/fundamentalsHandlers";

/**
 * Os fundamentos pelo símbolo na demonstração (a folha do ativo e a página de
 * qualquer ativo do mercado): o da carteira fictícia, quando há; para os
 * papéis do universo fictício, uma companhia ou um fundo de exemplo com o
 * símbolo pedido. Números inventados.
 */
export function demoSymbolFundamentals(portfolio: () => AssetFundamentals[]): HttpHandler {
  return http.get("/api/v1/market/assets/:symbol/fundamentals", ({ params, request }) => {
    const symbol = String(params.symbol).toUpperCase();
    const list = portfolio();
    const own = list.find((a) => a.symbol === symbol);
    const fund = new URL(request.url).searchParams.get("class") === "br_reits";
    const template = own ?? list.find((a) => a.kind === (fund ? "fund" : "company"));
    const asset: AssetFundamentals = template
      ? { ...template, symbol, asset_id: own ? template.asset_id : "00000000-0000-0000-0000-000000000000" }
      : { asset_id: "00000000-0000-0000-0000-000000000000", symbol, kind: "unsupported", company: null, fund: null, reason: "pending" };
    return HttpResponse.json({ asset, rates: sampleRates() });
  });
}
