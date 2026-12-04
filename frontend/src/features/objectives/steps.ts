/*
 * Degraus e conquistas (decisão do dono, 2026-12-04): vários objetivos do
 * mesmo tipo são degraus, do menor valor para o maior (R$ 500, depois
 * R$ 1.000), cada um com o seu "faltam"; o que chegou vira conquista, com a
 * meta, a data, quanto tempo levou, o recebido do mês e o próximo degrau.
 * Funções puras: a tela passa a lista que a API devolveu.
 */

import type { Objective } from "../../api/objectivesTypes";
import { formatDay } from "../../lib/format";
import type { Money } from "../../lib/money";
import { formatDuration, targetText } from "../../lib/objectives";

/** O tipo de um objetivo, para os degraus: o mesmo tipo e, na classe, a mesma classe. */
export function stepKind(objective: Pick<Objective, "kind" | "asset_class">): string {
  return `${objective.kind}:${objective.asset_class ?? ""}`;
}

/** Os objetivos do mesmo tipo (este incluído), do menor valor para o maior. */
function sameKind(objective: Objective, all: readonly Objective[]): Objective[] {
  const kind = stepKind(objective);
  return all.filter((o) => stepKind(o) === kind).sort((a, b) => a.target - b.target || a.created_at.localeCompare(b.created_at));
}

/** O lugar do objetivo entre os do mesmo tipo: "Degrau 2 de 3". `null` quando ele é o único do tipo. */
export function stepLabel(objective: Objective, all: readonly Objective[]): string | null {
  const steps = sameKind(objective, all);
  if (steps.length < 2) return null;
  return `Degrau ${steps.findIndex((o) => o.id === objective.id) + 1} de ${steps.length}`;
}

/** O próximo degrau depois deste: o menor objetivo do mesmo tipo, ainda em andamento, com meta maior. */
export function nextStep(objective: Objective, all: readonly Objective[]): Objective | null {
  return sameKind(objective, all).find((o) => o.status === "active" && o.target > objective.target) ?? null;
}

/**
 * Os objetivos em andamento na ordem da tela: os do mesmo tipo juntos, do
 * menor valor para o maior; os tipos na ordem em que aparecem na lista.
 */
export function orderedActive(all: readonly Objective[]): Objective[] {
  const active = all.filter((o) => o.status === "active");
  const kinds = [...new Set(active.map(stepKind))];
  return kinds.flatMap((kind) => active.filter((o) => stepKind(o) === kind).sort((a, b) => a.target - b.target));
}

/** As conquistas, da mais recente para a mais antiga (sem data, por último). */
export function orderedConquests(all: readonly Objective[]): Objective[] {
  return all.filter((o) => o.status === "achieved").sort((a, b) => (b.achieved_at ?? "").localeCompare(a.achieved_at ?? ""));
}

/** Os meses inteiros entre duas datas ISO (a criação e a conquista). */
export function monthsBetween(from: string, to: string): number {
  const a = new Date(from);
  const b = new Date(to);
  const months = (b.getUTCFullYear() - a.getUTCFullYear()) * 12 + b.getUTCMonth() - a.getUTCMonth();
  return b.getUTCDate() < a.getUTCDate() ? months - 1 : months;
}

/** Quanto tempo levou, da criação à conquista: "1 ano e 2 meses", "menos de 1 mês". */
export function tookText(objective: Pick<Objective, "created_at" | "achieved_at">): string | null {
  if (!objective.achieved_at) return null;
  const months = Math.max(monthsBetween(objective.created_at, objective.achieved_at), 0);
  return months === 0 ? "menos de 1 mês" : formatDuration(months);
}

/** Uma linha do cartão da conquista: o rótulo e o valor já escritos. */
export type ConquestRow = { id: string; label: string; value: string };

/**
 * As linhas da conquista: a data, quanto tempo levou desde a criação, o
 * recebido do dia (na meta de renda, quando o livro sabe) e o próximo degrau
 * do mesmo tipo, com o "faltam" dele.
 */
export function conquestRows(objective: Objective, all: readonly Objective[], money: Money): ConquestRow[] {
  const rows: ConquestRow[] = [];
  if (objective.achieved_at) rows.push({ id: "date", label: "Conquistada em", value: formatDay(objective.achieved_at) });
  const took = tookText(objective);
  if (took) rows.push({ id: "took", label: "Levou", value: `${took} desde a criação` });
  const received = objective.received_at_achievement;
  if (objective.kind === "monthly_income" && received != null) {
    const what = objective.income_mode === "floor" ? "No menor mês recebido, naquele dia" : "Recebido por mês, naquele dia";
    rows.push({ id: "received", label: what, value: money.brl(received) });
  }
  const next = nextStep(objective, all);
  if (next) {
    const per = next.kind === "monthly_income" ? " por mês" : "";
    const lack = next.missing > 0 ? `, faltam ${money.brl(next.missing)}${per}` : "";
    rows.push({ id: "next", label: "Próximo degrau", value: `${targetText(next, money)}${lack}` });
  }
  return rows;
}
