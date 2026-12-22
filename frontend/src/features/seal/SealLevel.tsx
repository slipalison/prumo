import type { Seal, SealBrief } from "../../api/sealTypes";
import { cx } from "../../lib/cx";
import { LevelMark } from "./SealIcons";
import { incompleteShort } from "./sealStory";
import { levelListText, levelText } from "./sealText";
import "./seal.css";

type SealLevelProps = {
  /** `null`: ainda lendo, ou a leitura falhou. O lugar fica guardado, vazio. */
  seal: Seal | SealBrief | null;
  /** `list`: a linha sob o nome do ativo; `title`: o nível na seção e na faixa de números. */
  size?: "list" | "title";
  /** Acrescenta o que falta ("Incompleto · falta o segmento"). */
  withReason?: boolean;
};

/**
 * O nível do Selo Prumo: o ícone (a única cor) e a palavra na tinta do texto.
 * Na lista fica sob o nome do ativo, nunca numa coluna: a tabela não ordena por
 * ele. O leitor de tela ouve o nome inteiro ("Selo Prumo: Atende com ressalva").
 */
export function SealLevel({ seal, size = "list", withReason = false }: Readonly<SealLevelProps>) {
  if (!seal) return <span className={cx("seal-level", `seal-level--${size}`, "is-empty")} aria-hidden="true" />;
  const { level, reason } = seal;
  const why = withReason ? incompleteShort(seal) : "";
  const text = size === "list" ? levelListText(level, reason) : { lead: "", text: levelText(level, reason) };
  return (
    <span className={cx("seal-level", `seal-level--${size}`)} data-level={level}>
      <LevelMark level={level} size={size === "list" ? 14 : 26} />
      <span className="seal-level__text">
        {size === "list" && <span className="sr-only">Selo Prumo: {text.lead}</span>}
        {text.text}
        {why && <span className="seal-level__why"> · {why}</span>}
      </span>
    </span>
  );
}
