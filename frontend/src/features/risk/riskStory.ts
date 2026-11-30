import type { AssetRisk, Risk } from "../../api/riskTypes";
import { formatPercent, formatQuantity } from "../../lib/format";
import { formatCoefficient, formatVolatility, windowLabel } from "./riskFormat";

/*
 * Os títulos-conclusão do Risco (docs/design.md, "Gráficos e números"). Cada
 * um é uma regra pura sobre o dado da tela: fato com número e comparação,
 * nunca conselho (o risco é retrato do passado, não diz o que comprar).
 */

/**
 * Como a volatilidade da carteira se compara à do Ibovespa, pela razão
 * carteira ÷ Ibovespa: "menos da metade do" (< 0,5), "menos que o" (< 0,9),
 * "como o" (até 1,1), "mais que o" (< 2) e "N vezes o" daí para cima.
 */
export function volatilityRelation(portfolio: number, index: number): string | null {
  if (!Number.isFinite(portfolio) || !Number.isFinite(index) || index <= 0) return null;
  const ratio = portfolio / index;
  if (ratio < 0.5) return "menos da metade do";
  if (ratio < 0.9) return "menos que o";
  if (ratio <= 1.1) return "como o";
  if (ratio < 2) return "mais que o";
  return `${formatQuantity(Math.round(ratio * 10) / 10, true)} vezes o`;
}

/** "A carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%)"; sem a carteira, `null`. */
function volatilitySentence(risk: Risk): string | null {
  const own = risk.portfolio?.volatility_percent;
  if (own == null) return null;
  const sentence = `a carteira oscilou ${formatVolatility(own)}`;
  const index = risk.benchmark;
  const vol = index?.volatility_percent;
  if (!index || vol == null) return sentence;
  const relation = volatilityRelation(own, vol);
  return relation ? `${sentence}, ${relation} ${index.label} (${formatPercent(vol, 1)})` : sentence;
}

/**
 * O título do risco × retorno: quanto a carteira oscilou contra o Ibovespa
 * ("A carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%)").
 * Sem a volatilidade da carteira (histórico curto), só o que o gráfico é.
 */
export function riskReturnTitle(risk: Risk): string {
  const sentence = volatilitySentence(risk);
  if (sentence === null) return `Risco × retorno em ${windowLabel(risk.window)}`;
  return sentence.charAt(0).toUpperCase() + sentence.slice(1);
}

/**
 * A resposta da tela, no resumo do cabeçalho: a oscilação contra o Ibovespa e
 * a maior queda ("Em 12 meses, a carteira oscilou 8,4% ao ano, menos da
 * metade do Ibovespa (17,9%); a maior queda foi de 6,85%, já recuperada.").
 * Sem a volatilidade da carteira, nada: a faixa diz o que falta.
 */
export function riskAnswer(risk: Risk): string | null {
  const sentence = volatilitySentence(risk);
  if (sentence === null) return null;
  const drawdown = risk.portfolio?.drawdown;
  let fall = "";
  if (drawdown) {
    const depth = formatPercent(Math.abs(drawdown.depth_percent), 2);
    fall = `; a maior queda foi de ${depth}, ${drawdown.recovered ? "já recuperada" : "ainda não recuperada"}`;
  } else if (risk.portfolio?.return_percent != null) {
    fall = "; não houve queda na janela";
  }
  return `Em ${windowLabel(risk.window)}, ${sentence}${fall}.`;
}

/**
 * Os ativos pela parte do risco, da maior para a menor (a pergunta da tela é
 * risco, não peso); no empate, e para quem não entra na conta (no fim), pelo
 * peso.
 */
export function byRiskShare(assets: readonly AssetRisk[]): AssetRisk[] {
  const share = (a: AssetRisk) => a.risk_share_percent ?? Number.NEGATIVE_INFINITY;
  return [...assets].sort((a, b) => {
    if (share(a) !== share(b)) return share(b) > share(a) ? 1 : -1;
    return b.weight_percent - a.weight_percent;
  });
}

/** Os ativos pelo peso, do maior para o menor (a ordem da Carteira); no empate, pelo nome. */
export function byWeight(assets: readonly AssetRisk[]): AssetRisk[] {
  return [...assets].sort((a, b) => b.weight_percent - a.weight_percent || a.label.localeCompare(b.label, "pt-BR"));
}

/** Os `count` ativos com a maior parte do risco da carteira de hoje (só os que entram na conta). */
export function topShares(assets: readonly AssetRisk[], count: number): AssetRisk[] {
  return byRiskShare(assets)
    .filter((a) => a.risk_share_percent !== null)
    .slice(0, count);
}

/**
 * O título das maiores partes do risco: o ativo que mais pesa no risco e o
 * peso dele na carteira ("BTC responde por 11,1% do risco com 3,0% do peso").
 * Sem parte do risco calculada, só o que o painel é.
 */
export function sharesTitle(top: readonly AssetRisk[]): string {
  const [first] = top;
  if (first?.risk_share_percent == null) return "As maiores partes do risco";
  return `${first.label} responde por ${formatPercent(first.risk_share_percent, 1)} do risco com ${formatPercent(
    first.weight_percent,
    1,
  )} do peso`;
}

/**
 * Os `count` pares com a maior correlação da matriz, fora a diagonal, do maior
 * para o menor (no empate, na ordem da matriz). Par sem número (poucos pregões
 * em comum) não entra. É a mesma conta dos pares do servidor, com mais pares:
 * o painel ao lado do gráfico tem lugar para eles.
 */
export function strongestPairs(
  ids: readonly string[],
  values: ReadonlyArray<ReadonlyArray<number | null>>,
  count: number,
): Array<{ a: string; b: string; value: number }> {
  const pairs: Array<{ a: string; b: string; value: number }> = [];
  for (let i = 0; i < ids.length; i += 1) {
    for (let j = i + 1; j < ids.length; j += 1) {
      const value = values[i]?.[j];
      const a = ids[i];
      const b = ids[j];
      if (value != null && a !== undefined && b !== undefined) pairs.push({ a, b, value });
    }
  }
  // `sort` é estável: no empate, fica a ordem da matriz.
  return pairs.sort((x, y) => y.value - x.value).slice(0, count);
}

/**
 * O título dos pares: o par que mais anda junto e o número dele ("BTC e ETH
 * são o par que mais anda junto (0,81)"). Abaixo de 0,2 a correlação é "quase
 * sem relação" (riskFormat), e o título diz isso em vez de chamar de par.
 */
export function pairsTitle(pair: { a: string; b: string; value: number } | null): string {
  if (!pair) return "Os pares que mais andam juntos";
  if (pair.value < 0.2) return `Nenhum par anda junto: o maior valor é ${formatCoefficient(pair.value)}`;
  return `${pair.a} e ${pair.b} são o par que mais anda junto (${formatCoefficient(pair.value)})`;
}
