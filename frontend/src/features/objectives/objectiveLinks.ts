/** A seção das conquistas, no fim de Planejar › Objetivos. */
export const CONQUESTS_ID = "objectives-achieved";

export const OBJECTIVES_HREF = "#/planejar/objetivos";

/** A lista das conquistas. */
export const CONQUESTS_HREF = `${OBJECTIVES_HREF}?secao=conquistas`;

/** A faixa de um objetivo (`bandAnchor`). */
export function objectiveHref(id: string): string {
  return `${OBJECTIVES_HREF}?${new URLSearchParams({ objetivo: id }).toString()}`;
}
