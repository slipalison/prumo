import { useAllocationHistory } from "../../api/allocationHistory";
import { useIncomeHistory } from "../../api/incomeHistoryQueries";
import { useIncomeSummary } from "../../api/incomeQueries";
import { usePerformance } from "../../api/performance";
import { useRisk } from "../../api/risk";
import { VitalSigns } from "./VitalSigns";
import { VITALS_PERIOD } from "./vitalSignsStory";

/** A soma móvel da renda pede os baldes mensais, líquidos, pela data de pagamento: a mesma consulta (e o mesmo cache) dos "12 meses móveis" da Renda. */
const MONTHLY_NET = { interval: "month", basis: "payment", group: "total", value: "net" } as const;

/** Os sinais vitais com as consultas das telas de onde cada número vem, todas dos últimos 12 meses. */
export function VitalSignsSection({ onJump }: Readonly<{ onJump: (panelId: string) => void }>) {
  const performance = usePerformance(VITALS_PERIOD);
  const risk = useRisk(VITALS_PERIOD);
  const allocation = useAllocationHistory(VITALS_PERIOD);
  const income = useIncomeSummary();
  const incomeHistory = useIncomeHistory(MONTHLY_NET);
  return (
    <VitalSigns
      performance={performance}
      risk={risk}
      allocation={allocation}
      income={income}
      incomeHistory={incomeHistory}
      onJump={onJump}
    />
  );
}
