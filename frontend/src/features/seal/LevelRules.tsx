import { LevelMark } from "./SealIcons";
import { LEVEL_RULE, LEVEL_TEXT, ruledLevels } from "./sealText";

/** Os cinco níveis com o ícone, o nome e a regra. */
export function LevelRules() {
  return (
    <dl className="level-rules">
      {ruledLevels.map((level) => (
        <div key={level} className="level-rules__item">
          <dt>
            <LevelMark level={level} size={20} />
            {LEVEL_TEXT[level]}
          </dt>
          <dd>{LEVEL_RULE[level]}</dd>
        </div>
      ))}
    </dl>
  );
}
