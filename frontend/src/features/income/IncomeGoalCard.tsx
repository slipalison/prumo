import { motion } from "motion/react";
import { useEffect, useId, useState } from "react";
import { errorMessage } from "../../api/client";
import { useDeleteIncomeGoal, useSaveIncomeGoal } from "../../api/incomeQueries";
import type { IncomeGoal, IncomeGoalStep } from "../../api/incomeTypes";
import { CountUp } from "../../components/CountUp";
import { IconEdit, IconTarget } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { MoneyInput } from "../../components/MoneyInput";
import { Sheet } from "../../components/Sheet";
import { useToast } from "../../components/toastContext";
import { formatDay, formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { chartGrow } from "../../lib/motion";
import { useEntrance } from "../../lib/useEntrance";
import { IncomeGoalProjection } from "./IncomeGoalProjection";

type IncomeGoalCardProps = {
  goal: IncomeGoal | null;
  /** Todas as metas de renda, da menor para a maior: com mais de uma, a lista dos degraus vai sob a barra. */
  steps?: readonly IncomeGoalStep[];
  /** Média mensal do que foi recebido nos 12 meses; vale sem meta definida. */
  monthlyAverage: number;
  /** Estimativa mensal da carteira (histórico por cota). */
  estimatedMonthly: number;
};

/** O ⓘ da meta: como a renda é medida, pelo menor mês ou pela média, pelo recebido ou pela estimativa. */
function goalInfo(floor: boolean, basis: IncomeGoal["basis"]): string {
  if (floor) {
    return basis === "received"
      ? "O menor mês recebido nos 12 meses fechados: a meta conta quando todo mês chega lá."
      : "O pior mês pela estimativa (o que cada cota pagou nos últimos 12 meses, no calendário de cada ativo). Ainda não há proventos recebidos nos 12 meses fechados.";
  }
  return basis === "received"
    ? "Média do que você recebeu nos 12 meses fechados: o mês de hoje ainda tem pagamento por vir e fica de fora, para a barra não cair no começo de cada mês."
    : "Estimativa pelo que cada cota pagou nos últimos 12 meses, líquida do IR retido na fonte como o recebido. Ainda não há proventos recebidos nos 12 meses fechados.";
}

/**
 * Ao lado do número, o que ele é: o recebido (por mês ou no menor mês) ou, sem
 * nada recebido, a estimativa, que leva a etiqueta ao lado (docs/design.md,
 * Renda: o recebido é o fato; a estimativa sempre diz que é estimativa).
 */
function perText(floor: boolean, basis: IncomeGoal["basis"]): string {
  if (basis === "estimate") return floor ? " no menor mês" : " por mês";
  return floor ? " recebidos no menor mês" : " recebidos por mês";
}

/**
 * A meta de renda mensal contra a renda de 12 meses. A barra usa o recebido
 * (média mensal dos 12 meses fechados, nos dois modos); sem nada recebido
 * neles, usa a estimativa e diz isso.
 */
export function IncomeGoalCard({ goal, steps = [], monthlyAverage, estimatedMonthly }: Readonly<IncomeGoalCardProps>) {
  const money = useMoney();
  const [editing, setEditing] = useState(false);
  const enter = useEntrance();
  const basis = goal?.basis ?? (monthlyAverage > 0 ? "received" : "estimate");
  const current = goal?.current_monthly ?? (monthlyAverage > 0 ? monthlyAverage : estimatedMonthly);
  const percent = goal?.percent ?? 0;
  const shown = Math.min(Math.max(percent, 0), 100);
  const floor = goal?.mode === "floor";

  return (
    <Panel
      className="income-goal"
      title="Meta de renda mensal"
      info={goalInfo(floor, basis)}
      infoLabel="Como a renda da meta é medida"
      actions={
        <MagneticButton variant="ghost" magnetic={false} onClick={() => setEditing(true)}>
          {goal ? <IconEdit /> : <IconTarget />}
          {goal ? "Editar meta" : "Definir meta"}
        </MagneticButton>
      }
    >
      <p className="income-goal__now">
        <CountUp value={current} className="income-goal__value" />
        <span className="income-goal__per">{perText(floor, basis)}</span>
        {basis === "estimate" && <span className="income-tag"> estimativa</span>}
      </p>

      {goal ? (
        <>
          <div // NOSONAR: o <progress> nativo desenha a própria barra e não aceita filho; aqui o preenchimento anima com o Motion e tem a variante da estimativa
            className="income-progress"
            role="progressbar"
            aria-label="Progresso da meta de renda mensal"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(shown)}
            aria-valuetext={`${money.brl(goal.current_monthly)} de ${money.brl(goal.target)} por mês, ${formatPercent(percent, 0)}${basis === "estimate" ? ", pela estimativa" : ""}`}
          >
            <motion.div
              className={basis === "estimate" ? "income-progress__fill income-progress__fill--estimate" : "income-progress__fill"}
              // Cresce por `scaleX` (compositor), não por largura: nada de layout por quadro.
              style={{ originX: 0 }}
              initial={enter({ scaleX: 0 })}
              animate={{ scaleX: shown / 100 }}
              transition={chartGrow()}
            />
          </div>
          <p className="income-goal__legend">
            <strong>{formatPercent(percent, 0)}</strong> de {money.brl(goal.target)} por mês
          </p>
          {goal.achieved_at ? (
            <output className="income-goal__done">Meta atingida em {formatDay(goal.achieved_at)}.</output>
          ) : (
            <IncomeGoalProjection goalId={goal.id} />
          )}
          {steps.length > 1 && <GoalSteps steps={steps} shown={goal.id} />}
        </>
      ) : (
        <p className="field__hint">Defina quanto quer receber por mês e acompanhe a barra encher a cada pagamento.</p>
      )}

      <GoalSheet open={editing} goal={goal} onClose={() => setEditing(false)} />
    </Panel>
  );
}

/**
 * Os degraus de renda, do menor para o maior: o conquistado com a data, o
 * mostrado na barra como "o próximo", os outros com a meta. Todos à vista,
 * nenhum escolhido ao acaso (decisão do dono, 2026-12-04).
 */
function GoalSteps({ steps, shown }: Readonly<{ steps: readonly IncomeGoalStep[]; shown: string }>) {
  const money = useMoney();
  const stateOf = (step: IncomeGoalStep) => {
    if (step.achieved_at) return `conquistado em ${formatDay(step.achieved_at)}`;
    return step.id === shown ? "o próximo, na barra" : "depois";
  };
  return (
    <ol className="income-goal__steps" aria-label="Degraus da meta de renda">
      {steps.map((step) => (
        <li key={step.id} className={step.achieved_at ? "income-goal__step income-goal__step--done" : "income-goal__step"}>
          <strong>{money.brl(step.target)}</strong> {step.mode === "floor" ? "todo mês" : "por mês"} · {stateOf(step)}
        </li>
      ))}
    </ol>
  );
}

function GoalSheet({ open, goal, onClose }: Readonly<{ open: boolean; goal: IncomeGoal | null; onClose: () => void }>) {
  const inputId = useId();
  const [target, setTarget] = useState(goal?.target ?? 0);
  const [removing, setRemoving] = useState(false);
  const save = useSaveIncomeGoal();
  const remove = useDeleteIncomeGoal();
  const toast = useToast();
  const money = useMoney();

  // Cada abertura parte do que está salvo, não do que ficou digitado na anterior.
  useEffect(() => {
    if (open) {
      setTarget(goal?.target ?? 0);
      setRemoving(false);
      save.reset();
      remove.reset();
    }
    // `save` e `remove` mudam de identidade a cada render; só a abertura importa.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, goal?.target]);

  const submit = () => {
    if (target <= 0 || save.isPending) return;
    save.mutate(target, {
      onSuccess: () => {
        toast({ tone: "success", message: "Meta de renda salva." });
        onClose();
      },
    });
  };

  const confirmRemove = () =>
    remove.mutate(undefined, {
      onSuccess: () => {
        toast({ tone: "success", message: "Meta de renda removida." });
        setRemoving(false);
        onClose();
      },
    });

  const error = save.error ?? remove.error;

  return (
    <Sheet
      open={open}
      onClose={onClose}
      title="Meta de renda mensal"
      description="Quanto você quer receber de proventos por mês. Com vários degraus, aqui muda o próximo; para criar outro degrau, contar pelo pior mês ou trocar as premissas da projeção, use Planejar › Objetivos."
    >
      <form
        className="asset-form"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <MoneyInput id={inputId} label="Meta por mês" value={target} onChange={setTarget} focusOnMount={!money.hidden} onEnter={submit} />
        {error && (
          <p className="form-error" role="alert">
            {errorMessage(error)}
          </p>
        )}
        <MagneticButton type="submit" disabled={target <= 0} loading={save.isPending}>
          Salvar meta
        </MagneticButton>
        {goal &&
          (removing ? (
            <fieldset className="income-confirm" aria-label="Confirmar remoção da meta">
              <span>Remover a meta de renda?</span>
              <MagneticButton variant="danger" magnetic={false} loading={remove.isPending} onClick={confirmRemove}>
                Remover
              </MagneticButton>
              <MagneticButton variant="ghost" magnetic={false} onClick={() => setRemoving(false)}>
                Manter
              </MagneticButton>
            </fieldset>
          ) : (
            <button type="button" className="link-btn income-remove" onClick={() => setRemoving(true)}>
              Remover meta
            </button>
          ))}
      </form>
    </Sheet>
  );
}
