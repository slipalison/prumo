import { http, HttpResponse, type HttpHandler } from "msw";
import { sampleRates } from "../test/fundamentalsHandlers";
import { sampleUs, sampleUsReit, usAsset, usCompanyEntry, usHistory } from "../test/usFundamentalsHandlers";

/**
 * Os fundamentos dos EUA na demonstração: qualquer ticker dos EUA abre a
 * página com uma empresa fictícia (XREIT, um REIT fictício). Números
 * inventados. Para ver: `#/mercado/ativo/XMPL` e `#/mercado/ativo/XREIT`; o
 * cadastro sem a SEC, `#/mercado/ativo/XOFF` (desligada) e
 * `#/mercado/ativo/XPEND` (ainda não lida).
 */
const US_CLASSES = new Set(["intl_stocks", "us_reits"]);

export const demoUsHandlers: HttpHandler[] = [
  http.get("/api/v1/market/us/:symbol", ({ params }) => HttpResponse.json(usAsset(String(params.symbol).toUpperCase()))),
  http.get("/api/v1/market/assets/:symbol/fundamentals", ({ params, request }) => {
    const assetClass = new URL(request.url).searchParams.get("class") ?? "";
    if (!US_CLASSES.has(assetClass)) return undefined;
    const symbol = String(params.symbol).toUpperCase();
    const us = assetClass === "us_reits" ? sampleUsReit() : sampleUs();
    return HttpResponse.json({ asset: usCompanyEntry(symbol, us), rates: sampleRates() });
  }),
  http.get("/api/v1/fundamentals/history", ({ request }) => {
    const url = new URL(request.url);
    const assetClass = url.searchParams.get("class") ?? "";
    if (!US_CLASSES.has(assetClass)) return undefined;
    return HttpResponse.json(usHistory((url.searchParams.get("symbol") ?? "").toUpperCase(), assetClass === "us_reits"));
  }),
];
