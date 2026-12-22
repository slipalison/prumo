import { useId } from "react";
import { useSealSettings } from "../../api/sealQueries";
import { SEAL_LEVELS, type SealFacets, type SealLevelCode } from "../../api/sealTypes";
import type { Universe } from "../../api/marketTypes";
import { IconCheck } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { countsHint } from "./sealGrades";
import { LevelMark } from "./SealIcons";
import { SEAL_GRADES_HREF } from "./sealLinks";
import { LEVEL_RULE, LEVEL_TEXT, ruledLevels } from "./sealText";
import "./seal.css";

type SealFilterProps = {
  universe: Universe;
  /**
   * As contagens da tabela; `undefined` enquanto a primeira não chega. Sem
   * `seals` (servidor de antes do selo), o filtro não aparece.
   */
  facets: { seals?: SealFacets } | undefined;
  chosen: readonly string[];
  onChange: (next: string[]) => void;
};

/**
 * "Pelo Selo Prumo", em Seus critérios: uma ficha por nível, na ordem dos
 * níveis, com quantos papéis há em cada um. Várias ao mesmo tempo; nenhuma
 * marcada não filtra. A ficha zerada fica à vista, desligada: é ela que diz
 * que não há papel naquele nível. A linha embaixo explica o Incompleto enquanto
 * faltar nota de segmento.
 */
export function SealFilter({ universe, facets, chosen, onChange }: Readonly<SealFilterProps>) {
  const titleId = useId();
  const noteId = useId();
  const hint = countsHint(universe, useSealSettings().data?.coverage);
  if (facets && !facets.seals) return null;
  const toggle = (level: SealLevelCode) => onChange(chosen.includes(level) ? chosen.filter((l) => l !== level) : [...chosen, level]);
  return (
    <fieldset className="seal-filter" aria-labelledby={titleId} aria-describedby={noteId}>
      <legend className="field__label seal-filter__title">
        <span id={titleId}>Pelo Selo Prumo</span>
        <InfoTip label="Sobre os níveis do selo" align="start">
          {ruledLevels.map((level) => (
            <span key={level} className="seal-filter__rule">
              <strong>{LEVEL_TEXT[level]}:</strong> {LEVEL_RULE[level]}.
            </span>
          ))}
        </InfoTip>
      </legend>
      <div className="chips">
        {SEAL_LEVELS.map((level) => (
          <LevelChip key={level} level={level} count={facets?.seals?.[level]} on={chosen.includes(level)} onToggle={() => toggle(level)} />
        ))}
      </div>
      <p id={noteId} className="field__hint">
        {hint.text}
        {hint.toGrades && (
          <>
            {" "}
            <a className="link-btn seal-filter__link" href={SEAL_GRADES_HREF}>
              Dar as notas
            </a>
          </>
        )}
      </p>
    </fieldset>
  );
}

type LevelChipProps = { level: SealLevelCode; count: number | undefined; on: boolean; onToggle: () => void };

function LevelChip({ level, count, on, onToggle }: Readonly<LevelChipProps>) {
  const name = count === undefined ? LEVEL_TEXT[level] : `${LEVEL_TEXT[level]}, ${count} ${plural(count, ["papel", "papéis"])}`;
  return (
    <button type="button" className={cx("chip market-returns__chip", on && "is-active")} aria-pressed={on} aria-label={name} disabled={count === 0 && !on} onClick={onToggle}>
      {on && <IconCheck className="market-returns__check" width={14} height={14} aria-hidden="true" />}
      <LevelMark level={level} size={16} />
      {LEVEL_TEXT[level]}
      {count !== undefined && <span className="seal-filter__count">{count}</span>}
    </button>
  );
}
