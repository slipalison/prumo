import { cx } from "../lib/cx";
import { captionOrder } from "../lib/sort";
import type { SortControl } from "../lib/useSort";

type SortCaptionProps<T> = {
  /** A ordem da tabela; sem ela, ou com menos de duas linhas, a legenda é só o texto. */
  sort: SortControl<T> | undefined;
  /** O nome da tabela, como o leitor de tela anuncia ao entrar. */
  children: string;
  /** A legenda aparece na tela (padrão: só para o leitor de tela, porque o painel já tem título). */
  visible?: boolean;
  /** A classe da legenda visível (`data-table__caption`). */
  className?: string;
};

/**
 * A `<caption>` de uma tabela que ordena (docs/design.md, "Ordenar tabelas e
 * listas"): o nome da tabela e, no fim, a ordem em frase ("Ativos. Ordenada
 * por Valor, maior primeiro. Os cabeçalhos com botão ordenam."), com o ponto
 * que a legenda não tem.
 *
 * Para o leitor de tela a legenda é sempre um texto só: um pedaço à parte
 * (o `span` escondido) vira outro bloco, e o nome da tabela sai "Ativos .
 * Ordenada", com o ponto solto. Visível, a tela mostra o nome (fora da
 * árvore de acessibilidade) e o leitor lê a cópia inteira, escondida.
 */
export function SortCaption<T>({ sort, children, visible = false, className }: Readonly<SortCaptionProps<T>>) {
  const tail = sort?.enabled ? captionOrder(children, sort.spec, sort.state) : "";
  if (!visible) return <caption className={cx("sr-only", className)}>{children + tail}</caption>;
  if (!tail) return <caption className={className}>{children}</caption>;
  return (
    <caption className={className}>
      <span aria-hidden="true">{children}</span>
      <span className="sr-only">{children + tail}</span>
    </caption>
  );
}
