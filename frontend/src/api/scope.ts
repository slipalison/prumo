/**
 * A carteira das chamadas por carteira (docs/api.md § Carteiras).
 *
 * As rotas por carteira vão em `/api/v1/portfolios/{pid}/…`, com `pid` o id da
 * carteira ou `all` ("Todas"); as da pessoa (`/me`, `/alerts`, `/market/…`)
 * ficam sem prefixo. Cada `api/*.ts` passa por `scoped(...)` só nas rotas por
 * carteira. Sem carteira escolhida (antes de `GET /portfolios` responder, ou
 * com um servidor que ainda não a conhece), o caminho vai sem prefixo: a rota
 * sem prefixo é a carteira 1, para sempre.
 *
 * A escolha mora aqui, fora do React, porque é lida na hora de montar cada
 * pedido. Quem a troca é o `PortfolioScopeRoot`, antes de montar a árvore da
 * carteira nova; cada carteira tem o próprio `QueryClient`, então nada do
 * cache de uma aparece na outra.
 */

/** O `pid` de "Todas". */
export const ALL_PORTFOLIOS = "all";

let current: string | null = null;

/** Troca a carteira das próximas chamadas (`null` = sem prefixo, a carteira 1). */
export function setScope(id: string | null): void {
  current = id;
}

/** A carteira das chamadas de agora; `null` sem prefixo. */
export function getScope(): string | null {
  return current;
}

/** `scoped("/assets")` → `/portfolios/{pid}/assets` (relativo a `/api/v1`). */
export function scoped(path: string): string {
  return current === null ? path : `/portfolios/${encodeURIComponent(current)}${path}`;
}
