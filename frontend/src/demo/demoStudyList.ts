import { http, type HttpHandler } from "msw";
import { applyStudyScenario } from "../test/studyListHandlers";

/**
 * A lista de estudo dos EUA na demonstração: abre com um papel de cada estado
 * (lido, em leitura, ETF com marcas, sem dado na SEC). Os estados de borda
 * pelo endereço: `#/mercado/seguidos?lista=vazia`, `?lista=cheia` (100 papéis)
 * e `?lista=sem-sec` (a leitura da SEC desligada). Tickers e números
 * inventados.
 */
let scenario: string | null | undefined;

/** O estado pedido no endereço (`?lista=…` depois da rota). */
export function scenarioOf(hash: string): string | null {
  const at = hash.indexOf("?");
  return at === -1 ? null : new URLSearchParams(hash.slice(at)).get("lista");
}

/** Troca o estado da lista quando o endereço pede outro; devolve se trocou. */
export function syncStudyScenario(hash: string): boolean {
  const wanted = scenarioOf(hash);
  if (wanted === scenario) return false;
  scenario = wanted;
  applyStudyScenario(wanted);
  return true;
}

/** Confere o endereço e deixa o pedido seguir para o banco falso. */
function follow(): undefined {
  syncStudyScenario(window.location.hash);
  return undefined;
}

export const demoStudyListHandlers: HttpHandler[] = [
  http.get("/api/v1/study-list", follow),
  http.post("/api/v1/study-list", follow),
  http.delete("/api/v1/study-list/:symbol", follow),
];
