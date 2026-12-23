import type {
  AssetMovement,
  MovementCoverage,
  MovementDay,
  MovementGroup,
  MovementKind,
  MovementLive,
  MovementNote,
  MovementPeriods,
  Reading,
  ReadingReason,
  SessionState,
} from "../api/movementTypes";

/*
 * O movimento do preço no banco falso (docs/api.md § Movimentos): o calendário
 * dos pregões, os papéis fictícios com um caso de cada leitura e a regra do
 * servidor, que aqui também decide o nome: um dia só recebe a leitura que os
 * números dele dão. Papéis e números inventados.
 */

/* ---------- Sorteio repetível ---------- */

export type Random = () => number;

/** Um sorteio com semente: o mesmo texto dá sempre os mesmos números. */
export function randomFrom(seed: string): Random {
  let state = 2_166_136_261;
  for (const char of seed) state = Math.imul(state ^ (char.codePointAt(0) ?? 0), 16_777_619);
  return () => {
    state = (state + 0x6d_2b_79_f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4_294_967_296;
  };
}

export const between = (random: Random, low: number, high: number) => low + random() * (high - low);

const round = (value: number, digits: number) => Number(value.toFixed(digits));

/* ---------- O calendário ---------- */

const HOLIDAYS = new Set(["2026-09-07", "2026-10-12", "2026-11-02", "2026-11-20", "2026-12-24", "2026-12-25", "2026-12-31", "2027-01-01"]);

const isoOf = (date: Date) => date.toISOString().slice(0, 10);

function shiftDay(iso: string, days: number): string {
  const date = new Date(`${iso}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return isoOf(date);
}

export function isSession(iso: string): boolean {
  const week = new Date(`${iso}T12:00:00Z`).getUTCDay();
  return week !== 0 && week !== 6 && !HOLIDAYS.has(iso);
}

/** Os `count` pregões até `last`, do mais velho ao mais novo. */
export function sessionsUntil(last: string, count = 60): string[] {
  const sessions: string[] = [];
  for (let day = last; sessions.length < count; day = shiftDay(day, -1)) if (isSession(day)) sessions.unshift(day);
  return sessions;
}

/** O pregão `count` à frente (ou atrás, negativo) de `from`. */
export function shiftSession(from: string, count: number): string {
  let day = from;
  for (let left = Math.abs(count); left > 0; ) {
    day = shiftDay(day, Math.sign(count));
    if (isSession(day)) left -= 1;
  }
  return day;
}

/** O dia em que o mercado inteiro caiu (o pior pregão da pesquisa, com números inventados). */
export const CRASH = "2026-10-26";
export const LAST_SESSION = "2026-12-22";

/** Quanto a metade de cada grupo andou no pregão, em %. */
export function marketChange(group: MovementGroup, session: string): number {
  if (session === CRASH) return group === "stocks" ? -19.92 : -5.54;
  if (session === "2026-10-05") return group === "stocks" ? 3.12 : 0.62;
  if (session === LAST_SESSION) return group === "stocks" ? 0.41 : -0.08;
  const random = randomFrom(`market:${group}:${session}`);
  return round(between(random, -1, 1) * (group === "stocks" ? 1.1 : 0.35), 2);
}

/** Quanto o mercado costuma se mexer num dia. */
const MARKET_USUAL: Record<MovementGroup, number> = { stocks: 0.82, funds: 0.26 };

export function marketTimesUsual(group: MovementGroup, session: string): number {
  return round(Math.abs(marketChange(group, session)) / MARKET_USUAL[group], 1);
}

/* ---------- A regra ---------- */

/** O que se mediu no dia; a leitura sai daqui. */
export type RawDay = {
  change: number;
  market: number;
  /** Quanto o papel costuma se mexer além do mercado, em p.p. */
  usual: number;
  /** Quanto do caminho o preço médio do dia andou. */
  follow: number;
  trades: number;
  volumeRatio: number;
};

export type Verdict = { reading: Reading; reasons: ReadingReason[] };

function fragileReasons({ trades, follow }: RawDay): ReadingReason[] {
  const reasons: ReadingReason[] = [];
  if (trades < 20) reasons.push("few_trades_under_20");
  if (follow < 0.25) reasons.push("close_far_from_average");
  return reasons;
}

/** Com lastro e com volume de 3 vezes: o nome segue o lado do fechamento e o do movimento contra o mercado. */
function crowded(change: number, beyond: number): Reading {
  if (change > 0 && beyond > 0) return "euphoria";
  return change < 0 && beyond < 0 ? "panic" : "backed";
}

/** A regra do servidor (docs/mercado.md, "Movimentos"), com as correções da especificação. */
export function readDay(raw: RawDay): Verdict {
  const beyond = raw.change - raw.market;
  if (Math.abs(beyond) < 2 * raw.usual) {
    const swept = Math.abs(raw.change) >= 2 * raw.usual && raw.market / raw.change >= 0.5;
    return { reading: swept ? "with_market" : "common", reasons: [] };
  }
  const reasons = fragileReasons(raw);
  if (reasons.length > 0) return { reading: "fragile", reasons };
  if (raw.trades < 100) return { reading: "few_trades", reasons: [] };
  return { reading: raw.volumeRatio >= 3 ? crowded(raw.change, beyond) : "backed", reasons: [] };
}

/* ---------- Os papéis ---------- */

export type Override = Partial<RawDay> & { sector?: number; sibling?: { change_percent: number; reading: Reading }; notes?: MovementNote[] };

/** Por que o último pregão não tem leitura. */
type NoReading = { reading: "no_reading" | "no_trade"; reason?: ReadingReason; since: number };

export type Paper = {
  symbol: string;
  name: string;
  kind: MovementKind;
  group: MovementGroup;
  shareClass: string | null;
  sector: { name: string; papers: number } | null;
  /** O fechamento do último pregão. */
  price: number;
  usual: number;
  trades: number;
  volume: number;
  /** A parte emitida num dia comum, em %; `null` com o motivo em `issuedGap`. */
  issued: number | null;
  issuedGap?: "unit" | "share_class" | "unknown";
  sibling?: string;
  recovery?: boolean;
  /** O caso do último pregão. */
  last?: Override;
  /** O último pregão sem leitura. */
  none?: NoReading;
  /** Só negociou nos últimos `history` pregões. */
  history?: number;
  /** Os outros dias fora do comum: quantos pregões atrás. */
  unusual?: Readonly<Record<number, Override>>;
  /** O caso do dia em que o mercado inteiro caiu. */
  crash?: Override;
  /** O dia sorteado na lista do pregão (os papéis de recheio): a página do ativo mostra o mesmo. */
  drawn?: (session: string, last: string) => Override | undefined;
};

const INDUSTRIALS = { name: "Bens Industriais", papers: 31 };
const UTILITIES = { name: "Utilidade Pública", papers: 34 };
const CYCLICAL = { name: "Consumo Cíclico", papers: 58 };
const FINANCIAL = { name: "Financeiro", papers: 41 };
const MATERIALS = { name: "Materiais Básicos", papers: 27 };
const TECHNOLOGY = { name: "Tecnologia da Informação", papers: 19 };
const BRICK = { name: "Tijolo", papers: 96 };
const PAPER = { name: "Papel", papers: 88 };
const HYBRID = { name: "Híbrido", papers: 37 };
const FUND_OF_FUNDS = { name: "Fundo de fundos", papers: 21 };

const stock = (paper: Omit<Paper, "kind" | "group" | "shareClass"> & Partial<Pick<Paper, "kind" | "shareClass">>): Paper => ({
  kind: "stock",
  group: "stocks",
  shareClass: "ON",
  ...paper,
});
const fund = (paper: Omit<Paper, "kind" | "group" | "shareClass">): Paper => ({ kind: "fund", group: "funds", shareClass: null, ...paper });

/** Os papéis com nome, um para cada caso da especificação. */
export const PAPERS: readonly Paper[] = [
  stock({
    symbol: "FORT3",
    name: "FORTE INDÚSTRIA",
    sector: INDUSTRIALS,
    price: 42,
    usual: 1.708,
    trades: 1930,
    volume: 7_940_000,
    issued: 0.21,
    last: { change: 9.12, follow: 0.848, trades: 8412, volumeRatio: 5.2, sector: 0.62 },
    unusual: { 6: { change: -5.1, follow: 0.7, trades: 2460, volumeRatio: 1.6 }, 21: { change: 4.9, follow: 0.62, trades: 3105, volumeRatio: 2.97 }, 44: { change: -6.4, follow: 0.9, trades: 7020, volumeRatio: 3.6 } },
  }),
  stock({
    symbol: "DELT3",
    name: "DELTA BANCO",
    sector: FINANCIAL,
    price: 30.2,
    usual: 3.44,
    trades: 9_840,
    volume: 58_000_000,
    issued: 0.59,
    last: { change: -11.3, follow: 0.81, trades: 21_806, volumeRatio: 4.1, sector: -6.2 },
    unusual: { 17: { change: 8.1, follow: 0.55, trades: 14_200, volumeRatio: 1.9 } },
  }),
  stock({
    symbol: "GAMA11",
    name: "GAMA TRANSMISSÃO",
    kind: "unit",
    shareClass: null,
    sector: UTILITIES,
    price: 36.4,
    usual: 1.035,
    trades: 980,
    volume: 7_540_000,
    issued: null,
    issuedGap: "unit",
    last: { change: 3.1, follow: 0.814, trades: 1204, volumeRatio: 1.3, sector: 0.55 },
    unusual: { 12: { change: -2.9, follow: 0.5, trades: 1410, volumeRatio: 1.8 } },
  }),
  stock({
    symbol: "BETA3",
    name: "BETA VAREJO",
    sector: CYCLICAL,
    price: 4.36,
    usual: 2.4,
    trades: 35,
    volume: 61_000,
    issued: 0.03,
    sibling: "BETA4",
    last: { change: -8.4, follow: 0.19, trades: 14, volumeRatio: 0.623, sector: -0.35, sibling: { change_percent: -0.9, reading: "common" } },
    unusual: {
      12: { change: 6.1, follow: 0.8, trades: 164, volumeRatio: 2.2 },
      22: { change: -7.02, follow: 0.12, trades: 18, volumeRatio: 0.7 },
      31: { change: 5.6, follow: 0.6, trades: 61, volumeRatio: 1.4 },
      38: { change: -5.9, follow: 0.2, trades: 11, volumeRatio: 0.5 },
      51: { change: 6.6, follow: 0.7, trades: 122, volumeRatio: 1.9 },
    },
  }),
  stock({ symbol: "BETA4", name: "BETA VAREJO", shareClass: "PN", sector: CYCLICAL, price: 7.8, usual: 1.9, trades: 2210, volume: 18_600_000, issued: 0.42, sibling: "BETA3", last: { change: -0.9, follow: 0.6, trades: 1980, volumeRatio: 0.9, sector: -0.35 } }),
  stock({
    symbol: "CURT3",
    name: "CURTA SIDERURGIA",
    sector: MATERIALS,
    price: 14.6,
    usual: 1.9,
    trades: 720,
    volume: 8_200_000,
    issued: 0.31,
    last: { change: 6.4, follow: 0.13, trades: 640, volumeRatio: 1.2, sector: 0.8 },
  }),
  stock({ symbol: "ALFA4", name: "ALFA ENERGIA", shareClass: "PN", sector: UTILITIES, price: 11.5, usual: 3.1, trades: 2350, volume: 64_000_000, issued: 0.4, last: { change: -5.4, follow: 0.72, trades: 2100, volumeRatio: 1.4, sector: -1.1 } }),
  stock({ symbol: "HOLD4", name: "HOLD PARTICIPAÇÕES", shareClass: "PNA", sector: FINANCIAL, price: 9.9, usual: 1.2, trades: 26, volume: 41_000, issued: null, issuedGap: "share_class", last: { change: 0.8, follow: 0.6, trades: 9, volumeRatio: 0.4, sector: 0.12 } }),
  stock({ symbol: "AERF3", name: "AERO FICTÍCIA", sector: INDUSTRIALS, price: 21.9, usual: 2.6, trades: 1480, volume: 5_400_000, issued: 0.26, last: { change: -1.8, follow: 0.6, trades: 1390, volumeRatio: 0.9, sector: -0.35 }, crash: { change: -18.1, follow: 0.9, trades: 6120, volumeRatio: 2.6 } }),
  stock({ symbol: "SOLO3", name: "SOLO SEM CLASSIFICAÇÃO", sector: null, price: 5.3, usual: 2.9, trades: 610, volume: 700_000, issued: 0.18, last: { change: 0, follow: 0.5, trades: 402, volumeRatio: 0.7 }, crash: { change: -9.4, follow: 0.7, trades: 3200, volumeRatio: 4 } }),
  stock({ symbol: "NOVA3", name: "NOVA TECNOLOGIA", sector: TECHNOLOGY, price: 18.3, usual: 2.2, trades: 880, volume: 2_400_000, issued: null, issuedGap: "unknown", history: 12, none: { reading: "no_reading", reason: "short_history", since: 1 } }),
  stock({ symbol: "RECU3", name: "RECUPERA SA", sector: CYCLICAL, price: 0.43, usual: 6.8, trades: 340, volume: 900_000, issued: 1.4, recovery: true, none: { reading: "no_reading", reason: "corporate_event", since: 1 }, last: { change: 0, notes: [{ type: "reverse_split" }] } }),
  fund({
    symbol: "FAKE11",
    name: "FII FAKE LOGÍSTICA",
    sector: BRICK,
    price: 95,
    usual: 0.857,
    trades: 118,
    volume: 610_000,
    issued: 0.04,
    last: { change: -2.05, follow: 0.721, trades: 47, volumeRatio: 0.9, sector: -0.12, notes: [{ type: "ex_income", amount: 0.8 }] },
    unusual: { 20: { change: -2.4, follow: 0.66, trades: 92, volumeRatio: 1.7 } },
  }),
  fund({ symbol: "TIJO11", name: "FII TIJOLO LAJES", sector: BRICK, price: 61.5, usual: 0.9, trades: 22, volume: 88_000, issued: 0.02, none: { reading: "no_reading", reason: "no_prior_trade", since: 3 } }),
  fund({ symbol: "PAPL11", name: "FII PAPEL RECEBÍVEIS", sector: PAPER, price: 9.6, usual: 0.6, trades: 14, volume: 31_000, issued: 0.01, none: { reading: "no_trade", since: 3 } }),
  fund({ symbol: "HIBR11", name: "FII HÍBRIDO RENDA", sector: HYBRID, price: 101.2, usual: 0.7, trades: 640, volume: 5_600_000, issued: 0.09, last: { change: 0.3, follow: 0.6, trades: 590, volumeRatio: 1, sector: 0.04 } }),
  // Parou a um passo do corte: 1,96 vez é dia comum e não pode aparecer como 2,0.
  fund({ symbol: "FOFS11", name: "FII FUNDO DE FUNDOS", sector: FUND_OF_FUNDS, price: 8.4, usual: 0.5, trades: 210, volume: 900_000, issued: 0.05, last: { change: -1.06, follow: 0.7, trades: 560, volumeRatio: 2.97, sector: -0.2 } }),
];

/** Os tipos sem leitura, pelos papéis fictícios que o app já usa. */
const UNCOVERED: Readonly<Record<string, MovementCoverage>> = { BOVX11: "etf", BOVA11: "etf", IVVB11: "etf", BDRX34: "bdr", QBTC11: "crypto", BTC: "crypto", FIAG11: "fiagro" };

export function coverageOf(symbol: string): MovementCoverage {
  return UNCOVERED[symbol] ?? "covered";
}

const added = new Map<string, Paper>();

/** Mais papéis (os da página, que não têm caso próprio): a página do ativo também os abre. */
export function addPaper(paper: Paper) {
  added.set(paper.symbol, paper);
}

/** O papel pelo símbolo; o que não tem caso próprio vira um dia comum. */
export function paperOf(symbol: string): Paper {
  const own = PAPERS.find((paper) => paper.symbol === symbol) ?? added.get(symbol);
  if (own) return own;
  const random = randomFrom(symbol);
  const isFund = symbol.endsWith("11");
  const base = { symbol, name: symbol, price: round(between(random, 8, 90), 2), usual: round(between(random, 0.8, 2.4), 2), trades: 640, volume: 3_100_000, issued: 0.12 };
  const last = { change: round(between(random, -0.6, 0.9), 2), follow: 0.6, trades: 590, volumeRatio: 0.9, sector: 0.1 };
  return isFund ? fund({ ...base, usual: 0.7, sector: BRICK, last }) : stock({ ...base, sector: FINANCIAL, last });
}

/* ---------- Os dias de um papel ---------- */

/** Um dia comum sorteado: longe do corte e com o volume abaixo de 3 vezes. */
function ordinary(paper: Paper, session: string): Override {
  const random = randomFrom(`${paper.symbol}:${session}`);
  const market = marketChange(paper.group, session);
  const change = round(market + between(random, -1.3, 1.3) * paper.usual * (0.4 + random() * 0.6), 2);
  const follow = between(random, 0.3, 1);
  const busy = between(random, 0.6, 1.5);
  return {
    change,
    follow,
    trades: Math.max(1, Math.round(paper.trades * busy)),
    // O volume anda com os negócios, a menos do tamanho deles no dia.
    volumeRatio: round(busy * between(random, 0.8, 1.25), 3),
    sector: round(market + between(random, -0.6, 0.6), 2),
  };
}

function overrideOf(paper: Paper, session: string, ago: number, last: string): Override {
  const drawn = paper.drawn?.(session, last);
  if (drawn) return drawn;
  if (session === CRASH) return { ...ordinary(paper, session), ...(paper.crash ?? { change: marketChange(paper.group, session) + 0.4 * paper.usual }) };
  if (ago === 0 && paper.last) return paper.last;
  return paper.unusual?.[ago] ?? ordinary(paper, session);
}

const NO_NUMBERS = {
  last_trade_session: null,
  sessions_since_trade: null,
  last_trade_price: null,
  change_percent: null,
  average_change_percent: null,
  beyond_market_percent: null,
  usual_move_percent: null,
  times_usual: null,
  follow_through: null,
  sibling: null,
} as const;

/** O período de 5 ou 20 pregões: a variação composta dos dias dele contra a do mercado. */
function periodOf(paper: Paper, days: readonly MovementDay[], at: number, count: number): NonNullable<MovementPeriods["5"]> {
  const window = days.slice(at - count + 1, at + 1);
  // A partida é o fechamento de antes do primeiro pregão do período.
  const from = days[at - count]?.session ?? null;
  const empty = { from, change_percent: null, beyond_market_percent: null, times_usual: null, unusual: null, volume_ratio: null };
  if (from === null || window.length < count) return { ...empty, gap: "short_history" };
  if (window.some((day) => day.notes.some((note) => note.type !== "ex_income"))) return { ...empty, gap: "corporate_event" };
  const traded = window.filter((day) => day.change_percent !== null);
  if (traded.length < count * 0.6) return { ...empty, gap: "few_sessions" };
  const compound = (pick: (day: MovementDay) => number) => (traded.reduce((total, day) => total * (1 + pick(day) / 100), 1) - 1) * 100;
  const change = round(compound((day) => day.change_percent ?? 0), 2);
  const beyond = round(change - compound((day) => day.market_change_percent ?? 0), 2);
  const times = round(Math.abs(beyond) / (paper.usual * Math.sqrt(count)), 2);
  const volume = traded.reduce((total, day) => total + (day.volume_ratio ?? 0), 0) / traded.length;
  return { from, change_percent: change, beyond_market_percent: beyond, times_usual: times, unusual: times >= 2, volume_ratio: round(volume, 2), gap: null };
}

function silentDay(paper: Paper, sessions: readonly string[], index: number): MovementDay {
  const none = paper.none ?? { reading: "no_trade", since: 1 };
  const session = sessions[index] ?? "";
  const reading: Reading = none.reading;
  const traded = reading === "no_reading";
  return {
    ...NO_NUMBERS,
    session,
    reading,
    reasons: none.reason ? [none.reason] : [],
    last_trade_session: shiftSession(session, -none.since),
    sessions_since_trade: none.since,
    last_trade_price: paper.price,
    valid_days: paper.history ?? 41,
    close: traded ? paper.price : null,
    average_price: traded ? paper.price : null,
    previous_close: none.since === 1 ? paper.price : null,
    adjusted_close: traded ? paper.price : null,
    market_change_percent: marketChange(paper.group, session),
    market_times_usual: marketTimesUsual(paper.group, session),
    trades: traded ? paper.trades : null,
    normal_trades: paper.trades,
    volume: traded ? paper.volume : null,
    normal_volume: paper.volume,
    volume_ratio: traded ? 1 : null,
    quantity: traded ? Math.round(paper.volume / paper.price) : null,
    normal_quantity: Math.round(paper.volume / paper.price),
    issued_share_percent: traded ? paper.issued : null,
    normal_issued_share_percent: paper.issued,
    issued_gap: paper.issuedGap ?? null,
    sector_change_percent: null,
    sector_papers: paper.sector?.papers ?? null,
    periods: {},
    notes: paper.last?.notes ?? [],
  };
}

function tradedDay(paper: Paper, session: string, ago: number, close: number, last: string): MovementDay {
  const over = overrideOf(paper, session, ago, last);
  const usual = over.usual ?? paper.usual;
  const market = marketChange(paper.group, session);
  const change = over.change ?? 0;
  const raw: RawDay = { change, market, usual, follow: over.follow ?? 0.6, trades: over.trades ?? paper.trades, volumeRatio: over.volumeRatio ?? 1 };
  const beyond = change - market;
  const average = round(market + raw.follow * beyond, 2);
  const previous = close / (1 + change / 100);
  const volume = Math.round(paper.volume * raw.volumeRatio);
  const verdict = readDay(raw);
  const silent = paper.history !== undefined;
  return {
    session,
    reading: silent ? "no_reading" : verdict.reading,
    reasons: silent ? ["short_history"] : verdict.reasons,
    last_trade_session: shiftSession(session, -1),
    sessions_since_trade: 1,
    last_trade_price: round(previous, 2),
    valid_days: paper.history ?? 58,
    close: round(close, 2),
    average_price: round(previous * (1 + average / 100), 2),
    previous_close: round(previous, 2),
    adjusted_close: round(close, 4),
    change_percent: change,
    average_change_percent: average,
    market_change_percent: market,
    market_times_usual: marketTimesUsual(paper.group, session),
    beyond_market_percent: round(beyond, 2),
    usual_move_percent: silent ? null : usual,
    times_usual: silent ? null : round(Math.abs(beyond) / usual, 4),
    follow_through: round(raw.follow, 3),
    trades: raw.trades,
    normal_trades: silent ? null : paper.trades,
    volume,
    normal_volume: silent ? null : paper.volume,
    volume_ratio: silent ? null : raw.volumeRatio,
    quantity: Math.round(volume / close),
    normal_quantity: silent ? null : Math.round(paper.volume / close),
    issued_share_percent: paper.issued === null ? null : round(paper.issued * raw.volumeRatio, 3),
    normal_issued_share_percent: paper.issued,
    issued_gap: paper.issuedGap ?? null,
    sector_change_percent: paper.sector === null ? null : (over.sector ?? round(market, 2)),
    sector_papers: paper.sector?.papers ?? null,
    sibling: paper.sibling === undefined ? null : (over.sibling ?? { change_percent: round(change * 0.7, 2), reading: "common" }),
    periods: {},
    notes: over.notes ?? [],
  };
}

const daysMemory = new Map<string, MovementDay[]>();

/** Os 60 pregões de um papel até `last`, com o preço andando para trás a partir do de hoje. */
export function daysOf(symbol: string, last: string): MovementDay[] {
  const key = `${symbol}:${last}`;
  const known = daysMemory.get(key);
  if (known) return known;
  const paper = paperOf(symbol);
  const sessions = sessionsUntil(last);
  const days: MovementDay[] = [];
  let close = paper.price;
  for (let index = sessions.length - 1; index >= 0; index -= 1) {
    const ago = sessions.length - 1 - index;
    if (paper.history !== undefined && ago >= paper.history) break;
    const quiet = paper.none !== undefined && ago < (paper.none.reading === "no_trade" ? paper.none.since : 1);
    const day = quiet ? silentDay(paper, sessions, index) : tradedDay(paper, sessions[index] ?? "", ago, close, last);
    days.unshift(day);
    if (!quiet) close = close / (1 + (day.change_percent ?? 0) / 100);
  }
  const complete = days.map((day, index) => ({ ...day, periods: { "5": periodOf(paper, days, index, 5), "20": periodOf(paper, days, index, 20) } }));
  daysMemory.set(key, complete);
  return complete;
}

/* ---------- O dia de hoje ---------- */

export type LiveSeed = { status: MovementLive["status"]; as_of: string; change?: number; ratio?: number; notes?: MovementNote[] };

/** O bloco de hoje de um papel, contra o último fechamento. */
export function liveOf(symbol: string, state: SessionState, seed: LiveSeed): MovementLive {
  const paper = paperOf(symbol);
  const { price: previous } = paper;
  const change = seed.change ?? 1.2;
  const ratio = seed.ratio ?? 0.42;
  const normal = Math.round(paper.volume / previous);
  const silent = seed.status === "no_trade";
  const gone = silent || seed.status === "not_tracked";
  // Sem negócio hoje, o preço e a hora são os do último negócio.
  const last = silent && state.last_session !== null ? { as_of: `${state.last_session}T20:12:00Z`, price: previous } : { as_of: null, price: null };
  return {
    status: seed.status,
    ...(gone ? last : { as_of: seed.as_of, price: round(previous * (1 + change / 100), 2) }),
    change_percent: gone ? null : change,
    previous_close: previous,
    previous_session: state.last_session,
    quantity: gone ? null : Math.round(normal * ratio),
    normal_quantity: normal,
    usual_move_percent: paper.usual,
    issued_share_percent: gone || paper.issued === null ? null : round(paper.issued * ratio, 3),
    normal_issued_share_percent: paper.issued,
    notes: gone ? [] : (seed.notes ?? []),
  };
}

const TYPICAL_DAYS: Record<MovementGroup, number> = { stocks: 6, funds: 5 };

/** A resposta de `GET /market/assets/{symbol}/movement`. */
export function movementOf(symbol: string, state: SessionState, live: MovementLive | null): AssetMovement {
  const coverage = coverageOf(symbol);
  if (coverage !== "covered") {
    return { symbol, coverage, group: null, kind: null, share_class: null, session_state: state, sector: null, sibling: null, judicial_recovery: false, typical_unusual_days: null, days: [], live: null };
  }
  const paper = paperOf(symbol);
  return {
    symbol,
    coverage,
    group: paper.group,
    kind: paper.kind,
    share_class: paper.shareClass,
    session_state: state,
    sector: paper.sector,
    sibling: paper.sibling === undefined ? null : { symbol: paper.sibling },
    judicial_recovery: paper.recovery === true,
    typical_unusual_days: TYPICAL_DAYS[paper.group],
    days: state.last_session === null ? [] : daysOf(symbol, state.last_session),
    live,
  };
}
