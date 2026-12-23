import type {
  IssuedGap,
  MovementCoverage,
  MovementDocumentType,
  MovementGroup,
  MovementKind,
  PeriodDays,
  PeriodGap,
  Reading,
  SessionState,
} from "../../api/movementTypes";
import { isoDay } from "../../lib/dates";
import { formatBRLPerShare, formatPercent, formatPoints, formatSignedPercent, formatSignedPoints } from "../../lib/format";
import type { Money } from "../../lib/money";
import { CLOSURE_LABEL } from "../agenda/agendaText";

/*
 * Os nomes e os números do movimento do preço (docs/design.md, "Movimentos").
 * Um número à vista nunca contradiz a leitura: perto de um corte da regra, ele
 * ganha as casas que faltam para ficar do lado certo ("1,96 vez" é dia comum).
 */

/** As leituras na ordem de todo lugar: de mais para menos negócios. */
export const READINGS: readonly Reading[] = [
  "euphoria",
  "panic",
  "backed",
  "few_trades",
  "fragile",
  "with_market",
  "common",
  "no_reading",
  "no_trade",
];

export const READING_LABEL: Record<Reading, string> = {
  euphoria: "Euforia",
  panic: "Pânico",
  backed: "Com lastro",
  few_trades: "Poucos negócios",
  fragile: "Preço frágil",
  with_market: "Com o mercado",
  common: "Dia comum",
  no_reading: "Sem leitura",
  no_trade: "Não negociou",
};

/** O que cada nome quer dizer, sempre no mesmo bloco que ele. */
export const READING_DEFINITION: Record<Reading, string> = {
  euphoria: "alta com volume de 3 vezes o normal ou mais",
  panic: "queda com volume de 3 vezes o normal ou mais",
  backed: "100 negócios ou mais, e o preço médio do dia foi junto",
  few_trades: "de 20 a 99 negócios",
  fragile: "menos de 20 negócios, ou o fechamento longe do preço médio do dia",
  with_market: "se mexeu bastante, e o mercado também",
  common: "dentro do que costuma se mexer",
  no_reading: "falta base para comparar",
  no_trade: "nenhum negócio no pregão",
};

/** O verbete do glossário de cada leitura; as duas sem base não têm. */
export const READING_TERM: Partial<Record<Reading, string>> = {
  euphoria: "euforia",
  panic: "panico",
  backed: "com-lastro",
  few_trades: "poucos-negocios",
  fragile: "preco-fragil",
  with_market: "com-o-mercado",
  common: "dia-comum",
};

/** As leituras fora do comum; "Com o mercado" não conta: o que foi fora do comum foi o mercado. */
export const UNUSUAL_READINGS: readonly Reading[] = ["euphoria", "panic", "backed", "few_trades", "fragile"];

export function isUnusual(reading: Reading): boolean {
  return UNUSUAL_READINGS.includes(reading);
}

/** O papel tem número no dia (a variação e a comparação existem). */
export function hasReading(reading: Reading): boolean {
  return reading !== "no_reading" && reading !== "no_trade";
}

export const GROUP_LABEL: Record<MovementGroup, string> = { stocks: "Ações", funds: "FIIs" };

/** A ficha do tipo ao lado do nome; ação não leva (é o comum da tabela). */
export const KIND_TAG: Record<MovementKind, string | null> = { stock: null, unit: "unit", fund: "FII" };

export function issuedNoun(group: MovementGroup | null): "ações" | "cotas" {
  return group === "funds" ? "cotas" : "ações";
}

/** Como se conta o que foi negociado: `20.600 ações`, `cotas`, `units`. */
export function titlesNoun(kind: MovementKind | null, group: MovementGroup | null): string {
  return kind === "unit" ? "units" : issuedNoun(group);
}

/* ---------- Números ---------- */

/** Os cortes da regra em "vezes": 2 para sair do comum, 3 para Euforia e Pânico. */
const CUTS = [2, 3] as const;
const MAX_DIGITS = 4;

/** O arredondamento passa do corte de que o número não passou. */
function crosses(value: number, digits: number): boolean {
  const shown = Number(value.toFixed(digits));
  return CUTS.some((cut) => value < cut && shown >= cut);
}

function timesDigits(value: number): number {
  if (value >= 100) return 0;
  let digits = 1;
  while (digits < MAX_DIGITS && crosses(value, digits)) digits += 1;
  return digits;
}

/** `3,7`, e perto de um corte as casas que faltam: `1,96`, `2,97`. */
export function formatTimes(value: number): string {
  return formatPercent(value, timesDigits(value)).replace("%", "");
}

/** "vez" abaixo de 2, "vezes" a partir de 2. */
export function timesWord(value: number): "vez" | "vezes" {
  return value < 2 ? "vez" : "vezes";
}

/** `0,6 vez`, `3,7 vezes`. */
export function timesText(value: number): string {
  return `${formatTimes(value)} ${timesWord(value)}`;
}

/** Abaixo disto, a variação aparece como 0,00%: é o mesmo preço. */
const FLAT = 0.005;

export function isFlat(change: number | null): boolean {
  return change !== null && Math.abs(change) < FLAT;
}

/** `−8,40%`: a variação com o sinal e duas casas. */
export function changeText(value: number): string {
  return formatSignedPercent(value, 2);
}

/** `8,40%`, para depois de "caiu" e "subiu". */
export function moveText(value: number): string {
  return formatPercent(Math.abs(value), 2);
}

export function pointsText(value: number): string {
  return formatPoints(Math.abs(value), 2);
}

export function signedPointsText(value: number): string {
  return formatSignedPoints(value, 2);
}

/** `−12,82`: só o número, quando a unidade já está no nome da linha. */
export function signedPointsNumber(value: number): string {
  return formatSignedPercent(value, 2).replace("%", "");
}

/** "caiu", "subiu". */
export function moved(value: number): "subiu" | "caiu" {
  return value < 0 ? "caiu" : "subiu";
}

/** "queda", "alta". */
export function moveNoun(value: number): "alta" | "queda" {
  return value < 0 ? "queda" : "alta";
}

/** "caiu 8,40%", ou "não mudou". */
export function movedBy(value: number): string {
  return isFlat(value) ? "ficou no mesmo lugar" : `${moved(value)} ${moveText(value)}`;
}

/** `0,02%`; o que arredonda a zero sai "menos de 0,01%". */
export function issuedText(value: number): string {
  if (value > 0 && value < 0.005) return "menos de 0,01%";
  return formatPercent(value, 2);
}

const wholeNumber = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 0 });

/** `8.412`: negócios e títulos do mercado, que não são da pessoa e não se escondem. */
export function countText(value: number): string {
  return wholeNumber.format(value);
}

/** "14 negócios", "1 negócio". */
export function tradesText(value: number): string {
  return `${countText(value)} ${Math.round(value) === 1 ? "negócio" : "negócios"}`;
}

/** O provento por título, com até 4 casas; com o olho fechado, a máscara. */
export function perShareText(money: Money, value: number): string {
  return money.hidden ? money.brl(value) : formatBRLPerShare(value);
}

/* ---------- Datas ---------- */

const WEEKDAY = ["domingo", "segunda", "terça", "quarta", "quinta", "sexta", "sábado"] as const;
const WEEKDAY_SHORT = ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."] as const;

/** O dia da semana de um `AAAA-MM-DD`, sem passar pelo fuso do aparelho. */
function weekdayOf(iso: string): number {
  return new Date(`${iso}T12:00:00Z`).getUTCDay();
}

export function weekday(iso: string): string {
  return WEEKDAY[weekdayOf(iso)] ?? "";
}

export function weekdayShort(iso: string): string {
  return WEEKDAY_SHORT[weekdayOf(iso)] ?? "";
}

/** "22/12"; com o ano quando não é o de `today`. */
export function shortDay(iso: string, today: string): string {
  return isoDay(iso, iso.slice(0, 4) !== today.slice(0, 4));
}

/** "terça, 22/12". */
export function sessionDay(iso: string, today: string): string {
  return `${weekday(iso)}, ${shortDay(iso, today)}`;
}

/** "na terça, 22/12"; "no sábado, 19/12". */
export function onSessionDay(iso: string, today: string): string {
  const day = weekdayOf(iso);
  return `${day === 0 || day === 6 ? "no" : "na"} ${sessionDay(iso, today)}`;
}

/** "ter., 22/12/2026": o seletor de pregão. */
export function pickerDay(iso: string): string {
  return `${weekdayShort(iso)}, ${isoDay(iso, true)}`;
}

/** "14h32", no horário de Brasília. */
export function clockText(iso: string): string {
  const time = new Date(iso).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit", timeZone: "America/Sao_Paulo" });
  return time.replace(":", "h");
}

/** O dia de Brasília de um instante, `AAAA-MM-DD`. */
export function dayOfInstant(iso: string): string {
  return new Date(iso).toLocaleDateString("en-CA", { timeZone: "America/Sao_Paulo" });
}

/** "sábado", "domingo" ou o nome do feriado. */
export function closureName({ closure, today }: Pick<SessionState, "closure" | "today">): string | null {
  if (closure === null) return null;
  return closure === "weekend" ? weekday(today) : (CLOSURE_LABEL[closure] ?? "feriado");
}

/* ---------- O que fica de fora ---------- */

/** Por que o papel não tem leitura, pelo tipo. */
export const COVERAGE_TEXT: Record<Exclude<MovementCoverage, "covered">, string> = {
  etf: "ETF não tem esta leitura: o preço dele segue a cesta que está dentro, e a regra foi testada só em ações, units e FIIs.",
  bdr: "BDR não tem esta leitura: o preço dele segue a ação lá fora e o dólar.",
  crypto: "Cripto não tem esta leitura: negocia sem parar em muitos lugares, sem um fechamento nem um número de negócios só.",
  us: "Papel dos EUA não tem esta leitura: ela usa o número de negócios que a B3 publica, e o Prumo não tem esse dado de lá.",
  fiagro: "Fica fora: a regra foi testada só em ações, units e FIIs.",
  other: "Fica fora: a regra foi testada só em ações, units e FIIs.",
};

/** O tipo na conta dos seus ativos: "3 ETFs". */
export const COVERAGE_NOUN: Record<Exclude<MovementCoverage, "covered">, [string, string]> = {
  etf: ["ETF", "ETFs"],
  bdr: ["BDR", "BDRs"],
  crypto: ["cripto", "criptos"],
  us: ["papel dos EUA", "papéis dos EUA"],
  fiagro: ["Fiagro", "Fiagros"],
  other: ["ativo de outro tipo", "ativos de outros tipos"],
};

export const ISSUED_GAP_TEXT: Record<IssuedGap, string> = {
  unit: "A unit é um pacote de ações: não há um total dela.",
  share_class: "A B3 não publica o total desta classe separado.",
  unknown: "O Prumo ainda não tem o total emitido.",
};

/** O mesmo motivo na célula da tabela, curto. */
export const ISSUED_GAP_SHORT: Record<IssuedGap, string> = {
  unit: "unit: não há total",
  share_class: "classe sem total",
  unknown: "sem total",
};

export const PERIOD_GAP_TEXT: Record<PeriodGap, string> = {
  corporate_event: "Houve evento da empresa no meio do período.",
  few_sessions: "Negociou em poucos desses pregões.",
  short_history: "Ainda não há pregões bastantes.",
};

export const PERIOD_DAYS: readonly PeriodDays[] = ["5", "20"];

export const DOCUMENT_LABEL: Record<MovementDocumentType, string> = {
  material_fact: "Fato relevante",
  market_notice: "Comunicado ao mercado",
  shareholder_notice: "Aviso aos acionistas",
  meeting: "Assembleia",
  results: "Resultado",
};

/* ---------- Os textos fixos ---------- */

export const NEVER_PREDICTS = "A leitura descreve o dia. Ela não diz se o preço volta.";
export const NEWS_BY_DATE = "O que saiu perto desse dia, pela data. O Prumo não liga notícia a preço.";
export const READING_TONIGHT = "A leitura de hoje sai à noite, quando a B3 publica quantos negócios houve e o preço médio do dia.";

export const TIP = {
  section: {
    label: "De onde vem o movimento do preço",
    text: "Compara o pregão com os 60 anteriores do próprio papel. Preço, negócios e volume vêm do arquivo que a B3 publica à noite. Informa; não é recomendação.",
  },
  issued: {
    label: "Por que a parte emitida não entra na leitura",
    text: "É o número que mais parece explicar e não explica: num dia comum metade das ações negocia menos de 0,24% do que existe, e numa queda forte, 0,81%.",
  },
  strong: {
    label: "O que é alta forte com volume",
    text: "Conta os papéis com 100 negócios ou mais que andaram 2 vezes o que costumam, com 2 vezes o volume normal. Não desconta o mercado; Euforia e Pânico descontam.",
  },
  headlines: {
    label: "De onde vêm as manchetes",
    text: "Só título, veículo, data e link, da busca do Google Notícias. Entra a que cita o ticker ou o nome.",
  },
  documents: {
    label: "De onde vêm os comunicados",
    text: "Fato relevante, comunicado, aviso, assembleia e resultado, do arquivo semanal da CVM (nos FIIs, do Fundos.NET). O Prumo mostra o título; não interpreta.",
  },
} as const;

export const HOW_MEASURES = "De quantos negócios saiu o preço do dia, e quanto o papel se afastou do que costuma.";
export const HOW_SCALE =
  "Compare sempre com o normal dele, não com outro papel. Mais negócios quer dizer que o preço foi testado mais vezes; menos, que poucos negócios bastaram para mudá-lo. Nenhum dos dois diz se ele volta.";
