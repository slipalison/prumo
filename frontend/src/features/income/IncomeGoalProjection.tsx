import { useObjectives } from "../../api/objectivesQueries";
import { rangeText, shortDate } from "../../lib/objectives";
import { receivedEtaText } from "../objectives/needStory";
import "./incomeProjection.css";

/**
 * A data estimada da meta de renda, em uma linha, sob a barra da Renda. A
 * conta inteira (premissas, curva, cenários) mora em Planejar › Objetivos; se a
 * consulta falha, a linha some e o cartão segue.
 */
export function IncomeGoalProjection({ goalId }: Readonly<{ goalId: string }>) {
  const objectives = useObjectives();
  const goal = objectives.data?.objectives.find((o) => o.id === goalId);
  if (goal?.status !== "active" || !goal.scenarios) return null;
  // Em reais de hoje, como o título em Planejar › Objetivos (a meta com o poder de compra de agora).
  const base = goal.scenarios.base.today;
  // A previsão já cobre a meta e o recebido não: a data é a do recebido, só com os ativos de hoje (decisão do dono, 2026-12-04).
  const lead =
    base.state === "reached"
      ? (receivedEtaText(goal) ?? "Pela previsão, os ativos de hoje pagariam a meta; ela é marcada quando o recebido chegar lá.")
      : `Cenário base, em reais de hoje: ${shortDate(base)}. ${rangeText(goal.scenarios, "today")}`;
  return (
    <p className="income-goal__projection">
      {lead}{" "}
      <a className="link-btn" href="#/planejar/objetivos">
        Ver projeção e premissas
      </a>
    </p>
  );
}
