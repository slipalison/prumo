import { captionOrder } from "../lib/sort";
import type { SortControl } from "../lib/useSort";

type SortCaptionProps<T> = {
  /** A ordem da tabela; sem ela, ou com menos de duas linhas, a legenda é só o texto. */
  sort: SortControl<T> | undefined;
  /** O nome da tabela, como o leitor de tela anuncia ao entrar. */
  children: string;
  /** `sr-only` (o painel já tem título) ou a classe da legenda visível. */
  className?: string;
};

/**
 * A `<caption>` de uma tabela que ordena (docs/design.md, "Ordenar tabelas e
 * listas"): o nome da tabela e, no fim, só para o leitor de tela, a ordem em
 * frase ("Ordenada por Valor, maior primeiro. Os cabeçalhos com botão
 * ordenam."). A legenda visível não muda.
 */
export function SortCaption<T>({ sort, children, className }: Readonly<SortCaptionProps<T>>) {
  return (
    <caption className={className}>
      {children}
      {sort?.enabled && <span className="sr-only">{captionOrder(sort.spec, sort.state)}</span>}
    </caption>
  );
}
