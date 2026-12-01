import type { ReactNode } from "react";
import { glossaryEntry, termsIn, type GlossaryEntry } from "../lib/glossary";
import { cx } from "../lib/cx";
import { Toggletip, type ToggletipAlign, type ToggletipPlacement } from "./Toggletip";

type TermProps = {
  /**
   * A chave do termo no glossário (`lib/glossaryTerms.ts`). Sem ela, o termo é
   * achado pelo próprio texto ("P/VP", "Volatilidade a.a.").
   */
  id?: string;
  /** O texto como a tela o escreve: a sigla, o jargão ou o rótulo que o cita. */
  children: string;
  className?: string;
  placement?: ToggletipPlacement;
  align?: ToggletipAlign;
  /**
   * A pontuação que vem colada no termo (")", ",", ":"): fica na mesma linha
   * dele. O gatilho é um botão, e depois de um botão a linha sempre pode
   * quebrar; sem a cola, o ")" de "(… a Selic)" ia sozinho para baixo.
   */
  trailing?: string;
};

/** O que abre: o termo, o nome por extenso, o que é e como ler. Só conteúdo de frase (vai num `<output>`). */
export function TermCard({ entries }: Readonly<{ entries: readonly GlossaryEntry[] }>) {
  return (
    <>
      {entries.map((entry) => (
        <span key={entry.id} className="term-card">
          <span className="term-card__name">
            <strong>{entry.term}</strong>
            {entry.name && <span className="term-card__long"> · {entry.name}</span>}
          </span>
          <span className="term-card__line">{entry.what}</span>
          <span className="term-card__line">
            <span className="term-card__label">Como ler: </span>
            {entry.how}
          </span>
        </span>
      ))}
    </>
  );
}

/**
 * Uma sigla ou um jargão com a explicação no lugar (docs/design.md,
 * "Glossário"): a marca é um pontilhado discreto sob o texto; a explicação abre
 * no ponteiro, no foco do teclado e no toque (o `Toggletip`), sempre com o
 * mesmo texto, que vem do glossário.
 *
 * O nome acessível do gatilho é o próprio texto (quem procura a coluna "P/VP"
 * continua achando "P/VP"); a explicação entra na região de status ao abrir.
 * Texto que não cita termo nenhum sai como veio, sem marca.
 */
export function Term({ id, children, className, placement, align = "start", trailing }: Readonly<TermProps>) {
  const known = id === undefined ? undefined : glossaryEntry(id);
  const entries = known ? [known] : termsIn(children);
  if (entries.length === 0) return <>{trailing ? children + trailing : children}</>;
  const tip = (
    <Toggletip content={<TermCard entries={entries} />} className={cx("term", className)} placement={placement} align={align}>
      {children}
    </Toggletip>
  );
  if (!trailing) return tip;
  return (
    <span className="term-glue">
      {tip}
      {trailing}
    </span>
  );
}

/**
 * Um rótulo que talvez cite um termo do glossário (o cabeçalho de uma coluna,
 * o nome de um número): com termo, vira `Term`; sem, texto puro. É por aqui que
 * `StatStrip` e `DataTable` explicam as siglas sem cada tela pedir.
 */
export function TermLabel({ children }: Readonly<{ children: ReactNode }>) {
  return typeof children === "string" ? <Term>{children}</Term> : <>{children}</>;
}
