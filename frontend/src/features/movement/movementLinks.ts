/** A âncora da seção "Movimento do preço" na Página do ativo; é também o `?secao=` que leva a ela. */
export const MOVEMENT_SECTION_ID = "movimento";

/** A página do pregão inteiro. */
export const MOVEMENTS_HREF = "#/mercado/movimentos";

/** A seção do papel, no pregão certo. */
export function movementHref(symbol: string, session: string | null): string {
  const query = new URLSearchParams({ secao: MOVEMENT_SECTION_ID });
  if (session !== null) query.set("pregao", session);
  return `#/mercado/ativo/${encodeURIComponent(symbol)}?${query.toString()}`;
}

/** Os movimentos dos ativos da pessoa, no pregão certo. */
export function ownMovementsHref(session: string | null): string {
  const query = new URLSearchParams({ meus: "1" });
  if (session !== null) query.set("pregao", session);
  return `${MOVEMENTS_HREF}?${query.toString()}`;
}
