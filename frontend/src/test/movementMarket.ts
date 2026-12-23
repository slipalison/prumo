import type {
  MarketMovements,
  MovementDay,
  MovementGroup,
  MovementGroupSummary,
  MovementPeriod,
  MovementRow,
  MovementSector,
  MovementSession,
  PortfolioMovement,
  Reading,
  SessionCount,
  SessionState,
  UncoveredCount,
} from "../api/movementTypes";
import { addPaper, between, CRASH, daysOf, LAST_SESSION, marketChange, marketTimesUsual, PAPERS, randomFrom, readDay, sessionsUntil, type Paper, type Random, type RawDay } from "./movementFake";

/*
 * O pregão inteiro da bolsa no banco falso: uns 600 papéis inventados
 * (`QX…3`, `QX…4` e `QY…11`), com as contagens da especificação no último
 * pregão e no dia em que o mercado inteiro caiu. Cada linha sai dos números,
 * pela mesma regra do servidor.
 */

/* ---------- Os papéis de recheio ---------- */

const FIRST_NAMES = ["LUMARA", "TOVIRA", "CANDEMO", "NERUVA", "OSTAVE", "PALUMBRA", "RIVANTE", "SOLENDRA", "TAMARCO", "VELUNDRA", "ZENARO", "BORUVIA", "CALIDORA", "DRUMARE", "ELVANTO", "FARUNDO"];

const STOCK_SECTORS: ReadonlyArray<readonly [name: string, word: string, papers: number]> = [
  ["Bens Industriais", "MÁQUINAS", 31],
  ["Comunicações", "TELECOM", 9],
  ["Consumo Cíclico", "VAREJO", 58],
  ["Consumo não Cíclico", "ALIMENTOS", 33],
  ["Financeiro", "PARTICIPAÇÕES", 41],
  ["Materiais Básicos", "METAIS", 27],
  ["Petróleo, Gás e Biocombustíveis", "PETRÓLEO", 14],
  ["Saúde", "SAÚDE", 24],
  ["Tecnologia da Informação", "SISTEMAS", 19],
  ["Utilidade Pública", "ENERGIA", 34],
];
const FUND_SECTORS: ReadonlyArray<readonly [name: string, word: string, papers: number]> = [
  ["Tijolo", "GALPÕES", 96],
  ["Papel", "RECEBÍVEIS", 88],
  ["Híbrido", "RENDA MISTA", 37],
  ["Fundo de fundos", "FUNDO DE FUNDOS", 21],
];

/** Com menos negócios que isto num dia comum, o papel é parado: dele saem Poucos negócios e o Preço frágil de menos de 20. */
const THIN = 160;
const isThin = (paper: Paper) => paper.trades < THIN;

/** Quantos negócios o papel tem num dia comum: dois em cada cinco são parados. */
function usualTrades(isFund: boolean, random: Random): number {
  if (random() < 0.4) return Math.round(between(random, 8, THIN - 10));
  return Math.round(THIN + random() ** 2.4 * (isFund ? 1_900 : 9_000));
}

/** `0` → `AA`, `27` → `BB`: as letras do ticker inventado. */
const letters = (index: number) => String.fromCodePoint(65 + (Math.floor(index / 26) % 26), 65 + (index % 26));

function fillerPaper(group: MovementGroup, index: number): Paper {
  const isFund = group === "funds";
  const random = randomFrom(`${group}:${index}`);
  const sectors = isFund ? FUND_SECTORS : STOCK_SECTORS;
  const [name, word, papers] = sectors[Math.floor(random() * sectors.length)] ?? ["", "", 0];
  // Um em cada quarenta sem setor na referência.
  const sector = index % 40 === 39 ? null : { name, papers };
  const preferred = !isFund && index % 5 === 3;
  const suffix = isFund ? "11" : (preferred && "4") || "3";
  const symbol = `${isFund ? "QY" : "QX"}${letters(index)}${suffix}`;
  const price = Number(between(random, isFund ? 8 : 1.4, isFund ? 118 : 62).toFixed(2));
  const trades = usualTrades(isFund, random);
  // O tamanho médio de um negócio, em R$: é ele que liga os negócios ao volume.
  const ticket = isFund ? between(random, 500, 4_200) : between(random, 1_400, 9_500);
  return {
    symbol,
    name: `${isFund ? "FII " : ""}${FIRST_NAMES[index % FIRST_NAMES.length] ?? ""} ${word}`,
    kind: isFund ? "fund" : "stock",
    group,
    shareClass: isFund ? null : (preferred && "PN") || "ON",
    sector,
    price,
    usual: Number(between(random, isFund ? 0.35 : 0.9, isFund ? 1.2 : 3.4).toFixed(3)),
    trades,
    volume: Math.round(trades * ticket),
    issued: Number(between(random, 0.01, isFund ? 0.09 : 0.6).toFixed(3)),
    drawn: (session, last) => drawnDay(symbol, session, last),
  };
}

const POOL_SIZE: Record<MovementGroup, number> = { stocks: 360, funds: 310 };
const pools = new Map<MovementGroup, Paper[]>();

/** Os papéis de recheio de um grupo, sempre os mesmos. */
export function fillerPapers(group: MovementGroup): Paper[] {
  let pool = pools.get(group);
  if (!pool) {
    pool = Array.from({ length: POOL_SIZE[group] }, (_, index) => fillerPaper(group, index));
    for (const paper of pool) addPaper(paper);
    pools.set(group, pool);
  }
  return pool;
}

/* ---------- Quantos em cada leitura ---------- */

type Direction = "up" | "down" | "flat";
/** Um lugar no pregão: a leitura, o lado e, no Preço frágil, se é o de menos de 20 negócios. */
type Slot = { reading: Reading; side: Direction; thin?: boolean };

type Plan = {
  /** Fora do comum: quantos subindo e quantos caindo, por leitura. */
  unusual: Partial<Record<Reading, readonly [up: number, down: number]>>;
  /** Dia comum e com o mercado: subindo, caindo e no mesmo preço. */
  common: readonly [up: number, down: number, flat: number];
  withMarket: readonly [up: number, down: number];
  noReading: number;
};

/** As contagens da especificação nos dois pregões medidos. */
const PLANS: Record<string, Record<MovementGroup, Plan>> = {
  [LAST_SESSION]: {
    stocks: { unusual: { euphoria: [3, 0], panic: [0, 2], backed: [12, 6], few_trades: [2, 1], fragile: [4, 3] }, common: [147, 117, 13], withMarket: [0, 0], noReading: 22 },
    funds: { unusual: { euphoria: [1, 0], panic: [0, 1], backed: [3, 2], few_trades: [1, 2], fragile: [0, 2] }, common: [104, 114, 20], withMarket: [0, 0], noReading: 35 },
  },
  [CRASH]: {
    stocks: { unusual: { euphoria: [9, 0], panic: [0, 57], backed: [4, 98], few_trades: [1, 22], fragile: [1, 23] }, common: [0, 12, 1], withMarket: [0, 79], noReading: 31 },
    funds: { unusual: { euphoria: [3, 0], panic: [0, 19], backed: [5, 45], few_trades: [2, 15], fragile: [2, 19] }, common: [2, 17, 0], withMarket: [0, 117], noReading: 42 },
  },
};

/** Um pregão do meio da fila, sorteado perto do comum. */
function ordinaryPlan(group: MovementGroup, session: string): Plan {
  const random = randomFrom(`plan:${group}:${session}`);
  const share = group === "stocks" ? 1 : 0.55;
  const some = (low: number, high: number) => Math.round(between(random, low, high) * share);
  return {
    unusual: { euphoria: [some(0, 4), 0], panic: [0, some(0, 4)], backed: [some(3, 12), some(3, 12)], few_trades: [some(0, 4), some(0, 4)], fragile: [some(1, 6), some(1, 6)] },
    common: [some(110, 160), some(105, 150), some(6, 15)],
    withMarket: [0, 0],
    noReading: some(18, 26),
  };
}

const NOBODY: Plan = { unusual: {}, common: [150, 148, 12], withMarket: [0, 0], noReading: 22 };

const repeat = (count: number, slot: Slot) => Array.from({ length: Math.max(0, count) }, () => slot);

function slotsOf(plan: Plan): Slot[] {
  const unusual = Object.entries(plan.unusual)
    .flatMap(([reading, [up, down]]) => [...repeat(up, { reading: reading as Reading, side: "up" }), ...repeat(down, { reading: reading as Reading, side: "down" })])
    // De cada três preços frágeis, dois são de menos de 20 negócios; o outro fechou longe da média.
    .map((slot, index) => ({ ...slot, thin: slot.reading === "few_trades" || (slot.reading === "fragile" && index % 3 !== 0) }));
  const [up, down, flat] = plan.common;
  return [
    ...unusual,
    ...repeat(plan.withMarket[0], { reading: "with_market", side: "up" }),
    ...repeat(plan.withMarket[1], { reading: "with_market", side: "down" }),
    ...repeat(up, { reading: "common", side: "up" }),
    ...repeat(down, { reading: "common", side: "down" }),
    ...repeat(flat, { reading: "common", side: "flat" }),
    ...repeat(plan.noReading, { reading: "no_reading", side: "flat" }),
  ];
}

function sideOf(change: number | null): Direction {
  if (change === null || change === 0) return "flat";
  return change > 0 ? "up" : "down";
}

/** Tira do plano os lugares que os papéis com nome já ocupam. */
function withoutNamed(slots: readonly Slot[], named: readonly MovementRow[]): Slot[] {
  const left = [...slots];
  for (const row of named) {
    const reading = row.reading === "no_trade" ? "no_reading" : row.reading;
    const at = left.findIndex((slot) => slot.reading === reading && (reading === "no_reading" || slot.side === sideOf(row.change_percent)));
    if (at >= 0) left.splice(at, 1);
  }
  return left;
}

/** Embaralha sempre do mesmo jeito: a leitura não fica junta por ordem de ticker. */
function shuffled<T>(items: readonly T[], random: Random): T[] {
  const mixed = [...items];
  for (let index = mixed.length - 1; index > 0; index -= 1) {
    const other = Math.floor(random() * (index + 1));
    [mixed[index], mixed[other]] = [mixed[other] as T, mixed[index] as T];
  }
  return mixed;
}

/* ---------- Os números de cada linha ---------- */

const SIGN: Record<Direction, number> = { up: 1, down: -1, flat: 0 };

/** A variação e o "costuma" de um dia comum, do lado pedido e longe do corte. */
function quietMove(side: Direction, market: number, usual: number, random: Random): Pick<RawDay, "change" | "usual"> {
  // Num dia de mercado, só é comum quem costuma se mexer muito.
  const wide = Math.max(usual, Math.abs(market) * 0.62);
  if (side === "flat") return { change: 0, usual: wide };
  const room = Math.min(1.85 * wide + SIGN[side] * market, 1.9 * wide);
  return { change: SIGN[side] * (0.02 + random() ** 1.6 * Math.max(room - 0.04, 0.01)), usual: wide };
}

/** Junto com o mercado: a diferença é pequena e a variação, grande. */
function sweptMove(market: number, usual: number, random: Random): Pick<RawDay, "change" | "usual"> {
  const narrow = Math.min(usual, Math.abs(market) / 3.2);
  return { change: market + between(random, -1.7, 1.7) * narrow, usual: narrow };
}

/** Fora do comum: do lado pedido, de 2 a uns 6 vezes o que costuma, contra ou a favor do mercado. */
function unusualMove({ reading, side }: Slot, market: number, usual: number, random: Random): Pick<RawDay, "change" | "usual"> {
  const sign = SIGN[side];
  const times = 2.05 + random() ** 2.4 * 4;
  const against = reading === "backed" && sign * market > 3 && random() < 0.5;
  if (against) {
    // Foi para o lado do mercado, mas bem menos que ele.
    const narrow = Math.min(usual, Math.abs(market) / 4);
    const change = market - sign * times * narrow;
    if (Math.sign(change) === sign) return { change, usual: narrow };
  }
  const change = market + sign * times * usual;
  if (Math.sign(change) === sign && Math.abs(change) > 0.1) return { change, usual };
  // O mercado puxa forte para o outro lado: a distância é que precisa crescer.
  const own = sign * between(random, 0.6, 5.5);
  return { change: own, usual: Math.min(usual, Math.abs(own - market) / 2.4) };
}

function moveOf(slot: Slot, market: number, usual: number, random: Random): Pick<RawDay, "change" | "usual"> {
  if (slot.reading === "common") return quietMove(slot.side, market, usual, random);
  return slot.reading === "with_market" ? sweptMove(market, usual, random) : unusualMove(slot, market, usual, random);
}

const within = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high);

/** Quantos negócios houve e quantas vezes o normal foi o volume: um anda com o outro, a menos do tamanho dos negócios do dia. */
function activityOf({ reading, thin }: Slot, normal: number, random: Random): Pick<RawDay, "trades" | "volumeRatio"> {
  const size = between(random, 0.8, 1.25);
  if (thin) {
    const [low, high] = reading === "few_trades" ? [between(random, 21, 40), between(random, 70, 98)] : [1, between(random, 5, 19)];
    const trades = Math.round(within(normal * between(random, 0.2, 1.4), low, high));
    return { trades, volumeRatio: (trades / normal) * size };
  }
  const volumeRatio = volumeOf(reading, random);
  const quiet = reading === "common" || reading === "with_market";
  return { trades: Math.max(Math.round((normal * volumeRatio) / size), quiet ? 1 : 100), volumeRatio };
}

function followOf(reading: Reading, trades: number, random: Random): number {
  if (reading === "fragile" && (trades >= 20 || random() < 0.4)) return between(random, 0.02, 0.22);
  return between(random, 0.35, 0.98);
}

function volumeOf(reading: Reading, random: Random): number {
  if (reading === "euphoria" || reading === "panic") return between(random, 3.05, 4.2) + random() ** 5 * 40;
  return between(random, reading === "backed" ? 0.8 : 0.5, reading === "backed" ? 2.9 : 1.9);
}

function rawOf(paper: Paper, slot: Slot, session: string): RawDay {
  const random = randomFrom(`${paper.symbol}:${session}:${slot.reading}`);
  const market = marketChange(paper.group, session);
  const { change, usual } = moveOf(slot, market, paper.usual, random);
  const { trades, volumeRatio } = activityOf(slot, paper.trades, random);
  return { change: Number(change.toFixed(4)), market, usual, trades, follow: followOf(slot.reading, trades, random), volumeRatio: Number(volumeRatio.toFixed(3)) };
}

type Seat = { paper: Paper; slot: Slot };

/** Quem ocupa cada lugar: o de poucos negócios pede papel parado; o de 100 ou mais, papel que negocia; o dia comum, qualquer um. */
function seatsOf(slots: readonly Slot[], papers: readonly Paper[], random: Random): Seat[] {
  const thin = shuffled(papers.filter(isThin), random);
  const busy = shuffled(
    papers.filter((paper) => !isThin(paper)),
    random,
  );
  const seat = (slot: Slot, pool: Paper[]): Seat[] => {
    const paper = pool.pop();
    return paper ? [{ paper, slot }] : [];
  };
  const anyone = (slot: Slot) => slot.thin === undefined;
  const chosen = slots.filter((slot) => !anyone(slot)).flatMap((slot) => seat(slot, slot.thin ? thin : busy));
  return [...chosen, ...slots.filter(anyone).flatMap((slot) => seat(slot, thin.length > busy.length ? thin : busy))];
}

/** O dia de um papel de recheio como a lista daquele pregão o sorteou. */
function drawnDay(symbol: string, session: string, last: string): RawDay | undefined {
  const group = symbol.endsWith("11") ? "funds" : "stocks";
  const seat = seatsIn(group, session, { last }).find(({ paper }) => paper.symbol === symbol);
  return seat && seat.slot.reading !== "no_reading" ? rawOf(seat.paper, seat.slot, session) : undefined;
}

const NO_PERIOD = { from: null, change_percent: null, beyond_market_percent: null, times_usual: null, unusual: null, volume_ratio: null };

function fillerPeriod(paper: Paper, session: string, days: 5 | 20, sessions: readonly string[]): MovementPeriod {
  const random = randomFrom(`${paper.symbol}:${session}:${days}`);
  // A partida é o fechamento de antes do primeiro pregão do período.
  const from = sessions[sessions.indexOf(session) - days] ?? null;
  if (from === null) return { ...NO_PERIOD, gap: "short_history" };
  if (random() < 0.04) return { ...NO_PERIOD, ...(random() < 0.5 ? { from, gap: "corporate_event" } : { gap: "few_sessions" }) };
  const times = random() ** 4 * 3.4;
  const beyond = (random() < 0.5 ? -1 : 1) * times * paper.usual * Math.sqrt(days);
  const change = beyond + between(random, -0.8, 0.9);
  return {
    from,
    change_percent: Number(change.toFixed(2)),
    beyond_market_percent: Number(beyond.toFixed(2)),
    times_usual: Number(times.toFixed(3)),
    unusual: times >= 2,
    volume_ratio: Number(between(random, 0.4, times >= 2 ? 4.4 : 1.8).toFixed(2)),
    gap: null,
  };
}

const NO_NUMBER = { change_percent: null, average_change_percent: null, times_usual: null, volume_ratio: null, issued_share_percent: null } as const;

function fillerRow(paper: Paper, slot: Slot, session: string, sessions: readonly string[]): MovementRow {
  const identity = {
    symbol: paper.symbol,
    name: paper.name,
    kind: paper.kind,
    group: paper.group,
    sector: paper.sector?.name ?? null,
    in_portfolio: false,
    followed: false,
    normal_trades: paper.trades,
    normal_volume: paper.volume,
    normal_issued_share_percent: paper.issued,
    issued_gap: paper.issuedGap ?? null,
  };
  if (slot.reading === "no_reading") {
    return { ...identity, ...NO_NUMBER, reading: "no_reading", reasons: ["short_history"], trades: Math.round(paper.trades / 4), volume: Math.round(paper.volume / 4), periods: {} };
  }
  const raw = rawOf(paper, slot, session);
  const beyond = raw.change - raw.market;
  const verdict = readDay(raw);
  return {
    ...identity,
    ...verdict,
    change_percent: raw.change,
    average_change_percent: Number((raw.market + raw.follow * beyond).toFixed(4)),
    times_usual: Number((Math.abs(beyond) / raw.usual).toFixed(4)),
    trades: raw.trades,
    volume: Math.round(paper.volume * raw.volumeRatio),
    volume_ratio: raw.volumeRatio,
    issued_share_percent: paper.issued === null ? null : Number((paper.issued * raw.volumeRatio).toFixed(3)),
    periods: { "5": fillerPeriod(paper, session, 5, sessions), "20": fillerPeriod(paper, session, 20, sessions) },
  };
}

function namedRow(paper: Paper, day: MovementDay): MovementRow {
  return {
    symbol: paper.symbol,
    name: paper.name,
    kind: paper.kind,
    group: paper.group,
    sector: paper.sector?.name ?? null,
    in_portfolio: false,
    followed: false,
    reading: day.reading,
    reasons: day.reasons,
    change_percent: day.change_percent,
    average_change_percent: day.average_change_percent,
    times_usual: day.times_usual,
    trades: day.trades,
    normal_trades: day.normal_trades,
    volume: day.volume,
    normal_volume: day.normal_volume,
    volume_ratio: day.volume_ratio,
    issued_share_percent: day.issued_share_percent,
    normal_issued_share_percent: day.normal_issued_share_percent,
    issued_gap: day.issued_gap,
    periods: day.periods,
  };
}

/* ---------- O pregão ---------- */

export type MarketOptions = {
  /** O último pregão do cenário: os papéis com nome contam os 60 até ele. */
  last: string;
  /** Nenhum papel fora do comum. */
  quiet?: boolean;
  /** `Comunicações` com 5 papéis, um deles sem volume normal: a variação sai, o volume não. */
  sectorWithoutVolume?: boolean;
  owned: readonly string[];
  covered: number;
  uncovered: UncoveredCount[];
};

/** O que decide o sorteio de um pregão. */
type Day = Pick<MarketOptions, "last" | "quiet">;

/** O plano do pregão; o último de qualquer cenário é o calmo da especificação. */
function planFor(group: MovementGroup, session: string, options: Day): Plan {
  if (options.quiet) return NOBODY;
  const measured = session === options.last && session !== CRASH ? PLANS[LAST_SESSION] : PLANS[session];
  return measured?.[group] ?? ordinaryPlan(group, session);
}

/** Os papéis com nome que ficam comuns quando o cenário pede um dia sem ninguém. */
function namedRows(group: MovementGroup, session: string, options: Day): MovementRow[] {
  return PAPERS.filter((paper) => paper.group === group).flatMap((paper) => {
    const day = daysOf(paper.symbol, options.last).find((d) => d.session === session);
    if (!day) return [];
    const row = namedRow(paper, day);
    const loud = options.quiet && !["common", "no_reading", "no_trade"].includes(row.reading);
    return loud ? [] : [row];
  });
}

const seatsMemory = new Map<string, Seat[]>();

/** Os papéis de recheio do pregão, cada um no lugar dele. */
function seatsIn(group: MovementGroup, session: string, options: Day): Seat[] {
  const key = `${group}:${session}:${options.last}:${options.quiet === true}`;
  const known = seatsMemory.get(key);
  if (known) return known;
  const slots = withoutNamed(slotsOf(planFor(group, session, options)), namedRows(group, session, options));
  const seats = seatsOf(slots, fillerPapers(group), randomFrom(`mix:${group}:${session}`));
  seatsMemory.set(key, seats);
  return seats;
}

const rowsMemory = new Map<string, MovementRow[]>();

function rowsOf(session: string, options: MarketOptions): MovementRow[] {
  const key = `${session}:${options.last}:${options.quiet === true}`;
  const known = rowsMemory.get(key);
  if (known) return known;
  const sessions = sessionsUntil(options.last);
  const rows = (["stocks", "funds"] as const).flatMap((group) => [
    ...namedRows(group, session, options),
    ...seatsIn(group, session, options).map(({ paper, slot }) => fillerRow(paper, slot, session, sessions)),
  ]);
  rowsMemory.set(key, rows);
  return rows;
}

function countOf(rows: readonly MovementRow[], group: MovementGroup): SessionCount {
  const unusual = rows.filter((row) => row.group === group && ["euphoria", "panic", "backed", "few_trades", "fragile"].includes(row.reading));
  const side = (wanted: Direction) => unusual.filter((row) => sideOf(row.change_percent) === wanted).length;
  return {
    unusual_up: side("up"),
    unusual_down: side("down"),
    unusual_flat: side("flat"),
    euphoria: unusual.filter((row) => row.reading === "euphoria").length,
    panic: unusual.filter((row) => row.reading === "panic").length,
  };
}

const sessionsMemory = new Map<string, MovementSession[]>();

function sessionsOf(options: MarketOptions): MovementSession[] {
  const key = `${options.last}:${options.quiet === true}`;
  const known = sessionsMemory.get(key);
  if (known) return known;
  const sessions = sessionsUntil(options.last).map((session) => {
    const rows = rowsOf(session, { ...options, quiet: options.quiet && session === options.last });
    return { session, stocks: countOf(rows, "stocks"), funds: countOf(rows, "funds") };
  });
  sessionsMemory.set(key, sessions);
  return sessions;
}

const median = (values: readonly number[]) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
};

/** De quantos papéis o papel do meio sai: dez de 100 negócios ou mais num dia comum, ou cinco quaisquer. */
const FIRM_TRADES = 100;
const FIRM_QUORUM = 10;
const QUORUM = 5;

/** O volume do papel do meio, em vezes o normal dele (a conta do servidor, docs/movimento.md, "O mercado e o setor"). */
function middleVolume(rows: readonly MovementRow[]): number | null {
  const known = rows.filter((row) => row.volume_ratio !== null);
  const firm = known.filter((row) => (row.normal_trades ?? 0) >= FIRM_TRADES);
  const line = firm.length >= FIRM_QUORUM ? firm : known;
  return line.length < QUORUM ? null : median(line.map((row) => row.volume_ratio ?? 0));
}

function isStrong(row: MovementRow): boolean {
  return (row.trades ?? 0) >= 100 && (row.volume_ratio ?? 0) >= 2 && Math.abs(row.change_percent ?? 0) >= 2;
}

function groupSummary(group: MovementGroup, session: string, rows: readonly MovementRow[], sessions: readonly MovementSession[]): MovementGroupSummary {
  const own = rows.filter((row) => row.group === group);
  const read = own.filter((row) => row.change_percent !== null);
  return {
    group,
    papers: own.length,
    with_reading: read.length,
    market_change_percent: marketChange(group, session),
    market_times_usual: marketTimesUsual(group, session),
    volume_ratio: middleVolume(read),
    strong_up: read.filter((row) => isStrong(row) && (row.change_percent ?? 0) > 0).length,
    strong_down: read.filter((row) => isStrong(row) && (row.change_percent ?? 0) < 0).length,
    strong_base: read.filter((row) => (row.trades ?? 0) >= 100).length,
    typical_unusual: median(sessions.map((s) => (s[group]?.unusual_up ?? 0) + (s[group]?.unusual_down ?? 0))),
  };
}

function sectorsOf(session: string, rows: readonly MovementRow[]): MovementSector[] {
  const names = new Map<string, MovementRow[]>();
  for (const row of rows) {
    if (row.sector === null) continue;
    const key = `${row.group}|${row.sector}`;
    names.set(key, [...(names.get(key) ?? []), row]);
  }
  return [...names].map(([key, members]) => {
    const [group = "stocks", name = ""] = key.split("|");
    const read = members.filter((row) => row.change_percent !== null);
    const base = marketChange(group as MovementGroup, session);
    const random = randomFrom(`sector:${key}:${session}`);
    return {
      group: group as MovementGroup,
      name,
      papers: members.length,
      change_percent: read.length < QUORUM ? null : Number((base + between(random, -0.75, 0.75)).toFixed(2)),
      volume_ratio: middleVolume(read),
      strong_up: read.filter((row) => isStrong(row) && (row.change_percent ?? 0) > 0).length,
      strong_down: read.filter((row) => isStrong(row) && (row.change_percent ?? 0) < 0).length,
      unusual: members.filter((row) => ["euphoria", "panic", "backed", "few_trades", "fragile"].includes(row.reading)).length,
    };
  });
}

/** `Comunicações` fica com menos de 5 papéis: entra em "Outros setores", com o motivo. */
const SMALL_SECTOR = "Comunicações";

function thinSector(rows: readonly MovementRow[], { sectorWithoutVolume }: MarketOptions): MovementRow[] {
  let kept = 0;
  return rows.map((row) => {
    // Os cinco têm de ter variação, para o setor também ter.
    if (row.sector !== SMALL_SECTOR || (sectorWithoutVolume && row.change_percent === null)) return row;
    kept += 1;
    if (sectorWithoutVolume && kept === 1) return { ...row, normal_volume: null, volume_ratio: null };
    return kept <= (sectorWithoutVolume ? QUORUM : 3) ? row : { ...row, sector: "Consumo não Cíclico" };
  });
}

/** A resposta de `GET /market/movements`. */
export function marketMovements(state: SessionState, session: string | null, options: MarketOptions): MarketMovements {
  if (state.last_session === null || session === null) {
    return { session_state: state, session: null, computed_at: null, sessions: [], groups: [], sectors: [], rows: [], owned: { covered: options.covered, uncovered: options.uncovered } };
  }
  const sessions = sessionsOf(options);
  const owned = new Set(options.owned);
  const rows = thinSector(rowsOf(session, { ...options, quiet: options.quiet && session === options.last }), options).map((row) => (owned.has(row.symbol) ? { ...row, in_portfolio: true } : row));
  return {
    session_state: state,
    session,
    computed_at: `${session}T20:41:00-03:00`,
    sessions,
    groups: (["stocks", "funds"] as const).map((group) => groupSummary(group, session, rows, sessions)),
    sectors: sectorsOf(session, rows),
    rows,
    owned: { covered: options.covered, uncovered: options.uncovered },
  };
}

/** A resposta de `GET /portfolio/movement`: os fora do comum, do mais afastado para o menos. */
export function portfolioMovement(state: SessionState, options: MarketOptions): PortfolioMovement {
  const market = marketMovements(state, state.last_session, options);
  const mine = market.rows.filter((row) => row.in_portfolio);
  const items = mine
    .filter((row) => ["euphoria", "panic", "backed", "few_trades", "fragile"].includes(row.reading))
    .map((row) => ({ asset_id: `m-${row.symbol.toLowerCase()}`, symbol: row.symbol, reading: row.reading, change_percent: row.change_percent ?? 0, times_usual: row.times_usual ?? 0 }))
    .sort((a, b) => b.times_usual - a.times_usual);
  return {
    session_state: state,
    session: market.session,
    covered: options.covered,
    uncovered: options.uncovered,
    with_market: mine.filter((row) => row.reading === "with_market").length,
    market: market.groups.map((g) => ({ group: g.group, change_percent: g.market_change_percent, times_usual: g.market_times_usual })),
    items,
  };
}
