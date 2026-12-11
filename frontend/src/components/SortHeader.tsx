import type { ReactNode } from "react";
import { cx } from "../lib/cx";
import { termsIn } from "../lib/glossary";
import { fieldOf } from "../lib/sort";
import type { SortControl } from "../lib/useSort";
import { Term, TermLabel } from "./Term";

type SortHeaderProps<T> = {
  sort: SortControl<T>;
  /** O campo que este cabeçalho ordena (`SortField.key`). */
  by: string;
  /** O nome da coluna, como na tela. Texto que cita um termo do glossário vira `Term`, com a seta ao lado. */
  label: string;
  /**
   * Um nome mais rico que o texto: o `Term` com `id`, "Quantidade · preço · PM".
   * Com ele, o nome fica como veio e a seta ao lado é o botão de ordenar (um
   * botão não vai dentro de outro). Texto puro aqui desliga a marca automática.
   */
  name?: ReactNode;
  /** `false`: o rótulo sai como texto, sem a marca automática de termo (o termo já foi marcado antes no bloco). */
  markTerms?: boolean;
  /** O ⓘ do cabeçalho: vem depois do botão, com um vão que não divide alvo. */
  info?: ReactNode;
  /** Uma linha pequena embaixo do nome ("média · 12 meses", "parte calculável"). */
  sub?: ReactNode;
  /** Coluna de número (à direita): o nome e a seta encostam na direita, e o balão do termo abre para dentro. */
  align?: "start" | "end" | "center";
  className?: string;
};

/**
 * O cabeçalho que ordena (docs/design.md, "Ordenar tabelas e listas"), para o
 * `<th>` da `DataTable`, de uma tabela própria ou do cabeçalho de uma
 * pseudo-tabela (a lista de ativos da Carteira).
 *
 * - Nome sem termo: o `<button>` é o nome mais a seta. O nome acessível é o
 *   rótulo ("Valor"), não "Ordenar por Valor": a navegação célula a célula do
 *   leitor de tela continua lendo "Valor, R$ 1.000,00". O estado vai no
 *   `aria-sort` do `<th>` (quem o põe é a tabela) e a legenda avisa que os
 *   cabeçalhos ordenam.
 * - Nome com termo: o `Term` abre a explicação, e a seta ao lado é o botão,
 *   com `aria-label` "Ordenar por {campo por extenso}".
 *
 * Setas finas: `↕` ordena, `↑` crescente, `↓` decrescente (`▲ ▼` são subiu e
 * caiu). A ativa e a inativa se distinguem pela forma; a tinta só reforça.
 * Com `sort.enabled` falso (menos de duas linhas), só o nome.
 */
export function SortHeader<T>({ sort, by, label, name, markTerms = true, info, sub, align = "start", className }: Readonly<SortHeaderProps<T>>) {
  const field = fieldOf(sort.spec, by);
  const tipAlign = align === "end" ? "end" : "start";
  const enabled = sort.enabled && field !== undefined;
  const active = enabled && sort.order?.by === by;
  const withTerm = name !== undefined || (markTerms && termsIn(label).length > 0);
  // A seta é desenho (sort.css a escreve): fora do texto da célula e do nome acessível.
  if (!enabled) {
    return <ColumnHead name={name ?? (markTerms ? <TermLabel>{label}</TermLabel> : label)} info={info} sub={sub} align={align} className={className} />;
  }
  const arrow = <span className="sort-head__arrow" data-dir={active && sort.order ? sort.order.dir : "none"} aria-hidden="true" />;
  let row: ReactNode;
  if (!withTerm) {
    row = (
      <button type="button" className="sort-head__button" onClick={() => sort.toggle(by)}>
        <span className="sort-head__name">{label}</span>
        {arrow}
      </button>
    );
  } else {
    row = (
      <>
        <span className="sort-head__name">
          {name ?? (
            <Term align={tipAlign} className="sort-head__term">
              {label}
            </Term>
          )}
        </span>
        <button type="button" className="sort-head__arrow-button" aria-label={`Ordenar por ${field.label}`} onClick={() => sort.toggle(by)}>
          {arrow}
        </button>
      </>
    );
  }
  return (
    <span className={cx("sort-head", withTerm && "sort-head--term", align === "end" && "sort-head--end", active && "is-active", className)}>
      <span className="sort-head__row">
        {row}
        {info && <span className="sort-head__info">{info}</span>}
      </span>
      {sub && <HeadSub>{sub}</HeadSub>}
    </span>
  );
}

type ColumnHeadProps = {
  /** O nome, como na tela (texto, `TermLabel` ou `Term`). */
  name: ReactNode;
  info?: ReactNode;
  sub?: ReactNode;
  align?: "start" | "end" | "center";
  className?: string;
};

/**
 * O cabeçalho que não ordena (menos de duas linhas, ou coluna sem campo), com
 * o mesmo desenho do que ordena: o ⓘ com o mesmo vão depois do nome e a linha
 * de baixo no mesmo lugar. Assim o cabeçalho não muda de forma quando a
 * tabela ganha a segunda linha, e ninguém precisa pôr espaço à mão.
 */
export function ColumnHead({ name, info, sub, align = "start", className }: Readonly<ColumnHeadProps>) {
  return (
    <span className={cx("sort-head", "is-static", align === "end" && "sort-head--end", className)}>
      <span className="sort-head__row">
        <span className="sort-head__name">{name}</span>
        {info && <span className="sort-head__info">{info}</span>}
      </span>
      {sub && <HeadSub>{sub}</HeadSub>}
    </span>
  );
}

/**
 * A linha pequena embaixo do nome. O espaço antes dela não se vê (entre dois
 * itens de uma caixa flexível, espaço sozinho não desenha), mas separa as
 * palavras no texto da célula e no nome que o leitor de tela monta: "Renda a
 * mais por mês média · 12 meses", não "mêsmédia".
 */
export function HeadSub({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <>
      {" "}
      <span className="sort-head__sub">{children}</span>
    </>
  );
}
