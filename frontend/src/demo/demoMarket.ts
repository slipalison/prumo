import { http, HttpResponse, type HttpHandler } from "msw";
import type { AssetFundamentals } from "../api/fundamentalsTypes";
import { samplePeriod, sampleRates } from "../test/fundamentalsHandlers";
import { followSymbols, marketSuggestions, setHistoryPending, setIndexDown } from "../test/marketHandlers";

// A demonstração abre com seis ativos seguidos (fictícios), de setores e segmentos diferentes.
followSymbols(["ALFA4", "BETA3", "DELT3", "FAKE11", "FORT3", "TIJO11"]);

/*
 * O retorno no período do Rastreador na demonstração. Sempre: o SMLL sem
 * número no ano (escolhê-lo "No ano" mostra a recusa do índice); NOVA3 sem
 * pregão até a data-base (a recusa do papel). Pelo endereço, os estados de
 * borda: `#/mercado/rastreador?retorno=em-leitura` (o histórico de pregões em
 * leitura) e `?retorno=sem-indice` (o Ibovespa e o IFIX sem número: a coluna
 * Contra fica sem número sem derrubar a tabela). Números inventados.
 */
setIndexDown("SMLL", true, "ytd");

let returnScenario: string | null | undefined;

function syncReturnScenario(hash: string) {
  const at = hash.indexOf("?");
  const wanted = at === -1 ? null : new URLSearchParams(hash.slice(at)).get("retorno");
  if (wanted === returnScenario) return;
  returnScenario = wanted;
  setHistoryPending(wanted === "em-leitura");
  setIndexDown("IBOV", wanted === "sem-indice");
  setIndexDown("IFIX", wanted === "sem-indice");
}

export const demoReturnHandlers: HttpHandler[] = [
  // Confere o endereço e deixa o pedido seguir para o mercado falso.
  http.post("/api/v1/market/screen", () => {
    syncReturnScenario(window.location.hash);
    return undefined;
  }),
  // A busca de ticker acha os papéis fictícios do Rastreador e dois ETFs (BOVA11, IVVB11); o resto segue para a busca de sempre.
  http.get("/api/v1/symbols", ({ request }) => {
    const found = marketSuggestions(new URL(request.url).searchParams.get("query") ?? "");
    return found.length > 0 ? HttpResponse.json(found) : undefined;
  }),
];

/**
 * Os fundamentos pelo símbolo na demonstração (a folha do ativo e a página de
 * qualquer ativo do mercado): o da carteira fictícia, quando há; para os
 * papéis do universo fictício, uma companhia ou um fundo de exemplo com o
 * símbolo pedido. Números inventados.
 */
/** Um exemplo fora da carteira: o fundo da carteira, ou uma indústria (não holding). */
function example(list: AssetFundamentals[], fund: boolean): AssetFundamentals | undefined {
  const base = list.find((a) => a.kind === (fund ? "fund" : "company"));
  if (base?.kind !== "company") return base;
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
