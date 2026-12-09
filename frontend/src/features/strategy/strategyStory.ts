import type { IncomeMode, NoContribution, Objective, ObjectiveKind, Projection } from "../../api/objectivesTypes";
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
import { paysIncome } from "../../api/basketTypes";
import { paramsOf } from "../../api/strategyTypes";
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

/** O nome da cesta, igual em toda tela (telas-f2-h § 0). */
export const BASKET_NAME = "Cesta pelos seus critérios";

/** O nome fixo do caminho, igual na tela, no Aportar e no histórico (telas-f1 § 0). */
export function pathName(params: StrategyParams): string {
  if (params.kind === "balanced") return "Pela meta da carteira";
  if (params.kind === "basket") return BASKET_NAME;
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

/** O limite do veredito: abaixo disto, em p.p., a distância "não muda" (proposta § 4.4). */
const UNCHANGED_LIMIT = "0,05 p.p.";

type Distances = Pick<GoalEffect, "distance_before" | "distance_after" | "verdict">;

/**
 * Para que lado a distância andou. No "não muda" (|ΔD| < 0,05 p.p.) a conta
 * ainda tem lado, e a tela o diz: `flat` só quando as duas casas são iguais.
 */
export function leanOf(effect: Distances): "closer" | "farther" | "flat" {
  if (effect.verdict !== "unchanged") return effect.verdict;
  const steps = Math.round((effect.distance_after - effect.distance_before) * 100);
  if (steps > 0) return "farther";
  return steps < 0 ? "closer" : "flat";
}

/** `afasta 0,02 p.p.`: o lado e o tamanho de um "não muda"; `null` quando não mexe ou o veredito já diz. */
export function slightText(effect: Distances): string | null {
  const lean = leanOf(effect);
  if (effect.verdict !== "unchanged" || lean === "flat") return null;
  const step = formatDistance(Math.abs(effect.distance_after - effect.distance_before));
  return `${lean === "farther" ? "afasta" : "aproxima"} ${step}`;
}

/** O espaço que não quebra: a conta "7,80 → 59,80 p.p." fica inteira numa linha. */
const NBSP = "\u00a0";

/**
 * `aproxima: 5,00 → 0,00 p.p.`; no "não muda", o lado ao fim: `não muda:
 * 32,98 → 33,00 p.p. (afasta 0,02 p.p.)`. Dentro da conta, o espaço não
 * quebra: a quebra cai depois de "aproxima:", nunca antes de "0,00 p.p."
 * (E-I10 da revisão do design-engineer).
 */
export function distanceText(effect: GoalEffect): string {
  const slight = slightText(effect);
  const tail = slight ? ` (${slight.replace(" p.p.", `${NBSP}p.p.`)})` : "";
  const before = formatDistance(effect.distance_before).replace(" p.p.", "");
  const after = formatDistance(effect.distance_after).replace(" p.p.", `${NBSP}p.p.`);
  return `${verdictWord(effect)}: ${before}${NBSP}→${NBSP}${after}${tail}`;
}

/** Quantos caminhos aproximam, afastam ou mexem menos que o limite (e para que lado). */
type Tally = { closer: number; farther: number; slightCloser: number; slightFarther: number; flat: number };

function tally(effects: ReadonlyArray<Distances>): Tally {
  const out: Tally = { closer: 0, farther: 0, slightCloser: 0, slightFarther: 0, flat: 0 };
  for (const e of effects) {
    const lean = leanOf(e);
    if (e.verdict === "closer") out.closer += 1;
    else if (e.verdict === "farther") out.farther += 1;
    else if (lean === "closer") out.slightCloser += 1;
    else if (lean === "farther") out.slightFarther += 1;
    else out.flat += 1;
  }
  return out;
}

/** "2 afastam e 1 aproxima menos de 0,05 p.p.; 1 não mexe na distância": os que o veredito chama de "não muda". */
function slightPhrase(t: Tally): string | null {
  const moving: string[] = [];
  if (t.slightFarther > 0) moving.push(`${t.slightFarther} ${plural(t.slightFarther, ["afasta", "afastam"])}`);
  if (t.slightCloser > 0) moving.push(`${t.slightCloser} ${plural(t.slightCloser, ["aproxima", "aproximam"])}`);
  const parts: string[] = [];
  if (moving.length > 0) parts.push(`${moving.join(" e ")} menos de ${UNCHANGED_LIMIT}`);
  if (t.flat > 0) parts.push(`${t.flat} não ${plural(t.flat, ["mexe", "mexem"])} na distância`);
  return parts.length > 0 ? parts.join("; ") : null;
}

type SameEffect = { distance_before?: number | null; distance_after?: number | null; verdict: GoalEffect["verdict"] | null };

/** A distância antes e depois de um efeito com veredito (sem metas por classe, nenhuma). */
function measuredOf(effect: SameEffect): Distances[] {
  if (effect.verdict === null) return [];
  const after = effect.distance_after ?? effect.distance_before ?? 0;
  return [{ distance_before: effect.distance_before ?? after, distance_after: after, verdict: effect.verdict }];
}

/**
 * O título de "O mesmo valor em cada caminho": quantos caminhos aproximam a
 * carteira da meta. Sem metas por classe não há distância: o título diz o que
 * as linhas comparam.
 */
export function samePathsTitle(amount: number, paths: ReadonlyArray<{ goal_effect: SameEffect }>, money: Money): string {
  const total = paths.length;
  if (paths.every((p) => p.goal_effect.verdict === null)) {
    return `Com ${money.brl(amount)}, o quanto cada um dos ${total} caminhos investe e paga a mais por mês.`;
  }
  const t = tally(paths.map((p) => p.goal_effect).flatMap(measuredOf));
  const parts = [`Com ${money.brl(amount)}, ${t.closer} dos ${total} caminhos ${plural(t.closer, ["aproxima", "aproximam"])} a carteira da meta`];
  if (t.farther > 0) parts.push(`${t.farther} ${plural(t.farther, ["afasta", "afastam"])}`);
  const slight = slightPhrase(t);
  if (slight) parts.push(slight);
  const text = parts.join("; ");
  // "… menos de 0,05 p.p." já termina em ponto.
  return text.endsWith(".") ? text : `${text}.`;
}

/** `0,42 p.p. · aproxima`: a distância depois com a palavra (no "não muda", o lado); sem metas por classe, diz por quê. */
export function samePathDistance(effect: SameEffect): string {
  const [measured] = measuredOf(effect);
  if (effect.distance_after === null || effect.distance_after === undefined || !measured) return "sem metas por classe";
  const slight = slightText(measured);
  const tail = slight ? ` (${slight})` : "";
  return `${formatDistance(effect.distance_after)} · ${verdictWord(measured)}${tail}`;
}

/** `, com folga de R$ 600,00`, ou nada sem folga. */
function surplusTail(data: Pick<StrategiesResponse, "surplus">, money: Money): string {
  return data.surplus && data.surplus >= 0.01 ? `, com folga de ${money.brl(data.surplus)}` : "";
}

/** "por mês", ou "no menor mês" na meta todo mês. */
function perMonth(data: Pick<StrategiesResponse, "income_mode">): string {
  return data.income_mode === "floor" ? "no menor mês" : "por mês";
}

/**
 * O que o recebido nos 12 meses fechados diz da meta de renda (decisão do
 * dono, 2026-12-04: o objetivo conta pelo recebido; a estimativa é previsão):
 * quanto falta, ou que o recebido já passou dela.
 */
export function receivedClause(data: Pick<StrategiesResponse, "target" | "received" | "income_mode">, money: Money): string {
  const received = data.received ?? 0;
  const per = perMonth(data);
  if (received >= data.target) return `o recebido nos 12 meses fechados (${money.brl(received)} ${per}) já passou da meta`;
  return `pelo recebido nos 12 meses fechados faltam ${money.brl(data.target - received)} ${per}`;
}

/** `; o recebido passa da meta em mai/2027 só com os ativos de hoje`, ou nada sem mês. */
function receivedEtaTail(data: Pick<StrategiesResponse, "received_eta">): string {
  const month = data.received_eta?.month ?? data.received_eta?.month_12m;
  if (!month) return "";
  const basis = data.received_eta?.month ? "" : " (se repetir os 12 meses)";
  return `; o recebido passa da meta em ${formatMonth(month)} só com os ativos de hoje, sem aporte${basis}`;
}

/** "pelo recebido nos 12 meses fechados faltam R$ 98,00" (sem o "por mês": a meta, antes, já diz). */
function receivedShort(data: Pick<StrategiesResponse, "target" | "received" | "income_mode">, money: Money): string {
  const received = data.received ?? 0;
  if (received >= data.target) return `o recebido nos 12 meses fechados (${money.brl(received)}) já passou da meta`;
  return `pelo recebido nos 12 meses fechados faltam ${money.brl(data.target - received)}`;
}

/** A previsão cobre a meta: o que falta pelo recebido e quando ele chega, sem dizer que a meta chegou (§ 3.6). */
function reachedSummary(data: StrategiesResponse, money: Money): string {
  const eta = data.reached_received ? "" : receivedEtaTail(data);
  return `Para ${money.brl(data.target)} ${perMonth(data)}, ${receivedShort(data, money)}. A previsão dos ativos de hoje já cobre a meta, então nenhum caminho precisa de capital a mais${eta}.`;
}

/**
 * O resumo do cabeçalho (I12 da revisão do designer): uma frase com a meta e
 * quanto falta (na renda, pelo recebido); os números de cada caminho ficam
 * na faixa de Valor e Tempo, logo abaixo, e não num parágrafo de quatro
 * números.
 */
export function pageSummary(data: StrategiesResponse, money: Money): string {
  if (data.kind === "monthly_income") {
    if (data.reached) return reachedSummary(data, money);
    return `Para ${money.brl(data.target)} ${perMonth(data)}, ${receivedShort(data, money)}. Abaixo, quanto cada caminho pede e quando chega.`;
  }
  if (data.reached) {
    return `O valor de hoje já passou dos ${money.brl(data.target)}${surplusTail(data, money)}. Os caminhos mostram o efeito de um aporte na meta da carteira, na renda e na concentração.`;
  }
  if (data.kind === "class_value") {
    const name = data.asset_class ? pathClassName(data.asset_class) : "na classe";
    return `Para ${money.brl(data.target)} em ${name} faltam ${money.brl(data.missing)}. Só o que entra em ${name} soma: cada caminho pede um capital, e os que não põem nada lá ficam fora da conta.`;
  }
  return `Para ${money.brl(data.target)} faltam ${money.brl(data.missing)}.`;
}

const closes = (entry: StrategyEntry) => entry.gap === null && entry.capital !== null;

/**
 * "2 dos 6 caminhos afastam a carteira da meta (2 por menos de 0,05 p.p.)":
 * no fim do caminho, ou depois de um aporte quando não há caminho. Os que
 * mexem menos que o limite também contam, com o tamanho dito.
 */
function awayPhrase(entries: readonly StrategyEntry[]): string {
  const effects = entries.map((e) => e.goal_effect_path ?? e.goal_effect_once).filter((e): e is GoalEffect => e !== null);
  const t = tally(effects);
  const away = t.farther + t.slightFarther;
  const slight = t.slightFarther > 0 ? ` (${t.slightFarther} por menos de ${UNCHANGED_LIMIT})` : "";
  return `${away} dos ${entries.length} caminhos ${plural(away, ["afasta", "afastam"])} a carteira da meta${slight}`;
}

function range(values: number[], money: Money): string | null {
  if (values.length === 0) return null;
  const low = Math.min(...values);
  const high = Math.max(...values);
  return Math.abs(high - low) < 0.005 ? `é ${money.brl(low)}` : `vai de ${money.brl(low)} a ${money.brl(high)}`;
}

/** "de R$ 29,8 mil a R$ 136,1 mil" (ou "R$ 13,6 mil", quando todos pedem o mesmo): o dinheiro curto do título. */
function moneySpan(values: number[], money: Money): string | null {
  if (values.length === 0) return null;
  const low = Math.min(...values);
  const high = Math.max(...values);
  return Math.abs(high - low) < 0.005 ? money.compact(low) : `de ${money.compact(low)} a ${money.compact(high)}`;
}

/** "entre 3 anos e 3 meses e 10 anos e 11 meses" (ou "em 5 meses", quando todos chegam no mesmo mês). */
function timeSpan(months: number[]): string | null {
  if (months.length === 0) return null;
  const low = Math.min(...months);
  const high = Math.max(...months);
  return low === high ? `em ${durationShort(low)}` : `entre ${durationShort(low)} e ${durationShort(high)}`;
}

/** "8 meses", "2 anos e 9 meses" (a mesma duração da faixa de Valor e Tempo). */
function durationShort(months: number): string {
  return months <= 24 ? `${months} ${plural(months, ["mês", "meses"])}` : formatDuration(months);
}

/** O Tempo de cada caminho que fecha: pelo recebido na renda, pela previsão no valor (o da faixa). */
function closingMonths(data: StrategiesResponse): number[] {
  const income = data.kind === "monthly_income";
  return data.strategies
    .filter(closes)
    .map((e) => (income ? e.headline?.received?.months : e.headline?.time?.today.months))
    .filter((m): m is number => m !== undefined && m !== null && m > 0);
}

/**
 * O título do quadro "Lado a lado" (I12 da revisão do designer): fala de
 * Valor e Tempo. Na renda e na classe, quanto os caminhos pedem e quando
 * chegam aportando o de hoje; no patrimônio, onde os dois são iguais em todo
 * caminho, o que muda: a renda no fim. Depois, quantos afastam a carteira da
 * meta.
 */
export function boardTitle(data: StrategiesResponse, money: Money): string {
  const away = data.goal_distance === null ? "" : awayPhrase(data.strategies);
  const awayTail = away ? `; ${away}` : "";
  if (data.kind === "monthly_income" && data.reached) return reachedBoardTitle(data, awayTail, money);
  if (data.kind === "net_worth") return worthBoardTitle(data, awayTail, money);
  const span = moneySpan(
    data.strategies.filter(closes).map((e) => e.capital as number),
    money,
  );
  const name = data.asset_class ? pathClassName(data.asset_class) : "a classe";
  if (!span) return data.kind === "class_value" ? `Nenhum caminho leva ${name} à meta${awayTail}.` : `Nenhum caminho fecha a conta com os ativos de hoje${awayTail}.`;
  const lead = data.kind === "class_value" ? `Os caminhos que somam a ${name} pedem ${span}` : `Os caminhos pedem ${span}`;
  const when = timeSpan(closingMonths(data));
  const arrives = data.kind === "monthly_income" ? "o recebido chega à meta" : `${name} chega à meta`;
  const time = when ? `; aportando ${money.brl(data.monthly_contribution)} por mês, ${arrives} ${when}` : "";
  return `${lead}${time}${awayTail}.`;
}

/** Patrimônio: o mesmo valor e o mesmo tempo em todo caminho; muda a renda no fim. */
function worthBoardTitle(data: StrategiesResponse, awayTail: string, money: Money): string {
  const incomes = data.strategies.filter(closes).map((e) => e.income_after).filter((v): v is number => v !== null);
  const low = incomes.length > 0 ? Math.min(...incomes) : null;
  const high = incomes.length > 0 ? Math.max(...incomes) : null;
  if (low === null || high === null || Math.abs(high - low) < 0.005) {
    return `Com o mesmo valor e o mesmo tempo, muda a concentração de cada caminho${awayTail}.`;
  }
  return `Com o mesmo valor e o mesmo tempo, muda a renda no fim: de ${money.brl(low)} a ${money.brl(high)} por mês${awayTail}.`;
}

/** O título do quadro com a previsão acima da meta: nenhum capital a mais, e quando o recebido chega. */
function reachedBoardTitle(data: StrategiesResponse, awayTail: string, money: Money): string {
  // O recebido que já passou da meta não "chega": a frase diz que passou.
  const when = data.reached_received ? null : timeSpan(closingMonths(data));
  const received = when ? `, e o recebido chega à meta ${when}` : `, e ${receivedClause(data, money)}`;
  return `Nenhum caminho precisa de capital a mais: a previsão dos ativos de hoje já cobre a meta${received}${awayTail}.`;
}

/** O subtítulo do quadro: o que é igual em todos os caminhos, com o aporte de hoje (saiu do cabeçalho da coluna do prazo). */
export function boardSubtitle(data: Pick<StrategiesResponse, "kind" | "monthly_contribution">, money: Money): string {
  const contribution = `aporte de hoje: ${money.brl(data.monthly_contribution)} por mês`;
  return data.kind === "monthly_income"
    ? `Mesmo objetivo e mesmas premissas em todos; capital à vista; ${contribution}; média de até 5 anos em cima, 12 meses embaixo.`
    : `Mesmo objetivo e mesmas premissas em todos; ${contribution}; média de até 5 anos em cima, 12 meses embaixo.`;
}

/** Por que a linha não fecha, na célula (a linha nunca some). */
export function gapText(gap: StrategyGap): string {
  switch (gap.code) {
    case "no_targets":
      return "sem metas por classe: não há como dividir";
    case "no_yield":
      return "não paga proventos: sem capital para renda";
    case "class_excluded":
      return "a classe não paga proventos";
    case "no_assets":
      return "sem ativo avaliado nesta classe: o aporte não tem onde entrar";
    case "uncovered_months":
      return `não fecha: nada aqui paga em ${joinNames(gap.months.map((m) => MONTH_SHORT[m - 1] ?? String(m)))}`;
    case "not_reached":
      return "não fecha: nem R$ 1 bilhão chega à meta por aqui";
    case "not_this_objective":
      return "não soma a este objetivo";
    case "no_members":
      return "sem membros: nenhum ativo passa nas regras da cesta";
  }
}

/**
 * Uma data curta do prazo: `14 meses`, `3 anos e 2 meses`, ou o estado. Na
 * meta já coberta, "parte acima": a conta começa acima da meta (na renda, pela
 * previsão; o objetivo espera o recebido, decisão do dono de 2026-12-04).
 */
export function etaShort(projection: Projection): string {
  switch (projection.state) {
    case "reached":
      return "parte acima";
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

/**
 * As duas partes do prazo, em reais de hoje e em reais da época: `["14",
 * "12 meses"]` quando as duas são meses, senão cada uma inteira. A tela
 * põe cada parte num `span` que não quebra (a quebra cai no "·").
 */
export function etaParts(pair: EtaPair): [string, string] {
  const { today, nominal } = pair;
  const short = (p: Projection) => p.state === "eta" && (p.months ?? 0) <= 24;
  if (short(today) && short(nominal) && (today.months ?? 0) > 1 && (nominal.months ?? 0) > 1) {
    return [String(today.months), `${nominal.months} meses`];
  }
  return [etaShort(today), etaShort(nominal)];
}

/** `14 · 12 meses`: o prazo em reais de hoje e em reais da época, lado a lado. */
export function etaPairText(pair: EtaPair): string {
  return etaParts(pair).join(" · ");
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

/** A classe única de um direcionado já está na meta ou acima: cada real ali afasta (P2 do § 4.4). */
export function startsAbove(entry: Pick<StrategyEntry, "params" | "classes_once">): boolean {
  if (entry.params.kind !== "directed" || entry.params.classes.length !== 1) return false;
  const only = entry.params.classes[0]?.asset_class;
  const cls = entry.classes_once.find((c) => c.asset_class === only);
  return !!cls && cls.target_percent > 0 && cls.percent_before >= cls.target_percent;
}

const isPlural = (name: string) => name === "FIIs" || name.endsWith("s");

/**
 * A frase do ponto de virada embaixo das barras (2.2) ou `null` quando não se
 * aplica. `amount` é o valor que o efeito mede (o aporte da premissa ou o
 * capital): com ele, o "não muda" de quem já está acima diz que cada real
 * afasta, mas o valor move menos de 0,05 p.p.
 */
export function turningText(entry: StrategyEntry, effect: GoalEffect | null, money: Money, amount: number | null = null): string | null {
  if (entry.params.kind === "balanced") return "Pela meta da carteira, nenhum real afasta.";
  const [only] = entry.params.classes;
  if (entry.params.classes.length !== 1 || !only) return null;
  const name = pathClassName(only.asset_class);
  if (effect?.turning_point !== null && effect?.turning_point !== undefined && effect.turning_point > 0) {
    return `Os primeiros ${money.brl(effect.turning_point)} em ${name} aproximam a carteira da meta; daí em diante, afastam.`;
  }
  if (!startsAbove(entry)) return null;
  const head = `${name} já ${isPlural(name) ? "estão" : "está"} acima da meta`;
  if (effect?.verdict !== "unchanged") return `${head}: afasta desde o primeiro real.`;
  const value = amount === null ? "este valor" : money.brl(amount);
  const moves = `${formatDistance(effect.distance_before).replace(" p.p.", "")} → ${formatDistance(effect.distance_after)}`;
  return `${head}: cada real aqui afasta, mas ${value} move a distância menos de ${UNCHANGED_LIMIT} (${moves}).`;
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

/**
 * As classes que não pagam proventos neste objetivo de renda: as do
 * direcionado a uma classe que o servidor diz `class_excluded` (Renda Fixa sem
 * renda por cota, cripto). O chip do direcionado avisa (I13 da revisão do
 * designer); fora da renda, nenhuma.
 */
export function notPayingClasses(entries: ReadonlyArray<Pick<StrategyEntry, "params" | "gap">> | undefined): AssetClass[] {
  return (entries ?? []).flatMap((e) => {
    const [only] = e.params.kind === "directed" ? e.params.classes : [];
    return only && e.params.kind === "directed" && e.params.classes.length === 1 && e.gap?.code === "class_excluded" ? [only.asset_class] : [];
  });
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
      return "Paga há menos de 1 ano: conta os 12 meses";
    case "never_paid":
      return "Não pagou proventos: conta zero";
    case "outlier_year":
      return "Ano fora do padrão";
    case "sources_disagree":
      return "Fontes não fecham: só os 12 meses";
    case "amortization_excluded":
      return value === null ? "Amortização fora" : `Amortização fora: ${money.brl(value)}`;
    case "history_pending":
      return "Histórico em leitura: usa os 12 meses";
    case "no_source_history":
      return "Sem histórico de proventos na fonte";
    case "tax_composition_unknown":
      return "JCP não separado: conta 17,5% sobre tudo";
    case "etf_tax_by_duration":
      return "ETF de renda fixa: IR de 15% a 25% pelo prazo; conta 25%";
    default:
      return "IR da declaração não descontado";
  }
}

/** Marca de atenção (desenho de alerta) ou de informação; a cor nunca vai sozinha, o texto diz. */
export function markTone(mark: YieldMark): "down" | "up" | "alert" | "info" {
  if (["cut", "falling", "stopped", "never_paid"].includes(mark.code)) return "down";
  if (mark.code === "grew" || mark.code === "rising") return "up";
  if (["outlier_year", "sources_disagree", "insufficient_history"].includes(mark.code)) return "alert";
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
  const never = buys.find((b) => b.marks.some((m) => m.code === "never_paid"));
  const parts: string[] = [];
  if (cut) {
    const value = cut.marks.find((m) => m.code === "cut")?.value;
    parts.push(`${cut.symbol} pagou nos 12 meses ${percentBefore(value || null)}abaixo da média dos anos anteriores`);
  }
  if (stopped) parts.push(`${stopped.symbol} não pagou nada e conta zero`);
  if (never) parts.push(`${never.symbol} não pagou proventos no histórico e conta zero`);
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

/**
 * Objetivo de renda: o ativo que não paga provento fica fora dos caminhos
 * (decisão do dono 3), e a tabela "De onde vem o rendimento" o agrupa à parte.
 * Vale o `payer` do servidor (só `pays` e `young` pagam); sem ele (servidor de
 * antes), as marcas de parou e nunca pagou, ou nenhum caminho o comprar sem
 * ser o novo que já paga.
 */
export function notPayingBuy(buy: Pick<StrategyBuy, "marks" | "paths" | "payer">): boolean {
  if (buy.payer !== null) return !paysIncome(buy.payer);
  const marked = buy.marks.some((m) => m.code === "stopped" || m.code === "never_paid");
  const young = buy.marks.some((m) => m.code === "insufficient_history");
  return marked || (buy.paths.length === 0 && !young);
}

/** A linha do grupo de quem não paga: "Não pagam proventos, fora dos caminhos de renda: 2 (XPTO3 e ACUM11)". */
export function notPayingLine(buys: readonly Pick<StrategyBuy, "symbol">[]): string {
  const n = buys.length;
  return `${plural(n, ["Não paga", "Não pagam"])} proventos, fora dos caminhos deste objetivo de renda: ${n} (${joinNames(buys.map((b) => b.symbol))})`;
}

/** O nome curto de um caminho por classes: `FIIs`, `FIIs 60% · Ações Nacionais 40%`, `Cesta`. */
function shortPathName(params: StrategyParams): string {
  return params.kind === "basket" ? "Cesta" : pathName(params).replace(/^Direcionado( a|:) /, "");
}

/** `nos caminhos: Pela meta · FIIs`: onde o ativo recebe, em texto curto. */
export function buyPaths(buy: StrategyBuy, entries: readonly StrategyEntry[]): string {
  const names = buy.paths
    .map((id) => entries.find((e) => e.id === id))
    .filter((e): e is StrategyEntry => e !== undefined)
    .map((e) => (e.params.kind === "balanced" ? "Pela meta" : shortPathName(e.params)));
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

/**
 * Os caminhos sem faixa no mês a mês, em frases: os que não precisam de
 * capital (a previsão já cobre a meta) e os que não fecham a conta, cada um com
 * o motivo. Vazio quando todos têm faixa.
 */
export function monthsLeftText(data: StrategiesResponse, money: Money): string[] {
  const left = data.strategies.filter((e) => !e.months_after);
  const there = left.filter((e) => e.gap === null && e.capital === 0);
  const broken = left.filter((e) => !there.includes(e));
  const out: string[] = [];
  if (there.length > 0) out.push(monthsThereText(data, there, money));
  if (broken.length > 0) out.push(`Sem faixa, porque não fecham a conta: ${broken.map((e) => monthsPathLine(e, data.target, money)).join("; ")}.`);
  return out;
}

/** A previsão já cobre a meta: nenhum caminho precisa de capital; na média sem todo mês chegar, o capital do todo mês. */
function monthsThereText(data: StrategiesResponse, there: readonly StrategyEntry[], money: Money): string {
  const months = data.months_today ?? [];
  const all = there.length === data.strategies.length ? "nenhum caminho" : `${there.length} ${plural(there.length, ["caminho não", "caminhos não"])}`;
  const need = all === "nenhum caminho" ? "precisa" : plural(there.length, ["precisa", "precisam"]);
  if (monthsReaching(months, data.target).reaching === 12) {
    return `Pela média de até 5 anos, os ativos de hoje pagariam os ${money.brl(data.target)} em todos os meses: ${all} ${need} de capital a mais, e por isso não há faixa depois.`;
  }
  const head = `Pela média de até 5 anos, os ativos de hoje pagariam os ${money.brl(data.target)} por mês: ${all} ${need} de capital a mais para a média, e por isso não há faixa depois.`;
  const span = range(
    there.map((e) => e.capital_other_mode).filter((v): v is number => v !== null && v > 0),
    money,
  );
  return span ? `${head} Para todo mês chegar, o capital ${span} (coluna "Capital: todo mês" do quadro).` : head;
}

/** O título do "No tempo": entre que meses a meta chega, conforme o caminho. */
export function timeTitle(data: StrategiesResponse, basis: "today" | "nominal", money: Money): string {
  const projections = data.strategies.map((e) => e.eta?.[basis]).filter((p): p is Projection => p !== undefined);
  const already = projections.filter((p) => p.state === "reached").length;
  const etas = projections
    .filter((p) => p.state === "eta" && p.month !== null)
    .map((p) => p.month as string)
    .sort((a, b) => a.localeCompare(b));
  const pace = `Com ${money.brl(data.monthly_contribution)} por mês`;
  const first = etas[0];
  const last = etas.at(-1);
  if (already > 0 && already === projections.length) {
    const eta = data.kind === "monthly_income" && !data.reached_received ? receivedEtaTail(data) : "";
    return `${pace}, todos os caminhos partem acima da meta pela previsão: a conta cruza a meta no mês de hoje${eta}.`;
  }
  const startsAboveText = `${already} ${plural(already, ["caminho parte", "caminhos partem"])} acima da meta pela previsão`;
  if (!first || !last) return already > 0 ? `${pace}, ${startsAboveText}; nenhum outro chega nesta conta.` : `${pace}, nenhum caminho chega à meta nesta conta.`;
  const lead = already > 0 ? `${startsAboveText}; nos outros, ` : "";
  if (first === last) return `${pace}, ${lead}a meta chega em ${formatMonth(first)} em todos os caminhos que fecham.`;
  return `${pace}, ${lead}a meta chega entre ${formatMonth(first)} e ${formatMonth(last)}, conforme o caminho.`;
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
    if (ordered.every((r) => r.capital !== null && r.capital <= 0)) {
      return `Entre ${rate(first)} e ${rate(last)} ao ano de rendimento do dinheiro novo, nenhuma taxa pede capital: pela média de até 5 anos, os ativos de hoje pagariam a meta.`;
    }
    return `A ${rate(first)} ao ano, a meta pede ${money.brl(first.capital)} de capital; a ${rate(last)}, ${money.brl(last.capital)}.`;
  }
  const dated = ordered.filter((r) => r.eta?.state === "eta" && r.eta.month);
  const early = dated.at(-1)?.eta?.month;
  const late = dated[0]?.eta?.month;
  if (!early || !late) return null;
  return `Entre ${rate(first)} e ${rate(last)} ao ano acima da inflação, a meta chega entre ${formatMonth(early)} e ${formatMonth(late)}.`;
}

/** `faltariam R$ 250,00`, ou que os ativos de hoje pagariam a meta (previsão, nunca o recebido). */
function missingPhrase(missing: number, money: Money): string {
  return missing > 0 ? `faltariam ${money.brl(missing)}` : "os ativos de hoje pagariam a meta";
}

/** O aviso de premissa, em frase inteira. */
export function noticeText(
  notice: StrategyNotice,
  data: Pick<StrategiesResponse, "missing" | "missing_12m"> & Partial<Pick<StrategiesResponse, "kind">>,
  money: Money,
): string {
  const n = "symbols" in notice ? notice.symbols.length : 0;
  // Objetivo de renda: quem não paga provento sai dos caminhos (decisão do dono 3), não "conta zero".
  const zero = data.kind === "monthly_income" ? plural(n, ["fica fora dos caminhos deste objetivo de renda", "ficam fora dos caminhos deste objetivo de renda"]) : plural(n, ["conta zero", "contam zero"]);
  switch (notice.code) {
    case "bases_diverge":
      return `As duas bases diferem em mais de 10%: pela média de até 5 anos, ${missingPhrase(data.missing, money)}; pelos 12 meses, ${missingPhrase(data.missing_12m ?? 0, money)}.`;
    case "stopped":
      return `${n} ${plural(n, ["ativo não pagou", "ativos não pagaram"])} nada em 12 meses e ${zero}: ${joinNames(notice.symbols)}.`;
    case "history_pending":
      return `O histórico de 5 anos de ${n} ${plural(n, ["ativo", "ativos"])} ainda está em leitura; por ora, ${plural(n, ["ele entra", "eles entram"])} pelos 12 meses.`;
    case "never_paid":
      return `${n} ${plural(n, ["ativo não pagou", "ativos não pagaram"])} provento nenhum no histórico e ${zero}: ${joinNames(notice.symbols)}.`;
    case "insufficient_history":
      return `${n} ${plural(n, ["ativo paga", "ativos pagam"])} há menos de 1 ano: sem média, ${plural(n, ["entra", "entram"])} pelo que ${plural(n, ["pagou", "pagaram"])} nos 12 meses: ${joinNames(notice.symbols)}.`;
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
  const slight = slightText(effect);
  if (slight) return `Este aporte move a distância da meta menos de ${UNCHANGED_LIMIT}: de ${before} para ${after} (${slight})`;
  return `Este aporte não muda a distância da meta: ${formatDistance(effect.distance_after)}`;
}

type ClassMove = { asset_class: AssetClass; target_percent: number; percent_before: number; percent_after: number };

/** A primeira linha do painel no direcionado: como as classes escolhidas se movem e até onde ainda aproximava. */
export function directedLine(params: StrategyParams, classes: readonly ClassMove[], effect: GoalEffect | null, money: Money): string | null {
  if (params.kind === "balanced") return null;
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
  return paramsOf(contribution.strategy);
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

/**
 * `faltariam R$ 50,00 dos R$ 500,00`; com a previsão na meta, a folga (antes
 * do aporte ou só com ele). É previsão: o objetivo só chega com o recebido
 * (decisão do dono, 2026-12-04), então o verbo fica no condicional.
 */
function whereTo(effect: ObjectiveEffect, money: Money, who: string): string {
  const target = money.brl(effect.target);
  if (effect.missing_after > 0) return `faltariam ${money.brl(effect.missing_after)} dos ${target}`;
  const slack = money.brl(Math.max(effect.after - effect.target, 0));
  if (effect.before >= effect.target) return `${who} pagaria os ${target} antes deste aporte, e a folga da previsão vai a ${slack}`;
  return `com este aporte, ${who} pagaria os ${target}, com folga de ${slack} na previsão`;
}

/** As frases da renda de um objetivo em "Seus objetivos": o menor mês, ou a média com os 12 meses ao lado. */
function incomeEffectLines(effect: ObjectiveEffect, money: Money): string[] {
  if (effect.income_mode === "floor") {
    const month = effect.floor_month ? ` (${monthName(effect.floor_month - 1)})` : "";
    const reaching = (effect.months_reaching_after ?? null) === null ? "" : ` ${effect.months_reaching_after} de 12 meses chegam à meta.`;
    return [`O menor mês vai de ${money.brl(effect.before)} para ${money.brl(effect.after)}${month}; ${whereTo(effect, money, "todo mês")}.${reaching}`];
  }
  const lines = [`Pela média de até 5 anos, a renda vai de ${money.brl(effect.before)} para ${money.brl(effect.after)} por mês; ${whereTo(effect, money, "a carteira")}.`];
  if (effect.before_12m !== null && effect.after_12m !== null) {
    lines.push(`Pelos 12 meses, de ${money.brl(effect.before_12m)} para ${money.brl(effect.after_12m)}.`);
  }
  return lines;
}

/** O recebido de um objetivo de renda, como Objetivos o mostra. */
export type ReceivedOf = Pick<Objective, "income_mode" | "income_received_closed" | "missing" | "percent" | "target">;

/**
 * A primeira frase da renda em "Seus objetivos": o recebido nos 12 meses
 * fechados, que é o que marca o objetivo (decisão do dono, 2026-12-04). Um
 * aporte não muda esse número: entra nele quando os ativos comprados pagarem.
 */
export function receivedLine(objective: ReceivedOf, money: Money): string {
  const target = money.brl(objective.target);
  const share = formatPercent(Math.max(objective.percent, 0), 1);
  const received = objective.income_received_closed;
  const lead =
    objective.income_mode === "floor"
      ? `Pelo recebido, o menor dos 12 meses fechados foi ${money.brl(received ?? 0)} de ${target} (${share})`
      : `Pelo recebido nos 12 meses fechados, ${money.brl(received ?? 0)} de ${target} por mês (${share})`;
  if (objective.missing <= 0) return `${lead}: o recebido já chegou à meta.`;
  return `${lead}: faltam ${money.brl(objective.missing)}; este aporte entra no recebido quando os ativos comprados pagarem.`;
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

/**
 * A data com aportes assim, antes e depois deste aporte, nas duas leituras.
 * Na renda, a conta é previsão: a meta só é alcançada quando o recebido chegar
 * (decisão do dono, 2026-12-04), e a frase diz isso.
 */
function dateLine(effect: ObjectiveEffect): string | null {
  const after = effect.projection_after.today;
  const before = effect.projection_before.today;
  const income = effect.kind === "monthly_income";
  const received = "; o objetivo é marcado quando o recebido nos 12 meses fechados chegar lá";
  if (before.state === "reached") return income ? `Pela previsão, os ativos de hoje pagariam a meta antes deste aporte${received}.` : "A conta já estava na meta antes deste aporte.";
  if (after.state === "reached") return income ? `Com este aporte, a previsão passa da meta${received}.` : "Com este aporte, a meta é alcançada.";
  if (after.state !== "eta" || !after.month) return null;
  const without = before.state === "eta" && before.month && before.month !== after.month ? ` (sem este aporte, ${formatMonth(before.month)})` : "";
  const nominal = effect.projection_after.nominal;
  const era = nominal.state === "eta" && nominal.month ? `; em reais da época, ${formatMonth(nominal.month)}` : "";
  return `Com aportes assim, a meta chega em ${formatMonth(after.month)}${without}, em reais de hoje${era}.`;
}
