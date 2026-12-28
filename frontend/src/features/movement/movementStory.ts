import type { AssetMovement, MovementDay, MovementLive, MovementNews, MovementNote, MovementPeriod, NewsWindow, PeriodDays, Reading, SessionState } from "../../api/movementTypes";
import { dayOfInstant } from "../../lib/dates";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import {
  changeText,
  clockText,
  closureName,
  countText,
  isFlat,
  isUnusual,
  ISSUED_GAP_TEXT,
  issuedNoun,
  issuedText,
  moved,
  movedBy,
  moveNoun,
  moveText,
  onSessionDay,
  perShareText,
  PERIOD_DAYS,
  pointsText,
  READING_TONIGHT,
  READING_LABEL,
  sessionDay,
  shortDay,
  timesText,
  titlesNoun,
  tradesText,
  weekday,
  weekdayShort,
} from "./movementText";

/*
 * As frases do movimento de um papel (docs/design.md, "Movimentos"): uma função
 * pura por título, testada em cada ramo. O dia lido vem sempre no passado e com
 * a data; o de hoje, no presente e sem o nome de leitura nenhuma.
 */

const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** O papel foi para um lado e, descontado o mercado, para o outro. */
export function againstMarket(day: Pick<MovementDay, "change_percent" | "beyond_market_percent">): boolean {
  const { change_percent: change, beyond_market_percent: beyond } = day;
  if (change === null || beyond === null || isFlat(change)) return false;
  return Math.sign(change) !== Math.sign(beyond);
}

const round2 = (value: number) => Math.round(value * 100) / 100;

/** A diferença para o mercado, contada com os números à vista: quem refaz a conta na tela acha o mesmo. */
export function beyondShown(day: Pick<MovementDay, "change_percent" | "market_change_percent" | "beyond_market_percent">): number | null {
  if (day.change_percent === null || day.market_change_percent === null) return day.beyond_market_percent;
  return round2(round2(day.change_percent) - round2(day.market_change_percent));
}

/* ---------- A frase do dia ---------- */

/** O que houve no dia, em uma frase, com o número que decide a leitura. */
export function dayTitle(symbol: string, day: MovementDay, today: string): string {
  const change = day.change_percent ?? 0;
  const when = onSessionDay(day.session, today);
  const did = `${symbol} ${moved(change)} ${moveText(change)} ${when}`;
  if (day.reading === "euphoria" || day.reading === "panic") return `${did}, com volume ${timesText(day.volume_ratio ?? 0)} o normal dele.`;
  if (day.reading === "with_market") return `${did}, com o mercado em ${moveNoun(day.market_change_percent ?? 0)} de ${moveText(day.market_change_percent ?? 0)}.`;
  const market = `o mercado ${movedBy(day.market_change_percent ?? 0)}`;
  if (isFlat(day.change_percent)) return `${symbol} fechou no mesmo preço ${when}; ${market}.`;
  if (againstMarket(day)) return `${did}; ${market}.`;
  return `${did}, com ${tradesText(day.trades ?? 0)}.`;
}

const FEW = 20;
/** De quanto em diante a variação assusta, mesmo sendo comum para o papel. */
const LOOKS_BIG = 5;

function fragileMeaning(day: MovementDay): string {
  const few = day.reasons.includes("few_trades_under_20");
  const far = day.reasons.includes("close_far_from_average");
  const average = changeText(day.average_change_percent ?? 0);
  const one = "Com tão poucos negócios, um só já muda o preço do dia.";
  if (few && far) return `${one} E o fechamento ficou longe dos outros: na média do dia, os negócios saíram a ${average}.`;
  if (far) return `O fechamento ficou longe dos outros negócios: na média do dia, eles saíram a ${average}.`;
  return one;
}

/** O fim da frase do dia comum que saiu de menos de 20 negócios. */
function fewTradesNote(trades: number | null): string {
  if (trades === null || trades >= FEW) return "";
  if (trades === 1) return " O preço saiu de um negócio só.";
  return ` O preço saiu de ${tradesText(trades)}: com tão poucos, um só já muda o preço do dia.`;
}

function commonMeaning(day: MovementDay): string {
  const big = Math.abs(day.change_percent ?? 0) >= LOOKS_BIG && day.usual_move_percent !== null;
  const base = big
    ? `Parece muito, mas é comum para ele: num dia qualquer, ele se mexe cerca de ${pointsText(day.usual_move_percent ?? 0)} além do mercado.`
    : "Está dentro do que ele costuma se mexer num dia.";
  return base + fewTradesNote(day.trades);
}

function backedMeaning(day: MovementDay): string {
  const many = "preço saiu de muitos negócios, e o preço médio do dia foi junto.";
  if (!againstMarket(day)) return `O ${many}`;
  const side = (day.beyond_market_percent ?? 0) > 0 ? "acima" : "abaixo";
  return `Descontado o mercado, ele ficou ${side} dos outros. O ${many}`;
}

/** O que a leitura quer dizer, em linguagem comum. */
export function dayMeaning(day: MovementDay): string {
  const together = `Foram ${tradesText(day.trades ?? 0)}, e o preço médio do dia foi junto.`;
  switch (day.reading) {
    case "euphoria":
      return `${together} Euforia é o nome que o Prumo dá à alta com muito volume; não é um juízo sobre o preço.`;
    case "panic":
      return `${together} Pânico é o nome que o Prumo dá à queda com muito volume; não é um juízo sobre o preço.`;
    case "backed":
      return backedMeaning(day);
    case "few_trades":
      return "É pouco para um movimento desse tamanho, mas o preço médio do dia foi junto.";
    case "fragile":
      return fragileMeaning(day);
    case "with_market":
      return "É mais do que ele costuma se mexer, mas foi o mercado inteiro. Descontado o mercado, o dia dele foi comum.";
    case "common":
      return commonMeaning(day);
    default:
      return "";
  }
}

/* ---------- Sem leitura ---------- */

const EVENT_NOTE: Record<"split" | "reverse_split" | "bonus", string> = {
  split: "desdobramento",
  reverse_split: "grupamento",
  bonus: "bonificação",
};

function eventName(day: MovementDay): string {
  const note = day.notes.find((n) => n.type !== "ex_income");
  return note ? EVENT_NOTE[note.type] : "um evento da empresa";
}

function sessionsAgo(count: number | null): string {
  if (count === null) return "";
  return count === 1 ? ", 1 pregão atrás" : `, ${count} pregões atrás`;
}

/** Quantos dias com negócio a regra pede nos 60 pregões. */
const NEEDED_DAYS = 30;

/** Por que o dia não tem leitura, com o número que falta. */
export function noReadingText(symbol: string, day: MovementDay, today: string, money: Money): string {
  const on = shortDay(day.session, today);
  if (day.reading === "no_trade") {
    const last = day.last_trade_session === null ? "" : ` O último negócio foi em ${shortDay(day.last_trade_session, today)}${priceAt(day.last_trade_price, money)}.`;
    return `${symbol} não negociou em ${on}.${last}`;
  }
  if (day.reasons.includes("no_prior_trade")) {
    const before = day.last_trade_session === null ? "" : ` O negócio de antes foi em ${shortDay(day.last_trade_session, today)}${sessionsAgo(day.sessions_since_trade)}, e a variação de um dia não existe.`;
    return `Sem leitura em ${on}: ${symbol} não negociou no pregão anterior.${before}`;
  }
  if (day.reasons.includes("corporate_event")) {
    return `Sem leitura em ${on}: houve ${eventName(day)} ou um salto grande de preço. A variação do dia mistura as duas coisas.`;
  }
  if (day.reasons.includes("zero_normal_volume")) {
    return `Sem leitura: em mais da metade dos pregões ${symbol} não negocia. Não há um dia normal para comparar.`;
  }
  return `Sem leitura: o Prumo precisa de ${NEEDED_DAYS} dias com negócio nos últimos 60 pregões para saber o que é normal, e ${symbol} tem ${day.valid_days ?? 0}.`;
}

function priceAt(price: number | null, money: Money): string {
  return price === null ? "" : `, a ${money.brl(price)}`;
}

/** A primeira leitura ainda não saiu. */
export function computingText({ sessions_read, sessions_needed }: NonNullable<SessionState["computing"]>): string {
  return `Calculando a primeira leitura. Para saber o que é normal de cada papel, o Prumo lê os ${sessions_needed} pregões anteriores: ${sessions_read} de ${sessions_needed} até agora. Sai sozinho, sem você fazer nada.`;
}

/** "Hoje não tem pregão (sábado). Este é o de sexta, 18/12."; `null` em dia de pregão. */
export function closureText(state: SessionState): string | null {
  const name = closureName(state);
  if (name === null) return null;
  const last = state.last_session === null ? "" : ` Este é o de ${sessionDay(state.last_session, state.today)}.`;
  return `Hoje não tem pregão (${name}).${last}`;
}

export type MovementStatText = {
  /** A leitura desenhada na caixa; `null` quando o que vai nela é só texto. */
  reading: Reading | null;
  text: string;
  /** O dia, embaixo, com o separador antes do caminho. */
  day: string;
  link: string | null;
};

/** A caixa "Movimento" da faixa de números: com o pregão de hoje por ler, a de ontem fica embaixo. */
export function movementStatText(movement: { session: string; reading: Reading } | null, state: SessionState | undefined): MovementStatText {
  if (movement === null) {
    if (state?.computing) return { reading: null, text: "Calculando", day: "primeira leitura", link: null };
    return { reading: null, text: "Sem leitura", day: "", link: "ver por quê" };
  }
  const { session, reading } = movement;
  const day = `em ${shortDay(session, state?.today ?? session)}`;
  if (state?.state === "open" || state?.state === "awaiting_file") {
    return { reading: null, text: "Sai à noite", day: `${day}: ${READING_LABEL[reading]} · `, link: "ver" };
  }
  return { reading, text: READING_LABEL[reading], day: `${day} · `, link: reading === "no_trade" ? "ver" : "ver por quê" };
}

/* ---------- O porquê ---------- */

export type WhyStepId = "price" | "average" | "trades" | "volume" | "issued";

export type WhyStep = {
  id: WhyStepId;
  question: string;
  /** O resultado, à direita. */
  result: string;
  text: string;
  /** Esta linha definiu a leitura. */
  decided: boolean;
};

/** Que linhas definiram cada leitura; a dos emitidos, nunca. */
function decidedBy(day: MovementDay): readonly WhyStepId[] {
  switch (day.reading) {
    case "euphoria":
    case "panic":
      return ["volume"];
    case "backed":
      return ["trades", "volume"];
    case "few_trades":
      return ["trades"];
    case "fragile":
      return [
        ...(day.reasons.includes("close_far_from_average") ? (["average"] as const) : []),
        ...(day.reasons.includes("few_trades_under_20") ? (["trades"] as const) : []),
      ];
    default:
      return ["price"];
  }
}

/** Em dia comum, as linhas 2 a 4 só mostram o número: não há o que julgar. */
const isQuiet = (reading: Reading) => reading === "common" || reading === "with_market";

function priceStep(day: MovementDay): Omit<WhyStep, "decided"> {
  const times = day.times_usual ?? 0;
  const change = day.change_percent ?? 0;
  const did = isFlat(change) ? "Fechou no mesmo preço" : sentence(movedBy(change));
  const usual = day.usual_move_percent ?? 0;
  const text = `${did}; o mercado ${movedBy(day.market_change_percent ?? 0)}. A diferença, ${pointsText(beyondShown(day) ?? 0)}, é ${timesText(times)} o que ele se mexe num dia comum (${pointsText(usual)}).`;
  return { id: "price", question: "Mexeu mais do que costuma?", result: priceResult(day.reading, times), text };
}

function priceResult(reading: Reading, times: number): string {
  if (reading === "with_market") return "Não, foi o mercado";
  return `${reading === "common" ? "Não" : "Sim"}, ${timesText(times)}`;
}

/** Quanto do caminho do fechamento o preço médio do dia andou, em palavra. */
export function followWord(ratio: number | null): "Sim" | "Em parte" | "Não" {
  if (ratio !== null && ratio >= 0.75) return "Sim";
  return ratio !== null && ratio >= 0.25 ? "Em parte" : "Não";
}

function averageStep(day: MovementDay): Omit<WhyStep, "decided"> {
  const average = changeText(day.average_change_percent ?? 0);
  return {
    id: "average",
    question: "O preço médio do dia foi junto?",
    result: isQuiet(day.reading) ? average : followWord(day.follow_through),
    text: `No fechamento, ${changeText(day.change_percent ?? 0)}; na média do dia, ${average}.`,
  };
}

function tradesBand(trades: number): string {
  if (trades < FEW) return "menos de 20";
  return trades < 100 ? "de 20 a 99" : "100 ou mais";
}

function tradesStep(day: MovementDay): Omit<WhyStep, "decided"> {
  const trades = day.trades ?? 0;
  return {
    id: "trades",
    question: "Saiu de quantos negócios?",
    result: isQuiet(day.reading) ? countText(trades) : `${countText(trades)}: ${tradesBand(trades)}`,
    text: day.normal_trades === null ? "" : `Num dia comum dele, são ${countText(day.normal_trades)}.`,
  };
}

function volumeStep(day: MovementDay, money: Money): Omit<WhyStep, "decided"> {
  const ratio = day.volume_ratio;
  const normal = day.normal_volume === null ? "" : `; num dia comum, ${money.compact(day.normal_volume)}`;
  const side = day.reading === "backed" && (ratio ?? 0) >= 3 ? " Vira Euforia só quando o papel sobe, e Pânico, só quando cai." : "";
  const times = ratio === null ? "Sem número" : timesText(ratio);
  return {
    id: "volume",
    question: "Quanto volume?",
    result: ratio === null || isQuiet(day.reading) ? times : `${times} o normal`,
    text: `${money.compact(day.volume ?? 0)}${normal}.${side}`,
  };
}

function issuedStep(day: MovementDay, group: AssetMovement["group"]): Omit<WhyStep, "decided"> {
  const question = `Quanto das ${issuedNoun(group)} emitidas?`;
  if (day.issued_share_percent === null) {
    return { id: "issued", question, result: "Sem número", text: `${ISSUED_GAP_TEXT[day.issued_gap ?? "unknown"]} Não entra na leitura.` };
  }
  const normal = day.normal_issued_share_percent === null ? "" : `Num dia comum dele, ${issuedText(day.normal_issued_share_percent)}. `;
  return { id: "issued", question, result: issuedText(day.issued_share_percent), text: `${normal}Não entra na leitura.` };
}

/** As cinco linhas do porquê, na ordem da regra. */
export function whySteps(day: MovementDay, group: AssetMovement["group"], money: Money): WhyStep[] {
  const decided = decidedBy(day);
  return [priceStep(day), averageStep(day), tradesStep(day), volumeStep(day, money), issuedStep(day, group)].map((step) => ({
    ...step,
    decided: decided.includes(step.id),
  }));
}

/** O provento ou o evento em ações que entrou na abertura, já fora da variação. */
function noteText(note: MovementNote, when: "neste dia" | "hoje", money: Money): string {
  const what = note.type === "ex_income" ? `Ficou sem direito ao provento de ${perShareText(money, note.amount)}` : `Teve ${EVENT_NOTE[note.type]}`;
  return `${what} ${when}. A variação daqui já desconta isso.`;
}

/** O que mais aconteceu no dia e muda como o número se lê. */
export function dayNotes(day: MovementDay, judicialRecovery: boolean, money: Money): string[] {
  const notes: string[] = [];
  if (day.close !== null && day.close > 0 && day.close < 1) {
    notes.push(`Um centavo é ${formatPercent(1 / day.close, 1)} deste preço: ele muda muito em % com pouco dinheiro.`);
  }
  notes.push(...day.notes.map((note) => noteText(note, "neste dia", money)));
  if (judicialRecovery) notes.push("Em recuperação judicial: ele se mexe tanto que muita coisa grande passa por dia comum.");
  return notes;
}

/* ---------- A régua do dia ---------- */

/** Até onde vai o dia comum, em % contra a véspera: o mercado, mais ou menos 2 vezes o que o papel costuma. */
export function commonBand(day: MovementDay): { from: number; to: number } | null {
  if (day.market_change_percent === null || day.usual_move_percent === null) return null;
  return { from: day.market_change_percent - 2 * day.usual_move_percent, to: day.market_change_percent + 2 * day.usual_move_percent };
}

/** O resumo da régua para o leitor de tela: a conclusão primeiro. */
export function rulerSummary(day: MovementDay): string {
  const band = commonBand(day);
  const change = day.change_percent ?? 0;
  const average = day.average_change_percent;
  if (band === null) return `Fechamento ${changeText(change)}.`;
  const where = (value: number) => (value < band.from || value > band.to ? "fora" : "dentro");
  const close = `Fechamento ${changeText(change)}, ${where(change)} da faixa do dia comum, de ${changeText(band.from)} a ${changeText(band.to)}.`;
  const middle = average === null ? "" : ` Preço médio do dia ${changeText(average)}, ${where(average)} dela.`;
  return `${close}${middle} Mercado ${changeText(day.market_change_percent ?? 0)}.`;
}

/* ---------- De onde veio ---------- */

/** A parte da variação que o setor ou o mercado explica. */
const HALF = 0.5;

/** O papel, o setor ou o mercado: de onde veio a maior parte. */
export function sourceTitle(day: MovementDay): string {
  const change = day.change_percent ?? 0;
  if (Math.abs(change) < 0.5) return "O papel, o setor e o mercado no dia";
  if ((day.market_change_percent ?? 0) / change >= HALF) return `A maior parte da ${moveNoun(change)} foi do mercado`;
  if (day.sector_change_percent === null) return "Foi além do mercado; não há setor para comparar";
  if (day.sector_change_percent / change >= HALF) return `O setor ${moved(change)} junto`;
  return `A maior parte da ${moveNoun(change)} foi do papel`;
}

/** Por que não há barra do setor. */
export function sectorGapText(symbol: string, movement: Pick<AssetMovement, "sector">): string {
  return movement.sector === null ? `O Prumo não tem o setor de ${symbol}.` : "Menos de 5 papéis do setor negociaram nesse dia.";
}

export function marketLabel(group: AssetMovement["group"]): string {
  return group === "funds" ? "Mercado (metade dos FIIs)" : "Mercado (metade das ações)";
}

/* ---------- No período ---------- */

function hasNumber(period: MovementPeriod | undefined): period is MovementPeriod & { change_percent: number } {
  return period?.change_percent !== undefined && period.change_percent !== null && period.gap === null;
}

/** Os 5 e os 20 pregões: o maior fora do comum vence. */
export function periodsTitle(day: Pick<MovementDay, "periods">): string {
  const known = PERIOD_DAYS.filter((days) => hasNumber(day.periods[days]));
  const unusual = known.filter((days) => day.periods[days]?.unusual === true);
  const widest = unusual.at(-1);
  if (widest !== undefined) return `Em ${widest} pregões, ${movedBy(day.periods[widest]?.change_percent ?? 0)}: fora do comum para ele`;
  if (known.length === 0) return "Em 5 e em 20 pregões, sem número para comparar";
  return `Em ${known.join(" e em ")} pregões, nada fora do comum`;
}

/** "fora do comum" ou "comum", na linha "Para ele". */
export function periodWord(unusual: boolean | null): string {
  if (unusual === null) return "—";
  return unusual ? "fora do comum" : "comum";
}

/** O motivo de cada período sem número, com o nome dele. */
export function periodGap(day: Pick<MovementDay, "periods">, days: PeriodDays): MovementPeriod["gap"] {
  return day.periods[days]?.gap ?? null;
}

/* ---------- Os 60 pregões ---------- */

/** "3 com preço frágil", "2 de euforia": a leitura depois da contagem. */
const COUNTED: Partial<Record<Reading, string>> = {
  euphoria: "de euforia",
  panic: "de pânico",
  backed: "com lastro",
  few_trades: "com poucos negócios",
  fragile: "com preço frágil",
};

export function unusualDays(days: readonly MovementDay[]): MovementDay[] {
  return days.filter((day) => isUnusual(day.reading));
}

/** A leitura que mais se repetiu; `null` no empate. */
function mostFrequent(days: readonly MovementDay[]): { reading: Reading; count: number } | null {
  const counts = new Map<Reading, number>();
  for (const day of days) counts.set(day.reading, (counts.get(day.reading) ?? 0) + 1);
  const ranked = [...counts].sort(([, a], [, b]) => b - a);
  const [first, second] = ranked;
  if (!first || first[1] === second?.[1]) return null;
  return { reading: first[0], count: first[1] };
}

/** Quantos dias fora do comum houve, e com que leitura na maioria. */
export function timelineTitle(days: readonly MovementDay[]): string {
  const unusual = unusualDays(days);
  const span = `em ${days.length} pregões`;
  const [only] = unusual;
  if (!only) return `Nenhum dia fora do comum ${span}`;
  if (unusual.length === 1) return `1 dia fora do comum ${span}, ${COUNTED[only.reading] ?? ""}`;
  const most = mostFrequent(unusual);
  const which = most ? `; ${most.count} ${COUNTED[most.reading] ?? ""}` : "";
  return `${unusual.length} dias fora do comum ${span}${which}`;
}

export type TimelineMeasure = "trades" | "volume" | "issued";

const MEASURE_NOUN: Record<TimelineMeasure, string> = { trades: "negócios", volume: "volume", issued: "parte dos títulos emitidos" };

/** O que o gráfico mede, sob o título. */
export function timelineSubtitle(movement: Pick<AssetMovement, "days" | "group" | "typical_unusual_days">, measure: TimelineMeasure, today: string): string {
  const [first] = movement.days;
  if (!first) return "";
  const { typical_unusual_days: typical } = movement;
  const half = movement.group === "funds" ? "dos FIIs" : "das ações";
  const compare = typical === null ? "" : ` Metade ${half} teve ${typical} ou mais.`;
  return `Variação acumulada desde ${shortDay(first.session, today)} e ${MEASURE_NOUN[measure]} por pregão; o tracejado é o normal dele.${compare}`;
}

/** "14 negócios (normal: 35)". */
function tradesPair({ trades, normal_trades: normal }: MovementDay): string {
  if (trades === null) return "";
  return normal === null ? tradesText(trades) : `${tradesText(trades)} (normal: ${countText(normal)})`;
}

/** A medida de um pregão por extenso, com o normal daquele dia. */
function measureText(day: MovementDay, measure: TimelineMeasure, money: Money): string {
  const pair = (value: number | null, normal: number | null, text: (value: number) => string) => {
    if (value === null) return "";
    return normal === null ? text(value) : `${text(value)} (normal: ${text(normal)})`;
  };
  if (measure === "trades") return tradesPair(day);
  if (measure === "volume") return pair(day.volume, day.normal_volume, money.compact);
  return pair(day.issued_share_percent, day.normal_issued_share_percent, issuedText);
}

/** Um pregão numa linha, embaixo do gráfico: o dia, a leitura, a variação e a medida. */
export function sessionReadout(day: MovementDay, measure: TimelineMeasure, today: string, money: Money): string {
  const change = day.change_percent === null ? "" : changeText(day.change_percent);
  return [`${weekdayShort(day.session)}, ${shortDay(day.session, today)}`, READING_LABEL[day.reading], change, measureText(day, measure, money)].filter((part) => part !== "").join(" · ");
}

/** O resumo do gráfico para o leitor de tela: a conclusão e cada dia fora do comum. */
export function timelineSummary(days: readonly MovementDay[], today: string): string {
  const listed = unusualDays(days).map((day) => `${shortDay(day.session, today)}, ${changeText(day.change_percent ?? 0)}, ${READING_LABEL[day.reading]}`);
  return [timelineTitle(days), ...listed].join(". ");
}

/* ---------- O bloco de hoje ---------- */

/** Em que momento o bloco de hoje está: aberto, fechado à espera do arquivo, ou o arquivo de ontem que não saiu. */
export type LiveMoment = "open" | "closed" | "late";

export function liveMoment(state: SessionState, live: MovementLive | null): LiveMoment | null {
  if (state.state === "idle" || live === null) return null;
  if (state.state === "open") return "open";
  return isLate(state, live) ? "late" : "closed";
}

/** O preço é de um pregão de antes que ainda não tem leitura. Sem negócio hoje, a hora é a do último negócio e não diz isso. */
function isLate({ today, last_session: last }: SessionState, { status, as_of: asOf }: MovementLive): boolean {
  if (status === "no_trade" || asOf === null) return false;
  const day = dayOfInstant(asOf);
  return day < today && (last === null || day > last);
}

/** O dia de que o bloco fala: hoje, a não ser no pregão de antes à espera do arquivo. */
function liveDay(state: SessionState, live: MovementLive, moment: LiveMoment): string {
  return moment === "late" && live.as_of !== null ? dayOfInstant(live.as_of) : state.today;
}

/** O provento ou o evento de hoje, com o texto das notas do dia. */
export function liveNotes(live: MovementLive, moment: LiveMoment, money: Money): string[] {
  return live.notes.map((note) => noteText(note, moment === "late" ? "neste dia" : "hoje", money));
}

/** "Hoje, qua., 23/12 · em andamento". */
export function liveHeading(state: SessionState, live: MovementLive, moment: LiveMoment): string {
  const day = liveDay(state, live, moment);
  const name = `${weekdayShort(day)}, ${shortDay(day, state.today)}`;
  if (moment === "open") return `Hoje, ${name} · em andamento`;
  if (moment === "closed") return `Hoje, ${name} · fechado, leitura a caminho`;
  return `${sentence(name)} · leitura ainda não saiu`;
}

/** O preço de antes, pelo dia: "ontem" ou "sexta, 19/12". */
function previousDay(previous: string | null, today: string): string {
  if (previous === null) return "do último fechamento";
  const gap = (Date.parse(`${today}T12:00:00Z`) - Date.parse(`${previous}T12:00:00Z`)) / 86_400_000;
  return gap === 1 ? "de ontem" : `de ${weekday(previous)}, ${shortDay(previous, today)}`;
}

/** A frase do preço de agora, no presente; fechado, no passado. */
export function livePriceText(symbol: string, state: SessionState, live: MovementLive, moment: LiveMoment, money: Money): string {
  const change = live.change_percent;
  if (change === null || live.price === null) return "";
  if (moment !== "open") {
    const closed = isFlat(change) ? `no mesmo preço, ${money.brl(live.price)}` : `em ${moveNoun(change)} de ${moveText(change)}, a ${money.brl(live.price)}`;
    return `${symbol} fechou ${closed}.`;
  }
  if (isFlat(change)) return `${symbol} está no preço ${previousDay(live.previous_session, state.today)}, ${money.brl(live.price)}.`;
  // "p.p." já fecha a frase.
  const usual = live.usual_move_percent === null ? "" : ` Num dia comum inteiro, ele se mexe cerca de ${pointsText(live.usual_move_percent)}`;
  return `${symbol} ${change < 0 ? "cai" : "sobe"} ${moveText(change)} agora, a ${money.brl(live.price)}.${usual}`;
}

/** Quanto já negociou contra um dia inteiro comum: só o que é definitivo com o pregão no meio. */
export function liveVolumeText(live: MovementLive, asset: Pick<AssetMovement, "kind" | "group">, moment: LiveMoment): string {
  const { quantity, normal_quantity: normal } = live;
  if (quantity === null || normal === null || normal <= 0) return "";
  const noun = titlesNoun(asset.kind, asset.group);
  const ratio = quantity / normal;
  if (moment !== "open") return `Negociou ${countText(quantity)} ${noun}; um dia comum tem ${countText(normal)}.`;
  if (ratio >= 1) return `Já negociou mais que um dia inteiro comum: ${countText(quantity)} ${noun}, ${timesText(ratio)}.`;
  return `Até agora, ${countText(quantity)} ${noun}; um dia inteiro comum tem ${countText(normal)}. Ainda falta pregão: isto não diz se o volume está abaixo do comum.`;
}

export function liveIssuedText(live: MovementLive, group: AssetMovement["group"]): string {
  if (live.issued_share_percent === null) return "";
  const normal = live.normal_issued_share_percent === null ? "" : `; num dia inteiro comum, ${issuedText(live.normal_issued_share_percent)}`;
  return `${sentence(issuedText(live.issued_share_percent))} das ${issuedNoun(group)} emitidas${normal}.`;
}

/** Quando a leitura chega. */
export function liveClosingText(state: SessionState, live: MovementLive, moment: LiveMoment): string {
  if (moment === "late") return `A leitura de ${shortDay(liveDay(state, live, moment), state.today)} ainda não saiu: a B3 não publicou o arquivo desse dia.`;
  if (moment === "closed") return "A leitura sai à noite, quando a B3 publicar o arquivo do dia.";
  const { previous_session: previous } = live;
  const missing = previous !== null && state.last_session !== null && previous > state.last_session;
  const before = missing ? `A leitura de ${shortDay(previous, state.today)} ainda não saiu: a B3 não publicou o arquivo desse dia. ` : "";
  return before + READING_TONIGHT;
}

/** O preço de hoje a caminho: a tela pergunta rápido, já passou a perguntar com calma, ou não há o que esperar. */
export type PriceStep = "waiting" | "overdue" | "settled";

export function livePriceStep(live: MovementLive, overdue: boolean): PriceStep {
  if (live.status !== "not_tracked") return "settled";
  return overdue ? "overdue" : "waiting";
}

/**
 * O pregão que o molde do bloco mede enquanto o preço não chega: os números do
 * papel que já se sabem, com meio dia de negócios. As frases saem do tamanho de
 * sempre; os algarismos não aparecem (`blankDigits`).
 */
export function expectedLive(live: MovementLive): MovementLive {
  const { previous_close: close, normal_quantity: quantity, normal_issued_share_percent: issued } = live;
  return { ...live, status: "live", price: close ?? 0, change_percent: 1, quantity: quantity === null ? null : Math.round(quantity / 2), issued_share_percent: issued };
}

/** "R$ 42,57" vira "R$ 00,00": a mesma largura (algarismos tabulares), sem número nenhum escrito. */
export function blankDigits(text: string): string {
  return text.replaceAll(/\d/g, "0");
}

/** O bloco de hoje sem preço para mostrar. */
export function liveGapText(symbol: string, state: SessionState, live: MovementLive, money: Money, overdue = false): string | null {
  if (live.status === "no_trade") {
    const last = live.previous_session === null || live.previous_close === null ? "" : ` O último foi em ${shortDay(live.previous_session, state.today)}, a ${money.brl(live.previous_close)}.`;
    return `O Prumo não recebeu nenhum negócio de ${symbol} hoje.${last}`;
  }
  if (live.status === "not_tracked") {
    if (!overdue) return `Buscando o preço de hoje de ${symbol}…`;
    return `O preço de hoje de ${symbol} ainda não chegou, e isso não quer dizer que ele não negociou. Esta página pergunta de novo a cada minuto.`;
  }
  if (live.status !== "offline") return null;
  // Sem negócio hoje não há preço de hoje embaixo: só a falta de conexão.
  const shown = live.as_of !== null && live.change_percent !== null ? ` O que está aqui é das ${clockText(live.as_of)}.` : "";
  return `Sem conexão com o preço ao vivo agora.${shown}`;
}

/* ---------- Notícias e comunicados ---------- */

export function newsTitle(session: string, window: NewsWindow, today: string): string {
  return window === "near" ? `Notícias e comunicados perto de ${shortDay(session, today)}` : "Notícias e comunicados dos últimos 30 dias";
}

/** "véspera", "no dia", "1 pregão depois". */
export function distanceText(sessions: number): string {
  if (sessions < 0) return "véspera";
  if (sessions === 0) return "no dia";
  return sessions === 1 ? "1 pregão depois" : `${sessions} pregões depois`;
}

/**
 * Com que frequência um movimento forte não tem comunicado (pesquisa de 2010 a
 * 2023, fato relevante e resultado): só para ação e unit fora do comum, também
 * quando há notícia, para a frase não virar pista.
 */
export function baseRateText(day: MovementDay, group: AssetMovement["group"]): string | null {
  if (group === "funds") return "Não achar nada aqui não diz nada sobre o preço.";
  if (!isUnusual(day.reading) || day.change_percent === null) return null;
  return `${shareWithout(day.change_percent)} não têm fato relevante nem resultado na véspera ou no dia (ações, 2010 a 2023). Não achar nada aqui é o comum e não diz nada sobre o preço.`;
}

function shareWithout(change: number): string {
  if (change >= 0) return "4 em cada 5 altas fortes";
  return change <= -10 ? "2 em cada 3 quedas de 10% ou mais" : "3 em cada 4 quedas fortes";
}

type NewsContext = { symbol: string; session: string; today: string; sector: string | null; window: NewsWindow };

/** De quem são as notícias que a busca procura. */
const wantedOf = ({ symbol, sector }: NewsContext) => (sector === null ? symbol : `papéis de ${sector}`);

/** O que dizer no lugar das manchetes; `null` quando há lista. */
export function headlinesGap({ headlines, from }: Pick<MovementNews, "headlines" | "from">, context: NewsContext): string | null {
  if (headlines.status === "failed") return "Não consegui buscar as manchetes agora.";
  if (headlines.items.length > 0) return null;
  if (headlines.status === "searching") return `Buscando manchetes de ${wantedOf(context)}…`;
  if (headlines.kept_since !== null && context.session < headlines.kept_since) {
    return `O Prumo guarda manchetes por 45 dias; de ${shortDay(context.session, context.today)} não há mais.`;
  }
  const when = context.window === "near" ? "perto desse dia" : `desde ${shortDay(from, context.today)}`;
  if (context.sector !== null) return `Nenhuma manchete ${when} cita os papéis do setor.`;
  return `Nenhuma manchete ${when} cita ${context.symbol} ou o nome da empresa. O Prumo lê só o título de cada matéria.`;
}

/** Até que dia o arquivo vai, quando ele não alcança a janela inteira; `null` quando alcança. */
export function documentsReach({ documents, to }: Pick<MovementNews, "documents" | "to">, today: string): string | null {
  const { source, published_through: through, status } = documents;
  if (status !== "ready" || source !== "cvm" || through === null || through >= to) return null;
  return `O arquivo da CVM vai até ${shortDay(through, today)} e sai uma vez por semana. O de depois ainda não chegou.`;
}

/** O que dizer no lugar dos comunicados; `null` quando há lista. */
export function documentsGap(news: Pick<MovementNews, "documents" | "from" | "to">, context: NewsContext): string | null {
  const { documents, from, to } = news;
  if (documents.status === "not_linked") return "O Prumo não achou esta companhia no cadastro da CVM. Isso não quer dizer que não saiu comunicado.";
  if (documents.status === "failed") return "Não consegui ler os comunicados agora.";
  if (documents.items.length > 0) return null;
  if (documents.status === "searching") return `Buscando comunicados de ${wantedOf(context)}…`;
  if (documents.published_through !== null && documents.published_through < context.session) return documentsReach(news, context.today) ?? "";
  const who = context.sector === null ? `Nenhum comunicado de ${context.symbol}` : "Nenhum fato relevante nem resultado no setor";
  const where = documents.source === "fundosnet" ? "no Fundos.NET" : "no arquivo da CVM";
  const through = documents.source === "fundosnet" ? null : documents.published_through;
  const until = through === null ? "" : `, que vai até ${shortDay(through, context.today)}`;
  // A janela que o arquivo de fato alcança.
  const end = through !== null && through < to ? through : to;
  return `${who} de ${shortDay(from, context.today)} a ${shortDay(end, context.today)} ${where}${until}.`;
}

export const CLARIFICATION = "Saiu depois do movimento: a B3 costuma pedir explicação quando o preço se mexe muito.";

/** O que o leitor de tela ouve ao trocar de pregão. */
export function sessionAnnouncement(day: MovementDay): string {
  const [year, month, date] = day.session.split("-");
  return `Pregão de ${date}/${month}/${year}: ${READING_LABEL[day.reading]}.`;
}

/** Chegou o arquivo e a leitura trocou sozinha. */
export function arrivalAnnouncement(day: MovementDay, today: string): string {
  return `Saiu a leitura de ${shortDay(day.session, today)}: ${READING_LABEL[day.reading]}.`;
}
