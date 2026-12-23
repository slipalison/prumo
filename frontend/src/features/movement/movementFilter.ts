import type { MovementRow, PeriodDays, Reading } from "../../api/movementTypes";
import { isFlat, isUnusual, READINGS } from "./movementText";
import { VOLUME_BANDS, volumeBand, type GroupFilter, type PeriodChoice, type VolumeBand } from "./pageStory";

/*
 * Os filtros da lista de movimentos: funções puras, com as contagens de cada
 * ficha. A contagem de uma ficha diz quantos papéis ela traria com os outros
 * filtros como estão: a dela mesma fica de fora da conta.
 */

export type Side = "both" | "up" | "down";

export type MovementFilters = {
  /** "Todos" no lugar de "Fora do comum". */
  everyone: boolean;
  mine: boolean;
  side: Side;
  readings: readonly Reading[];
  volumes: readonly VolumeBand[];
  sectors: readonly string[];
  search: string;
};

export const NO_FILTERS: MovementFilters = { everyone: false, mine: false, side: "both", readings: [], volumes: [], sectors: [], search: "" };

/** Há filtro para limpar ("Fora do comum" é o de sempre: não conta). */
export function hasFilters(filters: MovementFilters): boolean {
  return (
    filters.everyone ||
    filters.mine ||
    filters.side !== "both" ||
    filters.readings.length > 0 ||
    filters.volumes.length > 0 ||
    filters.sectors.length > 0 ||
    filters.search.trim() !== ""
  );
}

const plain = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .trim();

/** A ficha "Sem leitura" junta quem não tem base e quem não negociou. */
export function chipOf(reading: Reading): Reading {
  return reading === "no_trade" ? "no_reading" : reading;
}

/** A variação do recorte: a do dia, ou a do período. */
export function changeOf(row: MovementRow, period: PeriodChoice): number | null {
  return period === "day" ? row.change_percent : (row.periods[period]?.change_percent ?? null);
}

/** Fora do comum no dia, ou no período. */
export function standsOut(row: MovementRow, period: PeriodChoice): boolean {
  return period === "day" ? isUnusual(row.reading) : row.periods[period]?.unusual === true;
}

function onSide(change: number | null, side: Side): boolean {
  if (side === "both") return true;
  if (change === null || isFlat(change)) return false;
  return side === "up" ? change > 0 : change < 0;
}

function inBands(bands: readonly VolumeBand[], ratio: number | null | undefined): boolean {
  const band = volumeBand(ratio);
  return band !== null && bands.includes(band);
}

type Test = keyof MovementFilters;

function passes(row: MovementRow, filters: MovementFilters, period: PeriodChoice, skip?: Test): boolean {
  const tests: Record<Test, () => boolean> = {
    everyone: () => filters.everyone || filters.search.trim() !== "" || standsOut(row, period),
    mine: () => !filters.mine || row.in_portfolio,
    side: () => onSide(changeOf(row, period), filters.side),
    readings: () => period !== "day" || filters.readings.length === 0 || filters.readings.includes(chipOf(row.reading)),
    volumes: () => period === "day" || filters.volumes.length === 0 || inBands(filters.volumes, row.periods[period]?.volume_ratio),
    sectors: () => filters.sectors.length === 0 || filters.sectors.includes(row.sector ?? ""),
    search: () => {
      const wanted = plain(filters.search);
      return wanted === "" || plain(row.symbol).includes(wanted) || plain(row.name ?? "").includes(wanted);
    },
  };
  return (Object.keys(tests) as Test[]).every((name) => name === skip || tests[name]());
}

/** As linhas da lista. A busca procura em todas as leituras, não só no fora do comum. */
export function filterRows(rows: readonly MovementRow[], filters: MovementFilters, period: PeriodChoice): MovementRow[] {
  return rows.filter((row) => passes(row, filters, period));
}

export type FilterCounts = {
  unusual: number;
  everyone: number;
  mine: number;
  sides: Record<Side, number>;
  readings: Record<Reading, number>;
  volumes: Record<VolumeBand, number>;
  sectors: Array<{ name: string; count: number }>;
};

/** Quantos papéis cada controle traria, com os outros como estão. */
export function filterCounts(rows: readonly MovementRow[], filters: MovementFilters, period: PeriodChoice): FilterCounts {
  const without = (test: Test) => rows.filter((row) => passes(row, filters, period, test));
  const free = without("everyone");
  const bySide = without("side");
  const readings = Object.fromEntries(READINGS.map((reading) => [reading, 0])) as Record<Reading, number>;
  for (const row of without("readings")) readings[chipOf(row.reading)] += 1;
  const volumes = Object.fromEntries(VOLUME_BANDS.map((band) => [band, 0])) as Record<VolumeBand, number>;
  if (period !== "day") {
    for (const row of without("volumes")) {
      const band = volumeBand(row.periods[period]?.volume_ratio);
      if (band) volumes[band] += 1;
    }
  }
  const sectors = new Map<string, number>();
  for (const row of without("sectors")) if (row.sector) sectors.set(row.sector, (sectors.get(row.sector) ?? 0) + 1);
  return {
    unusual: free.filter((row) => standsOut(row, period)).length,
    everyone: free.length,
    mine: without("mine").filter((row) => row.in_portfolio).length,
    sides: {
      both: bySide.length,
      up: bySide.filter((row) => onSide(changeOf(row, period), "up")).length,
      down: bySide.filter((row) => onSide(changeOf(row, period), "down")).length,
    },
    readings,
    volumes,
    sectors: [...sectors].map(([name, count]) => ({ name, count })).sort((a, b) => a.name.localeCompare(b.name, "pt-BR")),
  };
}

/* ---------- No endereço ---------- */

export type PageAddress = { session: string | null; group: GroupFilter | null; period: PeriodChoice; filters: MovementFilters };

const list = (value: string | null) => (value ? value.split(",").filter(Boolean) : []);
/** O endereço é texto de fora: leitura que não existe não entra. */
const isReading = (value: string): value is Reading => (READINGS as readonly string[]).includes(value);

const GROUP_PARAM: Record<string, GroupFilter> = { acoes: "stocks", fiis: "funds", todos: "all" };
const SIDE_PARAM: Record<string, Side> = { altas: "up", quedas: "down" };

/** O recorte que o endereço pede: outra tela chega com a lista já filtrada. */
export function readAddress(query: URLSearchParams): PageAddress {
  const session = query.get("pregao");
  const period = query.get("periodo");
  return {
    session: session !== null && /^\d{4}-\d{2}-\d{2}$/.test(session) ? session : null,
    group: GROUP_PARAM[query.get("grupo") ?? ""] ?? null,
    period: period === "5" || period === "20" ? period : "day",
    filters: {
      ...NO_FILTERS,
      everyone: query.get("ver") === "todos",
      mine: query.get("meus") === "1",
      side: SIDE_PARAM[query.get("lado") ?? ""] ?? "both",
      readings: list(query.get("leitura")).filter(isReading),
      // Um por setor, não separados por vírgula: há setor da B3 com vírgula no nome.
      sectors: query.getAll("setor").filter(Boolean),
    },
  };
}

function put(query: URLSearchParams, name: string, value: string | null) {
  if (value === null || value === "") query.delete(name);
  else query.set(name, value);
}

/** Como o endereço escreve um valor; o de sempre não vai escrito. */
function nameOf<T>(names: Record<string, T>, value: T | null): string | null {
  return Object.entries(names).find(([, known]) => known === value)?.[0] ?? null;
}

/**
 * O recorte no endereço, para voltar a ele: o que não é desta tela fica como
 * está. O grupo só vai quando veio dele: o que a pessoa escolhe é lembrado no
 * aparelho.
 */
export function writeAddress(current: URLSearchParams, address: PageAddress): URLSearchParams {
  const query = new URLSearchParams(current);
  const { filters } = address;
  put(query, "pregao", address.session);
  put(query, "periodo", address.period === "day" ? null : address.period);
  put(query, "ver", filters.everyone ? "todos" : null);
  put(query, "meus", filters.mine ? "1" : null);
  put(query, "lado", nameOf(SIDE_PARAM, filters.side));
  put(query, "leitura", filters.readings.join(","));
  query.delete("setor");
  for (const sector of filters.sectors) query.append("setor", sector);
  put(query, "grupo", nameOf(GROUP_PARAM, address.group));
  return query;
}

/** Os dias do período como o tipo do contrato, quando há um. */
export function periodDays(period: PeriodChoice): PeriodDays | null {
  return period === "day" ? null : period;
}

/**
 * O pregão de partida da lista: o da maioria. Quem não negociou nele parte de um
 * antes, e quem não tem partida vem sem.
 */
export function periodStart(rows: readonly MovementRow[], period: PeriodChoice): string | null {
  const days = periodDays(period);
  if (days === null) return null;
  const counts = new Map<string, number>();
  for (const row of rows) {
    const from = row.periods[days]?.from;
    if (from) counts.set(from, (counts.get(from) ?? 0) + 1);
  }
  const [first] = [...counts].sort(([, a], [, b]) => b - a);
  return first?.[0] ?? null;
}
