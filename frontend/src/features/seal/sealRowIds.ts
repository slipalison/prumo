import type { SealGrade } from "../../api/sealTypes";

/** O `id` das pílulas de uma linha: o alvo de `?setor=` (sem espaço nem barra, que quebram o `aria-controls`). */
export const pickerIdOf = (rowId: string) => `nota-${rowId.replaceAll(/[^\p{L}\p{N}]+/gu, "-")}`;

/** O `id` da linha de cada nota no guia: a descrição da pílula dela para o leitor de tela. */
export const gradeNoteId = (grade: SealGrade) => `nota-de-estabilidade-${grade}`;

/** A linha de resultado dos limites de um critério (`all`: a de "Voltar todos"). */
export const limitRow = (criterion: string) => `limits:${criterion}`;
