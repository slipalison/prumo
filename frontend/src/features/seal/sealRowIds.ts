/** O `id` das pílulas de uma linha: o alvo de `?setor=` (sem espaço nem barra, que quebram o `aria-controls`). */
export const pickerIdOf = (rowId: string) => `nota-${rowId.replaceAll(/[^\p{L}\p{N}]+/gu, "-")}`;

/** A linha de resultado dos limites de um critério (`all`: a de "Voltar todos"). */
export const limitRow = (criterion: string) => `limits:${criterion}`;
