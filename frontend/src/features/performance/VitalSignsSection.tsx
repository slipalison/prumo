import { useAllocationHistory } from "../../api/allocationHistory";
import { useIncomeHistory } from "../../api/incomeHistoryQueries";
import { useIncomeSummary } from "../../api/incomeQueries";
import { usePerformance } from "../../api/performance";
import { useRisk } from "../../api/risk";
import { VitalSigns } from "./VitalSigns";

/** A soma móvel da renda pede os baldes mensais, líquidos, pela data de pagamento: a mesma consulta (e o mesmo cache) dos "12 meses móveis" da Renda. */
const MONTHLY_NET = { interval: "month", basis: "payment", group: "total", value: "net" } as const;

/** Os sinais vitais com as consultas das telas de onde cada número vem, todas dos últimos 12 meses. */
export function VitalSignsSection({ onJump }: Readonly<{ onJump: (panelId: string) => void }>) {
  const performance = usePerformance("12m");
  const risk = useRisk("12m");
  const allocation = useAllocationHistory("12m");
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
