import type { RuleResult } from "../../api/analysisTypes";
import { GlassCard } from "../../components/GlassCard";
import { IconAlert, IconArrowDown, IconCheck } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { attentionText, ruleSentence } from "../../lib/analysisText";
import { plural } from "../../lib/format";
import { formatRuleValue, warningTitle } from "../../lib/healthText";
import { useAnalysis } from "./useAnalysis";

const SHOWN = 2;

/** Uma linha do resumo: o que passou do limite, com o número de agora. */
function attentionLine(result: RuleResult): string {
  if (result.detail?.kind === "findings" && result.detail.warnings[0]) return warningTitle(result.detail.warnings[0]);
  const now = result.current === null ? "" : `: agora ${formatRuleValue(result.unit, result.current)}`;
  return `${ruleSentence(result)}${now}`;
}

/** O título do resumo: os pontos a ver, nenhum, ou ainda sem regra com o que medir. */
function summaryTitle(attention: number, measured: boolean): string {
  if (attention > 0) return attentionText(attention);
  return measured ? "Nenhum ponto a ver" : "Ainda sem o que medir";
}

/** "2 ativos abaixo do ideal" (com a seta) ou "Nenhum ativo abaixo do ideal", e o ⓘ que explica o ideal. */
function BelowIdealLine({ count }: Readonly<{ count: number }>) {
  return (
    <span className="stat-card__detail health-summary__ideal">
      {count > 0 && <IconArrowDown width={14} height={14} />}
      {count > 0 ? `${count} ${plural(count, ["ativo", "ativos"])} abaixo do ideal` : "Nenhum ativo abaixo do ideal"}
      <InfoTip label="Sobre o ideal de cada ativo" align="end">
        O ideal de um ativo é a fatia que o aporte mira dentro da classe: a nota dele dividida pela soma das notas de quem recebe
        aporte. Está abaixo quando passa de 0,5 ponto percentual aquém. Cada um tem o selo na sua linha.
      </InfoTip>
    </span>
  );
}

type AnalysisSummaryProps = {
  /** Quantos ativos estão abaixo do ideal da classe; `null` sem nenhum ativo que receba aporte (não há ideal). */
  belowIdeal?: number | null;
};

/**
 * Resumo curto da Análise para a faixa de números da Carteira: quantos pontos
 * a ver, quantos ativos estão abaixo do ideal e o caminho para a tela; os dois
 * primeiros pontos ficam no ⓘ. Nunca atrapalha a carteira: enquanto carrega ou
 * se falhar, não aparece.
 */
export function AnalysisSummary({ belowIdeal = null }: Readonly<AnalysisSummaryProps>) {
  const analysis = useAnalysis();
  if (!analysis.data) return null;
  const { attention_count: attention, dimensions } = analysis.data;
  const rules = dimensions.flatMap((d) => d.rules);
  const measured = rules.some((r) => r.status === "ok" || r.status === "warning");
  const warnings = rules.filter((r) => r.status === "warning");
  const extra = warnings.length - SHOWN;

  return (
    <GlassCard as="section" className="stat-card health-summary" aria-label="Análise da carteira">
      <span className="stat-card__label">
        {attention > 0 ? (
          <IconAlert className="health-summary__icon health-summary__icon--warn" width={14} height={14} />
        ) : (
          <IconCheck className="health-summary__icon health-summary__icon--ok" width={14} height={14} />
        )}
        Análise
        {warnings.length > 0 && (
          <InfoTip label="Os primeiros pontos a ver" align="start">
            <ul className="health-summary__list">
              {warnings.slice(0, SHOWN).map((result) => (
                <li key={result.rule}>{attentionLine(result)}</li>
              ))}
              {extra > 0 && <li className="muted">e mais {extra}</li>}
            </ul>
          </InfoTip>
        )}
      </span>
      <h2 className="stat-card__value health-summary__title">
        {summaryTitle(attention, measured)}
      </h2>
      {belowIdeal !== null && <BelowIdealLine count={belowIdeal} />}
      <a className="stat-card__detail health-summary__link" href="#/analise">
        Ver análise
      </a>
    </GlassCard>
  );
}
