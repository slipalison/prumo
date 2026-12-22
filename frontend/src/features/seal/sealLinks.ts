/** A âncora da seção na Página do ativo (`?secao=selo`, o índice e a faixa de números). */
export const SEAL_SECTION_ID = "selo-prumo";

export const SEAL_LIMITS_HREF = "#/ajustes/selo?secao=limites";
export const SEAL_GRADES_HREF = "#/ajustes/selo?secao=notas";

/** A seção do selo na página de um papel da B3. */
export const sealHref = (symbol: string) => `#/mercado/ativo/${encodeURIComponent(symbol)}?secao=selo`;
