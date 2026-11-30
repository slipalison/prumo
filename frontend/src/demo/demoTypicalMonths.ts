import { http, HttpResponse, type HttpHandler } from "msw";
import { typicalAsset, typicalMonthsOf, type TypicalKind } from "../test/typicalMonthsHandlers";
import { DEMO_CODES } from "./demoIncome";

/*
 * Os meses em que cada ativo costuma pagar, na demonstração: os mesmos pagadores
 * FICTÍCIOS da Renda (códigos inventados). FII paga todo mês, ação com JCP (final 4)
 * a cada trimestre e as outras de seis em seis meses; alguns pagadores fogem do
 * padrão para o desenho mostrar o histórico curto, a mudança de ritmo, o ativo que
 * não pagou e o que ainda não tem histórico. Nenhum valor tem relação com carteira
 * nenhuma.
 */

/** Os pagadores que fogem do padrão, pelo código. */
const EXCEPTIONS: Record<string, TypicalKind> = {
  BRAV11: "changed",
  ESTR11: "young",
  KORA11: "scattered",
  FARO3: "young",
  RUBI3: "no_payments",
  ZEFI4: "pending",
};

function kindOf(symbol: string): TypicalKind {
  const exception = EXCEPTIONS[symbol];
  if (exception) return exception;
  if (symbol.endsWith("11")) return "monthly";
  return symbol.endsWith("4") ? "quarterly" : "half_yearly";
}

const seedOf = (symbol: string) => [...symbol].reduce((acc, char) => acc + (char.codePointAt(0) ?? 0), 0) % 7;

const assetOf = (symbol: string, id: string | null) => typicalAsset(symbol, kindOf(symbol), seedOf(symbol), id);

export function demoTypicalMonthsHandlers(): HttpHandler[] {
  return [
    http.get("/api/v1/income/typical-months", ({ request }) => {
      const symbol = new URL(request.url).searchParams.get("symbol");
      if (symbol === null) {
        return HttpResponse.json(typicalMonthsOf(DEMO_CODES.map((code, index) => assetOf(code, `a-demo-${index}`))));
      }
      return HttpResponse.json(typicalMonthsOf([assetOf(symbol.toUpperCase(), null)]));
    }),
  ];
}
