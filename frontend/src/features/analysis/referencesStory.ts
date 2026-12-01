import type { References, RefValue } from "../../api/ceilingTypes";
import { plural } from "../../lib/format";

/*
 * As frases da página Análise › Referências de preço (docs/design.md, "Pergunta
 * e resposta no topo"): quantos ativos têm referência e quantos têm o teto que
 * a pessoa escolheu. Contagem, nunca juízo de preço: nada de "abaixo do teto,
 * vale comprar" — a referência é pública e o teto é escolha da pessoa.
 */

/** A resposta do cabeçalho: os ativos com referência e os tetos escolhidos. */
export function referencesSummary(references: References): string {
  const items = [...references.stocks, ...references.funds];
  if (items.length === 0) return "Ainda sem ações nem FIIs da B3 na carteira: as referências de preço valem para eles.";
  const chosen = items.filter((item) => item.ceiling !== null).length;
  const assets = `${items.length} ${plural(items.length, ["ativo", "ativos"])} com referência de preço`;
  if (chosen === 0) return `${assets}; nenhum com teto escolhido por você.`;
  if (chosen === items.length) {
    return items.length === 1 ? `${assets}, com o teto escolhido por você.` : `${assets}, todos com o teto escolhido por você.`;
  }
  const without = items.length - chosen;
  return `${assets}: ${chosen} com o teto escolhido por você, ${without} sem teto.`;
}

/**
 * "O seu número" das referências: de quantas referências possíveis, quantas
 * têm valor hoje (ações: Bazin e Graham; FIIs: VP e Rendimento). `undefined`
 * sem ativo.
 */
export function referencesReading(references: References): string | undefined {
  const values: RefValue[] = [
    ...references.stocks.flatMap((item) => [item.bazin, item.graham]),
    ...references.funds.flatMap((item) => [item.nav, item.fund_yield]),
  ];
  if (values.length === 0) return undefined;
  const found = values.filter((value) => value.value !== null).length;
  const assets = references.stocks.length + references.funds.length;
  const head = `Das ${values.length} referências possíveis ${assets === 1 ? "do seu ativo" : `dos seus ${assets} ativos`}`;
  if (found === values.length) return `${head}, todas têm valor hoje.`;
  if (found === 0) return `${head}, nenhuma tem valor hoje; o “—” de cada uma diz o motivo.`;
  const missing = values.length - found;
  return `${head}, ${found} ${plural(found, ["tem", "têm"])} valor hoje; ${plural(missing, ["a que falta diz", "as que faltam dizem"])} o motivo no “—”.`;
}
