import { useBenchmarkObjectives } from "../../api/benchmarkQueries";
import type { BenchmarkEffect, BenchmarkObjective } from "../../api/benchmarkTypes";
import { useObjectiveImpact, useObjectives } from "../../api/objectivesQueries";
import type { ImpactEntry, Objective } from "../../api/objectivesTypes";
import type { ObjectiveEffect } from "../../api/strategyTypes";
import type { Plan } from "../../api/types";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { formatPercent } from "../../lib/format";
import { assumptionLines, formatMonth, listedName, objectiveName, projectionText } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { progressOf } from "../strategy/strategyStory";
import { benchmarkName, effectLines as benchmarkLines, todayIso } from "./benchmarkStory";
import { receivedPercent } from "./needStory";
import { effectLines, receivedLine } from "./planEffectStory";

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
  if (effects) return <EffectsPanel effects={effects} benchmarks={plan.benchmark_effects ?? []} chosen={plan.strategy?.objective_id ?? null} />;
  const entries = impact.data?.objectives ?? [];
  const benchmarks = plan.benchmark_effects ?? [];
  if (entries.length + benchmarks.length === 0) return null;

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
        <BenchmarkEffectItems effects={benchmarks} />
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
  "A data é a do cenário base, uma conta com as premissas de cada objetivo (todas, com o pessimista e o otimista, em Planejar › Objetivos), em reais de hoje, com a leitura em reais da época ao lado. Na renda, a média de até 5 anos do que cada ativo pagou, com os 12 meses ao lado. Nos objetivos de índice, o aporte só muda a fatia em Renda Fixa e, com ela, a conta de empate. É um cenário, não uma promessa.";

/** "Seus objetivos" pelo `objective_effects`: todos os ativos, o do aporte primeiro e com o rótulo. */
type EffectsPanelProps = { effects: ObjectiveEffect[]; benchmarks: BenchmarkEffect[]; chosen: string | null };

function EffectsPanel({ effects, benchmarks, chosen }: Readonly<EffectsPanelProps>) {
  const money = useMoney();
  const objectives = useObjectives().data?.objectives ?? [];
  if (effects.length + benchmarks.length === 0) return null;
  const ordered = chosen ? [...effects.filter((e) => e.objective_id === chosen), ...effects.filter((e) => e.objective_id !== chosen)] : effects;
  const listed = ordered.map((e) => ({ ...e, id: e.objective_id }));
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
        {ordered.map((effect) => (
          <EffectItem
            key={effect.objective_id}
            effect={effect}
            name={listedName({ ...effect, id: effect.objective_id }, listed, money)}
            chosen={effect.objective_id === chosen}
            objective={objectives.find((o) => o.id === effect.objective_id) ?? null}
          />
        ))}
        <BenchmarkEffectItems effects={benchmarks} />
      </ul>
    </Panel>
  );
}

/** O objetivo de renda ativo, com o recebido para mostrar; os outros seguem só com o efeito. */
function incomeObjective(effect: ObjectiveEffect, objective: Objective | null): Objective | null {
  if (effect.kind !== "monthly_income" || objective?.status !== "active") return null;
  return objective;
}

type EffectItemProps = { effect: ObjectiveEffect; name: string; chosen: boolean; objective: Objective | null };

/**
 * Um objetivo em "Seus objetivos". Na renda, a barra e a primeira frase são
 * do recebido, o que marca o objetivo (decisão do dono, 2026-12-04); o efeito
 * do aporte, pela previsão, vem nas frases de baixo. A barra da renda usa a
 * mesma fração da frase (o recebido sobre a meta), nunca o `percent` da
 * estimativa.
 */
function EffectItem({ effect, name, chosen, objective }: Readonly<EffectItemProps>) {
  const money = useMoney();
  const income = incomeObjective(effect, objective);
  const clamp = (value: number) => Math.min(Math.max(value, 0), 100);
  const before = clamp(income ? receivedPercent(income) : progressOf(effect, "before"));
  const after = clamp(income ? receivedPercent(income) : progressOf(effect, "after"));
  const lines = income ? [receivedLine(income, money), ...effectLines(effect, money)] : effectLines(effect, money);
  return (
    <li className="plan-objectives__item">
      <div className="plan-objectives__head">
        <strong className="plan-objectives__name">{name}</strong>
        {chosen && <span className="plan-objectives__tag">Objetivo deste aporte</span>}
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
}

/** Os objetivos de índice em "Seus objetivos", com o placar de cada um (a lista de `/benchmark-objectives`). */
function BenchmarkEffectItems({ effects }: Readonly<{ effects: BenchmarkEffect[] }>) {
  const indexes = useBenchmarkObjectives(effects.length > 0).data?.objectives ?? [];
  return (
    <>
      {effects.map((effect) => (
        <BenchmarkEffectItem key={effect.objective_id} effect={effect} objective={indexes.find((o) => o.id === effect.objective_id)} />
      ))}
    </>
  );
}

/**
 * Um objetivo de índice em "Seus objetivos", depois dos outros e sem barra
 * (não há percentual): o aporte não muda o placar; muda a fatia em Renda Fixa
 * e, com ela, a conta de empate (telas-e § 5). Nunca é "Objetivo deste aporte".
 */
function BenchmarkEffectItem({ effect, objective }: Readonly<{ effect: BenchmarkEffect; objective: BenchmarkObjective | undefined }>) {
  return (
    <li className="plan-objectives__item">
      <div className="plan-objectives__head">
        <strong className="plan-objectives__name">{benchmarkName(effect)}</strong>
      </div>
      <div className="plan-objectives__lines">
        {benchmarkLines(effect, objective, todayIso()).map((line) => (
          <p key={line}>{line}</p>
        ))}
      </div>
    </li>
  );
}
