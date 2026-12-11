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
import { inScoreboardOrder, useScoreboardRank } from "./scoreboardSort";

/**
 * O que este aporte faz com os objetivos, abaixo do resultado do plano: o
 * percentual da meta com ele e o mês estimado de conclusão. Sem objetivo
 * ativo, ou se a consulta falha, o painel não aparece e o plano segue inteiro.
 * As premissas da conta de cada data ficam no ⓘ do objetivo.
 *
 * Os objetivos vêm na ordem do placar de Objetivos (a que a pessoa escolheu
 * lá, `objetivos.placar`), sem controle próprio; o objetivo deste aporte fica
 * fixo no topo.
 */
export function PlanObjectives({ plan }: Readonly<{ plan: Plan }>) {
  const items = plan.items.map((item) => ({ asset_class: item.asset_class, value: item.value }));
  // O servidor das estratégias já manda o efeito em todos os objetivos (renda
  // inclusive); o de antes, não: aí vale o `/objectives/impact` de sempre.
  const effects = plan.objective_effects ?? null;
  const benchmarks = plan.benchmark_effects ?? [];
  const impact = useObjectiveImpact(effects ? [] : items);
  const objectives = useObjectives().data?.objectives ?? [];
  const indexes = useBenchmarkObjectives(benchmarks.length > 0).data?.objectives ?? [];
  const rank = useScoreboardRank(objectives, indexes);
  if (effects) {
    return (
      <EffectsPanel
        effects={effects}
        benchmarks={benchmarks}
        chosen={plan.strategy?.objective_id ?? null}
        objectives={objectives}
        indexes={indexes}
        rank={rank}
      />
    );
  }
  const entries = impact.data?.objectives ?? [];
  if (entries.length + benchmarks.length === 0) return null;
  const listed = inScoreboardOrder(itemsOf(entries, benchmarks), rank, null);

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
        {listed.map((item) =>
          item.kind === "goal" ? (
            <Entry key={item.id} entry={item.value} />
          ) : (
            <BenchmarkEffectItem key={item.id} effect={item.value} objective={indexes.find((o) => o.id === item.id)} />
          ),
        )}
      </ul>
    </Panel>
  );
}

/** Um item de "Seus objetivos": de valor (o efeito ou a entrada do `/impact`) ou de índice. */
type Item<G> = { kind: "goal"; id: string; value: G } | { kind: "index"; id: string; value: BenchmarkEffect };

/** Os de valor e os de índice numa lista só, para seguir a ordem do placar (que mistura os dois quando ordenado). */
function itemsOf<G extends { id: string }>(goals: readonly G[], benchmarks: readonly BenchmarkEffect[]): Item<G>[] {
  return [
    ...goals.map((value): Item<G> => ({ kind: "goal", id: value.id, value })),
    ...benchmarks.map((value): Item<G> => ({ kind: "index", id: value.objective_id, value })),
  ];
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

/** "Seus objetivos" pelo `objective_effects`: todos os ativos, o do aporte primeiro e com o rótulo, os outros na ordem do placar. */
type EffectsPanelProps = {
  effects: ObjectiveEffect[];
  benchmarks: BenchmarkEffect[];
  chosen: string | null;
  objectives: readonly Objective[];
  indexes: readonly BenchmarkObjective[];
  rank: (id: string) => number;
};

function EffectsPanel({ effects, benchmarks, chosen, objectives, indexes, rank }: Readonly<EffectsPanelProps>) {
  const money = useMoney();
  if (effects.length + benchmarks.length === 0) return null;
  const named = effects.map((e) => ({ ...e, id: e.objective_id }));
  const ordered = inScoreboardOrder(itemsOf(named, benchmarks), rank, chosen);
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
        {ordered.map((item) =>
          item.kind === "goal" ? (
            <EffectItem
              key={item.id}
              effect={item.value}
              name={listedName(item.value, named, money)}
              chosen={item.id === chosen}
              objective={objectives.find((o) => o.id === item.id) ?? null}
            />
          ) : (
            <BenchmarkEffectItem key={item.id} effect={item.value} objective={indexes.find((o) => o.id === item.id)} />
          ),
        )}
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

/**
 * Um objetivo de índice em "Seus objetivos", sem barra (não há percentual),
 * com o placar de cada um (a lista de `/benchmark-objectives`): o aporte não
 * muda o placar; muda a fatia em Renda Fixa e, com ela, a conta de empate
 * (telas-e § 5). Nunca é "Objetivo deste aporte". Na ordem padrão do placar,
 * vem depois dos de valor.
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
