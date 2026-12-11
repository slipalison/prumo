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
