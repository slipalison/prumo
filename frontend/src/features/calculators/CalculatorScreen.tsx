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

/** O que vale para as quatro: o que a conta é. A resposta vem logo abaixo, no título do resultado. */
const SUMMARY = "Um cenário com as suas premissas, não uma promessa: a conta é feita no seu navegador.";

/**
 * A casca de uma calculadora (Planejar › <calculadora>): cada uma é uma página
 * com nome na navegação e endereço próprio (`#/planejar/reserva-de-emergencia`),
 * em vez de uma opção dentro de Objetivos. O título é a pergunta que ela
 * responde; a resposta é o título do primeiro painel (o resultado), que vem
 * antes das premissas: no celular, acima da dobra. A conta não mudou
 * (docs/projecao.md, "Calculadoras").
 */
function CalculatorPage({ title, children }: Readonly<{ title: string; children: ReactNode }>) {
  return (
    <Page className="calculators">
      <PageHeader title={title} summary={SUMMARY} />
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
    <CalculatorPage title="Quanto o seu dinheiro vira com juros compostos?">
      <CompoundCalculator prefill={{ initial: total, monthly }} />
    </CalculatorPage>
  );
}

/** Planejar › Reserva de emergência: quantos meses de gasto guardar e quanto isso dá. */
export function ReserveScreen() {
  return (
    <CalculatorPage title="De quanto é a sua reserva de emergência?">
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
    <CalculatorPage title="Quanto patrimônio paga a renda que você quer?">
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
    <CalculatorPage title="Quantas cotas de um FII pagam uma cota nova por mês?">
      <MagicNumberCalculator funds={funds} />
    </CalculatorPage>
  );
}
