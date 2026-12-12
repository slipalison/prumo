import type {
  ContributionByAsset,
  ContributionByClass,
  ContributionByPortfolio,
  ContributionDayCounts,
  ContributionDayKind,
  ContributionHistoryMonth,
  ContributionMonth,
  ContributionPoint,
  ContributionReference,
  ContributionReferenceReason,
  ContributionRollingMonth,
  ContributionsOverview,
} from "../../api/contributionsTypes";
import { CLASS_META } from "../../lib/assetClasses";
import { niceScale } from "../../lib/chartScale";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, joinNames, plural } from "../../lib/format";
import { formatMonth, targetText } from "../../lib/objectives";
import type { Money } from "../../lib/money";

/*
 * As frases de Carteira › Aportes (proposta § 8): título-conclusão de cada
 * painel e a resposta do topo. Fato, nunca conselho: nada de "alto", "baixo",
 * "bom", "ruim", "melhor" ou "demais" (o teste varre). Cada R$ sai por
 * `useMoney()`; com o olho fechado, a frase que dependia do valor troca de
 * forma, e contagens, meses, datas e percentuais ficam.
 */

const aportes = (n: number) => `${n} ${plural(n, ["aporte", "aportes"])}`;
const meses = (n: number) => `${n} ${plural(n, ["mês", "meses"])}`;

/** "em 12 meses", "desde mar/2024", "em 2026", "em nov/2026", "de 01/03/2026 a 30/06/2026". */
export function periodPhrase(overview: Pick<ContributionsOverview, "period" | "first_buy">): string {
  const { period } = overview;
  switch (period.key) {
    case "month":
      return `em ${isoMonthLabel(period.from)}`;
    case "ytd":
      return `em ${period.to.slice(0, 4)}`;
    case "12m":
      return "em 12 meses";
    case "2y":
      return "em 2 anos";
    case "5y":
      return "em 5 anos";
    case "all":
      return `desde ${isoMonthLabel(overview.first_buy ?? period.from)}`;
    default:
      return `de ${isoDay(period.from, true)} a ${isoDay(period.to, true)}`;
  }
}

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** O nome do recorte na frase: a classe ou o ativo pelo nome; outros filtros, "com esses filtros". */
export type FilterNaming = { name: string | null; any: boolean };

function filterWords(filter: FilterNaming): string {
  if (filter.name) return ` em ${filter.name}`;
  return filter.any ? " com esses filtros" : "";
}

/**
 * Um pedaço da resposta do topo: texto, ou a contagem que leva à lista. O
 * `key` é o lugar do pedaço na frase (o começo, a contagem, o fim): cada um
 * aparece uma vez, e a tela o usa como chave.
 */
export type AnswerPiece = { key: "lead" | "tail"; text: string } | { key: "count"; count: string };

/**
 * A resposta do topo (`contributionsAnswer`): o período, o total, a contagem,
 * os meses e a média por aporte, numa frase. Vazio, diz o último aporte.
 */
export function contributionsAnswer(overview: ContributionsOverview, filter: FilterNaming, money: Money): AnswerPiece[] {
  const { totals } = overview;
  const when = periodPhrase(overview);
  const where = filterWords(filter);
  if (totals.contributions === 0) {
    const last = totals.last;
    const lastValue = last && !money.hidden ? ", de " + money.brl(last.value) : "";
    const lastText = last ? ` O último foi em ${isoDay(last.date, true)}${lastValue}.` : "";
    return [{ key: "lead", text: `Nenhum aporte ${when}${where}.${lastText}` }];
  }
  const monthsText = totals.months_total > 1 ? `, em ${totals.months_with} dos ${meses(totals.months_total)}` : "";
  const count: AnswerPiece = { key: "count", count: aportes(totals.contributions) };
  if (money.hidden) {
    return [{ key: "lead", text: `${capital(when)}, você fez ` }, count, { key: "tail", text: `${where}${monthsText}.` }];
  }
  const mean = totals.contributions > 1 && totals.mean !== null ? `: ${money.brl(totals.mean)} por aporte, em média` : "";
  return [
    { key: "lead", text: `${capital(when)}, você aportou ${money.compact(totals.bought)}${where} em ` },
    count,
    { key: "tail", text: `${monthsText}${mean}.` },
  ];
}

export const answerText = (pieces: readonly AnswerPiece[]) => pieces.map((p) => ("text" in p ? p.text : p.count)).join("");

/** "Nenhuma compra lançada ainda; 12 ativos entraram como saldo inicial em 03/03/2025." */
export function openingOnlyAnswer(opening: NonNullable<ContributionsOverview["opening"]>): string {
  const ativos = `${opening.assets} ${plural(opening.assets, ["ativo entrou", "ativos entraram"])}`;
  return `Nenhuma compra lançada ainda; ${ativos} como saldo inicial em ${isoDay(opening.first, true)}.`;
}

// ---------------------------------------------------------------- Mês a mês

/** O id de uma referência: o tipo e o objetivo ("objective_need:<id>"). */
export type ReferenceId = `${ContributionReference["kind"]}:${string}`;

/**
 * Uma referência de objetivo do "Comparar com". `id` junta o tipo e o
 * objetivo: o mesmo objetivo pode vir com "pede" e com "informado".
 * `monthly`: o valor por mês da linha; `null` sem linha (não há aporte que
 * chegue ao prazo, ou a meta chega sem aporte novo), e o `notice` diz por quê
 * no lugar dela. Com linha, o `notice` diz quando o aporte de hoje já basta.
 * `tag`: o mesmo, curto, no nome da opção.
 */
export type NamedReference = {
  id: ReferenceId;
  kind: ContributionReference["kind"];
  name: string;
  monthly: number | null;
  notice: string | null;
  tag: string | null;
};

/** O que o Mês a mês compara: a média do período, um objetivo, ou nada. */
export type RhythmReference = { kind: "mean"; monthly: number } | { kind: "objective"; reference: NamedReference } | null;

/** Por que não há aporte que chegue ao prazo (as frases de Planejar › Objetivos). */
const NO_CONTRIBUTION: Record<ContributionReferenceReason, string> = {
  no_yield: "o dinheiro novo não rende proventos na conta, e aporte sem rendimento não traz renda nova",
  uncovered_month: "em algum mês do ano a carteira não paga proventos, e a meta todo mês pede renda em todos os meses",
  out_of_reach: "o aporte passaria do limite que o Prumo calcula, de um quatrilhão de reais por mês",
};

type ReferenceLine = Pick<NamedReference, "monthly" | "notice" | "tag">;

/**
 * A linha e o aviso de uma referência. O informado é sempre linha; o que o
 * objetivo pede pode não ter linha (sem conta para o prazo, ou chega sem
 * aporte novo) ou vir com o aporte de hoje já bastando, que não é "atingido":
 * atingido é só pelo recebido.
 */
function referenceLine(reference: ContributionReference, name: string): ReferenceLine {
  if (reference.kind === "objective_informed") return { monthly: reference.monthly, notice: null, tag: null };
  const month = formatMonth(reference.deadline);
  const by = month ? `em ${month}` : "no prazo";
  if (reference.monthly === null) {
    const why = NO_CONTRIBUTION[reference.reason ?? "out_of_reach"];
    return { monthly: null, notice: `Sem linha para ${name}: não há aporte que chegue ${by}, porque ${why}.`, tag: "sem conta para o prazo" };
  }
  if (reference.monthly <= 0) {
    return { monthly: null, notice: `Sem linha para ${name}: no cenário base, a meta chega ${by} sem aporte novo.`, tag: "chega sem aporte novo" };
  }
  if (reference.already_enough) {
    return { monthly: reference.monthly, notice: `O aporte de hoje já basta para ${name} chegar ${by}, no cenário base.`, tag: "o aporte de hoje já basta" };
  }
  return { monthly: reference.monthly, notice: null, tag: null };
}

/**
 * As referências do "Comparar com": todas aparecem. A que não tem valor por
 * mês para desenhar entra com o aviso em texto no lugar da linha.
 */
export function namedReferences(references: readonly ContributionReference[], nameOf: (reference: ContributionReference) => string): NamedReference[] {
  return references.map((r): NamedReference => {
    const name = nameOf(r);
    return { id: `${r.kind}:${r.objective_id}`, kind: r.kind, name, ...referenceLine(r, name) };
  });
}

/** O texto da opção: "O que Patrimônio total pede (chega sem aporte novo)". */
export function compareOptionText(reference: NamedReference): string {
  const head = reference.kind === "objective_need" ? `O que ${reference.name} pede` : `O informado em ${reference.name}`;
  return reference.tag ? head + " (" + reference.tag + ")" : head;
}

/**
 * O nome do objetivo de uma referência: o `label` do servidor (o mesmo da
 * tela de Objetivos) e, com outro objetivo de mesmo nome entre as referências
 * (degraus do mesmo tipo), a meta junto, como no `listedName`:
 * "Patrimônio total · R$ 1.000.000,00". A meta sai pelo `money` (o olho).
 */
export function referenceName(reference: ContributionReference, references: readonly ContributionReference[], money: Money): string {
  const twin = references.some((r) => r.objective_id !== reference.objective_id && r.label === reference.label);
  if (!twin) return reference.label;
  return `${reference.label} · ${targetText({ kind: reference.objective_kind, target: reference.target }, money)}`;
}

export type RhythmInterval = "month" | "year";
export type RhythmGrouping = "total" | "class" | "portfolio";

/** Um intervalo das barras (o mês, ou o ano juntando os meses). */
export type RhythmBucket = {
  key: string;
  label: string;
  /** "mar/2026", "2025", "dez/2026 (até 11/12)". */
  long: string;
  bought: number;
  withdrawn: number;
  net: number;
  contributions: number;
  partial: boolean;
  parts: Record<string, number>;
};

function partsOf(month: ContributionMonth, grouping: RhythmGrouping): Record<string, number> {
  const source = grouping === "class" ? month.by_class : month.by_portfolio;
  if (grouping === "total" || !source) return {};
  return Object.fromEntries(Object.entries(source).filter((e): e is [string, number] => typeof e[1] === "number"));
}

/** Os meses do período no intervalo pedido (o ano soma os meses dele). */
export function rhythmBuckets(months: readonly ContributionMonth[], interval: RhythmInterval, grouping: RhythmGrouping): RhythmBucket[] {
  if (interval === "month") {
    return months.map((m) => ({
      key: m.month,
      label: isoMonthLabel(m.month),
      long: m.until ? `${isoMonthLabel(m.month)} (até ${isoDay(m.until)})` : isoMonthLabel(m.month),
      bought: m.bought,
      withdrawn: m.withdrawn,
      net: m.net,
      contributions: m.contributions,
      partial: m.until !== null,
      parts: partsOf(m, grouping),
    }));
  }
  const years = new Map<string, RhythmBucket>();
  for (const m of months) {
    const year = m.month.slice(0, 4);
    const bucket = years.get(year) ?? { key: year, label: year, long: year, bought: 0, withdrawn: 0, net: 0, contributions: 0, partial: false, parts: {} };
    bucket.bought += m.bought;
    bucket.withdrawn += m.withdrawn;
    bucket.net += m.net;
    bucket.contributions += m.contributions;
    if (m.until) {
      bucket.partial = true;
      bucket.long = `${year} (até ${isoDay(m.until)})`;
    }
    for (const [key, value] of Object.entries(partsOf(m, grouping))) bucket.parts[key] = (bucket.parts[key] ?? 0) + value;
    years.set(year, bucket);
  }
  return [...years.values()];
}

function largestBucket(buckets: readonly RhythmBucket[]): RhythmBucket | null {
  return buckets.reduce<RhythmBucket | null>((top, b) => (top === null || b.bought > top.bought ? b : top), null);
}

type GroupName = (key: string) => string;

type RhythmContext = { reference: RhythmReference; grouping: RhythmGrouping; interval: RhythmInterval; when: string; groupName: GroupName };

/** Agrupado: o maior grupo do período ("Maior classe em 12 meses: FIIs, com R$ 9 mil"). */
function groupedTitle(buckets: readonly RhythmBucket[], context: RhythmContext, money: Money): string {
  const totals = new Map<string, number>();
  for (const b of buckets) for (const [key, value] of Object.entries(b.parts)) totals.set(key, (totals.get(key) ?? 0) + value);
  const top = [...totals.entries()].sort((a, b) => b[1] - a[1])[0];
  if (!top) return `Nenhum aporte ${context.when}`;
  const word = context.grouping === "class" ? "classe" : "carteira";
  const value = money.hidden ? "" : ", com " + money.compact(top[1]);
  return `Maior ${word} ${context.when}: ${context.groupName(top[0])}${value}`;
}

/** Contra um objetivo: os meses fechados que chegaram ao valor por mês dele. */
function objectiveTitle(buckets: readonly RhythmBucket[], reference: NamedReference, monthly: number, money: Money): string {
  const closed = buckets.filter((b) => !b.partial);
  const reached = closed.filter((b) => b.bought >= monthly).length;
  const value = money.hidden ? "ao valor por mês que" : `aos ${money.compact(monthly)} por mês que`;
  const tail = reference.kind === "objective_need" ? `${value} ${reference.name} pede` : `${value} você informou em ${reference.name}`;
  return `${reached} dos ${closed.length} ${plural(closed.length, ["mês fechado chegou", "meses fechados chegaram"])} ${tail}`;
}

/** O valor por mês da linha do objetivo comparado; `null` sem objetivo ou sem linha. */
export function objectiveMonthly(reference: RhythmReference): number | null {
  return reference?.kind === "objective" ? reference.reference.monthly : null;
}

/**
 * O título das Barras (`rhythmTitle`): com um objetivo que tem linha, os
 * intervalos fechados que chegaram ao valor dele; sem, os intervalos com
 * aporte e o maior; agrupado, o maior grupo.
 */
export function rhythmTitle(buckets: readonly RhythmBucket[], context: RhythmContext, money: Money): string {
  const { reference, grouping, interval, when } = context;
  if (buckets.every((b) => b.bought <= 0)) return `Nenhum aporte ${when}`;
  if (grouping !== "total") return groupedTitle(buckets, context, money);
  const monthly = objectiveMonthly(reference);
  if (reference?.kind === "objective" && monthly !== null && interval === "month") return objectiveTitle(buckets, reference.reference, monthly, money);
  const unit: [string, string] = interval === "month" ? ["mês", "meses"] : ["ano", "anos"];
  const withAporte = buckets.filter((b) => b.contributions > 0).length;
  const head = `Você aportou em ${withAporte} dos ${buckets.length} ${plural(buckets.length, unit)}`;
  const top = largestBucket(buckets);
  if (money.hidden || !top || buckets.length < 2) return head;
  return `${head}; o maior foi ${top.label}, com ${money.compact(top.bought)}`;
}

/** "Em 12 meses, as compras somaram R$ 22,2 mil; descontadas as retiradas, R$ 19,9 mil". */
export function accumulatedTitle(totals: Pick<ContributionsOverview["totals"], "bought" | "net" | "withdrawn">, when: string, money: Money): string {
  if (money.hidden) return `Compras e aporte líquido acumulados ${when}`;
  const head = `${capital(when)}, as compras somaram ${money.compact(totals.bought)}`;
  return totals.withdrawn > 0 ? `${head}; descontadas as retiradas, ${money.compact(totals.net)}` : `${head}, sem retiradas`;
}

/** As janelas de 12 meses que terminam dentro do período. */
export function rollingInPeriod(rolling: readonly ContributionRollingMonth[], from: string, to: string): ContributionRollingMonth[] {
  return rolling.filter((r) => r.month >= from.slice(0, 7) && r.month <= to.slice(0, 7));
}

/** "O aportado em 12 meses foi de R$ 18,8 mil (dez/2025) para R$ 22,2 mil (dez/2026)". */
export function rollingTitle(points: readonly ContributionRollingMonth[], money: Money): string {
  const first = points[0];
  const last = points.at(-1);
  if (money.hidden || !first || !last || first === last) return "Aportado em 12 meses, mês a mês";
  return `O aportado em 12 meses foi de ${money.compact(first.bought)} (${isoMonthLabel(first.month)}) para ${money.compact(last.bought)} (${isoMonthLabel(last.month)})`;
}

/** "Nos 12 meses até dez/2026 você aportou R$ 22,2 mil; nos 12 meses até dez/2025, R$ 18,8 mil." */
export function rollingReading(rolling: readonly ContributionRollingMonth[], money: Money): string | null {
  const last = rolling.at(-1);
  if (!last) return null;
  const yearBefore = rolling.find((r) => r.month === `${Number(last.month.slice(0, 4)) - 1}${last.month.slice(4)}`);
  const head = `Nos 12 meses até ${isoMonthLabel(last.month)} você aportou ${money.brl(last.bought)}`;
  if (!yearBefore) return `${head}.`;
  if (money.hidden) {
    const change = yearBefore.bought > 0 ? ((last.bought - yearBefore.bought) / yearBefore.bought) * 100 : null;
    return change === null ? `${head}.` : `O aportado nos 12 meses até ${isoMonthLabel(last.month)} ficou ${changeWords(change)} o dos 12 meses até ${isoMonthLabel(yearBefore.month)}.`;
  }
  return `${head}; nos 12 meses até ${isoMonthLabel(yearBefore.month)}, ${money.brl(yearBefore.bought)}.`;
}

function changeWords(percent: number): string {
  if (Math.abs(percent) < 0.5) return "no mesmo nível de";
  return `${formatPercent(Math.abs(percent), 0)} ${percent > 0 ? "acima de" : "abaixo de"}`;
}

// ---------------------------------------------------------------- Para onde foi

export type DestinationRow = { key: string; name: string; bought: number; share: number };

/** "Fundos Imobiliários recebeu 46% do que você aportou em 12 meses". */
export function destinationTitle(rows: readonly DestinationRow[], when: string): string {
  const sorted = [...rows].sort((a, b) => b.bought - a.bought);
  const top = sorted[0];
  if (!top) return `Nenhum aporte ${when}`;
  if (sorted.length === 1) return `Tudo o que você aportou ${when} foi para ${top.name}`;
  const head = `${top.name} recebeu ${formatPercent(top.share, 0)} do que você aportou ${when}`;
  const three = sorted.slice(0, 3).reduce((sum, r) => sum + r.share, 0);
  return sorted.length > 3 && three > 50 ? `${head}; os três maiores, ${formatPercent(three, 0)}` : head;
}

export const classRows = (rows: readonly ContributionByClass[]): DestinationRow[] =>
  rows.map((r) => ({ key: r.asset_class, name: CLASS_META[r.asset_class].label, bought: r.bought, share: r.share }));

export const assetKey = (r: Pick<ContributionByAsset, "symbol" | "display_name">) => r.symbol ?? r.display_name;

export const portfolioRows = (rows: readonly ContributionByPortfolio[], nameOf: (id: string) => string): DestinationRow[] =>
  rows.map((r) => ({ key: r.portfolio_id, name: nameOf(r.portfolio_id), bought: r.bought, share: r.share }));

// ---------------------------------------------------------------- Tamanho

export type SizeBin = { from: number; to: number; count: number };

/** As faixas de valor: passos redondos (`niceScale`) do zero ao maior aporte; o último inclui o teto. */
export function sizeBins(points: readonly Pick<ContributionPoint, "value">[]): SizeBin[] {
  if (points.length === 0) return [];
  const scale = niceScale(
    points.map((p) => p.value),
    { includeZero: true, count: 7 },
  );
  const edges = scale.ticks;
  const bins: SizeBin[] = [];
  for (let i = 0; i < edges.length - 1; i += 1) bins.push({ from: edges[i] ?? 0, to: edges[i + 1] ?? 0, count: 0 });
  for (const p of points) {
    const index = bins.findIndex((b, i) => p.value < b.to || i === bins.length - 1);
    const bin = bins[Math.max(index, 0)];
    if (bin) bin.count += 1;
  }
  return bins;
}

/** "9 dos 14 aportes ficaram entre R$ 1.000 e R$ 2.000". */
export function sizesTitle(bins: readonly SizeBin[], total: number, when: string, money: Money): string {
  const top = bins.reduce<SizeBin | null>((best, b) => (best === null || b.count > best.count ? b : best), null);
  if (money.hidden || !top || total === 0) return `Tamanho dos aportes ${when}`;
  return `${top.count} dos ${aportes(total)} ${plural(top.count, ["ficou", "ficaram"])} entre ${money.axis(top.from)} e ${money.axis(top.to)}`;
}

/** "Os aportes foram de R$ 300 a R$ 5.000 em 12 meses". */
export function pointsTitle(points: readonly Pick<ContributionPoint, "value">[], when: string, money: Money): string {
  if (money.hidden || points.length === 0) return `Cada aporte ${when}`;
  const values = points.map((p) => p.value);
  return `Os aportes foram de ${money.axis(Math.min(...values))} a ${money.axis(Math.max(...values))} ${when}`;
}

/** Um valor redondo para a frase ("passaram de R$ 4.000,00"): dois algarismos. */
function roundish(value: number): number {
  if (value <= 0) return 0;
  const magnitude = 10 ** Math.max(Math.floor(Math.log10(value)) - 1, 0);
  return Math.round(value / magnitude) * magnitude;
}

/**
 * "O seu número" do Tamanho (`sizesReading`): a mediana, a média e o que
 * afasta as duas. Com o olho fechado, a diferença em percentual.
 */
export function sizesReading(points: readonly Pick<ContributionPoint, "value">[], mean: number | null, median: number | null, money: Money): string | null {
  if (mean === null || median === null || median <= 0 || points.length < 2) return null;
  const gap = ((mean - median) / median) * 100;
  if (money.hidden) {
    if (Math.abs(gap) < 5) return "A média fica perto da mediana: os aportes têm tamanhos parecidos.";
    return gap > 0
      ? `A média fica ${formatPercent(gap, 0)} acima da mediana: poucos aportes grandes puxam a média.`
      : `A média fica ${formatPercent(-gap, 0)} abaixo da mediana: poucos aportes pequenos puxam a média.`;
  }
  const head = `Metade dos seus aportes foi de até ${money.brl(median)}; a média, ${money.brl(mean)},`;
  if (Math.abs(gap) < 5) return `${head} fica perto dela: os aportes têm tamanhos parecidos.`;
  if (gap > 0) {
    const line = roundish(median * 2);
    const above = points.filter((p) => p.value > line).length;
    return above > 0
      ? `${head} fica acima porque ${aportes(above)} ${plural(above, ["passou", "passaram"])} de ${money.brl(line)}.`
      : `${head} fica acima: os aportes maiores puxam a média.`;
  }
  const line = roundish(median / 2);
  const below = points.filter((p) => p.value < line).length;
  return below > 0
    ? `${head} fica abaixo porque ${aportes(below)} ${plural(below, ["ficou", "ficaram"])} abaixo de ${money.brl(line)}.`
    : `${head} fica abaixo: os aportes menores puxam a média.`;
}

// ---------------------------------------------------------------- Calendário

/** "Você aportou em 30 dos 34 meses desde mar/2024". */
export function calendarTitle(history: readonly ContributionHistoryMonth[]): string {
  const first = history[0];
  if (!first) return "Nenhum aporte ainda";
  const withAporte = history.filter((m) => m.contributions > 0).length;
  return `Você aportou em ${withAporte} dos ${meses(history.length)} desde ${isoMonthLabel(first.month)}`;
}

// ---------------------------------------------------------------- Números

/** "em 11 de 12 meses · 10 meses seguidos" (a sequência só a partir de 2). */
export function regularityLine(totals: ContributionsOverview["totals"]): string {
  const months = `em ${totals.months_with} de ${meses(totals.months_total)}`;
  const streak = totals.streak;
  return streak && streak.months >= 2 ? `${months} · ${streak.months} meses seguidos até ${isoMonthLabel(streak.until)}` : months;
}

/** A referência do `Delta` ("dos 12 meses anteriores", "do mesmo trecho de 2025"). */
export function previousReference(overview: Pick<ContributionsOverview, "period" | "previous">): string {
  const { period, previous } = overview;
  if (!previous) return "";
  switch (period.key) {
    case "month":
      return "dos mesmos dias do mês anterior";
    case "ytd":
      return `do mesmo trecho de ${previous.from.slice(0, 4)}`;
    case "12m":
      return "dos 12 meses anteriores";
    case "2y":
      return "dos 2 anos anteriores";
    case "5y":
      return "dos 5 anos anteriores";
    default:
      return `de ${isoDay(previous.from, true)} a ${isoDay(previous.to, true)}`;
  }
}

/** A variação percentual contra o período anterior (`null`: sem como comparar). */
export function changePercent(current: number | null, previous: number | null | undefined): number | null {
  if (current === null || previous === null || previous === undefined || previous <= 0) return null;
  return ((current - previous) / previous) * 100;
}

/** A ponte com o Desempenho, no ⓘ do aporte líquido (`null` com filtro ou sem a série). */
export function performanceBridge(bridges: ContributionsOverview["bridges"], money: Money): string | null {
  const p = bridges?.performance;
  if (!p) return null;
  const part = (value: number, what: string) => `${value < 0 ? "menos" : "mais"} ${money.brl(Math.abs(value))} de ${what}`;
  const extras: string[] = [];
  if (p.opening !== 0) extras.push(part(p.opening, "saldo inicial"));
  if (p.adjustments !== 0) extras.push(part(p.adjustments, "ajuste de quantidade"));
  if (p.transfers !== 0) extras.push(part(p.transfers, "transferência entre carteiras"));
  const head = `No Desempenho, os aportes do mesmo intervalo somam ${money.brl(p.contributions)}`;
  const body = extras.length === 0 ? `${head}: o mesmo aporte líquido.` : `${head}: este aporte líquido, ${joinNames(extras)}, que lá entram pelo preço do dia.`;
  // O resto (cotação que faltou num dia, lançamento sem preço do dia, arredondamento) fecha a conta no centavo.
  return p.other === 0 ? body : `${body} Os outros ${money.brl(Math.abs(p.other))} vêm de cotação que faltou num dia e de arredondamento.`;
}

/** A ponte com os Objetivos, no ⓘ do "Por mês, em média". */
export function objectivesBridge(bridges: ContributionsOverview["bridges"], money: Money): string | null {
  const o = bridges?.objectives_monthly;
  if (!o) return null;
  const income = o.reinvest_income ? " e os proventos (que você reinveste)" : "";
  return `Os Objetivos usam ${money.brl(o.value)} por mês: as compras menos as retiradas${income} dos últimos ${o.months} meses, divididas por ${o.months}.`;
}

// ---------------------------------------------------------------- Todos os aportes

const DAY_KIND_WORDS: ReadonlyArray<[ContributionDayKind, [string, string]]> = [
  ["contribution", ["aporte", "aportes"]],
  ["withdrawal", ["retirada", "retiradas"]],
  ["opening", ["saldo inicial", "saldos iniciais"]],
  ["transfer", ["transferência", "transferências"]],
];

/**
 * A contagem do subtítulo de Por aporte: os blocos pelo que são, "25 aportes e
 * 1 retirada", "1 aporte, 1 saldo inicial e 1 transferência". A contagem vem
 * do servidor (`counts`), da lista inteira com o recorte que estiver ligado.
 */
export function daysCountText(counts: ContributionDayCounts): string {
  const parts = DAY_KIND_WORDS.filter(([kind]) => counts[kind] > 0).map(([kind, words]) => `${counts[kind]} ${plural(counts[kind], words)}`);
  return parts.length > 0 ? joinNames(parts) : "0 aportes";
}

/** A contagem do subtítulo de Por lançamento: "41 lançamentos". */
export const entriesCountText = (total: number) => `${total} ${plural(total, ["lançamento", "lançamentos"])}`;
