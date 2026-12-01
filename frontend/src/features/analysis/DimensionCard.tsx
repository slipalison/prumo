import type { Dimension, RuleResult, RuleStatus } from "../../api/analysisTypes";
import { Panel } from "../../components/Layout";
import { termPieces, type TermPiece } from "../../lib/termPieces";
import { DIMENSION_TEXT, dimensionAnchor, groupCaption, ruleSentence, scorePercent, scoreText } from "../../lib/analysisText";
import { RuleTable } from "./RuleTable";

/** Os pontos a ver primeiro; depois o que está bem, o que não tem dado e o que está desligado. */
const ORDER: readonly RuleStatus[] = ["warning", "ok", "no_data", "off"];

/**
 * As frases das regras com as siglas marcadas uma vez no painel inteiro
 * (docs/design.md, "Glossário e Term": uma marca por bloco), na ordem em que
 * aparecem na tela.
 */
function sentencePieces(groups: ReadonlyArray<readonly RuleResult[]>): Map<string, TermPiece[]> {
  const used = new Set<string>();
  const pieces = new Map<string, TermPiece[]>();
  for (const rules of groups) for (const result of rules) pieces.set(result.rule, termPieces(ruleSentence(result), used));
  return pieces;
}

/**
 * Uma dimensão: as regras agrupadas pelo estado, todas à vista, uma tabela
 * por grupo. O estado é o título do grupo ("Pontos a ver · 6", "Ok · 3"),
 * escrito e no nome da tabela, em vez de um selo repetido em cada linha. O
 * cabeçalho repete a pontuação, com o número exato.
 */
export function DimensionCard({ dimension }: Readonly<{ dimension: Dimension }>) {
  const text = DIMENSION_TEXT[dimension.id];
  const { score } = dimension;
  const groups = ORDER.map((status) => ({ status, rules: dimension.rules.filter((r) => r.status === status) })).filter(
    (group) => group.rules.length > 0,
  );
  const pieces = sentencePieces(groups.map((group) => group.rules));
  const percent = scorePercent(score);
  const calm = !groups.some((group) => group.status === "warning");

  return (
    <Panel
      id={dimensionAnchor(dimension.id)}
      tabIndex={-1}
      className="dimension"
      flush
      title={text.title}
      info={text.lead}
      actions={
        <p className="dimension__score">
          {score.measured > 0 ? scoreText(score) : "Nenhuma regra com dado ainda"}
          {percent && <strong className="dimension__percent">{percent}</strong>}
        </p>
      }
    >
      {calm && <p className="dimension__calm">Nenhum ponto a ver nesta dimensão.</p>}
      {groups.map((group, index) => (
        <RuleTable
          key={group.status}
          status={group.status}
          title={groupCaption(group.status, group.rules.length)}
          caption={`${groupCaption(group.status, group.rules.length).replace(" · ", ` em ${text.title}: `)}`}
          rules={group.rules}
          pieces={pieces}
          first={index === 0}
        />
      ))}
    </Panel>
  );
}
