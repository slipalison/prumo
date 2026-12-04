import type { IncomeMode, NoContribution, ObjectiveKind, Projection } from "../../api/objectivesTypes";
import type {
  EtaPair,
  EtaRange,
  GoalEffect,
  ObjectiveEffect,
  StrategiesResponse,
  StrategyBuy,
  StrategyClassShare,
  StrategyEntry,
  StrategyGap,
  StrategyNotice,
  RequiredNote,
  StrategyParams,
  StrategySensitivityRow,
  YieldMark,
} from "../../api/strategyTypes";
import type { AssetClass, Contribution } from "../../api/types";
import { CLASS_META } from "../../lib/assetClasses";
import { MONTH_SHORT } from "../../lib/dates";
import { formatPercent, formatPoints, joinNames, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { formatDuration, formatMonth, objectiveName } from "../../lib/objectives";

/*
 * Os textos de Planejar › Estratégias, do caminho no Aportar e da linha do
 * histórico (telas-f1.md §§ 0, 2, 3): títulos-conclusão, "O seu número",
 * motivos e marcas. Funções puras, testadas. O verbo é da conta, nunca da
 * pessoa; todo R$ passa pela máscara do olho (`Money`); % e p.p. ficam.
 */

/** A leitura da 2.2: depois de um aporte da premissa, ou no fim do caminho. */
export type GoalMoment = "once" | "path";

/** O rótulo fixo de toda visão de estratégia (telas-f1 § 0; troca o do § 1.4 da proposta). */
export const STUDY_LABEL =
  "Cenário para estudo. Usa o que cada ativo pagou por cota em até 5 anos (os 12 meses ao lado) e as suas premissas; o que pagou pode não se repetir. Não é recomendação.";

/** A classe no nome do caminho: "FIIs" (como a pessoa fala), o resto pelo nome da Carteira. */
export function pathClassName(assetClass: AssetClass): string {
  return assetClass === "br_reits" ? "FIIs" : CLASS_META[assetClass].label;
}

/** `60%`, `33,33%`: a parte de uma classe no sob medida, sem casas à toa. */
export function formatShare(share: number): string {
  return Number.isInteger(share) ? `${share}%` : formatPercent(share, 2);
}

/** O nome fixo do caminho, igual na tela, no Aportar e no histórico (telas-f1 § 0). */
export function pathName(params: StrategyParams): string {
  if (params.kind === "balanced") return "Pela meta da carteira";
  const [only] = params.classes;
  if (params.classes.length === 1 && only) return `Direcionado a ${pathClassName(only.asset_class)}`;
  return `Direcionado: ${params.classes.map(shareLabel).join(" · ")}`;
}

/** `FIIs 60%`: a classe e a parte dela no direcionado. */
function shareLabel(share: StrategyClassShare): string {
  return `${pathClassName(share.asset_class)} ${formatShare(share.share)}`;
}

/** `5,00 p.p.`: a distância da meta com duas casas, como a Carteira. */
export function formatDistance(value: number): string {
  return formatPoints(value, 2);
}

/** O sentido em palavra, nunca seta (teste congelado da Carteira). */
export function verdictWord(effect: Pick<GoalEffect, "verdict">): string {
  if (effect.verdict === "closer") return "aproxima";
  if (effect.verdict === "farther") return "afasta";
  return "não muda";
}

/** `aproxima: 5,00 → 0,00 p.p.` */
export function distanceText(effect: GoalEffect): string {
  return `${verdictWord(effect)}: ${formatDistance(effect.distance_before).replace(" p.p.", "")} → ${formatDistance(effect.distance_after)}`;
}


/**
 * O título de "O mesmo valor em cada caminho": quantos caminhos aproximam a
 * carteira da meta. Sem metas por classe não há distância: o título diz o que
 * as linhas comparam.
 */
export function samePathsTitle(amount: number, paths: ReadonlyArray<{ goal_effect: Pick<GoalEffect, "verdict"> | { verdict: null } }>, money: Money): string {
  const total = paths.length;
  if (paths.every((p) => p.goal_effect.verdict === null)) {
    return `Com ${money.brl(amount)}, o quanto cada um dos ${total} caminhos investe e paga a mais por mês.`;
  }
  const closer = paths.filter((p) => p.goal_effect.verdict === "closer").length;
  return `Com ${money.brl(amount)}, ${closer} dos ${total} caminhos ${plural(closer, ["aproxima", "aproximam"])} a carteira da meta.`;
}

/** `0,42 p.p. · aproxima`: a distância depois com a palavra; sem metas por classe, diz por quê. */
export function samePathDistance(effect: { distance_after: number | null; verdict: GoalEffect["verdict"] | null }): string {
  if (effect.distance_after === null || effect.verdict === null) return "sem metas por classe";
  return `${formatDistance(effect.distance_after)} · ${verdictWord({ verdict: effect.verdict })}`;
}

/** O resumo do cabeçalho: quanto falta e o que os caminhos comparam. */
export function pageSummary(data: StrategiesResponse, money: Money): string {
  const count = data.strategies.length;
  if (data.kind === "monthly_income") {
    if (data.reached) {
      const surplus = data.surplus && data.surplus >= 0.01 ? `, com folga de ${money.brl(data.surplus)}` : "";
      return `Pela média de até 5 anos, a carteira já paga os ${money.brl(data.target)} por mês${surplus}. Os caminhos mostram o efeito de um aporte na meta da carteira e na renda.`;
    }
    const basis = data.income_mode === "floor" ? "no menor mês, pela média de até 5 anos" : "pela média de até 5 anos";
    return `Para ${money.brl(data.target)} por mês faltam ${money.brl(data.missing)} ${basis}: ${count} ${plural(count, ["caminho", "caminhos"])} para estudar.`;
  }
  return `Para ${money.brl(data.target)} faltam ${money.brl(data.missing)}. Os caminhos pedem o mesmo capital e o mesmo aporte, porque a conta depende da rentabilidade suposta, não do ativo; muda o efeito na meta da carteira, a renda e a concentração.`;
}

const closes = (entry: StrategyEntry) => entry.gap === null && entry.capital !== null;

/** Quantos caminhos afastam a carteira da meta no fim do caminho (ou depois de um aporte, sem caminho). */
function fartherCount(entries: readonly StrategyEntry[]): number {
  return entries.filter((e) => (e.goal_effect_path ?? e.goal_effect_once)?.verdict === "farther").length;
}

function range(values: number[], money: Money): string | null {
  if (values.length === 0) return null;
  const low = Math.min(...values);
  const high = Math.max(...values);
  return Math.abs(high - low) < 0.005 ? `é ${money.brl(low)}` : `vai de ${money.brl(low)} a ${money.brl(high)}`;
}

/** O título do quadro "Lado a lado". */
export function boardTitle(data: StrategiesResponse, money: Money): string {
  const total = data.strategies.length;
  const farther = fartherCount(data.strategies);
  const away = data.goal_distance === null ? "" : `${farther} dos ${total} caminhos afastam a carteira da meta`;
  if (data.kind !== "monthly_income") {
    const head = `Com ${money.brl(data.missing)} de capital em qualquer caminho`;
    return away ? `${head}, ${away}.` : `${head}, muda a renda e a concentração de cada um.`;
  }
  const closing = data.strategies.filter(closes);
  const span = range(
    closing.map((e) => e.capital as number),
    money,
  );
  const awayTail = away ? `; ${away}` : "";
  if (!span) return `Nenhum caminho fecha a conta com os ativos de hoje${awayTail}.`;
  const main = `O capital para os ${money.brl(data.target)} ${span}${awayTail}.`;
  if (!data.bases_diverge) return main;
  const twelve = closing.map((e) => e.capital_12m).filter((v): v is number => v !== null);
  const low = twelve.length > 0 ? Math.min(...twelve) : null;
  const high = twelve.length > 0 ? Math.max(...twelve) : null;
  if (low === null || high === null) return main;
  return `${main} Pelos 12 meses, de ${money.brl(low)} a ${money.brl(high)}.`;
}

/** O subtítulo do quadro: o que é igual em todos os caminhos. */
export function boardSubtitle(kind: ObjectiveKind): string {
  return kind === "monthly_income"
    ? "Mesmo objetivo e mesmas premissas em todos; capital à vista; prazo com o aporte de hoje; média de até 5 anos em cima, 12 meses embaixo."
    : "Mesmo objetivo e mesmas premissas em todos; o capital e o aporte são os do resumo; média de até 5 anos em cima, 12 meses embaixo.";
}

/** Por que a linha não fecha, na célula (a linha nunca some). */
export function gapText(gap: StrategyGap): string {
  switch (gap.code) {
    case "no_targets":
      return "sem metas por classe: não há como dividir";
    case "no_yield":
      return "não paga proventos: sem capital para renda";
    case "no_assets":
      return "sem ativo avaliado nesta classe: o aporte não tem onde entrar";
    case "uncovered_months":
      return `não fecha: nada aqui paga em ${joinNames(gap.months.map((m) => MONTH_SHORT[m - 1] ?? String(m)))}`;
    case "not_reached":
      return "não fecha: nem R$ 1 bilhão chega à meta por aqui";
    case "not_this_objective":
      return "não soma a este objetivo";
  }
}

/** Uma data curta do prazo: `14 meses`, `3 anos e 2 meses`, ou o estado. */
export function etaShort(projection: Projection): string {
  switch (projection.state) {
    case "reached":
      return "já chega";
    case "unreachable":
      return "não chega";
    case "beyond":
      return "mais de 100 anos";
    default: {
      const months = projection.months ?? 0;
      return months <= 24 ? `${months} ${plural(months, ["mês", "meses"])}` : formatDuration(months);
    }
  }
}

/** `14 · 12 meses`: o prazo em reais de hoje e em reais da época, lado a lado. */
export function etaPairText(pair: EtaPair): string {
  const { today, nominal } = pair;
  const short = (p: Projection) => p.state === "eta" && (p.months ?? 0) <= 24;
  if (short(today) && short(nominal) && (today.months ?? 0) > 1 && (nominal.months ?? 0) > 1) {
    return `${today.months} · ${nominal.months} meses`;
  }
  return `${etaShort(today)} · ${etaShort(nominal)}`;
}

/**
 * A faixa do prazo em reais de hoje, do otimista ao pessimista: "faixa: 12 a
 * 16 meses", "faixa: 1 ano e 2 meses a não chega".
 */
export function etaRangeText(range: EtaRange): string {
  const high = etaShort(range.optimistic.today);
  const low = etaShort(range.pessimistic.today);
  if (high === low) return `faixa: ${high}`;
  const bothMonths = high.endsWith(" meses") && low.endsWith(" meses");
  return bothMonths ? `faixa: ${high.replace(/ meses$/, "")} a ${low}` : `faixa: ${high} a ${low}`;
}

/** Por que não há aporte que chegue ao prazo num caminho, em frase curta. */
export function requiredReasonText(reason: NoContribution): string {
  switch (reason) {
    case "no_yield":
      return "sem conta: o dinheiro novo deste caminho não rende proventos";
    case "uncovered_month":
      return "sem conta: algum mês do ano fica sem provento";
    case "out_of_reach":
      return "sem conta: passaria de um quatrilhão de reais por mês";
  }
}

/** O aporte para o prazo de um caminho, já escrito: o valor, "sem aporte novo" ou o motivo de não haver conta. */
export function requiredText(amount: number | null, note: RequiredNote | null, money: Money): string {
  if (amount === null) return note?.reason ? requiredReasonText(note.reason) : "sem conta";
  if (amount <= 0) return "sem aporte novo";
  return money.brl(amount);
}

/** A frase do ponto de virada embaixo das barras (2.2) ou `null` quando não se aplica. */
export function turningText(entry: StrategyEntry, effect: GoalEffect | null, money: Money): string | null {
  if (entry.params.kind === "balanced") return "Pela meta da carteira, nenhum real afasta.";
  const [only] = entry.params.classes;
  if (entry.params.classes.length !== 1 || !only) return null;
  const name = pathClassName(only.asset_class);
  if (effect?.turning_point !== null && effect?.turning_point !== undefined && effect.turning_point > 0) {
    return `Os primeiros ${money.brl(effect.turning_point)} em ${name} aproximam a carteira da meta; daí em diante, afastam.`;
  }
  const cls = entry.classes_once.find((c) => c.asset_class === only.asset_class);
  if (cls && cls.percent_before >= cls.target_percent) {
    return `${name} já ${name === "FIIs" || name.endsWith("s") ? "estão" : "está"} acima da meta: afasta desde o primeiro real.`;
  }
  return null;
}

/** Fora de quem fica acima da meta: "fora de FIIs" no direcionado. */
function outsideOf(params: StrategyParams): string {
  if (params.kind === "balanced") return "";
  return `, fora de ${joinNames(params.classes.map((c) => pathClassName(c.asset_class)))}`;
}

/** O aporte de volta à meta, de hoje ao fim do caminho (ou a depois de um aporte). */
export function backText(entry: StrategyEntry, effect: GoalEffect, money: Money, moment: GoalMoment = "path"): string {
  if (effect.needs_selling_after.length > 0) {
    return `Aporte de volta à meta: não volta sem vender, porque ${joinNames(effect.needs_selling_after.map(pathClassName))} tem meta zero e valor.`;
  }
  const when = moment === "path" ? "no fim" : "depois do aporte";
  return `Aporte de volta à meta: ${money.brl(effect.back_to_target_before)} hoje → ${money.brl(effect.back_to_target_after)} ${when}${outsideOf(entry.params)}.`;
}

/** A concentração depois do caminho: a maior fatia de um ativo e o peso dos três maiores pagadores. */
export function concentrationText(entry: StrategyEntry): string | null {
  const parts: string[] = [];
  const largest = entry.largest_asset_after;
  if (largest) {
    const limit = largest.limit_percent === null ? "" : ` (seu limite, ${formatPercent(largest.limit_percent)})`;
    parts.push(`Maior fatia de um ativo depois: ${largest.symbol}, ${formatPercent(largest.percent)}${limit}.`);
  }
  if (entry.top3_income_percent_after !== null) {
    parts.push(`Os 3 maiores pagadores: ${formatPercent(entry.top3_income_percent_after, 0)} da renda.`);
  }
  return parts.length > 0 ? parts.join(" ") : null;
}

/** O título da 2.2: a faixa da distância entre os caminhos, contra a de hoje. */
export function goalTitle(data: StrategiesResponse, moment: GoalMoment, money: Money): string | null {
  if (data.goal_distance === null) return null;
  const effects = data.strategies
    .map((e) => (moment === "path" ? e.goal_effect_path : e.goal_effect_once))
    .filter((e): e is GoalEffect => e !== null);
  if (effects.length === 0) return `Hoje, a distância da meta é ${formatDistance(data.goal_distance)}`;
  const low = Math.min(...effects.map((e) => e.distance_after));
  const high = Math.max(...effects.map((e) => e.distance_after));
  const head = moment === "path" ? "No fim do caminho" : `Depois de um aporte de ${money.brl(data.monthly_contribution)}`;
  return `${head}, a distância da meta vai de ${formatDistance(low).replace(" p.p.", "")} a ${formatDistance(high)} entre os caminhos; hoje é ${formatDistance(data.goal_distance)}`;
}

/** "O seu número" da 2.2: a distância de hoje, de cada R$ 100. */
export function goalYours(distance: number, money: Money): string {
  const share = formatPercent(distance, 2);
  if (money.hidden) return `Hoje, ${share} da carteira teria de mudar de lugar para ficar na meta.`;
  return `Hoje, ${share} da carteira teria de mudar de lugar para ficar na meta: de cada ${money.brl(100)}, ${money.brl(distance)}.`;
}

/** "O seu número" do quadro: o que R$ 100 de capital pagam por mês no balanceado e num direcionado. */
export function boardYours(data: StrategiesResponse, money: Money): string | null {
  const balanced = data.strategies.find((e) => e.params.kind === "balanced" && e.net_yield_percent !== null);
  const chosenId = data.chosen ? data.strategies.find((e) => sameParams(e.params, data.chosen as StrategyParams))?.id : undefined;
  const directed =
    data.strategies.find((e) => e.id === chosenId && e.params.kind === "directed" && e.net_yield_percent !== null) ??
    data.strategies.find((e) => e.params.kind === "directed" && e.net_yield_percent !== null && e.net_yield_percent > 0);
  const first = balanced ?? directed;
  const firstYield = first?.net_yield_percent ?? null;
  if (!first || firstYield === null) return null;
  const head = balanced ? "Pelo caminho da meta da carteira" : pathName(first.params);
  const other = balanced && directed && directed.net_yield_percent !== null ? directed : null;
  const otherName = other ? pathName(other.params).replace("Direcionado", "direcionado") : "";
  if (money.hidden) {
    const tail = other ? `; ${otherName}, ${formatPercent(other.net_yield_percent as number, 2)}` : "";
    return `${head}, o capital rende ${formatPercent(firstYield, 2)} ao ano em proventos${tail}.`;
  }
  const per100 = (yieldPercent: number) => money.brl(yieldPercent / 12);
  const tail = other ? `; ${otherName}, ${per100(other.net_yield_percent as number)}` : "";
  return `${head}, cada ${money.brl(100)} de capital paga ${per100(firstYield)} por mês${tail}.`;
}

/** Dois caminhos são o mesmo: o mesmo tipo, as mesmas classes e as mesmas partes, em qualquer ordem. */
export function sameParams(a: StrategyParams, b: StrategyParams): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === "balanced" || b.kind === "balanced") return true;
  if (a.classes.length !== b.classes.length) return false;
  const shares = new Map(a.classes.map((c) => [c.asset_class, c.share]));
  return b.classes.every((c) => shares.has(c.asset_class) && Math.abs((shares.get(c.asset_class) ?? 0) - c.share) < 0.005);
}

/** A divisão padrão pela proporção das metas das classes escolhidas (iguais, sem meta); a última leva o resto dos centavos. */
export function defaultShares(classes: ReadonlyArray<{ asset_class: AssetClass; target_percent: number }>): StrategyClassShare[] {
  if (classes.length === 0) return [];
  const total = classes.reduce((sum, c) => sum + c.target_percent, 0);
  const raw = classes.map((c) => (total > 0 ? (c.target_percent / total) * 100 : 100 / classes.length));
  const rounded = raw.map((v) => Math.round(v * 100) / 100);
  const rest = Math.round((100 - rounded.slice(0, -1).reduce((s, v) => s + v, 0)) * 100) / 100;
  return classes.map((c, i) => ({ asset_class: c.asset_class, share: i === classes.length - 1 ? rest : (rounded[i] as number) }));
}

/** A soma das partes, em centavos de ponto, para a validação "somam 100%". */
export function sharesTotal(shares: readonly StrategyClassShare[]): number {
  return Math.round(shares.reduce((sum, c) => sum + c.share, 0) * 100) / 100;
}

/**
 * A validação do sob medida, em linha: `null` quando dá para calcular. Uma
 * classe só é 100% sem pergunta.
 */
export function sharesProblem(shares: readonly StrategyClassShare[], context: "board" | "aportar"): string | null {
  if (shares.length === 0) return context === "aportar" ? "Escolha ao menos uma classe para calcular." : "Escolha ao menos duas classes.";
  if (shares.length === 1) return context === "board" ? "Escolha ao menos duas classes: com uma, o caminho já está no quadro." : null;
  const total = sharesTotal(shares);
  if (Math.abs(total - 100) < 0.005) return null;
  const sum = formatShare(total);
  if (context === "aportar") return `As partes somam ${sum}: ajuste para 100%.`;
  const diff = formatPoints(Math.abs(100 - total), Number.isInteger(Math.abs(100 - total)) ? 0 : 2);
  return total < 100 ? `As partes somam ${sum}; faltam ${diff} para 100%.` : `As partes somam ${sum}; passam ${diff} de 100%.`;
}

/** `47% ` (com o espaço) antes de "abaixo da média"; nada sem o número. */
function percentBefore(value: number | null): string {
  return value === null ? "" : `${formatPercent(value, 0)} `;
}

/** A frase de uma marca, com o tamanho escrito. */
export function markText(mark: YieldMark, money: Money): string {
  const value = mark.value ?? null;
  switch (mark.code) {
    case "cut":
      return `Cortou: 12 meses ${percentBefore(value)}abaixo da média dos anos anteriores`;
    case "grew":
      return value === null ? "Cresceu" : `Cresceu +${formatPercent(value, 0)}`;
    case "falling":
      return "Caindo";
    case "rising":
      return "Subindo";
    case "stopped":
      return "Parou de pagar: conta zero";
    case "short_history":
      return value === null || value <= 1 ? "Média de 1 ano: só os 12 meses" : `Média de ${value} anos`;
    case "insufficient_history":
      return "Menos de 1 ano: fora da conta";
    case "outlier_year":
      return "Ano fora do padrão";
    case "sources_disagree":
      return "Fontes não fecham: só os 12 meses";
    case "amortization_excluded":
      return value === null ? "Amortização fora" : `Amortização fora: ${money.brl(value)}`;
    case "history_pending":
      return "Histórico em leitura: usa os 12 meses";
    case "tax_composition_unknown":
      return "JCP não separado: conta 17,5% sobre tudo";
    case "price_drop":
      return "Preço caiu mais de 30% em 12 meses";
    case "payout_above_earnings":
      return "Pagou mais do que lucrou";
    default:
      return "IR da declaração não descontado";
  }
}

/** Marca de atenção (desenho de alerta) ou de informação; a cor nunca vai sozinha, o texto diz. */
export function markTone(mark: YieldMark): "down" | "up" | "alert" | "info" {
  if (mark.code === "cut" || mark.code === "falling" || mark.code === "stopped") return "down";
  if (mark.code === "grew" || mark.code === "rising") return "up";
  if (["outlier_year", "sources_disagree", "price_drop", "payout_above_earnings", "insufficient_history"].includes(mark.code)) return "alert";
  return "info";
}

/** A diferença entre as duas bases de um ativo, em % da média (0 sem média). */
export function baseGap(buy: StrategyBuy): number {
  if (buy.yield_percent === null || buy.yield_12m_percent === null || buy.yield_percent <= 0) return 0;
  return Math.abs(buy.yield_12m_percent - buy.yield_percent) / buy.yield_percent;
}

/** O título da 2.3: quem cortou e quem parou, ou o quanto as bases ficam perto. */
export function yieldsTitle(buys: readonly StrategyBuy[]): string {
  const cut = buys.find((b) => b.marks.some((m) => m.code === "cut"));
  const stopped = buys.find((b) => b.marks.some((m) => m.code === "stopped"));
  const parts: string[] = [];
  if (cut) {
    const value = cut.marks.find((m) => m.code === "cut")?.value;
    parts.push(`${cut.symbol} pagou nos 12 meses ${percentBefore(value || null)}abaixo da média dos anos anteriores`);
  }
  if (stopped) parts.push(`${stopped.symbol} não pagou nada e conta zero`);
  if (parts.length > 0) {
    const text = parts.join("; ");
    return `${text.charAt(0).toUpperCase()}${text.slice(1)}.`;
  }
  const count = buys.length;
  if (count === 0) return "Nenhum caminho põe dinheiro em ativo que paga proventos.";
  const widest = [...buys].sort((a, b) => baseGap(b) - baseGap(a))[0] as StrategyBuy;
  const gap = baseGap(widest);
  const where = `Nos ${count} ${plural(count, ["ativo", "ativos"])}`;
  if (gap <= 0.1) return `${where}, os 12 meses ficam a até 10% da média de até 5 anos.`;
  return `${where}, a maior diferença entre os 12 meses e a média de até 5 anos é de ${formatPercent(gap * 100, 0)}, em ${widest.symbol}.`;
}

/** "O seu número" da 2.3: o ativo de maior diferença entre as bases. */
export function yieldsYours(buys: readonly StrategyBuy[], money: Money): string | null {
  const widest = [...buys].filter((b) => baseGap(b) > 0).sort((a, b) => baseGap(b) - baseGap(a))[0];
  const average = widest?.yield_percent ?? null;
  const recent = widest?.yield_12m_percent ?? null;
  if (!widest || average === null || recent === null) return null;
  if (money.hidden) {
    return `Em ${widest.symbol}, os 12 meses renderam ${formatPercent(recent, 2)} ao ano, contra ${formatPercent(average, 2)} pela média.`;
  }
  return `Em ${widest.symbol}, cada ${money.brl(100)} em cotas pagou ${money.brl(recent)} nos 12 meses, contra ${money.brl(average)} pela média.`;
}

/** `nos caminhos: Pela meta · FIIs`: onde o ativo recebe, em texto curto. */
export function buyPaths(buy: StrategyBuy, entries: readonly StrategyEntry[]): string {
  const names = buy.paths
    .map((id) => entries.find((e) => e.id === id))
    .filter((e): e is StrategyEntry => e !== undefined)
    .map((e) => (e.params.kind === "balanced" ? "Pela meta" : pathName(e.params).replace(/^Direcionado( a|:) /, "")));
  return names.length > 0 ? `nos caminhos: ${names.join(" · ")}` : "";
}

const monthName = (index: number) => MONTH_SHORT[index] ?? "";

/** Quantos meses chegam à meta e qual é o menor (índice 0 a 11). */
export function monthsReaching(months: readonly number[], target: number): { reaching: number; low: number; lowIndex: number } {
  let lowIndex = 0;
  months.forEach((v, i) => {
    if (v < (months[lowIndex] ?? Infinity)) lowIndex = i;
  });
  return { reaching: months.filter((v) => v >= target - 0.005).length, low: months[lowIndex] ?? 0, lowIndex };
}

/** O título do mês a mês: hoje, quantos meses chegam e o menor. */
export function monthsTitle(months: readonly number[], target: number, money: Money): string {
  const { reaching, low, lowIndex } = monthsReaching(months, target);
  return `Hoje, ${reaching} de 12 meses chegam a ${money.brl(target)}; ${monthName(lowIndex)} é o menor, com ${money.brl(low)}.`;
}

/** A linha de cada faixa do mês a mês: o caminho, o capital e os meses que chegam. */
export function monthsPathLine(entry: StrategyEntry, target: number, money: Money): string {
  const name = pathName(entry.params);
  if (!entry.months_after || entry.capital === null) return `${name}: ${entry.gap ? gapText(entry.gap) : "sem conta"}`;
  const { reaching } = monthsReaching(entry.months_after, target);
  return `${name}, com ${money.brl(entry.capital)}: ${reaching} de 12 meses`;
}

/** O título do "No tempo": entre que meses a meta chega, conforme o caminho. */
export function timeTitle(data: StrategiesResponse, basis: "today" | "nominal", money: Money): string {
  const etas = data.strategies
    .map((e) => e.eta?.[basis])
    .filter((p): p is Projection => p?.state === "eta" && p.month !== null)
    .map((p) => p.month as string)
    .sort((a, b) => a.localeCompare(b));
  const pace = `Com ${money.brl(data.monthly_contribution)} por mês`;
  const first = etas[0];
  const last = etas.at(-1);
  if (!first || !last) return `${pace}, nenhum caminho chega à meta nesta conta.`;
  if (first === last) return `${pace}, a meta chega em ${formatMonth(first)} em todos os caminhos que fecham.`;
  return `${pace}, a meta chega entre ${formatMonth(first)} e ${formatMonth(last)}, conforme o caminho.`;
}

/** O título do "E se": o capital nas pontas (renda) ou as datas nas pontas (patrimônio). */
export function sensitivityTitle(rows: readonly StrategySensitivityRow[], kind: ObjectiveKind, money: Money): string | null {
  const ordered = [...rows].sort((a, b) => a.rate_percent - b.rate_percent);
  const first = ordered[0];
  const last = ordered.at(-1);
  if (!first || !last || first === last) return null;
  const rate = (r: StrategySensitivityRow) => formatPercent(r.rate_percent, Number.isInteger(r.rate_percent) ? 0 : 2);
  if (kind === "monthly_income") {
    if (first.capital === null || last.capital === null) return null;
    return `A ${rate(first)} ao ano, a meta pede ${money.brl(first.capital)} de capital; a ${rate(last)}, ${money.brl(last.capital)}.`;
  }
  const dated = ordered.filter((r) => r.eta?.state === "eta" && r.eta.month);
  const early = dated.at(-1)?.eta?.month;
  const late = dated[0]?.eta?.month;
  if (!early || !late) return null;
  return `Entre ${rate(first)} e ${rate(last)} ao ano acima da inflação, a meta chega entre ${formatMonth(early)} e ${formatMonth(late)}.`;
}

/** O aviso de premissa, em frase inteira. */
export function noticeText(notice: StrategyNotice, data: Pick<StrategiesResponse, "missing" | "missing_12m">, money: Money): string {
  switch (notice.code) {
    case "bases_diverge":
      return `As duas bases diferem em mais de 10%: pela média de até 5 anos, faltam ${money.brl(data.missing)}; pelos 12 meses, ${money.brl(data.missing_12m ?? 0)}.`;
    case "stopped": {
      const n = notice.symbols.length;
      return `${n} ${plural(n, ["ativo não pagou", "ativos não pagaram"])} nada em 12 meses e ${plural(n, ["conta", "contam"])} zero: ${joinNames(notice.symbols)}.`;
    }
    case "history_pending": {
      const n = notice.symbols.length;
      return `O histórico de 5 anos de ${n} ${plural(n, ["ativo", "ativos"])} ainda está em leitura; por ora, ${plural(n, ["ele entra", "eles entram"])} pelos 12 meses.`;
    }
    default:
      return "Estimativa de renda indisponível agora: a conta parte de zero.";
  }
}

// ---------- Aportar ----------

/** O título do painel da carteira com o plano: a distância antes e depois, em todo caminho. */
export function planGoalTitle(effect: GoalEffect): string {
  if (effect.distance_after < 0.05) return "Com este aporte, a carteira fica na meta";
  const before = formatDistance(effect.distance_before).replace(" p.p.", "");
  const after = formatDistance(effect.distance_after);
  if (effect.verdict === "closer") return `Este aporte aproxima a carteira da meta: de ${before} para ${after}`;
  if (effect.verdict === "farther") return `Este aporte afasta a carteira da meta: de ${before} para ${after}`;
  return `Este aporte não muda a distância da meta: ${formatDistance(effect.distance_after)}`;
}

type ClassMove = { asset_class: AssetClass; target_percent: number; percent_before: number; percent_after: number };

/** A primeira linha do painel no direcionado: como as classes escolhidas se movem e até onde ainda aproximava. */
export function directedLine(params: StrategyParams, classes: readonly ClassMove[], effect: GoalEffect | null, money: Money): string | null {
  if (params.kind !== "directed") return null;
  const moves = params.classes
    .map((part) => classes.find((c) => c.asset_class === part.asset_class))
    .filter((c): c is ClassMove => c !== undefined)
    .map((c) => {
      const name = pathClassName(c.asset_class);
      const verb = name === "FIIs" || name.endsWith("s") ? "passam" : "passa";
      return `${name} ${verb} de ${formatPercent(c.percent_before)} para ${formatPercent(c.percent_after)} (meta ${formatPercent(c.target_percent)})`;
    });
  if (moves.length === 0) return null;
  const turning =
    effect?.turning_point && effect.turning_point > 0 && effect.verdict === "farther"
      ? ` Os primeiros ${money.brl(effect.turning_point)} ainda aproximavam.`
      : "";
  return `${moves.join("; ")}.${turning}`;
}

/** A segunda linha do painel: o aporte de volta à meta, antes → depois. */
export function backLine(effect: GoalEffect, money: Money): string {
  if (effect.needs_selling_after.length > 0) {
    return `não volta sem vender, porque ${joinNames(effect.needs_selling_after.map(pathClassName))} tem meta zero e valor.`;
  }
  return `${money.brl(effect.back_to_target_before)} → ${money.brl(effect.back_to_target_after)}.`;
}

type NamedObjective = { kind: ObjectiveKind; asset_class: AssetClass | null; income_mode?: IncomeMode | null };

/** Embaixo do "com R$ X" do plano: o caminho e o objetivo do aporte. */
export function planStrategyLine(params: StrategyParams, objective: NamedObjective | null): string {
  return objective ? `${pathName(params)} · para ${objectiveName(objective)}` : pathName(params);
}

/** A linha da folha "Registrar aporte". */
export function registeredLine(params: StrategyParams, objective: NamedObjective | null): string {
  const target = objective ? `objetivo: ${objectiveName(objective)}` : "sem objetivo";
  return `Caminho registrado: ${pathName(params)} · ${target}`;
}

/** Os parâmetros de um aporte gravado (`strategy` do `GET /contributions`). */
export function contributionParams(contribution: Contribution): StrategyParams | null {
  const strategy = contribution.strategy;
  if (strategy?.kind === "balanced") return { kind: "balanced" };
  if (strategy?.kind === "directed" && strategy.classes.length > 0) return { kind: "directed", classes: strategy.classes };
  return null;
}

/** `R$ 250 mil` → `R$ 251,5 mil` no valor; `R$ 390,83` na renda. */
function measurePair(objective: NamedObjective, before: number, after: number, money: Money): string {
  if (objective.kind === "monthly_income") {
    const label = objective.income_mode === "floor" ? "menor mês" : "renda";
    return `${label} ${money.brl(before)} → ${money.brl(after)}`;
  }
  return `${money.compact(before)} → ${money.compact(after)}`;
}

/** A linha do caminho no histórico de aportes (telas-f1 § 3.4). */
export function contributionStrategyLine(contribution: Contribution, objective: NamedObjective | null, money: Money): string {
  const params = contributionParams(contribution);
  if (!params) return "Sem caminho registrado";
  const parts = [pathName(params)];
  if (objective) parts.push(objectiveName(objective));
  const { goal_distance_before: before, goal_distance_after: after, objective_before: ob, objective_after: oa } = contribution.strategy ?? {};
  if (before !== null && before !== undefined && after !== null && after !== undefined) {
    parts.push(`distância ${formatDistance(before).replace(" p.p.", "")} → ${formatDistance(after)}`);
  }
  if (objective && ob !== null && ob !== undefined && oa !== null && oa !== undefined) parts.push(measurePair(objective, ob, oa, money));
  return parts.join(" · ");
}

/** O progresso em % da meta, antes ou depois: o do servidor ou a conta (`medida ÷ meta`), até 100%. */
export function progressOf(effect: ObjectiveEffect, moment: "before" | "after"): number {
  const given = moment === "before" ? effect.percent_before : effect.percent_after;
  if (given !== undefined) return given;
  const value = moment === "before" ? effect.before : effect.after;
  return effect.target > 0 ? Math.min((value / effect.target) * 100, 100) : 0;
}

/** As frases da renda de um objetivo em "Seus objetivos": o menor mês, ou a média com os 12 meses ao lado. */
function incomeEffectLines(effect: ObjectiveEffect, money: Money): string[] {
  const target = money.brl(effect.target);
  if (effect.income_mode === "floor") {
    const month = effect.floor_month ? ` (${monthName(effect.floor_month - 1)})` : "";
    const reaching = (effect.months_reaching_after ?? null) === null ? "" : ` ${effect.months_reaching_after} de 12 meses chegam à meta.`;
    return [`O menor mês vai de ${money.brl(effect.before)} para ${money.brl(effect.after)}${month}; faltam ${money.brl(effect.missing_after)} dos ${target}.${reaching}`];
  }
  const lines = [
    `Pela média de até 5 anos, a renda vai de ${money.brl(effect.before)} para ${money.brl(effect.after)} por mês; faltam ${money.brl(effect.missing_after)} dos ${target}.`,
  ];
  if (effect.before_12m !== null && effect.after_12m !== null) {
    lines.push(`Pelos 12 meses, de ${money.brl(effect.before_12m)} para ${money.brl(effect.after_12m)}.`);
  }
  return lines;
}

/** As frases de um objetivo em "Seus objetivos" (telas-f1 § 3.3), a partir do `objective_effects`. */
export function effectLines(effect: ObjectiveEffect, money: Money): string[] {
  const lines =
    effect.kind === "monthly_income"
      ? incomeEffectLines(effect, money)
      : [
          `Com este aporte, você chega a ${formatPercent(progressOf(effect, "after"), 1)} da meta de ${money.brl(effect.target)} (hoje, ${formatPercent(progressOf(effect, "before"), 1)}).`,
        ];
  const date = dateLine(effect);
  if (date) lines.push(date);
  return lines;
}

/** A data com aportes assim, antes e depois deste aporte, nas duas leituras. */
function dateLine(effect: ObjectiveEffect): string | null {
  const after = effect.projection_after.today;
  const before = effect.projection_before.today;
  if (after.state === "reached") return "Com este aporte, a meta é alcançada.";
  if (after.state !== "eta" || !after.month) return null;
  const without = before.state === "eta" && before.month && before.month !== after.month ? ` (sem este aporte, ${formatMonth(before.month)})` : "";
  const nominal = effect.projection_after.nominal;
  const era = nominal.state === "eta" && nominal.month ? `; em reais da época, ${formatMonth(nominal.month)}` : "";
  return `Com aportes assim, a meta chega em ${formatMonth(after.month)}${without}, em reais de hoje${era}.`;
}
