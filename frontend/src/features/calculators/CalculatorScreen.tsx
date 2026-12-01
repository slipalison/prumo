import { useMemo, type ReactNode } from "react";
import { useObjectives } from "../../api/objectivesQueries";
import { useContributions, usePortfolio } from "../../api/queries";
import { Page, PageHeader } from "../../components/Layout";
import { averageMonthlyContribution } from "../../lib/calculators";
import { CompoundCalculator } from "./CompoundCalculator";
import { IncomeCalculator } from "./IncomeCalculator";
import { MagicNumberCalculator } from "./MagicNumberCalculator";
import { ReserveCalculator } from "./ReserveCalculator";
import "./calculators.css";

/** O que vale para as quatro: de onde vem o que já chega preenchido e o que a conta é. */
const SUMMARY = "Conta no seu navegador, com as premissas à vista e editáveis: é um cenário, não uma promessa.";

/**
 * A casca de uma calculadora (Planejar › <calculadora>): cada uma é uma página
 * com nome na navegação e endereço próprio (`#/planejar/reserva-de-emergencia`),
 * em vez de uma opção dentro de Objetivos. A conta e o desenho de cada uma não
 * mudaram (docs/projecao.md, "Calculadoras").
 */
function CalculatorPage({ title, children }: Readonly<{ title: string; children: ReactNode }>) {
  return (
    <Page className="calculators">
      <PageHeader eyebrow="Calculadora" title={title} summary={SUMMARY} />
      {children}
    </Page>
  );
}

/** O patrimônio de hoje e o aporte médio dos últimos 12 meses: o que vem preenchido, e a pessoa pode trocar. */
function usePrefill(): { total: number; monthly: number } {
  const portfolio = usePortfolio();
  const contributions = useContributions();
  const monthly = useMemo(
    () => (contributions.data ? (averageMonthlyContribution(contributions.data, new Date()) ?? 0) : 0),
    [contributions.data],
  );
  return { total: portfolio.data?.total_value ?? 0, monthly };
}

/** Planejar › Juros compostos: quanto o que você tem, mais um aporte por mês, vira no prazo. */
export function CompoundScreen() {
  const { total, monthly } = usePrefill();
  return (
    <CalculatorPage title="Juros compostos">
      <CompoundCalculator prefill={{ initial: total, monthly }} />
    </CalculatorPage>
  );
}

/** Planejar › Reserva de emergência: quantos meses de gasto guardar e quanto isso dá. */
export function ReserveScreen() {
  return (
    <CalculatorPage title="Reserva de emergência">
      <ReserveCalculator />
    </CalculatorPage>
  );
}

/** Planejar › Renda com proventos: o patrimônio que paga a renda mensal que você quer. */
export function IncomeCalculatorScreen() {
  const { total } = usePrefill();
  const objectives = useObjectives();
  const portfolioYield = objectives.data?.defaults.income_yield_percent ?? 0;
  return (
    <CalculatorPage title="Renda com proventos">
      <IncomeCalculator prefill={{ current: total, portfolioYield: portfolioYield > 0 ? portfolioYield : null }} />
    </CalculatorPage>
  );
}

/** Planejar › Número mágico: quantas cotas de um FII fazem o rendimento do mês pagar uma cota nova. */
export function MagicNumberScreen() {
  const portfolio = usePortfolio();
  const funds = useMemo(
    () =>
      [...new Set((portfolio.data?.assets ?? []).flatMap((a) => (a.asset_class === "br_reits" && a.symbol ? [a.symbol] : [])))].sort((a, b) => a.localeCompare(b)),
    [portfolio.data],
  );
  return (
    <CalculatorPage title="Número mágico de FII">
      <MagicNumberCalculator funds={funds} />
    </CalculatorPage>
  );
}
