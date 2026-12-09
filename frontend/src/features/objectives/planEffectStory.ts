import type { Objective } from "../../api/objectivesTypes";
import type { ObjectiveEffect } from "../../api/strategyTypes";
import { MONTH_SHORT } from "../../lib/dates";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { formatMonth } from "../../lib/objectives";
import { progressOf } from "../strategy/strategyStory";
import { RECEIVED_MARKS, receivedPercent } from "./needStory";

/*
 * As frases de "Seus objetivos" no Aportar, a partir do `objective_effects` do
 * `POST /plans` (telas-f1 § 3.3). Moram em Objetivos, que é quem as mostra
 * (antes estavam em `strategy/strategyStory.ts`). Funções puras.
 *
 * Na renda, o objetivo conta pelo **recebido** nos 12 meses fechados (decisão
 * do dono, 2026-12-04): a primeira frase é a dele, e o que o aporte faz com a
 * previsão vem embaixo, no condicional e com o nome. Nenhuma frase diz "chega"
 * ou "falta" pela previsão sem dizer que é previsão (revisão do designer, C1).
 */

const monthName = (index: number) => MONTH_SHORT[index] ?? "";

/**
 * `faltariam R$ 50,00 dos R$ 500,00`; com a previsão na meta, a folga (antes
 * do aporte ou só com ele). É previsão: o verbo fica no condicional.
 */
function whereTo(effect: ObjectiveEffect, money: Money, who: string): string {
  const target = money.brl(effect.target);
  if (effect.missing_after > 0) return `faltariam ${money.brl(effect.missing_after)} dos ${target}`;
  const slack = money.brl(Math.max(effect.after - effect.target, 0));
  if (effect.before >= effect.target) return `${who} pagaria os ${target} antes deste aporte, e a folga da previsão vai a ${slack}`;
  return `com este aporte, ${who} pagaria os ${target}, com folga de ${slack} na previsão`;
}

/** As frases da renda de um objetivo pela previsão: o menor mês, ou a média com os 12 meses ao lado. */
function incomeEffectLines(effect: ObjectiveEffect, money: Money): string[] {
  if (effect.income_mode === "floor") {
    const month = effect.floor_month ? ` (${monthName(effect.floor_month - 1)})` : "";
    const reaching = (effect.months_reaching_after ?? null) === null ? "" : ` ${effect.months_reaching_after} de 12 meses chegariam à meta.`;
    return [`Pela previsão, o menor mês vai de ${money.brl(effect.before)} para ${money.brl(effect.after)}${month}; ${whereTo(effect, money, "todo mês")}.${reaching}`];
  }
  const lines = [`Pela média de até 5 anos, a renda vai de ${money.brl(effect.before)} para ${money.brl(effect.after)} por mês; ${whereTo(effect, money, "a carteira")}.`];
  if (effect.before_12m !== null && effect.after_12m !== null) {
    lines.push(`Pelos 12 meses, de ${money.brl(effect.before_12m)} para ${money.brl(effect.after_12m)}.`);
  }
  return lines;
}

/**
 * O recebido de um objetivo de renda, como Objetivos o mostra. Sem o
 * `percent`: na base "estimate" ele é o da previsão, e a frase do recebido
 * calcula a fração do próprio número que mostra (revisão do designer, I10).
 */
export type ReceivedOf = Pick<Objective, "income_mode" | "income_received_closed" | "missing" | "target">;

/**
 * A primeira frase da renda em "Seus objetivos": o recebido nos 12 meses
 * fechados, que é o que marca o objetivo. Um aporte não muda esse número:
 * entra nele quando os ativos comprados pagarem.
 */
export function receivedLine(objective: ReceivedOf, money: Money): string {
  const target = money.brl(objective.target);
  const share = formatPercent(Math.max(receivedPercent(objective), 0), 1);
  const received = money.brl(objective.income_received_closed ?? 0);
  const lead =
    objective.income_mode === "floor"
      ? `Pelo recebido, o menor dos 12 meses fechados foi ${received} de ${target} (${share})`
      : `Pelo recebido nos 12 meses fechados, ${received} de ${target} por mês (${share})`;
  if (objective.missing <= 0) return `${lead}: o recebido já chegou à meta.`;
  return `${lead}: faltam ${money.brl(objective.missing)}; este aporte entra no recebido quando os ativos comprados pagarem.`;
}

/** "(sem este aporte, jan/2028)" e "; em reais da época, out/2027": o que acompanha a data de depois do aporte. */
function dateSides(effect: ObjectiveEffect, after: string): { without: string; era: string } {
  const before = effect.projection_before.today;
  const nominal = effect.projection_after.nominal;
  return {
    without: before.state === "eta" && before.month && before.month !== after ? ` (sem este aporte, ${formatMonth(before.month)})` : "",
    era: nominal.state === "eta" && nominal.month ? `; em reais da época, ${formatMonth(nominal.month)}` : "",
  };
}

/**
 * A data na renda: é a da previsão pelos ativos, no condicional e com o nome,
 * e a frase diz que o objetivo espera o recebido.
 */
function incomeDateLine(effect: ObjectiveEffect): string | null {
  const after = effect.projection_after.today;
  if (effect.projection_before.today.state === "reached") return `Pela previsão, os ativos de hoje pagariam a meta antes deste aporte. ${RECEIVED_MARKS}`;
  if (after.state === "reached") return `Com este aporte, a previsão passa da meta. ${RECEIVED_MARKS}`;
  if (after.state !== "eta" || !after.month) return null;
  const { without, era } = dateSides(effect, after.month);
  return `Pela previsão dos ativos, a renda chegaria à meta em ${formatMonth(after.month)}${without}, em reais de hoje${era}. ${RECEIVED_MARKS}`;
}

/** A data com aportes assim, antes e depois deste aporte, nas duas leituras (patrimônio e classe). */
function valueDateLine(effect: ObjectiveEffect): string | null {
  const after = effect.projection_after.today;
  if (effect.projection_before.today.state === "reached") return "A conta já estava na meta antes deste aporte.";
  if (after.state === "reached") return "Com este aporte, a meta é alcançada.";
  if (after.state !== "eta" || !after.month) return null;
  const { without, era } = dateSides(effect, after.month);
  return `Com aportes assim, a meta chega em ${formatMonth(after.month)}${without}, em reais de hoje${era}.`;
}

/** As frases de um objetivo em "Seus objetivos" (telas-f1 § 3.3), a partir do `objective_effects`. */
export function effectLines(effect: ObjectiveEffect, money: Money): string[] {
  const income = effect.kind === "monthly_income";
  const lines = income
    ? incomeEffectLines(effect, money)
    : [
        `Com este aporte, você chega a ${formatPercent(progressOf(effect, "after"), 1)} da meta de ${money.brl(effect.target)} (hoje, ${formatPercent(progressOf(effect, "before"), 1)}).`,
      ];
  const date = income ? incomeDateLine(effect) : valueDateLine(effect);
  if (date) lines.push(date);
  return lines;
}
