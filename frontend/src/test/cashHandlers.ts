import { http, HttpResponse } from "msw";
import type { Cash, CashMovement } from "../api/cashTypes";
import { orderedByRoute, rankOf } from "./sortQuery";

/** O teto dos movimentos recentes no servidor (`RECENT_SHOWN`). */
const RECENT_SHOWN = 30;

/** O valor com o sinal que a tela escreve: entrada positiva, aporte negativo. */
const signed = (m: CashMovement) => (m.kind === "contribution" ? -m.amount : m.amount);

/** A ordem A–Z dos nomes que a tela escreve: Aporte, Provento, Venda. */
const KINDS: readonly CashMovement["kind"][] = ["contribution", "income", "sale"];

/**
 * `GET /cash` como o servidor responde (spec de ordenação, R6): com `sort` e
 * `direction`, só `recent` muda, ordenado sobre todos os movimentos antes do
 * teto de 30; saldo e fontes iguais. Parâmetro, chave ou sentido que a rota
 * não conhece dão 422. `recent` do caixa de entrada é a ordem de sempre (data
 * decrescente), que desempata.
 */
export function cashResponse(request: Request, cash: Cash): Response {
  const recent = orderedByRoute(new URL(request.url), cash.recent, {
    date: { first: "desc", value: (m) => m.date },
    kind: { first: "asc", value: (m) => rankOf(KINDS, m.kind) },
    label: { first: "asc", value: (m) => m.label },
    amount: { first: "desc", value: signed },
  });
  if (recent instanceof Response) return recent;
  return HttpResponse.json({ ...cash, recent: recent.slice(0, RECENT_SHOWN) });
}

/** A rota do caixa com o caixa que o teste (ou a demonstração) quer; `calls` conta as buscas. */
export function cashRoute(value: () => Cash, calls: { n: number } = { n: 0 }) {
  return http.get("/api/v1/cash", ({ request }) => {
    calls.n += 1;
    return cashResponse(request, value());
  });
}
