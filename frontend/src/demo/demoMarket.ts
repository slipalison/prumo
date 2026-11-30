import { http, HttpResponse, type HttpHandler } from "msw";
import type { AssetFundamentals } from "../api/fundamentalsTypes";
import { samplePeriod, sampleRates } from "../test/fundamentalsHandlers";
import { followSymbols } from "../test/marketHandlers";

// A demonstração abre com três ativos seguidos (fictícios).
followSymbols(["ALFA4", "FAKE11", "TIJO11"]);

/**
 * Os fundamentos pelo símbolo na demonstração (a folha do ativo e a página de
 * qualquer ativo do mercado): o da carteira fictícia, quando há; para os
 * papéis do universo fictício, uma companhia ou um fundo de exemplo com o
 * símbolo pedido. Números inventados.
 */
/** Um exemplo fora da carteira: o fundo da carteira, ou uma indústria (não holding). */
function example(list: AssetFundamentals[], fund: boolean): AssetFundamentals | undefined {
  const base = list.find((a) => a.kind === (fund ? "fund" : "company"));
  if (!base || base.kind !== "company") return base;
  return {
    ...base,
    company: {
      ...base.company,
      name: "INDÚSTRIA FICTICIA S.A.",
      holding: false,
      trailing: samplePeriod(),
      years: [2021, 2022, 2023, 2024, 2025].map((year) => ({ year, figures: samplePeriod({ period_end: `${year}-12-31` }) })),
      revenue_cagr: { value: 0.12, gap: null },
    },
  };
}

export function demoSymbolFundamentals(portfolio: () => AssetFundamentals[]): HttpHandler {
  return http.get("/api/v1/market/assets/:symbol/fundamentals", ({ params, request }) => {
    const symbol = String(params.symbol).toUpperCase();
    const list = portfolio();
    const own = list.find((a) => a.symbol === symbol);
    const fund = new URL(request.url).searchParams.get("class") === "br_reits";
    const template = own ?? example(list, fund);
    const asset: AssetFundamentals = template
      ? { ...template, symbol, asset_id: own ? template.asset_id : "00000000-0000-0000-0000-000000000000" }
      : { asset_id: "00000000-0000-0000-0000-000000000000", symbol, kind: "unsupported", company: null, fund: null, reason: "pending" };
    return HttpResponse.json({ asset, rates: sampleRates() });
  });
}
