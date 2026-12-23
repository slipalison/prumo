import type { Reading } from "../../api/movementTypes";
import { TermById } from "../../components/TermText";
import { cx } from "../../lib/cx";
import { READING_LABEL, READING_TERM } from "./movementText";
import { ReadingMark } from "./ReadingMark";
import "./movement.css";

type ReadingLabelProps = {
  reading: Reading;
  /** `list`: numa linha de tabela; `title`: a leitura da seção e a da faixa de números. */
  size?: "list" | "title";
  /** O nome leva a explicação do glossário (uma vez por bloco). */
  term?: boolean;
  className?: string;
};

/** O nome da leitura com o desenho dela, na tinta do texto: a palavra diz tudo sem a forma, e a forma, sem cor. */
export function ReadingLabel({ reading, size = "list", term = false, className }: Readonly<ReadingLabelProps>) {
  const label = READING_LABEL[reading];
  return (
    <span className={cx("reading-label", `reading-label--${size}`, className)} data-reading={reading}>
      <ReadingMark reading={reading} size={size === "list" ? 14 : 22} />
      <TermById id={term ? READING_TERM[reading] : undefined}>{label}</TermById>
    </span>
  );
}
