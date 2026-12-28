import type { DayReference } from "../api/panelTypes";
import type { Asset, AssetClass } from "../api/types";
import { dayOfInstant } from "./dates";
import { assetName } from "./rating";

/** Diferença menor que um centavo é igual. */
const MONEY_EPSILON = 0.005;

export type Direction = "above" | "below" | "equal";

/** Se `value` está acima, abaixo ou igual a `base` (dinheiro: centavo; percentual: o que a tela mostra). */
export function compare(value: number, base: number, epsilon = MONEY_EPSILON): Direction {
  const diff = value - base;
  if (Math.abs(diff) < epsilon) return "equal";
  return diff > 0 ? "above" : "below";
}

const DIRECTION_WORD: Record<Direction, string> = { above: "acima", below: "abaixo", equal: "igual" };

/** A palavra que acompanha a seta: o sentido nunca depende só da cor ou do desenho. */
export function directionWord(direction: Direction): string {
  return DIRECTION_WORD[direction];
}

/** O sentido de um ganho ou perda (zero é "igual"). */
export function signDirection(value: number, epsilon = MONEY_EPSILON): Direction {
  return compare(value, 0, epsilon);
}

export type PatrimonyChange = { delta: number; percent: number };

/** Quanto o patrimônio andou desde o fim do mês anterior. `null` sem base (ou base zero). */
export function patrimonyChange(total: number, base: number | null): PatrimonyChange | null {
  if (base === null || base <= 0) return null;
  const delta = Math.round((total - base) * 100) / 100;
  return { delta, percent: (delta / base) * 100 };
}

/** `2026-11-01` → "novembro". */
export function monthName(iso: string): string {
  return new Date(`${iso}T12:00:00Z`).toLocaleDateString("pt-BR", { month: "long", timeZone: "UTC" });
}

/** O mês anterior ao de `iso` (primeiro dia do mês), no mesmo formato. */
export function previousMonthStart(iso: string): string {
  const [year = 0, month = 1] = iso.split("-").map(Number);
  return month === 1 ? `${year - 1}-12-01` : `${year}-${String(month - 1).padStart(2, "0")}-01`;
}

/** O que basta de um ativo para dizer de quando é o preço dele. */
type QuotedAsset = Pick<Asset, "price_source" | "unit_price" | "quote_updated_at">;

/** O dia de Brasília da cotação (`YYYY-MM-DD`). `null` sem cotação: preço manual, renda fixa por valor, papel ainda sem preço. */
export function quoteDay({ price_source, unit_price, quote_updated_at }: QuotedAsset): string | null {
  return price_source === "quote" && unit_price !== null && quote_updated_at !== null ? dayOfInstant(quote_updated_at) : null;
}

/** O mais novo dos dias; `null` sem nenhum. */
export function newestDay(days: Iterable<string | null>): string | null {
  let newest: string | null = null;
  for (const day of days) if (day !== null && (newest === null || day > newest)) newest = day;
  return newest;
}

/** O dia que a tela mostra. */
export type ShownDay = {
  day: string;
  /** Nenhum papel da B3 tem cotação: o dia é o de quem negocia em horário próprio, e não um pregão. */
  ownHours: boolean;
};

/** O que basta de um ativo para ele poder decidir o dia da carteira. */
type DatedAsset = QuotedAsset & Pick<Asset, "listed_on_b3" | "quantity">;

/** O dia mais novo entre os papéis da B3 ou, sem nenhum com cotação, entre todos. */
function newestAmong(assets: readonly DatedAsset[]): ShownDay | null {
  const onB3 = newestDay(assets.filter((asset) => asset.listed_on_b3).map(quoteDay));
  if (onB3 !== null) return { day: onB3, ownHours: false };
  const any = newestDay(assets.map(quoteDay));
  return any === null ? null : { day: any, ownHours: true };
}

/**
 * De que dia é a variação da carteira: o mais novo entre as cotações dos papéis
 * da B3. Quem diz é o preço, e não o relógio: o pregão abre às 10h e o primeiro
 * preço chega uns 15 minutos depois, e até lá todos ainda são do último pregão.
 * Cripto negocia no sábado e o papel dos EUA, no feriado daqui: eles não decidem
 * o dia. Só a carteira sem nenhum papel da B3 com cotação usa a cotação mais
 * nova que tiver (`ownHours`). Quem tem cotas vem primeiro: o papel da lista,
 * ainda não comprado, não decide o dia de quem só tem cripto. `null` sem cotação
 * nenhuma.
 */
export function shownDay(assets: readonly DatedAsset[]): ShownDay | null {
  return newestAmong(assets.filter((asset) => asset.quantity > 0)) ?? newestAmong(assets);
}

/**
 * De quando é a cotação do ativo contra o dia mostrado. Só `day` se compara com
 * os outros nas altas e baixas; a soma do dia é de todos.
 * - `day`: é desse dia;
 * - `after`: é de depois dele. Cripto negocia todo dia, e o papel dos EUA, no
 *   feriado daqui;
 * - `late`: é título do Tesouro, cujo preço sai com um dia de atraso e entra uma
 *   vez só, no dia em que chega;
 * - `stale`: é de um dia anterior, e o ativo não teve negócio no dia mostrado.
 */
export type Timing = "day" | "after" | "late" | "stale";

function timingOf(asset: Pick<Asset, "treasury">, day: string, shown: string): Timing {
  if (day === shown) return "day";
  if (day > shown) return "after";
  return asset.treasury ? "late" : "stale";
}

/** Quem não segue o pregão da B3, na ordem em que a tela os cita. */
export const OWN_CALENDARS = ["crypto", "us", "treasury"] as const;
export type OwnCalendar = (typeof OWN_CALENDARS)[number];

/** O calendário próprio de um ativo cotado; `null` em quem negocia na B3 (o ETF de cripto daqui segue a B3). */
function ownCalendar({ asset_class, listed_on_b3, treasury }: Pick<Asset, "asset_class" | "listed_on_b3" | "treasury">): OwnCalendar | null {
  if (treasury) return "treasury";
  if (listed_on_b3) return null;
  return asset_class === "crypto" ? "crypto" : "us";
}

/** Um ativo e como ele andou no dia. */
export type DayMover = {
  id: string;
  label: string;
  assetClass: AssetClass;
  /** O calendário próprio dele; `null` em quem segue o pregão da B3. */
  calendar: OwnCalendar | null;
  /** O dia da cotação (`YYYY-MM-DD`). */
  day: string;
  /** De quando é a cotação contra o dia mostrado: sem negócio nele (`stale`), o ativo ficou parado. */
  timing: Timing;
  /**
   * Variação do preço contra o fechamento anterior, em %. `null` quando não há
   * o que mostrar nas listas de altas e baixas: o ativo comprado hoje pela
   * primeira vez (não tinha fechamento), o que foi vendido inteiro e o que não
   * teve negócio no dia.
   */
  changePercent: number | null;
  /**
   * O resultado do dia em reais: o valor de agora menos o do fechamento, sem o
   * dinheiro das compras e vendas depois dele. A compra de hoje ganha ou perde
   * a partir do preço pago (com as taxas); a venda, até o preço de venda.
   */
  delta: number;
  /** A base do percentual: a posição no fechamento mais o que se comprou depois. */
  base: number;
  /** O dia do fechamento anterior (`YYYY-MM-DD`); `null` em quem não teve negócio no dia. */
  since: string | null;
};

/** O que a tela mostra, com `digits` casas: o que arredonda a zero não é alta nem baixa. */
const rounded = (percent: number, digits: number) => Math.round(percent * 10 ** digits) / 10 ** digits;

/** O sentido de uma variação do dia: o que arredonda para zero, nas casas à vista, é "sem variação". */
export function dayDirection(percent: number, digits = 1): Direction {
  return signDirection(rounded(percent, digits), 0.5 * 10 ** -digits);
}

/** O que se mede de um ativo no dia; o resto do `DayMover` é quem ele é. */
type Measure = Pick<DayMover, "changePercent" | "delta" | "base" | "since">;

/** Sem negócio no dia mostrado, o ativo ficou parado: nenhum real, e a posição inteira na base do percentual. */
const stopped = (quantity: number, price: number): Measure => ({ changePercent: null, delta: 0, base: quantity * price, since: null });

/**
 * O dia de um ativo contra o fechamento anterior. Sem fechamento, as cotas que
 * já havia entram pelo preço de agora (não há o que medir nelas) e só o negócio
 * conta.
 */
function measure(quantity: number, price: number, reference: DayReference): Measure {
  const close = reference.previous_close !== null && reference.previous_close > 0 ? reference.previous_close : null;
  const previousValue = reference.previous_quantity * (close ?? price);
  return {
    changePercent: close !== null && quantity > 0 ? (price / close - 1) * 100 : null,
    delta: quantity * price - previousValue - reference.bought + reference.sold,
    base: previousValue + reference.bought,
    since: reference.date,
  };
}

/**
 * O dia de um ativo, no dia mostrado. Quem não teve negócio nele entra parado: a
 * variação que o preço guarda é a de outro dia. `null` quando não há o que
 * medir: sem cotação, sem referência, ou com uma que não é de antes da cotação
 * (a de um preço que esta tela ainda não tem).
 */
function moverOf(asset: Asset, shown: string, reference: DayReference | undefined, isSettled: boolean): DayMover | null {
  const day = quoteDay(asset);
  if (day === null || asset.unit_price === null) return null;
  const timing = timingOf(asset, day, shown);
  const who = { id: asset.id, label: assetName(asset), assetClass: asset.asset_class, calendar: ownCalendar(asset), day };
  // O título de preço velho demais: o servidor já respondeu e não o mede mais, então ele também está parado.
  const isTooOld = timing === "late" && reference === undefined && isSettled;
  if (timing === "stale" || isTooOld) return { ...who, timing: "stale", ...stopped(asset.quantity, asset.unit_price) };
  if (reference === undefined || reference.date >= day) return null;
  return { ...who, timing, ...measure(asset.quantity, asset.unit_price, reference) };
}

/**
 * O dia de cada ativo cotado, no dia que a tela mostra (`shownDay`). Ativo sem
 * cotação (preço manual, renda fixa por valor) ou sem referência fica de fora: o
 * dia dele não é medido. `isSettled`: as referências são a resposta do servidor
 * para estas cotações; a caminho, quem ainda não tem a dele espera.
 */
export function dayMovers(assets: readonly Asset[], references: readonly DayReference[], isSettled = true): DayMover[] {
  const shown = shownDay(assets);
  if (shown === null) return [];
  const byAsset = new Map(references.map((r) => [r.asset_id, r]));
  return assets.flatMap((asset) => {
    const mover = moverOf(asset, shown.day, byAsset.get(asset.id), isSettled);
    // Base zero: nada no fechamento e nada comprado depois.
    return mover === null || mover.base <= 0 ? [] : [mover];
  });
}

/**
 * Quem vai contar no dia, antes de o fechamento anterior chegar: as cotações já
 * dizem de quando é o preço de cada um. Todos parados, porque o número ainda não
 * existe; serve só para a tela guardar o lugar do texto que vem.
 */
export function expectedMovers(assets: readonly Asset[]): DayMover[] {
  const still = assets.map((asset) => ({ asset_id: asset.id, date: "", previous_close: asset.unit_price, previous_quantity: asset.quantity, bought: 0, sold: 0 }));
  return dayMovers(assets, still);
}

/** Quem se compara nas altas e baixas: só quem tem preço do dia mostrado. */
export function rankedMovers(movers: readonly DayMover[]): DayMover[] {
  return movers.filter((mover) => mover.timing === "day");
}

/** Os ativos sem preço do dia mostrado, pelo nome: a variação deles é a de outro dia. */
export function staleNames(movers: readonly DayMover[]): string[] {
  return movers.filter((mover) => mover.timing === "stale").map((mover) => mover.label);
}

/** Se alguém tem variação. Sem ninguém, "nenhum em alta" afirmaria o que não se sabe. */
export const hasChange = (rows: ReadonlyArray<{ changePercent: number | null }>) => rows.some((row) => row.changePercent !== null);

/**
 * Os ativos com cotas e cotação em que não dá para medir quanto o preço andou,
 * pelo nome: faltou o fechamento anterior. O parado (`stale`) tem a linha dele.
 */
export function unmeasuredNames(assets: readonly Asset[], movers: readonly DayMover[]): string[] {
  const byId = new Map(movers.map((mover) => [mover.id, mover]));
  const isUnmeasured = ({ id }: Asset) => {
    const mover = byId.get(id);
    return mover === undefined || (mover.timing !== "stale" && mover.changePercent === null);
  };
  return assets.filter((asset) => asset.quantity > 0 && quoteDay(asset) !== null && isUnmeasured(asset)).map(assetName);
}

export type DayTotal = {
  /** O resultado do dia da carteira, em reais. */
  delta: number;
  /** O mesmo sobre a posição no fechamento mais o que se comprou depois, em %. */
  percent: number;
  /** Quantos ativos foram medidos (quem ficou parado não conta). */
  count: number;
  /** O fechamento contra o qual o dia mostrado se mediu (`YYYY-MM-DD`): o do pregão da B3, se há papel dela. */
  since: string;
};

/** A soma do dia. O parado não soma reais, mas pesa na base: a carteira é ele também. */
function sumOf(movers: readonly DayMover[]): Pick<DayTotal, "delta" | "percent" | "count"> | null {
  const measured = movers.filter((m) => m.timing !== "stale");
  if (measured.length === 0) return null;
  const delta = measured.reduce((sum, m) => sum + m.delta, 0);
  const base = movers.reduce((sum, m) => sum + m.base, 0);
  return { delta, percent: base > 0 ? (delta / base) * 100 : 0, count: measured.length };
}

/**
 * O fechamento que a tela escreve: o dos papéis da B3 com preço do dia mostrado.
 * O da cripto é sempre o da véspera: na segunda depois do Natal, o dela é o de
 * domingo, e o pregão se mede contra quarta. Sem papel da B3, o de quem tem preço
 * do dia; sem ninguém, o mais novo que houver.
 */
function sinceOf(movers: readonly DayMover[]): string {
  const dated = rankedMovers(movers);
  const newest = (some: readonly DayMover[]) => newestDay(some.map((mover) => mover.since));
  return newest(dated.filter((mover) => mover.calendar === null)) ?? newest(dated) ?? newest(movers) ?? "";
}

/** O dia da carteira inteira. `null` sem nenhum ativo medido. */
export function dayTotal(movers: readonly DayMover[]): DayTotal | null {
  const sum = sumOf(movers);
  if (sum === null) return null;
  return { ...sum, since: sinceOf(movers) };
}

export type ClassDay = {
  assetClass: AssetClass;
  count: number;
  delta: number;
  /** Variação da classe no dia, em %: o resultado sobre a posição do fechamento mais o comprado depois. */
  percent: number;
};

/** O dia por classe, na ordem em que as classes aparecem em `order`; a que não teve negócio no dia fica de fora. */
export function classDays(movers: readonly DayMover[], order: readonly AssetClass[]): ClassDay[] {
  return order.flatMap((assetClass) => {
    const sum = sumOf(movers.filter((m) => m.assetClass === assetClass));
    return sum === null ? [] : [{ assetClass, ...sum }];
  });
}

/** Quem tem variação de preço para as listas. */
type Changing = { changePercent: number | null };
export type Priced<Row extends Changing> = Row & { changePercent: number };
export type PricedMover = Priced<DayMover>;

/**
 * As `limit` maiores altas (do maior para o menor) e baixas (da pior para a
 * menos pior), nas `digits` casas que a tela mostra.
 */
export function topMovers<Row extends Changing>(movers: readonly Row[], limit: number, digits = 1): { gainers: Priced<Row>[]; losers: Priced<Row>[] } {
  const priced = movers.filter((m): m is Priced<Row> => m.changePercent !== null);
  const up = priced.filter((m) => rounded(m.changePercent, digits) > 0);
  const down = priced.filter((m) => rounded(m.changePercent, digits) < 0);
  return {
    gainers: [...up].sort((a, b) => b.changePercent - a.changePercent).slice(0, limit),
    losers: [...down].sort((a, b) => a.changePercent - b.changePercent).slice(0, limit),
  };
}
