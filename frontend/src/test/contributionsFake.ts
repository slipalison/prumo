import type {
  ContributionByAsset,
  ContributionByClass,
  ContributionByPortfolio,
  ContributionDay,
  ContributionDayCounts,
  ContributionDaysPage,
  ContributionEntriesPage,
  ContributionEntry,
  ContributionEntryKind,
  ContributionHistoryMonth,
  ContributionItem,
  ContributionKindCounts,
  ContributionMonth,
  ContributionOpening,
  ContributionOrigin,
  ContributionPeriodKey,
  ContributionPreviousTotals,
  ContributionReference,
  ContributionsOverview,
  ContributionTotals,
  ContributionUnit,
} from "../api/contributionsTypes";
import type { Transaction } from "../api/ledgerTypes";
import type { AssetClass, Contribution } from "../api/types";
import { ASSET_CLASSES } from "../api/types";
import { CONTRIBUTION_ORIGINS } from "../api/contributionsTypes";
import { unitOf } from "../lib/assetClasses";
import type { StoredAsset } from "./fixtures";
import { readSortQuery, sortedBy, unknownField, type Direction } from "./sortQuery";

/*
 * Carteira › Aportes no banco falso (docs/api.md § Aportes do livro): a mesma
 * definição do servidor, lida do livro de cada carteira. Um aporte é o dia de
 * compras numa carteira; venda, resgate e amortização são retiradas; saldo
 * inicial, transferência, eventos da empresa, ajuste e ativo removido ficam
 * fora das contas. Serve aos testes e à demonstração.
 */

/** O livro de uma carteira, com os ativos de hoje (o que não está mais lá é ativo removido). */
export type LedgerSource = {
  portfolioId: string;
  transactions: readonly Transaction[];
  assets: readonly StoredAsset[];
  /** Os registros do Aportar (`POST /contributions`): o caminho e o caixa de cada um. */
  registrations: readonly Contribution[];
};

export type ContributionSources = {
  /** Em "Todas". */
  all: boolean;
  /** As carteiras do pedido (uma, ou as ativas em "Todas"). */
  ledgers: readonly LedgerSource[];
  /** Todas as carteiras ativas: a outra perna de uma transferência mora em outra. */
  everyone: readonly LedgerSource[];
  names: ReadonlyMap<string, string>;
};

export type FakeContext = { today: string; references: readonly ContributionReference[] };

type Problem = { error: string };

// ---------------------------------------------------------------- datas

const pad = (n: number) => String(n).padStart(2, "0");
const monthOf = (date: string) => date.slice(0, 7);

function addMonths(month: string, n: number): string {
  const [y, m] = month.split("-").map(Number);
  const index = (y ?? 0) * 12 + ((m ?? 1) - 1) + n;
  return `${Math.floor(index / 12)}-${pad((index % 12) + 1)}`;
}

function monthsBetween(first: string, last: string): number {
  const [y1, m1] = first.split("-").map(Number);
  const [y2, m2] = last.split("-").map(Number);
  return ((y2 ?? 0) - (y1 ?? 0)) * 12 + ((m2 ?? 1) - (m1 ?? 1));
}

function lastDayOf(month: string): string {
  const [y, m] = month.split("-").map(Number);
  const day = new Date(Date.UTC(y ?? 0, m ?? 1, 0)).getUTCDate();
  return `${month}-${pad(day)}`;
}

function addDays(date: string, n: number): string {
  const at = new Date(`${date}T12:00:00Z`);
  at.setUTCDate(at.getUTCDate() + n);
  return at.toISOString().slice(0, 10);
}

function daysBetween(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T12:00:00Z`) - Date.parse(`${from}T12:00:00Z`)) / 86_400_000);
}

/** O mesmo dia `months` meses antes, preso ao fim do mês ("31/03" → "29/02"). */
function sameDayMonthsBefore(date: string, months: number): string {
  const month = addMonths(monthOf(date), -months);
  const last = lastDayOf(month);
  const day = `${month}-${date.slice(8, 10)}`;
  return day > last ? last : day;
}

const round2 = (value: number) => Math.round(value * 100) / 100;

// ---------------------------------------------------------------- o livro lido

type Entry = {
  transaction: Transaction;
  portfolioId: string;
  date: string;
  assetClass: AssetClass;
  symbol: string | null;
  displayName: string;
  unit: ContributionUnit;
  listedOnB3: boolean;
  treasury: boolean;
  kind: Transaction["kind"];
  origin: ContributionOrigin;
  /** Em reais: o que saiu do bolso (compra) ou voltou (retirada). */
  value: number;
  feesBrl: number;
  removed: boolean;
};

function originOf(source: Transaction["source"]): ContributionOrigin {
  if (source === "b3_import") return "b3";
  if (source === "plan") return "aportar";
  return "manual";
}

const listedOf = (stored: StoredAsset | undefined, assetClass: AssetClass) => stored?.listed_on_b3 ?? (assetClass === "br_stocks" || assetClass === "br_reits");

function entryValue(t: Transaction, stored: StoredAsset | undefined): number {
  const fx = t.fx_rate ?? 1;
  const price = t.unit_price ?? 0;
  switch (t.kind) {
    case "buy":
      return round2((t.quantity * price + t.fees) * fx);
    case "sell":
    case "redemption":
      return round2((t.quantity * price - t.fees) * fx);
    case "amortization":
      return round2(t.quantity * price * fx);
    case "opening":
    case "transfer_in":
    case "transfer_out":
      return round2(t.quantity * (t.unit_price ?? stored?.quote_price ?? 0) * fx);
    default:
      return 0;
  }
}

function readLedger(source: LedgerSource): Entry[] {
  return source.transactions.map((t) => {
    const stored = source.assets.find((a) => a.id === t.asset_id);
    const assetClass = stored?.asset_class ?? t.asset_class;
    return {
      transaction: t,
      portfolioId: source.portfolioId,
      date: t.trade_date,
      assetClass,
      symbol: t.symbol ?? stored?.symbol ?? null,
      displayName: t.display_name || stored?.display_name || t.symbol || "",
      unit: unitOf(assetClass, listedOf(stored, assetClass), stored?.treasury ?? false),
      listedOnB3: listedOf(stored, assetClass),
      treasury: stored?.treasury ?? false,
      kind: t.kind,
      origin: originOf(t.source),
      value: entryValue(t, stored),
      feesBrl: round2(t.fees * (t.fx_rate ?? 1)),
      removed: t.asset_id === null || stored === undefined,
    };
  });
}

const isBuy = (e: Entry) => e.kind === "buy";
const isWithdrawal = (e: Entry) => e.kind === "sell" || e.kind === "redemption" || e.kind === "amortization";
const isTransfer = (e: Entry) => e.kind === "transfer_in" || e.kind === "transfer_out";
const isCorporate = (e: Entry) => e.kind === "split" || e.kind === "reverse_split" || e.kind === "bonus";

// ---------------------------------------------------------------- filtros

type Filters = {
  period: ContributionPeriodKey;
  from: string | null;
  to: string | null;
  assetClass: AssetClass | null;
  symbol: string | null;
  assetId: string | null;
  origins: ContributionOrigin[];
  min: number | null;
  max: number | null;
};

const PERIODS: readonly ContributionPeriodKey[] = ["month", "ytd", "12m", "2y", "5y", "all", "custom"];
const FILTER_FIELDS = ["period", "from", "to", "asset_class", "symbol", "asset_id", "origin", "min", "max"] as const;
const LIST_FIELDS = [...FILTER_FIELDS, "kinds", "include", "sort", "direction", "page", "page_size"] as const;
const ISO_DAY = /^\d{4}-\d{2}-\d{2}$/;

function readNumber(params: URLSearchParams, name: string): number | null | Problem {
  const raw = params.get(name);
  if (raw === null || raw === "") return null;
  const value = Number(raw);
  return Number.isFinite(value) && value >= 0 ? value : { error: `Valor inválido em ${name}: ${raw}.` };
}

function readDates(params: URLSearchParams, period: ContributionPeriodKey, today: string): { from: string | null; to: string | null } | Problem {
  const from = params.get("from");
  const to = params.get("to");
  if (period !== "custom") return from === null && to === null ? { from: null, to: null } : { error: "from e to só valem com period=custom." };
  if (!from || !to || !ISO_DAY.test(from) || !ISO_DAY.test(to)) return { error: "Informe from e to no formato AAAA-MM-DD." };
  if (from > to) return { error: "from depois de to." };
  if (to > today) return { error: "Data no futuro." };
  return { from, to };
}

function readFilters(params: URLSearchParams, today: string): Filters | Problem {
  const period = (params.get("period") ?? "12m") as ContributionPeriodKey;
  if (!PERIODS.includes(period)) return { error: `Valor desconhecido em period: ${period}.` };
  const dates = readDates(params, period, today);
  if ("error" in dates) return dates;
  const assetClass = params.get("asset_class");
  if (assetClass !== null && !ASSET_CLASSES.includes(assetClass as AssetClass)) return { error: `Valor desconhecido em asset_class: ${assetClass}.` };
  const origins = (params.get("origin") ?? "").split(",").filter(Boolean) as ContributionOrigin[];
  const wrong = origins.find((o) => !["b3", "manual", "aportar"].includes(o));
  if (wrong) return { error: `Valor desconhecido em origin: ${wrong}.` };
  const min = readNumber(params, "min");
  const max = readNumber(params, "max");
  if (min !== null && typeof min === "object") return min;
  if (max !== null && typeof max === "object") return max;
  return { period, ...dates, assetClass: assetClass as AssetClass | null, symbol: params.get("symbol"), assetId: params.get("asset_id"), origins, min, max };
}

/** O ativo do filtro por id tem de ser do alcance (de outra carteira, ou removido, é desconhecido). */
function unknownAsset(f: Filters, sources: ContributionSources): Problem | null {
  if (f.assetId === null) return null;
  const known = sources.ledgers.some((l) => l.assets.some((a) => a.id === f.assetId));
  return known ? null : { error: `Valor desconhecido em asset_id: ${f.assetId}.` };
}

const isFiltered = (f: Filters) => f.assetClass !== null || f.symbol !== null || f.assetId !== null || f.origins.length > 0 || f.min !== null || f.max !== null;

/** O filtro dos itens: classe, ativo e origem (o aporte é o que sobra do dia). */
function itemMatches(e: Entry, f: Filters, { withAsset = true, withOrigin = true } = {}): boolean {
  if (withAsset && f.assetClass !== null && e.assetClass !== f.assetClass) return false;
  if (withAsset && f.symbol !== null && (e.symbol ?? "").toUpperCase() !== f.symbol.toUpperCase()) return false;
  if (withAsset && f.assetId !== null && e.transaction.asset_id !== f.assetId) return false;
  return !withOrigin || f.origins.length === 0 || f.origins.includes(e.origin);
}

const valueMatches = (bought: number, f: Filters) => (f.min === null || bought >= f.min) && (f.max === null || bought <= f.max);

// ---------------------------------------------------------------- período

type Window = { from: string; to: string; months: number };

function firstOf(entries: readonly Entry[], keep: (e: Entry) => boolean): string | null {
  const dates = entries.filter((e) => keep(e) && !e.removed).map((e) => e.date);
  return dates.length === 0 ? null : dates.reduce((a, b) => (a < b ? a : b));
}

const firstBuyOf = (entries: readonly Entry[]) => firstOf(entries, isBuy);
/** "Tudo" começa no mês da primeira compra ou retirada (docs/api.md). */
const firstFlowOf = (entries: readonly Entry[]) => firstOf(entries, (e) => isBuy(e) || isWithdrawal(e));

const MONTHS_BACK: Partial<Record<ContributionPeriodKey, number>> = { "12m": 12, "2y": 24, "5y": 60 };

function windowOf(f: Filters, today: string, firstFlow: string | null): Window {
  const month = monthOf(today);
  if (f.period === "custom" && f.from && f.to) return { from: f.from, to: f.to, months: monthsBetween(monthOf(f.from), monthOf(f.to)) + 1 };
  if (f.period === "month") return { from: `${month}-01`, to: today, months: 1 };
  if (f.period === "ytd") return { from: `${today.slice(0, 4)}-01-01`, to: today, months: Number(today.slice(5, 7)) };
  if (f.period === "all") {
    const first = monthOf(firstFlow ?? today);
    return { from: `${first}-01`, to: today, months: monthsBetween(first, month) + 1 };
  }
  const back = MONTHS_BACK[f.period] ?? 12;
  return { from: `${addMonths(month, -(back - 1))}-01`, to: today, months: back };
}

function previousOf(f: Filters, w: Window): Window | null {
  if (f.period === "all") return null;
  if (f.period === "ytd") return { from: `${Number(w.to.slice(0, 4)) - 1}-01-01`, to: sameDayMonthsBefore(w.to, 12), months: w.months };
  if (f.period === "month") return { from: `${addMonths(monthOf(w.from), -1)}-01`, to: sameDayMonthsBefore(w.to, 1), months: 1 };
  if (f.period === "custom") {
    const span = daysBetween(w.from, w.to);
    const to = addDays(w.from, -1);
    return { from: addDays(to, -span), to, months: monthsBetween(monthOf(addDays(to, -span)), monthOf(to)) + 1 };
  }
  const from = `${addMonths(monthOf(w.from), -w.months)}-01`;
  return { from, to: addDays(w.from, -1), months: w.months };
}

const within = (date: string, w: Window) => date >= w.from && date <= w.to;

// ---------------------------------------------------------------- dias

type Day = { date: string; portfolioId: string; buys: Entry[]; withdrawals: Entry[]; bought: number; withdrawn: number };

/** As compras e retiradas que passam pelos filtros de item, juntas por dia × carteira. */
function daysOf(entries: readonly Entry[], f: Filters, options?: { withAsset?: boolean; withOrigin?: boolean }): Day[] {
  const byKey = new Map<string, Day>();
  for (const e of entries) {
    if (e.removed || !(isBuy(e) || isWithdrawal(e)) || !itemMatches(e, f, options)) continue;
    const key = `${e.date}:${e.portfolioId}`;
    const day = byKey.get(key) ?? { date: e.date, portfolioId: e.portfolioId, buys: [], withdrawals: [], bought: 0, withdrawn: 0 };
    if (isBuy(e)) {
      day.buys.push(e);
      day.bought = round2(day.bought + e.value);
    } else {
      day.withdrawals.push(e);
      day.withdrawn = round2(day.withdrawn + e.value);
    }
    byKey.set(key, day);
  }
  return [...byKey.values()];
}

const isContribution = (d: Day) => d.buys.length > 0;

/** O valor do aporte vale só para dias com compra; o dia só de retirada passa sem o filtro de valor. */
const valueOk = (d: Day, f: Filters) => !isContribution(d) || valueMatches(d.bought, f);

function median(values: readonly number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? (sorted[mid] ?? 0) : round2(((sorted[mid - 1] ?? 0) + (sorted[mid] ?? 0)) / 2);
}

function largestOf(days: readonly Day[]): ContributionTotals["largest"] {
  const best = days.reduce<Day | null>((top, d) => (top === null || d.bought > top.bought ? d : top), null);
  return best ? { date: best.date, portfolio_id: best.portfolioId, value: best.bought } : null;
}

/** Meses seguidos com aporte até o último mês fechado (ou até o de hoje, se ele já teve). */
function streakOf(history: readonly ContributionHistoryMonth[], today: string): ContributionTotals["streak"] {
  const withAporte = new Set(history.filter((m) => m.contributions > 0).map((m) => m.month));
  let month = withAporte.has(monthOf(today)) ? monthOf(today) : addMonths(monthOf(today), -1);
  const until = month;
  let count = 0;
  while (withAporte.has(month)) {
    count += 1;
    month = addMonths(month, -1);
  }
  return count === 0 ? null : { months: count, until };
}

function lastOf(days: readonly Day[]): ContributionTotals["last"] {
  const last = days.filter(isContribution).reduce<Day | null>((top, d) => (top === null || d.date > top.date ? d : top), null);
  return last ? { date: last.date, portfolio_id: last.portfolioId, value: last.bought } : null;
}

type Totals = Omit<ContributionTotals, "contributions_unfiltered" | "streak" | "last">;

function totalsOf(days: readonly Day[], months: number): Totals {
  const contributions = days.filter(isContribution);
  const bought = round2(contributions.reduce((sum, d) => sum + d.bought, 0));
  const withdrawn = round2(days.reduce((sum, d) => sum + d.withdrawn, 0));
  const buys = contributions.flatMap((d) => d.buys);
  return {
    contributions: contributions.length,
    buys: buys.length,
    assets: new Set(buys.map((e) => e.symbol ?? e.transaction.asset_id ?? e.displayName)).size,
    bought,
    fees: round2(buys.reduce((sum, e) => sum + e.feesBrl, 0)),
    withdrawn,
    net: round2(bought - withdrawn),
    mean: contributions.length === 0 ? null : round2(bought / contributions.length),
    median: median(contributions.map((d) => d.bought)),
    monthly_mean: months === 0 ? 0 : round2(bought / months),
    largest: largestOf(contributions),
    months_with: new Set(contributions.map((d) => monthOf(d.date))).size,
    months_total: months,
  };
}

function monthRow(month: string, days: readonly Day[]): ContributionHistoryMonth {
  const inMonth = days.filter((d) => monthOf(d.date) === month);
  const bought = round2(inMonth.filter(isContribution).reduce((sum, d) => sum + d.bought, 0));
  const withdrawn = round2(inMonth.reduce((sum, d) => sum + d.withdrawn, 0));
  return { month, bought, withdrawn, net: round2(bought - withdrawn), contributions: inMonth.filter(isContribution).length, until: null };
}

function monthList(first: string, last: string): string[] {
  const list: string[] = [];
  for (let month = first; month <= last; month = addMonths(month, 1)) list.push(month);
  return list;
}

function sumBy<K extends string>(entries: readonly Entry[], key: (e: Entry) => K): Partial<Record<K, number>> {
  const out: Partial<Record<K, number>> = {};
  for (const e of entries) out[key(e)] = round2((out[key(e)] ?? 0) + e.value);
  return out;
}

function monthsOf(days: readonly Day[], w: Window, all: boolean): ContributionMonth[] {
  return monthList(monthOf(w.from), monthOf(w.to)).map((month) => {
    const inMonth = days.filter((d) => monthOf(d.date) === month && isContribution(d));
    const partial = month === monthOf(w.to) && w.to < lastDayOf(month);
    return {
      ...monthRow(month, days),
      until: partial ? w.to : null,
      by_class: sumBy(inMonth.flatMap((d) => d.buys), (e) => e.assetClass),
      by_portfolio: all ? sumBy(inMonth.flatMap((d) => d.buys), (e) => e.portfolioId) : null,
    };
  });
}

function rollingOf(history: readonly ContributionHistoryMonth[]): ContributionsOverview["rolling_12m"] {
  return history.slice(11).map((row, index) => {
    const window = history.slice(index, index + 12);
    return { month: row.month, bought: round2(window.reduce((s, m) => s + m.bought, 0)), net: round2(window.reduce((s, m) => s + m.net, 0)) };
  });
}

// ---------------------------------------------------------------- explorador

type GroupAcc = { bought: number; withdrawn: number; days: Set<string>; last: string | null; quantity: number; paid: number; sample: Entry };

function groupBy(days: readonly Day[], key: (e: Entry) => string): Map<string, GroupAcc> {
  const groups = new Map<string, GroupAcc>();
  const touch = (e: Entry) => {
    const id = key(e);
    const acc = groups.get(id) ?? { bought: 0, withdrawn: 0, days: new Set<string>(), last: null, quantity: 0, paid: 0, sample: e };
    groups.set(id, acc);
    return acc;
  };
  for (const day of days) {
    for (const e of day.buys) {
      const acc = touch(e);
      acc.bought = round2(acc.bought + e.value);
      acc.days.add(`${day.date}:${day.portfolioId}`);
      acc.last = acc.last === null || e.date > acc.last ? e.date : acc.last;
      acc.quantity += e.transaction.quantity;
      acc.paid += e.transaction.quantity * (e.transaction.unit_price ?? 0) * (e.transaction.fx_rate ?? 1);
    }
    for (const e of day.withdrawals) touch(e).withdrawn = round2(touch(e).withdrawn + e.value);
  }
  return groups;
}

function groupBase(acc: GroupAcc, total: number) {
  const count = acc.days.size;
  return {
    bought: acc.bought,
    share: total > 0 ? Math.round((acc.bought / total) * 1000) / 10 : 0,
    contributions: count,
    mean: count === 0 ? null : round2(acc.bought / count),
    last: acc.last,
  };
}

const byBoughtDesc = <T extends { bought: number }>(rows: T[]) => rows.sort((a, b) => b.bought - a.bought);

function explorerOf(days: readonly Day[], all: boolean) {
  const total = round2(days.filter(isContribution).reduce((s, d) => s + d.bought, 0));
  const classes = groupBy(days, (e) => e.assetClass);
  // O mesmo símbolo junta as carteiras; sem símbolo, cada ativo pelo id (como o servidor).
  const assets = groupBy(days, (e) => (e.symbol ? `s:${e.symbol.toUpperCase()}` : `i:${e.transaction.asset_id ?? e.transaction.id}`));
  const portfolios = groupBy(days, (e) => e.portfolioId);
  const by_class: ContributionByClass[] = byBoughtDesc(
    [...classes.values()].filter((g) => g.bought > 0).map((g) => ({ asset_class: g.sample.assetClass, withdrawn: g.withdrawn, ...groupBase(g, total) })),
  );
  const by_asset: ContributionByAsset[] = byBoughtDesc(
    [...assets.values()]
      .filter((g) => g.bought > 0)
      .map((g) => ({
        symbol: g.sample.symbol,
        asset_id: g.sample.symbol ? null : g.sample.transaction.asset_id,
        asset_class: g.sample.assetClass,
        display_name: g.sample.displayName,
        unit: g.sample.unit,
        listed_on_b3: g.sample.listedOnB3,
        treasury: g.sample.treasury,
        quantity: g.sample.unit === "value" ? null : g.quantity,
        purchase_average_price: g.sample.unit !== "value" && g.quantity > 0 ? round2(g.paid / g.quantity) : null,
        ...groupBase(g, total),
      })),
  );
  const by_portfolio: ContributionByPortfolio[] | null = all
    ? byBoughtDesc([...portfolios.values()].filter((g) => g.bought > 0).map((g) => ({ portfolio_id: g.sample.portfolioId, withdrawn: g.withdrawn, ...groupBase(g, total) })))
    : null;
  return { by_class, by_asset, by_portfolio };
}

// ---------------------------------------------------------------- visão geral

function openingOf(entries: readonly Entry[]): ContributionOpening | null {
  const openings = entries.filter((e) => e.kind === "opening" && !e.removed);
  if (openings.length === 0) return null;
  const dates = openings.map((e) => e.date).sort((a, b) => a.localeCompare(b));
  return {
    entries: openings.length,
    assets: new Set(openings.map((e) => e.transaction.asset_id)).size,
    first: dates[0] ?? "",
    last: dates.at(-1) ?? "",
    value_at_day_price: round2(openings.reduce((s, e) => s + e.value, 0)),
    unpriced_assets: new Set(openings.filter((e) => e.value === 0).map((e) => e.transaction.asset_id)).size,
    unknown_cost_assets: new Set(openings.filter((e) => e.transaction.unit_price === null).map((e) => e.transaction.asset_id)).size,
  };
}

function bridgesOf(entries: readonly Entry[], w: Window, net: number, days: readonly Day[], today: string): ContributionsOverview["bridges"] {
  const inWindow = entries.filter((e) => !e.removed && within(e.date, w));
  const opening = round2(inWindow.filter((e) => e.kind === "opening").reduce((s, e) => s + e.value, 0));
  const transfers = round2(inWindow.filter(isTransfer).reduce((s, e) => s + (e.kind === "transfer_in" ? e.value : -e.value), 0));
  const adjustments = 0;
  const year: Window = { from: `${addMonths(monthOf(today), -11)}-01`, to: today, months: 12 };
  const net12 = days.filter((d) => within(d.date, year)).reduce((s, d) => s + d.bought - d.withdrawn, 0);
  return {
    performance: { contributions: round2(net + opening + adjustments + transfers), net, opening, adjustments, transfers, other: 0 },
    objectives_monthly: { value: round2(net12 / 12), months: 12, reinvest_income: true },
  };
}

function previousTotalsOf(days: readonly Day[], previous: Window | null, f: Filters): ContributionPreviousTotals | null {
  if (previous === null) return null;
  const t = totalsOf(days.filter((d) => within(d.date, previous) && valueOk(d, f)), previous.months);
  return {
    contributions: t.contributions,
    bought: t.bought,
    withdrawn: t.withdrawn,
    net: t.net,
    mean: t.mean,
    median: t.median,
    monthly_mean: t.monthly_mean,
    months_with: t.months_with,
    months_total: previous.months,
  };
}


function allEntries(sources: ContributionSources): Entry[] {
  return sources.ledgers.flatMap(readLedger);
}

export function overviewOf(sources: ContributionSources, params: URLSearchParams, ctx: FakeContext): ContributionsOverview | Problem {
  const unknown = unknownField(params, FILTER_FIELDS);
  if (unknown) return { error: unknown };
  const f = readFilters(params, ctx.today);
  if ("error" in f) return f;
  const stranger = unknownAsset(f, sources);
  if (stranger) return stranger;
  const entries = allEntries(sources);
  const firstBuy = firstBuyOf(entries);
  const w = windowOf(f, ctx.today, firstFlowOf(entries));
  const previous = previousOf(f, w);
  const firstEntry = entries.filter((e) => !e.removed).reduce<string | null>((first, e) => (first === null || e.date < first ? e.date : first), null);
  const everyDay = daysOf(entries, f).filter((d) => valueOk(d, f));
  const days = everyDay.filter((d) => within(d.date, w));
  const historyMonths = firstBuy ? monthList(monthOf(firstBuy), monthOf(ctx.today)) : [];
  const history = historyMonths.map((m) => monthRow(m, everyDay));
  const totals = totalsOf(days, w.months);
  const unfiltered = daysOf(entries, { ...f, assetClass: null, symbol: null, assetId: null, origins: [] }).filter((d) => within(d.date, w) && isContribution(d));
  const explorerDays = daysOf(entries, f, { withAsset: false }).filter((d) => within(d.date, w) && valueOk(d, f));
  const originDays = daysOf(entries, f, { withOrigin: false }).filter((d) => within(d.date, w));
  const inWindow = entries.filter((e) => within(e.date, w));
  const result: ContributionsOverview = {
    today: ctx.today,
    period: { key: f.period, from: w.from, to: w.to, months: w.months },
    previous: previous ? { from: previous.from, to: previous.to, covered: firstEntry !== null && firstEntry <= previous.from } : null,
    first_buy: firstBuy,
    filtered: isFiltered(f),
    totals: { ...totals, contributions_unfiltered: unfiltered.length, streak: streakOf(history, ctx.today), last: lastOf(everyDay) },
    previous_totals: previousTotalsOf(daysOf(entries, f), previous, f),
    months: monthsOf(days, w, sources.all),
    history,
    rolling_12m: rollingOf(history),
    points: days.filter(isContribution).map((d) => ({ date: d.date, portfolio_id: d.portfolioId, value: d.bought })),
    ...explorerOf(explorerDays, sources.all),
    origins: {
      b3: originDays.flatMap((d) => d.buys).filter((e) => e.origin === "b3").length,
      manual: originDays.flatMap((d) => d.buys).filter((e) => e.origin === "manual").length,
      aportar: originDays.flatMap((d) => d.buys).filter((e) => e.origin === "aportar").length,
    },
    references: [...ctx.references],
    opening: openingOf(entries),
    excluded: {
      corporate_events: inWindow.filter((e) => isCorporate(e) && !e.removed).length,
      adjustments: inWindow.filter((e) => e.kind === "adjustment" && !e.removed).length,
      transfers: new Set(inWindow.filter((e) => isTransfer(e) && !e.removed).map((e) => e.transaction.transfer_id ?? e.transaction.id)).size,
      removed_assets: new Set(inWindow.filter((e) => e.removed).map((e) => e.symbol ?? e.transaction.id)).size,
    },
    bridges: isFiltered(f) ? null : bridgesOf(entries, w, totals.net, days, ctx.today),
  };
  return result;
}

// ---------------------------------------------------------------- a lista

type ListQuery = {
  kinds: Set<string>;
  include: Set<string>;
  sort: string;
  direction: Direction;
  page: number;
  pageSize: number;
};

const DAY_SORT: Readonly<Record<string, Direction>> = { date: "desc", bought: "desc", net: "desc", items: "desc", portfolio: "asc" };
const ENTRY_SORT: Readonly<Record<string, Direction>> = {
  date: "desc",
  symbol: "asc",
  asset_class: "asc",
  kind: "asc",
  quantity: "desc",
  unit_price: "desc",
  fees: "desc",
  value: "desc",
  origin: "asc",
  portfolio: "asc",
};

function readList(params: URLSearchParams, keys: Readonly<Record<string, Direction>>): ListQuery | Problem {
  // As mesmas mensagens das outras listas do servidor (`direction` sozinho é recusado).
  const order = readSortQuery(params, keys);
  if (order !== null && "error" in order) return order;
  const { sort, direction } = order ?? { sort: "date", direction: keys.date ?? "desc" };
  const kinds = (params.get("kinds") ?? "buy,withdrawal,amortization").split(",").filter(Boolean);
  const wrongKind = kinds.find((k) => !["buy", "withdrawal", "amortization"].includes(k));
  if (wrongKind) return { error: `Valor desconhecido em kinds: ${wrongKind}.` };
  const include = (params.get("include") ?? "").split(",").filter(Boolean);
  const wrongInclude = include.find((k) => !["opening", "transfers"].includes(k));
  if (wrongInclude) return { error: `Valor desconhecido em include: ${wrongInclude}.` };
  const page = Number(params.get("page") ?? "1");
  const pageSize = Number(params.get("page_size") ?? "50");
  if (!Number.isInteger(page) || page < 1) return { error: "page começa em 1." };
  if (!Number.isInteger(pageSize) || pageSize < 1 || pageSize > 100) return { error: "page_size vai de 1 a 100." };
  return { kinds: new Set(kinds), include: new Set(include), sort, direction, page, pageSize };
}

const ENTRY_KIND_OF: Partial<Record<Transaction["kind"], ContributionEntryKind>> = {
  buy: "buy",
  sell: "sell",
  redemption: "redemption",
  amortization: "amortization",
  opening: "opening",
  transfer_in: "transfer_in",
  transfer_out: "transfer_out",
};

/** A outra perna de uma transferência, em qualquer carteira. */
function transferOf(e: Entry, sources: ContributionSources): ContributionItem["transfer"] {
  const id = e.transaction.transfer_id;
  if (!id) return null;
  const peer = sources.everyone.find((l) => l.portfolioId !== e.portfolioId && l.transactions.some((t) => t.transfer_id === id));
  const other = peer?.portfolioId ?? e.portfolioId;
  return e.kind === "transfer_out" ? { from_portfolio_id: e.portfolioId, to_portfolio_id: other } : { from_portfolio_id: other, to_portfolio_id: e.portfolioId };
}

/** O valor com o sinal do caminho: retirada e transferência que sai, negativas; sem preço (saldo inicial ou transferência de custo desconhecido), `null`. */
function signedValue(e: Entry): number | null {
  const priceless = (e.kind === "opening" || isTransfer(e)) && e.transaction.unit_price === null;
  if (priceless) return null;
  return isWithdrawal(e) || e.kind === "transfer_out" ? -e.value : e.value;
}

function itemOf(e: Entry, sources: ContributionSources): ContributionItem {
  const t = e.transaction;
  return {
    transaction_id: t.id,
    asset_id: t.asset_id,
    symbol: e.symbol,
    display_name: e.displayName,
    asset_class: e.assetClass,
    unit: e.unit,
    listed_on_b3: e.listedOnB3,
    treasury: e.treasury,
    kind: ENTRY_KIND_OF[t.kind] ?? "buy",
    quantity: t.quantity,
    unit_price: t.unit_price,
    currency: t.currency,
    fx_rate: t.fx_rate,
    fees: t.fees,
    value: signedValue(e),
    origin: e.origin,
    matched_b3: e.origin !== "b3" && t.external_ref !== null,
    contribution_id: t.contribution_id,
    transfer: isTransfer(e) ? transferOf(e, sources) : null,
  };
}

const withdrawalKind = (e: Entry) => (e.kind === "amortization" ? "amortization" : "withdrawal");

function registrationsOf(entries: readonly Entry[], sources: ContributionSources): ContributionDay["registrations"] {
  const ids = [...new Set(entries.map((e) => e.transaction.contribution_id).filter((id): id is string => id !== null))];
  return ids.flatMap((id) => {
    const found = sources.ledgers.flatMap((l) => l.registrations).find((r) => r.id === id);
    return found ? [{ id, created_at: found.created_at, amount: found.amount, cash_used: found.cash_used, strategy: found.strategy ?? null }] : [];
  });
}

/**
 * Um bloco de aporte ou retirada: os itens dos tipos ligados; o tipo e o
 * dinheiro são do dia inteiro (com os filtros), como no servidor: o dia de
 * troca continua um aporte quando só as vendas estão à vista.
 */
function contributionDay(day: Day, q: ListQuery, sources: ContributionSources): ContributionDay | null {
  const buys = q.kinds.has("buy") ? [...day.buys].sort((a, b) => b.value - a.value) : [];
  const withdrawals = day.withdrawals.filter((e) => q.kinds.has(withdrawalKind(e))).sort((a, b) => b.value - a.value);
  const items = [...buys, ...withdrawals];
  if (items.length === 0) return null;
  return {
    key: `${day.date}:${day.portfolioId}`,
    date: day.date,
    portfolio_id: day.portfolioId,
    kind: isContribution(day) ? "contribution" : "withdrawal",
    bought: day.bought,
    withdrawn: day.withdrawn,
    net: round2(day.bought - day.withdrawn),
    fees: round2(day.buys.reduce((s, e) => s + e.feesBrl, 0)),
    origins: [...new Set(items.map((e) => e.origin))],
    sold_same_day: isContribution(day) && day.withdrawals.some((e) => e.kind !== "amortization"),
    registrations: registrationsOf(buys, sources),
    items: items.map((e) => itemOf(e, sources)),
  };
}

/**
 * Os blocos que só aparecem a pedido: o saldo inicial de cada dia × carteira e
 * as transferências. Numa carteira, a perna dela; em "Todas", as transferências
 * de um dia num bloco só, sem carteira, cada uma um item `transfer`. Sem
 * aportado nem líquido (`null`).
 */
function extraDays(entries: readonly Entry[], kind: "opening" | "transfer", sources: ContributionSources): ContributionDay[] {
  const picked = entries.filter((e) => (kind === "opening" ? e.kind === "opening" : isTransfer(e)));
  const merged = kind === "transfer" && sources.all;
  const byKey = new Map<string, Entry[]>();
  for (const e of picked) {
    if (merged && e.kind === "transfer_in" && e.transaction.transfer_id) continue;
    const key = merged ? `${e.date}:all:transfer` : `${e.date}:${e.portfolioId}:${kind}`;
    byKey.set(key, [...(byKey.get(key) ?? []), e]);
  }
  return [...byKey.entries()].map(([key, list]) => {
    const first = list[0] as Entry;
    return {
      key,
      date: first.date,
      portfolio_id: merged ? null : first.portfolioId,
      kind,
      bought: null,
      withdrawn: null,
      net: null,
      fees: null,
      origins: [...new Set(list.map((e) => e.origin))],
      sold_same_day: false,
      registrations: [],
      items: list.map((e) => (merged ? mergedTransfer(itemOf(e, sources)) : itemOf(e, sources))),
    };
  });
}

/** A transferência de "Todas": um item só, sem o sinal de uma das pernas. */
function mergedTransfer(item: ContributionItem): ContributionItem {
  return { ...item, kind: "transfer", value: item.value === null ? null : Math.abs(item.value) };
}

type ListBase = { f: Filters; q: ListQuery; w: Window; days: ContributionDay[]; kinds: ContributionKindCounts };

function listBase(sources: ContributionSources, params: URLSearchParams, ctx: FakeContext, keys: Readonly<Record<string, Direction>>): ListBase | Problem {
  const unknown = unknownField(params, LIST_FIELDS);
  if (unknown) return { error: unknown };
  const f = readFilters(params, ctx.today);
  if ("error" in f) return f;
  const q = readList(params, keys);
  if ("error" in q) return q;
  const stranger = unknownAsset(f, sources);
  if (stranger) return stranger;
  const entries = allEntries(sources);
  const w = windowOf(f, ctx.today, firstFlowOf(entries));
  const base = daysOf(entries, f).filter((d) => within(d.date, w) && valueOk(d, f));
  // Classe, ativo e origem cortam também o saldo inicial e a transferência, como no servidor.
  const extras = entries.filter((e) => !e.removed && within(e.date, w) && itemMatches(e, f));
  const days = [
    ...base.map((d) => contributionDay(d, q, sources)).filter((d): d is ContributionDay => d !== null),
    ...(q.include.has("opening") ? extraDays(extras, "opening", sources) : []),
    ...(q.include.has("transfers") ? extraDays(extras, "transfer", sources) : []),
  ];
  const all = base.flatMap((d) => [...d.buys, ...d.withdrawals]);
  const kinds: ContributionKindCounts = {
    buy: all.filter(isBuy).length,
    withdrawal: all.filter((e) => e.kind === "sell" || e.kind === "redemption").length,
    amortization: all.filter((e) => e.kind === "amortization").length,
    opening: extras.filter((e) => e.kind === "opening").length,
    transfers: extras.filter((e) => isTransfer(e) && !(sources.all && e.kind === "transfer_in")).length,
  };
  return { f, q, w, days, kinds };
}

function page<T>(rows: readonly T[], q: ListQuery): T[] {
  return rows.slice((q.page - 1) * q.pageSize, q.page * q.pageSize);
}

function dayValue(day: ContributionDay, sort: string, names: ReadonlyMap<string, string>): number | string | null {
  if (sort === "bought") return day.bought;
  if (sort === "net") return day.net;
  if (sort === "items") return day.items.length;
  if (sort === "portfolio") return day.portfolio_id === null ? null : (names.get(day.portfolio_id) ?? null);
  return day.date;
}

export function daysOfRequest(sources: ContributionSources, params: URLSearchParams, ctx: FakeContext): ContributionDaysPage | Problem {
  const base = listBase(sources, params, ctx, DAY_SORT);
  if ("error" in base) return base;
  const { q, days, kinds } = base;
  // Empate fica na ordem de sempre (a data, do mais novo para o mais velho).
  const byDate = sortedBy(days, "desc", (d) => d.date);
  const ordered = sortedBy(byDate, q.direction, (d) => dayValue(d, q.sort, sources.names));
  const counts: ContributionDayCounts = { contribution: 0, withdrawal: 0, opening: 0, transfer: 0 };
  for (const day of days) counts[day.kind] += 1;
  return { total: ordered.length, page: q.page, page_size: q.pageSize, sort: q.sort, direction: q.direction, kinds, counts, days: page(ordered, q) };
}

/*
 * As ordens fixas de `GET /contributions/entries` (docs/api.md): o tipo, a
 * classe e a origem pela posição na ordem; fora dela (a transferência inteira
 * de "Todas") vai para o fim nos dois sentidos. Preço e taxas em reais.
 */
const KIND_RANK: readonly ContributionEntryKind[] = ["buy", "sell", "redemption", "amortization", "opening", "transfer_in", "transfer_out"];

function rankOf<T>(order: readonly T[], value: T): number | null {
  const index = order.indexOf(value);
  return index === -1 ? null : index;
}

const reais = (amount: number, e: ContributionEntry) => amount * (e.fx_rate ?? 1);

function entryValueOf(e: ContributionEntry, sort: string, names: ReadonlyMap<string, string>): number | string | null {
  switch (sort) {
    case "symbol":
      return e.symbol ?? e.display_name;
    case "asset_class":
      return rankOf(ASSET_CLASSES, e.asset_class);
    case "kind":
      return rankOf(KIND_RANK, e.kind);
    case "quantity":
      return e.quantity;
    case "unit_price":
      return e.unit_price === null ? null : reais(e.unit_price, e);
    case "fees":
      return reais(e.fees, e);
    case "value":
      return e.value;
    case "origin":
      return rankOf(CONTRIBUTION_ORIGINS, e.origin);
    case "portfolio":
      return e.portfolio_id === null ? null : (names.get(e.portfolio_id) ?? null);
    default:
      return e.date;
  }
}

export function entriesOfRequest(sources: ContributionSources, params: URLSearchParams, ctx: FakeContext): ContributionEntriesPage | Problem {
  const base = listBase(sources, params, ctx, ENTRY_SORT);
  if ("error" in base) return base;
  const { q, days, kinds } = base;
  const entries: ContributionEntry[] = sortedBy(days, "desc", (d) => d.date).flatMap((d) => d.items.map((item) => ({ ...item, date: d.date, portfolio_id: d.portfolio_id })));
  const ordered = sortedBy(entries, q.direction, (e) => entryValueOf(e, q.sort, sources.names));
  return { total: ordered.length, page: q.page, page_size: q.pageSize, sort: q.sort, direction: q.direction, kinds, entries: page(ordered, q) };
}
