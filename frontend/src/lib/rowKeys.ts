import { useState } from "react";

/**
 * A chave de linha de uma lista que chega inteira, sem id do servidor, e que o
 * navegador ordena: os campos que identificam a linha e a posição dela na
 * ordem de origem. A posição separa duas linhas iguais (dois lotes vendidos no
 * mesmo dia) e não muda quando a lista reordena, então o React e o deslize
 * acompanham a linha certa.
 *
 * A chave vai para o DOM (`data-key`), onde o olho fechado não esconde nada:
 * `identity` nunca leva valor em dinheiro nem quantidade.
 */
export function keyBySource<T extends object>(rows: readonly T[], identity: (row: T) => string): (row: T) => string {
  const position = new Map<T, number>(rows.map((row, index) => [row, index]));
  return (row) => `${identity(row)}#${position.get(row) ?? ""}`;
}

/**
 * As chaves de uma lista que o servidor manda sem id e em ordens diferentes
 * (cada ordem é um pedido novo, e o corte pode trazer outras linhas): a mesma
 * linha recebe a mesma chave em qualquer ordem enquanto a lista está montada,
 * e a chave não diz nada do conteúdo (`r1`, `r2`…).
 *
 * `signature` pode levar valor em dinheiro: ela fica na memória do componente
 * e nunca vai ao DOM. Linhas com a mesma assinatura são iguais na tela e se
 * separam pela ordem entre elas.
 */
export function useOpaqueKeys<T>(rows: readonly T[], signature: (row: T) => string): string[] {
  // Um cache que só cresce: assinatura → chave. Cada linha ganha a sua na primeira vez que aparece.
  const [known] = useState(() => new Map<string, string>());
  const seen = new Map<string, number>();
  return rows.map((row) => {
    const base = signature(row);
    const repeat = seen.get(base) ?? 0;
    seen.set(base, repeat + 1);
    const identity = `${base}\u0000${repeat}`;
    const existing = known.get(identity);
    if (existing !== undefined) return existing;
    const key = `r${known.size + 1}`;
    known.set(identity, key);
    return key;
  });
}
