/** A âncora da seção na Página do ativo (`?secao=selo`, o índice e a faixa de números). */
export const SEAL_SECTION_ID = "selo-prumo";

export const SEAL_LIMITS_HREF = "#/ajustes/selo?secao=limites";
export const SEAL_GRADES_HREF = "#/ajustes/selo?secao=notas";
/** "Os seus ativos", com a nota de cada um e a busca de outro. */
export const SEAL_ASSETS_HREF = "#/ajustes/selo?secao=ativos";
/** Os FIIs, os únicos em que a nota é tarefa da pessoa. */
export const SEAL_FUNDS_HREF = "#/ajustes/selo?secao=fiis";
/** A comparação dos segmentos da B3, com a calculada de cada um. */
export const SEAL_COMPARE_HREF = "#/ajustes/selo?secao=comparar";
/** Como o Prumo calcula a nota e o quanto ela acerta. */
export const SEAL_METHOD_HREF = "#/ajustes/selo?secao=calculo";

/** A seção do selo na página de um papel da B3. */
export const sealHref = (symbol: string) => `#/mercado/ativo/${encodeURIComponent(symbol)}?secao=selo`;
