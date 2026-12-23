import type {
  MarketMovements,
  MovementCoverage,
  MovementGroup,
  MovementGroupSummary,
  MovementRow,
  MovementSector,
  MovementSession,
  PeriodDays,
  PortfolioMovement,
  Reading,
  SessionCount,
  SessionState,
  UncoveredCount,
} from "../../api/movementTypes";
import { isoDay } from "../../lib/dates";
import { formatPercent, joinNames, plural } from "../../lib/format";
import {
  changeText,
  countText,
  COVERAGE_NOUN,
  COVERAGE_TEXT,
  GROUP_LABEL,
  hasReading,
  isFlat,
  isUnusual,
  movedBy,
  moveText,
  onSessionDay,
  shortDay,
  timesText,
  weekdayShort,
} from "./movementText";

/*
 * As frases da página "Movimentos: euforia e pânico" e do bloco da Carteira:
 * uma função pura por título. "Alta" e "queda" seguem a variação do fechamento
 * que a pessoa vê, nunca o sinal contra o mercado.
 */

/** Entre uma medida e outra: o "·" fica no fim da linha de cima, nunca no começo da de baixo. */
export const PART_BREAK = "\u00a0· ";

/** O recorte da página: os dois grupos ou um. */
export type GroupFilter = "all" | MovementGroup;

export function inGroup(filter: GroupFilter, group: MovementGroup): boolean {
  return filter === "all" || filter === group;
}

const PAPERS: Record<GroupFilter, [string, string]> = {
  all: ["papel", "papéis"],
  stocks: ["ação", "ações"],
  funds: ["FII", "FIIs"],
};

/** "1 papel", "45 papéis", "3 FIIs". */
export function papersText(count: number, filter: GroupFilter = "all"): string {
  return `${countText(count)} ${plural(count, PAPERS[filter])}`;
}

const HALF_OF: Record<MovementGroup, string> = { stocks: "metade das ações", funds: "metade dos FIIs" };

/** A partir de quantas vezes o dia comum dele o mercado vira a notícia. */
const MARKET_DAY = 2;

/** Os grupos em que o mercado inteiro se mexeu. */
export function marketDays(groups: readonly MovementGroupSummary[], filter: GroupFilter): MovementGroupSummary[] {
  return groups.filter((g) => inGroup(filter, g.group) && (g.market_times_usual ?? 0) >= MARKET_DAY && g.market_change_percent !== null);
}

function marketSubject([only, other]: readonly MovementGroupSummary[]): string {
  if (!only || other) return "O mercado inteiro";
  return only.group === "stocks" ? "O mercado de ações" : "O mercado de FIIs";
}

const fell = (change: number | null) => (change ?? 0) < 0;
const verbOf = (down: boolean) => (down ? "caiu" : "subiu");

/** "caiu 6,08% ou mais"; o segundo grupo, indo para o mesmo lado, não repete o verbo. */
function halfDid(change: number | null, repeats: boolean): string {
  const amount = `${moveText(change ?? 0)} ou mais`;
  return repeats ? `, ${amount}` : ` ${verbOf(fell(change))} ${amount}`;
}

/** O mercado primeiro: quanto a metade de cada grupo andou. */
export function marketDayText(groups: readonly MovementGroupSummary[], filter: GroupFilter, session: string, today: string): string | null {
  const days = marketDays(groups, filter);
  const [first] = days;
  if (!first) return null;
  const down = fell(first.market_change_percent);
  const together = days.every((g) => fell(g.market_change_percent) === down);
  const parts = days.map((g, index) => HALF_OF[g.group] + halfDid(g.market_change_percent, index > 0 && together));
  const did = together ? verbOf(down) : "se mexeu muito";
  return `${marketSubject(days)} ${did} ${onSessionDay(session, today)}: ${parts.join(", e ")}.`;
}

export type ReadingCounts = Record<Reading, number>;

/** Quantos papéis em cada leitura, no recorte. */
export function readingCounts(rows: readonly MovementRow[]): ReadingCounts {
  const counts: ReadingCounts = { euphoria: 0, panic: 0, backed: 0, few_trades: 0, fragile: 0, with_market: 0, common: 0, no_reading: 0, no_trade: 0 };
  for (const row of rows) counts[row.reading] += 1;
  return counts;
}

export function unusualCount(rows: readonly MovementRow[]): number {
  return rows.filter((row) => isUnusual(row.reading)).length;
}

function extremesText({ euphoria, panic }: Pick<SessionCount, "euphoria" | "panic">): string {
  if (euphoria === 0 && panic === 0) return "nenhum em euforia nem em pânico";
  if (euphoria === 0) return `nenhum em euforia e ${panic} em pânico`;
  if (panic === 0) return `${euphoria} em euforia e nenhum em pânico`;
  return `${euphoria} em euforia e ${panic} em pânico`;
}

/** A resposta do cabeçalho: o mercado, quando ele é a notícia, e quantos se mexeram fora do comum. */
export function marketAnswer(data: Pick<MarketMovements, "groups" | "rows" | "session">, filter: GroupFilter, today: string): string {
  if (data.session === null) return "";
  const rows = data.rows.filter((row) => inGroup(filter, row.group));
  const base = rows.filter((row) => hasReading(row.reading)).length;
  const unusual = unusualCount(rows);
  const market = marketDayText(data.groups, filter, data.session, today);
  const when = market === null ? ` ${onSessionDay(data.session, today)}` : "";
  const how = market === null ? "fora do comum" : "de um jeito diferente do mercado";
  const lead = market === null ? "" : `${market} `;
  if (unusual === 0) return `${lead}${filter === "stocks" ? "Nenhuma" : "Nenhum"} de ${papersText(base, filter)} se mexeu ${how}${when}.`;
  const counts = readingCounts(rows);
  const verb = unusual === 1 ? "se mexeu" : "se mexeram";
  return `${lead}${countText(unusual)} de ${papersText(base, filter)} ${verb} ${how}${when}: ${extremesText(counts)}.`;
}

/** Os dias úteis entre o último pregão lido e hoje: havendo um, o arquivo que falta não é o de hoje. */
function skipsWeekday(from: string, to: string): boolean {
  const day = new Date(`${from}T12:00:00Z`);
  day.setUTCDate(day.getUTCDate() + 1);
  while (day.toISOString().slice(0, 10) < to) {
    const week = day.getUTCDay();
    if (week !== 0 && week !== 6) return true;
    day.setUTCDate(day.getUTCDate() + 1);
  }
  return false;
}

/** A linha sob a resposta: por que o pregão de hoje ainda não está aqui; `null` quando não há o que dizer. */
export function pageMomentText(state: SessionState): string | null {
  if (state.state === "open") return "O pregão de hoje está em andamento: a leitura dele sai à noite. Agora, as altas e baixas dos seus ativos estão na";
  if (state.state === "idle") return null;
  const late = state.closure !== null || (state.last_session !== null && skipsWeekday(state.last_session, state.today));
  return late
    ? "A leitura do último pregão ainda não saiu: a B3 não publicou o arquivo desse dia."
    : "O pregão de hoje fechou. A leitura sai à noite, quando a B3 publicar o arquivo do dia.";
}

/* ---------- O dia ---------- */

export type DirectionCounts = { up: number; down: number; flat: number };

/** Quantos subiram, caíram e ficaram igual, entre os que têm leitura. */
export function directionCounts(rows: readonly MovementRow[]): DirectionCounts {
  const counts: DirectionCounts = { up: 0, down: 0, flat: 0 };
  for (const { reading, change_percent: change } of rows) {
    if (!hasReading(reading) || change === null) continue;
    if (isFlat(change)) counts.flat += 1;
    else if (change > 0) counts.up += 1;
    else counts.down += 1;
  }
  return counts;
}

/** "Ações: 168 subiram, 129 caíram e 13 não mudaram"; sem nenhum parado, a última parte sai. */
export function dayTitle(group: MovementGroup, { up, down, flat }: DirectionCounts): string {
  const parts = [`${countText(up)} ${plural(up, ["subiu", "subiram"])}`, `${countText(down)} ${plural(down, ["caiu", "caíram"])}`];
  if (flat > 0) parts.push(`${countText(flat)} não ${plural(flat, ["mudou", "mudaram"])}`);
  return `${GROUP_LABEL[group]}: ${joinNames(parts)}`;
}

/** O volume do grupo é o do papel do meio, não a soma: o termo diz de quem é o número. */
export const MIDDLE_VOLUME = { word: "volume do papel do meio", id: "volume-do-meio" } as const;

/** "Metade subiu 0,41% ou mais · volume do papel do meio: 1,1 vez o normal dele". */
export function dayDetail(summary: MovementGroupSummary): string {
  const market = summary.market_change_percent;
  const parts: string[] = [];
  if (market !== null) parts.push(isFlat(market) ? "O papel do meio da fila ficou no mesmo lugar" : `Metade ${movedBy(market)} ou mais`);
  if (summary.volume_ratio !== null) parts.push(`${MIDDLE_VOLUME.word}: ${timesText(summary.volume_ratio)} o normal dele`);
  return parts.join(PART_BREAK);
}

/** "alta forte com volume 4%, queda 1%": as contagens do servidor em % do grupo. */
export function strongText({ strong_up, strong_down, strong_base }: MovementGroupSummary): string {
  if (strong_base === 0) return "";
  const share = (count: number) => formatPercent((count / strong_base) * 100, 0);
  return `alta forte com volume ${share(strong_up)}, queda ${share(strong_down)}`;
}

/* ---------- Os 60 pregões ---------- */

/** O recorte de um pregão nos grupos da página. */
export function sessionCount(session: MovementSession, filter: GroupFilter): SessionCount {
  const total: SessionCount = { unusual_up: 0, unusual_down: 0, unusual_flat: 0, euphoria: 0, panic: 0 };
  for (const group of ["stocks", "funds"] as const) {
    const count = session[group];
    if (!count || !inGroup(filter, group)) continue;
    total.unusual_up += count.unusual_up;
    total.unusual_down += count.unusual_down;
    total.unusual_flat += count.unusual_flat;
    total.euphoria += count.euphoria;
    total.panic += count.panic;
  }
  return total;
}

export function totalUnusual({ unusual_up, unusual_down, unusual_flat }: SessionCount): number {
  return unusual_up + unusual_down + unusual_flat;
}

export function median(values: readonly number[]): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  if (sorted.length % 2 === 1) return sorted[middle] ?? 0;
  return ((sorted[middle - 1] ?? 0) + (sorted[middle] ?? 0)) / 2;
}

/** O pregão contra a metade dos 60: "45 fora do comum; num pregão comum são 47". */
export function sessionsTitle(sessions: readonly MovementSession[], filter: GroupFilter, session: string): string {
  const totals = sessions.map((s) => ({ session: s.session, total: totalUnusual(sessionCount(s, filter)) }));
  const typical = Math.round(median(totals.map((t) => t.total)));
  const now = totals.find((t) => t.session === session)?.total;
  if (now === undefined) return `Num pregão comum, ${typical} fora do comum`;
  return `${countText(now)} fora do comum; num pregão comum são ${countText(typical)}`;
}

/** Um pregão por extenso, embaixo do gráfico: "ter., 22/12 · 45 fora do comum: 26 altas e 19 quedas…". */
export function sessionReadout(session: MovementSession, filter: GroupFilter, today: string): string {
  const count = sessionCount(session, filter);
  const day = `${weekdayShort(session.session)}, ${shortDay(session.session, today)}`;
  const total = totalUnusual(count);
  if (total === 0) return `${day} · nenhum fora do comum`;
  const sides = [`${countText(count.unusual_up)} ${plural(count.unusual_up, ["alta", "altas"])}`, `${countText(count.unusual_down)} ${plural(count.unusual_down, ["queda", "quedas"])}`];
  return `${day} · ${countText(total)} fora do comum: ${sides.join(" e ")}; ${extremesText(count)}`;
}

/* ---------- Por setor ---------- */

/** Com menos papéis que isto, a metade do setor não diz nada. */
export const SECTOR_MINIMUM = 5;

/** O setor que mais andou, para o lado que for. */
export function sectorsTitle(sectors: readonly MovementSector[]): string {
  const known = sectors.filter((s): s is MovementSector & { change_percent: number } => s.change_percent !== null);
  const [first, ...rest] = known;
  if (!first) return "Nenhum setor com papéis bastantes para comparar";
  let top = first;
  for (const sector of rest) if (Math.abs(sector.change_percent) > Math.abs(top.change_percent)) top = sector;
  if (isFlat(top.change_percent)) return "Nenhum setor saiu do lugar";
  const what = top.group === "funds" ? "o tipo de FII" : "o setor";
  return `${top.name} foi ${what} que mais ${top.change_percent < 0 ? "caiu" : "subiu"}: ${changeText(top.change_percent)}`;
}

/** Setor com variação e sem volume: há 5 papéis para a primeira conta e menos para a segunda. */
export const NO_SECTOR_VOLUME = "Volume com “—”: menos de 5 papéis do setor têm um volume normal para comparar.";

/**
 * As medidas do setor em texto, para o celular, uma por trecho. A parte das
 * fortes só existe quando há alguma, e só com o lado que tem.
 */
export function sectorParts({ volume_ratio, unusual, strong_up, strong_down }: MovementSector): string[] {
  const parts = [unusual === 0 ? "nenhum fora do comum" : `${countText(unusual)} fora do comum`];
  if (volume_ratio !== null) parts.unshift(`volume ${timesText(volume_ratio)}`);
  if (strong_up > 0) parts.push(`${countText(strong_up)} ${plural(strong_up, ["alta forte", "altas fortes"])}`);
  if (strong_down > 0) parts.push(`${countText(strong_down)} ${plural(strong_down, ["queda forte", "quedas fortes"])}`);
  return parts;
}

/* ---------- A lista ---------- */

export type PeriodChoice = "day" | PeriodDays;

/** Quantos papéis ficaram fora da lista, por motivo; sem nenhum, `null`. */
export function leftOutText(rows: readonly MovementRow[], period: PeriodChoice): string | null {
  const parts = period === "day" ? dayLeftOut(rows) : periodLeftOut(rows, period);
  return parts.length === 0 ? null : `Fora desta lista: ${joinNames(parts)}.`;
}

function dayLeftOut(rows: readonly MovementRow[]): string[] {
  const counts = readingCounts(rows);
  const without = counts.no_reading + counts.no_trade;
  const parts: string[] = [];
  if (counts.with_market > 0) parts.push(`${countText(counts.with_market)} que ${plural(counts.with_market, ["foi", "foram"])} junto com o mercado`);
  if (counts.common > 0) parts.push(`${countText(counts.common)} de dia comum`);
  if (without > 0) parts.push(`${countText(without)} sem leitura`);
  return parts;
}

function periodLeftOut(rows: readonly MovementRow[], days: PeriodDays): string[] {
  const without = rows.filter((row) => row.periods[days]?.unusual === undefined || row.periods[days]?.unusual === null).length;
  const common = rows.filter((row) => row.periods[days]?.unusual === false).length;
  const parts: string[] = [];
  if (common > 0) parts.push(`${countText(common)} dentro do comum`);
  if (without > 0) parts.push(`${countText(without)} sem número no período`);
  return parts;
}

/** A linha "De 15/12 a 22/12/2026…" do período. */
export function periodRangeText(from: string | null, to: string): string {
  const range = from === null ? `Até ${isoDay(to, true)}` : `De ${isoDay(from, from.slice(0, 4) !== to.slice(0, 4))} a ${isoDay(to, true)}`;
  return `${range}. No período não há Euforia nem Pânico: essas leituras são de um dia.`;
}

export type ListTitle = { count: number; filter: GroupFilter; everyone: boolean; mine: boolean; period: PeriodChoice };

const MINE: Record<GroupFilter, string> = { all: "dos seus papéis", stocks: "das suas ações", funds: "dos seus FIIs" };
const NONE: Record<GroupFilter, string> = { all: "Nenhum papel", stocks: "Nenhuma ação", funds: "Nenhum FII" };

function listSubject({ count, filter, mine }: Pick<ListTitle, "count" | "filter" | "mine">): string {
  if (mine) return `${count === 0 ? NONE[filter].split(" ")[0] : countText(count)} ${MINE[filter]}`;
  return count === 0 ? NONE[filter] : papersText(count, filter);
}

/** "45 papéis fora do comum", "617 papéis", "3 dos seus papéis fora do comum em 5 pregões". */
export function listTitle({ count, filter, everyone, mine, period }: ListTitle): string {
  const what = everyone ? "" : " fora do comum";
  const span = period === "day" ? "" : ` em ${period} pregões`;
  return `${listSubject({ count, filter, mine })}${what}${span}`;
}

/** Com filtro: quantos dos papéis do recorte ficaram. */
export function narrowedText(count: number, base: number): string {
  if (count === base) return "Os filtros não tiraram nenhum papel desta lista.";
  return `Os filtros deixaram ${countText(count)} de ${countText(base)}.`;
}

/* ---------- O volume no período ---------- */

export type VolumeBand = "far_above" | "above" | "normal" | "below";

export const VOLUME_BANDS: readonly VolumeBand[] = ["far_above", "above", "normal", "below"];

export const VOLUME_BAND_LABEL: Record<VolumeBand, string> = {
  far_above: "Muito acima do normal",
  above: "Acima",
  normal: "Normal",
  below: "Abaixo",
};

/** O que cada faixa quer dizer, no ⓘ das fichas. */
export const VOLUME_BAND_TEXT =
  "O volume médio por pregão do período, contra o normal do papel. Muito acima: 3 vezes ou mais. Acima: de 1,5 a 3. Normal: de 0,75 a 1,5. Abaixo: menos de 0,75.";

export function volumeBand(ratio: number | null | undefined): VolumeBand | null {
  if (ratio === null || ratio === undefined) return null;
  if (ratio >= 3) return "far_above";
  if (ratio >= 1.5) return "above";
  return ratio >= 0.75 ? "normal" : "below";
}

/* ---------- Os seus ativos ---------- */

type Uncovered = Exclude<MovementCoverage, "covered">;

function uncoveredTotal(uncovered: readonly UncoveredCount[]): number {
  return uncovered.reduce((sum, { count }) => sum + count, 0);
}

function ownedText(count: number): string {
  return count === 1 ? "O seu único ativo com leitura não se mexeu fora do comum" : `Nenhum dos seus ${count} ativos com leitura se mexeu fora do comum`;
}

/** "Só os meus" sem ninguém: a conta de quantos foram olhados. */
export function mineEmptyText(covered: number, session: string, today: string): string {
  return `${ownedText(covered)} em ${shortDay(session, today)}.`;
}

/** Os seus ativos que ficam fora da leitura, contados; `null` quando não há. */
export function uncoveredText(uncovered: readonly UncoveredCount[]): string | null {
  const total = uncoveredTotal(uncovered);
  if (total === 0) return null;
  return total === 1 ? "O outro é de um tipo que fica fora desta leitura" : `Os outros ${total} são de tipos que ficam fora desta leitura`;
}

/** "3 ETFs: ETF não tem esta leitura…": um motivo por tipo. */
export function uncoveredReasons(uncovered: readonly UncoveredCount[]): string[] {
  return uncovered
    .filter((entry): entry is { coverage: Uncovered; count: number } => entry.coverage !== "covered" && entry.count > 0)
    .map(({ coverage, count }) => `${count} ${plural(count, COVERAGE_NOUN[coverage])}. ${COVERAGE_TEXT[coverage]}`);
}

/** Quantos cabem no bloco da Carteira. */
export const OWNED_SHOWN = 3;

/** O título do bloco: o dia do último pregão lido, nunca "hoje". */
export function ownedTitle(data: Pick<PortfolioMovement, "session" | "session_state">): string {
  return data.session === null ? "Fora do comum" : `Fora do comum em ${shortDay(data.session, data.session_state.today)}`;
}

/** O que dizer no lugar das linhas; `null` quando há linhas. */
export function ownedEmpty(data: PortfolioMovement): string | null {
  if (data.session_state.computing !== null || data.session === null) return "Calculando a primeira leitura.";
  if (data.covered === 0) return "Seus ativos são de tipos que ficam fora desta leitura.";
  return data.items.length === 0 ? `${ownedText(data.covered)}.` : null;
}

/** O mercado inteiro andou, e quantos dos seus foram junto. */
export function ownedMarketText(data: PortfolioMovement): string | null {
  const strong = data.market.filter((m) => (m.times_usual ?? 0) >= MARKET_DAY && m.change_percent !== null);
  const [first] = strong;
  if (!first || data.with_market === 0) return null;
  const down = fell(first.change_percent);
  const together = strong.every((m) => fell(m.change_percent) === down);
  return `O mercado inteiro ${together ? verbOf(down) : "se mexeu"}: ${data.with_market} dos seus ${data.covered} ativos ${plural(data.with_market, ["foi", "foram"])} junto.`;
}

/** O fim do bloco: o caminho para a página, com quantos são. */
export function ownedLinkText(count: number): string {
  return count > OWNED_SHOWN ? `Ver os ${count} em Movimentos` : "Ver em Movimentos";
}

export function ownedTip(data: Pick<PortfolioMovement, "covered" | "uncovered">): string {
  const others = uncoveredTotal(data.uncovered);
  const left = others === 0 ? "." : `: ${others} dos seus ${others + data.covered} ativos ${plural(others, ["é de outro tipo", "são de outros tipos"])}.`;
  return `O último pregão que a B3 já publicou, contra o que cada ativo costuma. Vale para ações, units e FIIs${left} Descreve o dia; não é recomendação.`;
}
