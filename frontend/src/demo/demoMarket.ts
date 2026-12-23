import { http, HttpResponse, type HttpHandler } from "msw";
import type { AssetFundamentals } from "../api/fundamentalsTypes";
import { samplePeriod, sampleRates } from "../test/fundamentalsHandlers";
import { addMarketPaper, followSymbols, marketSuggestions, setHistoryPending, setIndexDown } from "../test/marketHandlers";

// Os três casos de borda da nota de estabilidade: histórico sem os anos das
// crises, segmento sem empresa na conta e empresa que a B3 não classifica.
addMarketPaper({ symbol: "CURT3", kind: "stock", name: "CURTA SIDERURGIA", sector: "Materiais Básicos", segment: "Siderurgia", price: 14.6, previous: 14.4, liquidity: 8_200_000, values: { price_to_earnings: 8.4, price_to_book: 1.2, dividend_yield: 0.041, roe: 0.14, net_debt_to_ebitda: 1.3 } });
addMarketPaper({ symbol: "AERF3", kind: "stock", name: "AERO FICTÍCIA", sector: "Bens Industriais", segment: "Material Aeronáutico e de Defesa", price: 21.9, previous: 22.3, liquidity: 5_400_000, values: { price_to_earnings: 19.2, price_to_book: 2.9, dividend_yield: 0.008, roe: 0.15, net_debt_to_ebitda: 0.5 } });
addMarketPaper({ symbol: "SOLO3", kind: "stock", name: "SOLO SEM CLASSIFICAÇÃO", sector: null, segment: null, price: 5.3, previous: 5.3, liquidity: 700_000, values: { price_to_earnings: 9.7, price_to_book: 0.8, dividend_yield: 0.03, roe: 0.08, net_debt_to_ebitda: 0.8 } });

// A demonstração abre com doze ativos seguidos (fictícios), de setores e
// segmentos diferentes: um para cada caso da nota de estabilidade.
followSymbols(["AERF3", "ALFA4", "BETA3", "CURT3", "DELT3", "FAKE11", "FORT3", "GAMA11", "HOLD4", "NOVA3", "SOLO3", "TIJO11"]);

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
