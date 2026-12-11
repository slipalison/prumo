import type { ReactNode } from "react";
import { SortHeader } from "../../components/SortHeader";
import { cx } from "../../lib/cx";
import { ariaSortFor, type SortControl } from "../../lib/useSort";

type SortThProps<T> = {
  sort: SortControl<T>;
  by: string;
  label: string;
  /** Coluna de número: o nome e a seta encostam na direita. */
  end?: boolean;
  /** O nome com o `Term` do glossário; a seta ao lado é o botão de ordenar. */
  name?: ReactNode;
};

/**
 * O `<th>` que ordena das tabelas próprias dos objetivos de índice (as que não
 * são `DataTable`): o `aria-sort` só na coluna ativa, e o rótulo como na tela,
 * sem marcar termo sozinho (o termo vem marcado em `name`).
 */
export function SortTh<T>({ sort, by, label, end = false, name }: Readonly<SortThProps<T>>) {
  return (
    <th scope="col" className={cx(end && "is-end")} aria-sort={ariaSortFor(sort, by)}>
      <SortHeader sort={sort} by={by} label={label} name={name} markTerms={false} align={end ? "end" : "start"} />
    </th>
  );
}
