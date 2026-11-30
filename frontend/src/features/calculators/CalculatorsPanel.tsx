import { useId, useMemo } from "react";
import { useContributions, usePortfolio } from "../../api/queries";
import type { ObjectivesDefaults } from "../../api/objectivesTypes";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { averageMonthlyContribution } from "../../lib/calculators";
import { useViewChoice } from "../../lib/viewChoice";
import { CompoundCalculator } from "./CompoundCalculator";
import { IncomeCalculator } from "./IncomeCalculator";
import { MagicNumberCalculator } from "./MagicNumberCalculator";
import { ReserveCalculator } from "./ReserveCalculator";
import "./calculators.css";

type Calculator = "compound" | "reserve" | "income" | "magic";

const CALCULATORS: SegmentedOption<Calculator>[] = [
  { id: "compound", label: "Juros compostos" },
  { id: "reserve", label: "Reserva de emergência" },
  { id: "income", label: "Renda com proventos" },
  { id: "magic", label: "Número mágico de FII" },
];

const CALCULATOR_IDS = CALCULATORS.map((calculator) => calculator.id);

/** A calculadora escolhida, lembrada (`useViewChoice`, chave `<tela>.<painel>`). */
export const CALCULATOR_VIEW_KEY = "objetivos.calculadoras";

/**
 * Ajustes › Objetivos › Calculadoras: contas no navegador, sem dado do servidor
 * além do pré-preenchimento (o patrimônio, o aporte médio dos últimos 12 meses e
 * o rendimento da carteira), que a pessoa pode trocar. Cada uma mostra as
 * premissas ao lado do resultado e se diz cenário, nunca promessa.
 */
export function CalculatorsPanel({ defaults }: Readonly<{ defaults: ObjectivesDefaults }>) {
  const headingId = useId();
  const [choice, setChoice] = useViewChoice<Calculator>(CALCULATOR_VIEW_KEY, CALCULATOR_IDS, "compound");
  const portfolio = usePortfolio();
  const contributions = useContributions();

  const total = portfolio.data?.total_value ?? 0;
  const monthly = useMemo(
    () => (contributions.data ? (averageMonthlyContribution(contributions.data, new Date()) ?? 0) : 0),
    [contributions.data],
  );
  const funds = useMemo(
    () =>
      [...new Set((portfolio.data?.assets ?? []).flatMap((a) => (a.asset_class === "br_reits" && a.symbol ? [a.symbol] : [])))].sort((a, b) => a.localeCompare(b)),
    [portfolio.data],
  );

  return (
    <section className="calculators" aria-labelledby={headingId}>
      <div className="calculators__head">
        <div>
          <h2 id={headingId} className="section-title">
            Calculadoras
          </h2>
          <p className="field__hint">
            Contas no seu navegador, com as premissas à vista e editáveis: cenários, não promessas. O que vem preenchido é o
            seu patrimônio e o seu aporte médio dos últimos 12 meses, e você pode trocar.
          </p>
        </div>
        <Segmented label="Qual calculadora" options={CALCULATORS} value={choice} onChange={setChoice} />
      </div>
      {choice === "compound" && <CompoundCalculator prefill={{ initial: total, monthly }} />}
      {choice === "reserve" && <ReserveCalculator />}
      {choice === "income" && (
        <IncomeCalculator prefill={{ current: total, portfolioYield: defaults.income_yield_percent > 0 ? defaults.income_yield_percent : null }} />
      )}
      {choice === "magic" && <MagicNumberCalculator funds={funds} />}
    </section>
  );
}
