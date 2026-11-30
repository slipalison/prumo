import type { PortfolioSummary } from "../../api/portfoliosTypes";
import type { Taxpayer } from "../../api/taxpayersTypes";
import type { AssetPortfolioPart } from "../../api/types";

/*
 * O texto e as contas pequenas das várias carteiras, puros e testados à parte
 * (`portfoliosText.test.ts`).
 */

/** A parte da carteira no valor da posição juntada, em % (zero sem valor). */
export function holdingShare(holding: AssetPortfolioPart, total: number): number {
  return total > 0 ? (holding.current_value / total) * 100 : 0;
}

/** "Conta no meu IR" para o titular "Eu"; "IR de Ana (à parte)" para outro. */
export function taxpayerOption(taxpayer: Taxpayer): string {
  return taxpayer.is_self ? "Conta no meu IR" : `IR de ${taxpayer.name} (à parte)`;
}

/** A frase do IR da carteira, enquanto a lista de titulares não chega. */
export function taxLine(portfolio: PortfolioSummary, taxpayers: readonly Taxpayer[]): string {
  if (portfolio.taxpayer_id === null) return "Fora do IR";
  const owner = taxpayers.find((t) => t.id === portfolio.taxpayer_id);
  if (!owner) return "Conta no IR";
  return owner.is_self ? "Conta no meu IR" : `IR de ${owner.name}, à parte`;
}

/** O problema que impede transferir, ou `null`: quantidade acima de zero e até a posição. */
export function transferProblem(quantity: number | null, available: number, valueBased: boolean): string | null {
  if (quantity === null || quantity <= 0) return valueBased ? "Informe o valor." : "Informe a quantidade.";
  if (quantity > available) return valueBased ? "O valor passa do saldo da carteira." : "A quantidade passa da posição da carteira.";
  return null;
}
