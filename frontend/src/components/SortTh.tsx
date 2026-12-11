import type { ReactNode } from "react";
import { cx } from "../lib/cx";
import { ariaSortFor, type SortControl } from "../lib/useSort";
import { ColumnHead, SortHeader } from "./SortHeader";

type SortThProps<T> = {
  /** A ordem da tabela; sem ela (`undefined`) a coluna só tem o nome, como nas tabelas que não ordenam. */
  sort: SortControl<T> | undefined;
  /** O campo que esta coluna ordena (`SortField.key`). */
  by: string;
  /** O nome da coluna, como na tela. */
  label: string;
  /** O nome com o `Term` do glossário: a seta ao lado é o botão de ordenar. */
  name?: ReactNode;
  /**
   * Marca sozinha o termo citado no rótulo. Padrão: não. Na tabela própria
   * quem marca é a tela, em `name` (uma marca por termo no bloco).
   */
  markTerms?: boolean;
  /** O ⓘ do cabeçalho, depois do botão. */
  info?: ReactNode;
  /** A linha pequena embaixo do nome ("média · 12 meses"). */
  sub?: ReactNode;
  /** Coluna de número: à direita, com o nome e a seta encostados na direita. */
  align?: "start" | "end" | "center";
  /** Classe do `<th>` (largura, faixa da coluna). */
  className?: string;
};

const ALIGN = { start: undefined, end: "is-end", center: "is-center" } as const;

type UnsortedHeadProps = { name: ReactNode; info?: ReactNode; sub?: ReactNode; align?: "start" | "end" | "center" };

/**
 * O cabeçalho de coluna sem ordem (desta `SortTh` e da `DataTable`): com ⓘ ou
 * linha de baixo, o `ColumnHead`, com o mesmo desenho do que ordena; sem
 * eles, só o nome.
 */
export function UnsortedHead({ name, info, sub, align }: Readonly<UnsortedHeadProps>) {
  if (info === undefined && sub === undefined) return <>{name}</>;
  return <ColumnHead name={name} info={info} sub={sub} align={align} />;
}

/**
 * O `<th>` que ordena das tabelas próprias (as que não são `DataTable`;
 * docs/design.md, "Ordenar tabelas e listas"): `scope="col"`, o `aria-sort`
 * só na coluna ativa (nas outras o atributo some, nada de `none`) e o
 * `SortHeader` dentro. É o mesmo cabeçalho que a `DataTable` desenha.
 */
export function SortTh<T>({ sort, by, label, name, markTerms = false, info, sub, align = "start", className }: Readonly<SortThProps<T>>) {
  return (
    <th scope="col" className={cx(ALIGN[align], className)} aria-sort={ariaSortFor(sort, by)}>
      {sort ? (
        <SortHeader sort={sort} by={by} label={label} name={name} markTerms={markTerms} info={info} sub={sub} align={align} />
      ) : (
        <UnsortedHead name={name ?? label} info={info} sub={sub} align={align} />
      )}
    </th>
  );
}
