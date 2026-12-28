const brl = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL" });
const brlCompact = new Intl.NumberFormat("pt-BR", {
  style: "currency",
  currency: "BRL",
  notation: "compact",
  maximumFractionDigits: 1,
});

/**
 * O menos tipográfico (U+2212) no lugar do hífen que o Intl escreve
 * (`−R$ 3,00`, `−3,8%`, `−2.900`). O que arredonda a zero sai sem sinal: nada
 * de `-0,0%`.
 */
function typographicMinus(text: string): string {
  if (!text.startsWith("-")) return text;
  const magnitude = text.slice(1);
  return /[1-9]/.test(magnitude) ? `−${magnitude}` : magnitude;
}

/** `R$ 1.234,56` (com espaço inseparável, como o Intl escreve). */
export function formatBRL(value: number): string {
  return typographicMinus(brl.format(Number.isFinite(value) ? value : 0));
}

const brlPerShare = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL", minimumFractionDigits: 2, maximumFractionDigits: 4 });

/** `R$ 0,0953`: o valor por cota, com até 4 casas (o centavo some o que o rendimento de um FII tem de fino). */
export function formatBRLPerShare(value: number): string {
  return typographicMinus(brlPerShare.format(Number.isFinite(value) ? value : 0));
}

/** `R$ 136 mil` — para avisos, onde centavo é ruído. Abaixo de mil, valor cheio. */
export function formatCompactBRL(value: number): string {
  if (Math.abs(value) < 1000) return formatBRL(value);
  return typographicMinus(brlCompact.format(value));
}

const brlWhole = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL", maximumFractionDigits: 0 });

/**
 * A marca de um eixo em reais: `R$ 750`, `R$ 2,5 mil`, `R$ 1,2 mi`. A marca é
 * um número redondo: centavo ali é ruído (valor quebrado, como `R$ 2,50`,
 * mantém os centavos).
 */
export function formatAxisBRL(value: number): string {
  if (Math.abs(value) >= 1000) return formatCompactBRL(value);
  return Number.isInteger(value) ? typographicMinus(brlWhole.format(value)) : formatBRL(value);
}

/**
 * Um formatador por número de casas, criado uma vez: `toLocaleString` com
 * opções monta um `Intl.NumberFormat` novo a cada chamada, e uma régua de 50
 * linhas chama centenas de vezes por troca (perfil da Cesta em CPU ×4).
 */
const fixedDigits = new Map<number, Intl.NumberFormat>();

function fixed(value: number, digits: number): string {
  let format = fixedDigits.get(digits);
  if (!format) {
    format = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: digits, maximumFractionDigits: digits });
    fixedDigits.set(digits, format);
  }
  return typographicMinus(format.format(value));
}

/** `3,8%`. Percentuais chegam de 0 a 100, nunca de 0 a 1. */
export function formatPercent(value: number, digits = 1): string {
  return `${fixed(Number.isFinite(value) ? value : 0, digits)}%`;
}

/**
 * `+1,23%` / `−0,40%` / `0,00%`: o sinal escrito diz o sentido sem depender da
 * cor (o menos é o tipográfico, U+2212). O que arredonda a zero sai sem sinal,
 * para não haver "+0,00%".
 */
export function formatSignedPercent(value: number, digits = 1): string {
  const safe = Number.isFinite(value) ? value : 0;
  if (Math.abs(safe) < 0.5 * 10 ** -digits) return formatPercent(0, digits);
  const text = formatPercent(Math.abs(safe), digits);
  return safe > 0 ? `+${text}` : `−${text}`;
}

/**
 * Diferença entre dois percentuais, em pontos percentuais: `+4,0 p.p.` /
 * `−0,5 p.p.` / `0,0 p.p.` (35% → 39% é +4 p.p., não +11%).
 */
export function formatSignedPoints(value: number, digits = 1): string {
  return `${formatSignedPercent(value, digits).replace("%", "")} p.p.`;
}

/**
 * Pontos percentuais sem sinal: `34,8 p.p.` (o sentido vai na palavra ao lado,
 * "acima" ou "abaixo"). Para a diferença com sinal, `formatSignedPoints`.
 */
export function formatPoints(value: number, digits = 1): string {
  return formatPercent(value, digits).replace("%", " p.p.");
}

/** Múltiplo: `1,20×` (P/VP, dívida sobre EBITDA). */
export function formatMultiple(value: number, digits = 2): string {
  return `${fixed(value, digits)}×`;
}

const usd = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "USD" });

/** `US$ 1.234,56`, para preço de ativo dos EUA. */
export function formatUSD(value: number): string {
  return typographicMinus(usd.format(Number.isFinite(value) ? value : 0));
}

/** `+R$ 12,00` / `−R$ 3,00` / `R$ 0,00`: o sinal escrito, não só a cor. */
export function formatSignedBRL(value: number): string {
  if (Math.abs(value) < 0.005) return formatBRL(0);
  return value > 0 ? `+${formatBRL(value)}` : `−${formatBRL(-value)}`;
}

/** Quantidade: inteira sem casas; fracionada com até 8, sem zeros à direita. */
export function formatQuantity(value: number, fractional: boolean): string {
  if (!fractional) return typographicMinus(Math.round(value).toLocaleString("pt-BR"));
  return typographicMinus(value.toLocaleString("pt-BR", { maximumFractionDigits: 8 }));
}

/**
 * A nota do ativo: `7`, `0`, `−3`. A do checklist é sins − nãos e pode ser
 * negativa; o menos é o tipográfico (U+2212).
 */
export function formatScore(score: number): string {
  return formatQuantity(score, false);
}

/** Variação de quantidade, com o sinal escrito: `+55` / `−2.900` / `0`. */
export function formatSignedQuantity(value: number, fractional: boolean): string {
  const text = formatQuantity(Math.abs(value), fractional);
  if (!/[1-9]/.test(text)) return text;
  return value > 0 ? `+${text}` : `−${text}`;
}

export function plural(count: number, [singular, pluralForm]: [string, string]): string {
  return Math.abs(count) === 1 ? singular : pluralForm;
}

/** Entre uma medida e outra, numa linha que pode quebrar: o "·" fica no fim da linha de cima, nunca no começo da de baixo. */
export const PART_BREAK = "\u00a0· ";

/** "dezembro de 2026" → "Dezembro de 2026". */
export function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** "A", "A e B", "A, B e C". */
export function joinNames(names: readonly string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} e ${names.at(-1)}`;
}

const dateFormat = new Intl.DateTimeFormat("pt-BR", { dateStyle: "medium", timeStyle: "short" });

export function formatDateTime(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? "" : dateFormat.format(date);
}

const dayFormat = new Intl.DateTimeFormat("pt-BR", {
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  timeZone: "America/Sao_Paulo",
});

/** `19/11/2026`, no dia de Brasília. Vazio se não for data. */
export function formatDay(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? "" : dayFormat.format(date);
}

/** "agora há pouco", "há 12 min", "há 3 h", ou a data. */
export function formatRelative(iso: string | null, now: Date = new Date()): string {
  if (!iso) return "nunca";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "nunca";
  const minutes = Math.round((now.getTime() - date.getTime()) / 60000);
  if (minutes < 2) return "agora há pouco";
  if (minutes < 60) return `há ${minutes} min`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `há ${hours} h`;
  return formatDateTime(iso);
}

/** Lê número digitado em pt-BR ("1.234,5" ou "1234.5"). `null` se não for número. */
export function parseDecimal(text: string): number | null {
  const trimmed = text.trim();
  if (!trimmed) return null;
  const normalized = trimmed.includes(",") ? trimmed.replaceAll(".", "").replace(",", ".") : trimmed;
  if (!/^-?\d*(\.\d*)?$/.test(normalized)) return null;
  const value = Number(normalized);
  return Number.isFinite(value) ? value : null;
}
