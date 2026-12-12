import type { ContributionItem, ContributionOrigin } from "../../api/contributionsTypes";
import type { Asset } from "../../api/types";
import { nounOf } from "../../lib/assetClasses";
import { formatUSD, plural } from "../../lib/format";
import { MASK_BRL, signedMoney, type Money } from "../../lib/money";
import { kindLabel } from "../ledger/kinds";
import type { NamedObjective } from "../strategy/strategyStory";

/*
 * Os textos dos itens de Carteira › Aportes (a lista e a tabela por
 * lançamento): a origem, o tipo, a quantidade e o preço, o valor.
 */

export const ORIGIN_LABEL: Record<ContributionOrigin, string> = { b3: "B3", manual: "Manual", aportar: "Aportar" };

/** O que os itens precisam saber da página: a carteira (em "Todas"), os ativos e os objetivos. */
export type ItemContext = {
  /** Em "Todas", o nome de cada carteira; fora, `null`. */
  portfolioName: ((id: string) => string | null) | null;
  /** O ativo da carteira, pelo id ou pelo símbolo (o substantivo da unidade e o endereço da folha). */
  assetOf: (item: Pick<ContributionItem, "asset_id" | "symbol">) => Asset | null;
  objectiveOf: (id: string | null | undefined) => NamedObjective | null;
};

/** "B3", "Aportar · conferido na B3", "B3 · Manual". */
export function originText(origins: readonly ContributionOrigin[], matched: boolean): string {
  return origins.map((o) => (o === "aportar" && matched ? "Aportar · conferido na B3" : ORIGIN_LABEL[o])).join(" · ");
}

/** O tipo do item como a pessoa lê ("Compra", "Aplicação", "Transferência de Reserva"). */
export function itemKindLabel(item: ContributionItem, context: ItemContext): string {
  if (item.transfer && context.portfolioName) {
    const from = context.portfolioName(item.transfer.from_portfolio_id) ?? "outra carteira";
    const to = context.portfolioName(item.transfer.to_portfolio_id) ?? "outra carteira";
    return `Transferência de ${from} para ${to}`;
  }
  if (item.kind === "transfer") return "Transferência entre carteiras";
  return kindLabel(item.kind, item.unit);
}

/** O preço na moeda do lançamento ("R$ 140,00", "US$ 1.012,50", "EUR 1.250,50"), sempre com a vírgula do português. */
function priceText(value: number, currency: string, money: Money): string {
  if (currency === "BRL") return money.brl(value);
  if (money.hidden) return MASK_BRL.replace("R$", currency === "USD" ? "US$" : currency);
  if (currency === "USD") return formatUSD(value);
  return `${currency} ${value.toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

/** "5 cotas × R$ 140,00 · taxas R$ 0,40", "US$ 1.012,50 · câmbio R$ 5,42", "R$ 5.000,00 aplicados". */
export function itemDetail(item: ContributionItem, money: Money): string {
  if (item.unit === "value") {
    if (item.value === null) return "sem valor";
    const verb = item.kind === "buy" ? " aplicados" : "";
    return `${money.brl(Math.abs(item.value))}${verb}`;
  }
  if (item.unit_price === null) return `${money.quantity(item.quantity, item.unit === "fraction")} · sem preço médio`;
  const noun = nounOf(item.asset_class, item.listed_on_b3, item.treasury);
  const parts = [`${money.quantity(item.quantity, item.unit === "fraction")} ${plural(item.quantity, noun)} × ${priceText(item.unit_price, item.currency, money)}`];
  if (item.currency !== "BRL" && item.fx_rate !== null) parts.push(`câmbio ${money.brl(item.fx_rate)}`);
  if (item.fees > 0) parts.push(`taxas ${priceText(item.fees, item.currency, money)}`);
  return parts.join(" · ");
}

/** O valor à direita, com o sinal do servidor: a compra como está; a retirada e o que sai com "−"; sem preço, um traço. */
export function itemValue(item: Pick<ContributionItem, "value">, money: Money): string {
  if (item.value === null) return "—";
  return item.value < 0 ? signedMoney(money, item.value) : money.brl(item.value);
}
