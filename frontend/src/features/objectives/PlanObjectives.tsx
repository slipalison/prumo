import { useObjectiveImpact } from "../../api/objectivesQueries";
import type { ImpactEntry } from "../../api/objectivesTypes";
import type { ObjectiveEffect } from "../../api/strategyTypes";
import type { Plan } from "../../api/types";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { formatPercent } from "../../lib/format";
import { assumptionLines, formatMonth, listedName, objectiveName, projectionText } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { effectLines, progressOf } from "../strategy/strategyStory";

/**
 * O que este aporte faz com os objetivos, abaixo do resultado do plano: o
 * percentual da meta com ele e o mês estimado de conclusão. Sem objetivo
 * ativo, ou se a consulta falha, o painel não aparece e o plano segue inteiro.
 * As premissas da conta de cada data ficam no ⓘ do objetivo.
 */
export function PlanObjectives({ plan }: Readonly<{ plan: Plan }>) {
  const items = plan.items.map((item) => ({ asset_class: item.asset_class, value: item.value }));
  // O servidor das estratégias já manda o efeito em todos os objetivos (renda
  // inclusive); o de antes, não: aí vale o `/objectives/impact` de sempre.
  const effects = plan.objective_effects ?? null;
  const impact = useObjectiveImpact(effects ? [] : items);
  if (effects) return <EffectsPanel effects={effects} chosen={plan.strategy?.objective_id ?? null} />;
  const entries = impact.data?.objectives ?? [];
  if (entries.length === 0) return null;

  return (
    <Panel
      title="Seus objetivos"
      className="plan-objectives"
      infoLabel="Sobre as datas dos objetivos"
      info="A data é a do cenário base com a meta em reais de hoje (o poder de compra de agora), com a da meta como número fixo, em reais da época, ao lado; uma conta com as premissas de cada objetivo (as principais no ⓘ dele; todas, com o pessimista e o otimista, em Planejar › Objetivos). É um cenário, não uma promessa."
      actions={
        <a className="link-btn" href="#/planejar/objetivos">
          Trocar premissas
        </a>
      }
    >
      <ul className="plan-objectives__list">
        {entries.map((entry) => (
          <Entry key={entry.id} entry={entry} />
        ))}
      </ul>
    </Panel>
  );
}

function Entry({ entry }: Readonly<{ entry: ImpactEntry }>) {
  const money = useMoney();
  const name = objectiveName(entry);
  const lines = assumptionLines(entry.assumptions, money);
  const { projection, projection_today: today } = entry;
  const completes = projection.state === "reached";
  const pace =
    entry.assumptions.contribution_source === "ledger"
      ? "assim"
      : `de ${money.brl(entry.assumptions.monthly_contribution)} por mês`;
  const before = Math.min(Math.max(entry.percent_before, 0), 100);
  const after = Math.min(Math.max(entry.percent_after, 0), 100);

  return (
    <li className="plan-objectives__item">
      <div className="plan-objectives__head">
        <strong className="plan-objectives__name">{name}</strong>
        <InfoTip label={`Premissas da conta: ${name}`} align="start">
          <span className="plan-objectives__lines">
            <span>{lines.contribution}</span>
            <span>{lines.rate}</span>
          </span>
        </InfoTip>
      </div>
      <div className="plan-objectives__bar" aria-hidden="true">
        <span className="plan-objectives__added" style={{ width: `${after}%` }} />
        <span className="plan-objectives__before" style={{ width: `${before}%` }} />
      </div>
      {completes ? (
        <p>
          Com este aporte, você <strong className="gold">completa a meta de {money.brl(entry.target)}</strong>.
        </p>
      ) : (
        <p>
          Com este aporte, você chega a <strong className="gold">{formatPercent(entry.percent_after, 1)}</strong> da meta de{" "}
          {money.brl(entry.target)}
          <span className="muted"> (hoje, {formatPercent(entry.percent_before, 1)})</span>.
        </p>
      )}
      {!completes &&
        (today.state === "eta" ? (
          <p>
            Com aportes {pace}, a meta chega em <strong>{formatMonth(today.month)}</strong> em reais de hoje
            {projection.state === "eta" && <span className="muted"> ({formatMonth(projection.month)} em reais da época)</span>}.
          </p>
        ) : (
          <p>{projectionText(today, money)}</p>
        ))}
    </li>
  );
}

const INFO =
  "A data é a do cenário base, uma conta com as premissas de cada objetivo (todas, com o pessimista e o otimista, em Planejar › Objetivos), em reais de hoje, com a leitura em reais da época ao lado. Na renda, a média de até 5 anos do que cada ativo pagou, com os 12 meses ao lado. É um cenário, não uma promessa.";

/** "Seus objetivos" pelo `objective_effects`: todos os ativos, o do aporte primeiro e com o rótulo. */
function EffectsPanel({ effects, chosen }: Readonly<{ effects: ObjectiveEffect[]; chosen: string | null }>) {
  const money = useMoney();
  if (effects.length === 0) return null;
  const ordered = chosen ? [...effects.filter((e) => e.objective_id === chosen), ...effects.filter((e) => e.objective_id !== chosen)] : effects;
  return (
    <Panel
      title="Seus objetivos"
      className="plan-objectives"
      infoLabel="Sobre as datas dos objetivos"
      info={INFO}
      actions={
        <a className="link-btn" href="#/planejar/objetivos">
          Trocar premissas
        </a>
      }
    >
      <ul className="plan-objectives__list">
        {ordered.map((effect) => {
          const name = listedName({ ...effect, id: effect.objective_id }, ordered.map((e) => ({ ...e, id: e.objective_id })), money);
          const before = Math.min(Math.max(progressOf(effect, "before"), 0), 100);
          const after = Math.min(Math.max(progressOf(effect, "after"), 0), 100);
          const lines = effectLines(effect, money);
          return (
            <li key={effect.objective_id} className="plan-objectives__item">
              <div className="plan-objectives__head">
                <strong className="plan-objectives__name">{name}</strong>
                {effect.objective_id === chosen && <span className="plan-objectives__tag">Objetivo deste aporte</span>}
              </div>
              <div className="plan-objectives__bar" aria-hidden="true">
                <span className="plan-objectives__added" style={{ width: `${after}%` }} />
                <span className="plan-objectives__before" style={{ width: `${before}%` }} />
              </div>
              <div className="plan-objectives__lines">
                {lines.map((line) => (
                  <p key={line}>{line}</p>
                ))}
              </div>
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}
