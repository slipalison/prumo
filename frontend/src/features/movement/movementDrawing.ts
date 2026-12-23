import type { AssetMovement, MovementDay, MovementRow, Reading } from "../../api/movementTypes";
import { plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { commonBand, marketLabel, sectorGapText, whySteps, type TimelineMeasure, type WhyStepId } from "./movementStory";
import { changeText, countText, ISSUED_GAP_SHORT, issuedText, isUnusual } from "./movementText";

/*
 * A geometria dos desenhos do movimento do preço: que barras há, até onde vai
 * cada escala e onde cada marca cai. Funções puras, testadas sem desenhar.
 */

/* ---------- As barras contra o normal ---------- */

export type RatioRow = {
  id: Extract<WhyStepId, "trades" | "volume" | "issued">;
  name: string;
  /** Vezes o normal; `null` sem número. */
  ratio: number | null;
  /** "14 de 35"; sem número, o motivo. */
  text: string;
  /** Foi esta medida que definiu a leitura. */
  decided: boolean;
};

const against = (value: string, normal: string | null) => (normal === null ? value : `${value} de ${normal}`);

function ratioOf(value: number | null, normal: number | null): number | null {
  return value === null || normal === null || normal <= 0 ? null : value / normal;
}

function issuedRow(day: MovementDay): Omit<RatioRow, "decided"> {
  const { issued_share_percent: share, normal_issued_share_percent: normal } = day;
  const base = { id: "issued" as const, name: "Emitidas" };
  if (share === null) return { ...base, ratio: null, text: ISSUED_GAP_SHORT[day.issued_gap ?? "unknown"] };
  return { ...base, ratio: ratioOf(share, normal), text: against(issuedText(share), normal === null ? null : issuedText(normal)) };
}

/** As três medidas do pregão contra o normal do papel. */
export function ratioRows(day: MovementDay, money: Money): RatioRow[] {
  const decided = new Set(whySteps(day, "stocks", money).flatMap((step) => (step.decided ? [step.id] : [])));
  const rows: Array<Omit<RatioRow, "decided">> = [
    {
      id: "trades",
      name: "Negócios",
      ratio: ratioOf(day.trades, day.normal_trades),
      text: against(countText(day.trades ?? 0), day.normal_trades === null ? null : countText(day.normal_trades)),
    },
    {
      id: "volume",
      name: "Volume",
      ratio: day.volume_ratio,
      text: against(money.compact(day.volume ?? 0), day.normal_volume === null ? null : money.compact(day.normal_volume)),
    },
    issuedRow(day),
  ];
  return rows.map((row) => ({ ...row, decided: decided.has(row.id) }));
}

/** Daqui em diante a barra é cortada e o número diz o resto. */
export const RATIO_CUT = 10;
/** O volume que faz Euforia e Pânico, em vezes o normal. */
export const STRONG_VOLUME = 3;
/** De quanto em diante o traço das 3 vezes ajuda a ler a barra do volume. */
const NEAR_STRONG = 2;

/** O traço das 3 vezes só aparece quando o volume chega perto dele. */
export function showsStrongMark(day: Pick<MovementDay, "volume_ratio" | "reading">): boolean {
  if (!isUnusual(day.reading) || day.volume_ratio === null) return false;
  return day.volume_ratio >= NEAR_STRONG;
}

/** Até onde vai o eixo: a maior barra com folga, nunca menos que o normal à vista nem mais que o corte. */
export function ratioMax(ratios: ReadonlyArray<number | null>, withStrong = false): number {
  const known = ratios.filter((ratio): ratio is number => ratio !== null);
  const longest = Math.max(1.2, withStrong ? STRONG_VOLUME * 1.12 : 0, ...known.map((ratio) => ratio * 1.04));
  return Math.min(longest, RATIO_CUT);
}

/** O tamanho da barra em % do eixo, e se ela foi cortada. */
export function ratioWidth(ratio: number, max: number): { width: number; cut: boolean } {
  return { width: Math.min(ratio / max, 1) * 100, cut: ratio > max };
}

/* ---------- A régua do dia ---------- */

export type RulerMark = { id: "close" | "average" | "previous" | "market"; label: string; text: string; x: number };
export type Ruler = { band: { left: number; width: number } | null; marks: RulerMark[] };

const PAD = 0.07;

/** Onde caem a faixa do dia comum e as marcas, em % da largura. */
export function rulerOf(day: MovementDay): Ruler {
  const band = commonBand(day);
  const close = day.change_percent ?? 0;
  const values = [0, close, day.average_change_percent, day.market_change_percent, band?.from ?? null, band?.to ?? null].filter((v): v is number => v !== null);
  const low = Math.min(...values);
  const high = Math.max(...values);
  const span = Math.max(high - low, 0.5);
  const from = low - span * PAD;
  const at = (value: number) => ((value - from) / (span * (1 + 2 * PAD))) * 100;
  const marks: RulerMark[] = [{ id: "close", label: "fechamento", text: changeText(close), x: at(close) }];
  if (day.average_change_percent !== null) marks.push({ id: "average", label: "média", text: changeText(day.average_change_percent), x: at(day.average_change_percent) });
  marks.push({ id: "previous", label: "véspera", text: "", x: at(0) });
  if (day.market_change_percent !== null) marks.push({ id: "market", label: "mercado", text: changeText(day.market_change_percent), x: at(day.market_change_percent) });
  return { band: band ? { left: at(band.from), width: at(band.to) - at(band.from) } : null, marks };
}

/* ---------- De onde veio ---------- */

export type SourceRow = {
  id: "asset" | "sibling" | "sector" | "market";
  name: string;
  /** `null`: sem número, com o motivo em `gap`. */
  change: number | null;
  gap: string | null;
  /** A leitura do outro papel da empresa no mesmo dia. */
  reading: Reading | null;
};

/** O papel, o outro da empresa, o setor e o mercado, na mesma escala. */
export function sourceRows(movement: AssetMovement, day: MovementDay): SourceRow[] {
  const rows: SourceRow[] = [{ id: "asset", name: movement.symbol, change: day.change_percent, gap: null, reading: null }];
  if (movement.sibling && day.sibling) {
    const { change_percent: change, reading } = day.sibling;
    rows.push({ id: "sibling", name: `${movement.sibling.symbol}, mesma empresa`, change, gap: change === null ? "sem variação no dia" : null, reading });
  }
  const sector = day.sector_change_percent;
  if (sector === null) rows.push({ id: "sector", name: movement.sector ? `Setor: ${movement.sector.name}` : "Setor", change: null, gap: sectorGapText(movement.symbol, movement), reading: null });
  else rows.push({ id: "sector", name: `Setor: ${movement.sector?.name ?? ""}`, change: sector, gap: null, reading: null });
  rows.push({ id: "market", name: marketLabel(movement.group), change: day.market_change_percent, gap: null, reading: null });
  return rows;
}

export type Diverging = { zero: number; bar: (value: number) => { left: number; width: number } };

/** Barras do zero para os dois lados: onde o zero cai e onde cada barra começa, em % do trilho. */
export function diverging(values: ReadonlyArray<number | null>): Diverging {
  const known = values.filter((v): v is number => v !== null);
  const low = Math.min(0, ...known);
  const high = Math.max(0, ...known);
  const span = Math.max(high - low, 0.01);
  // Quando tudo cai (ou tudo sobe), o zero fica um passo para dentro: a linha dele continua à vista.
  const from = high === 0 ? low : low - span * 0.02;
  const to = low === 0 ? high : high + span * 0.02;
  const at = (value: number) => ((value - from) / (to - from)) * 100;
  const zero = at(0);
  return {
    zero,
    bar: (value) => {
      const end = at(value);
      return { left: Math.min(zero, end), width: Math.abs(end - zero) };
    },
  };
}

/* ---------- O histograma do dia ---------- */

export type DayBin = {
  /** A coluna: −1 é a primeira queda, −11 a ponta que junta o resto; 0, quem fechou no mesmo preço. */
  at: number;
  common: number;
  unusual: number;
  total: number;
};

/** Quantas colunas há de cada lado antes da ponta. */
export const BIN_EDGE = 10;
/** De quantos em quantos pontos as colunas andam. */
const BIN_STEPS = [1, 2, 3, 5, 10] as const;
/** Até quanto de um grupo as pontas juntam sem esconder o desenho do dia. */
const CROWDED_END = 0.1;

/**
 * O passo das colunas: 1 ponto num dia comum; quando mais de um papel em cada
 * dez de algum grupo cairia nas pontas, o menor passo que os abre. Vale para
 * os dois grupos: a mesma coluna quer dizer a mesma variação nos dois.
 */
export function dayStep(groups: ReadonlyArray<readonly MovementRow[]>): number {
  const sizes = groups.map((rows) => rows.flatMap((row) => (row.change_percent === null ? [] : [Math.abs(row.change_percent)])));
  const opens = (step: number) => sizes.every((group) => group.filter((size) => size >= step * BIN_EDGE).length <= group.length * CROWDED_END);
  return BIN_STEPS.find(opens) ?? 10;
}

function binOf(change: number, step: number): number {
  // Abaixo de meio centésimo a tela mostra 0,00%: fechou no mesmo preço.
  if (Math.abs(change) < 0.005) return 0;
  const whole = Math.floor(Math.abs(change) / step + 1e-9) + 1;
  return Math.sign(change) * Math.min(whole, BIN_EDGE + 1);
}

/** As colunas, de `step` em `step` pontos: "caiu até 1%", "caiu de 1% a 2%"… e as pontas "10% ou mais". */
export function dayBins(rows: readonly MovementRow[], step: number): DayBin[] {
  const bins = new Map<number, DayBin>();
  for (let at = -(BIN_EDGE + 1); at <= BIN_EDGE + 1; at += 1) bins.set(at, { at, common: 0, unusual: 0, total: 0 });
  for (const row of rows) {
    if (row.change_percent === null) continue;
    const bin = bins.get(binOf(row.change_percent, step));
    if (!bin) continue;
    if (isUnusual(row.reading)) bin.unusual += 1;
    else bin.common += 1;
    bin.total += 1;
  }
  return [...bins.values()];
}

/** "Nenhum papel", "1 papel", "29 papéis". */
function papersOf(count: number): string {
  return count === 0 ? "Nenhum papel" : `${countText(count)} ${plural(count, ["papel", "papéis"])}`;
}

/** Quanto a coluna andou: "10% ou mais", "até 1%", "de 1% a 2%". */
function binRange(at: number, step: number): string {
  const top = Math.abs(at);
  if (top > BIN_EDGE) return `${BIN_EDGE * step}% ou mais`;
  return top === 1 ? `até ${step}%` : `de ${(top - 1) * step}% a ${top * step}%`;
}

/** O que a coluna conta: "1 papel caiu até 1%", "5 papéis caíram de 1% a 2%", "Nenhum papel subiu 10% ou mais". */
export function binText(at: number, step: number, count: number): string {
  const papers = papersOf(count);
  if (at === 0) return count === 0 ? `${papers} ficou no mesmo preço` : `${papers} não ${plural(count, ["mudou", "mudaram"])} de preço`;
  // "Nenhum papel" pede o verbo no singular, como "1 papel".
  const did = plural(Math.max(count, 1), at < 0 ? ["caiu", "caíram"] : ["subiu", "subiram"]);
  return `${papers} ${did} ${binRange(at, step)}`;
}

/**
 * A coluna em palavras, para quem aponta e para quem ouve. Quando todos são
 * fora do comum, a frase diz "todos": "3 papéis…; 3 fora do comum" parece somar 6.
 */
export function binReadout({ at, total, unusual }: DayBin, step: number): string {
  const papers = binText(at, step, total);
  if (unusual === 0) return papers;
  if (unusual < total) return `${papers}; ${countText(unusual)} fora do comum`;
  return `${papers}, ${plural(total, ["fora do comum", "todos fora do comum"])}`;
}

/* ---------- Os 60 pregões do mercado ---------- */

/** De quantas vezes o pregão do meio em diante o dia é extremo e não manda na escala. */
const EXTREME_DAY = 3;
/** Com menos papéis que isto por lado, nenhum dia é extremo: 2 contra 7 é acaso. */
const FEW_PAPERS = 4;
/** Quanto a barra cortada passa da maior das outras: ela continua sendo a mais alta. */
const CUT_ROOM = 1.3;

/**
 * O teto das barras dos 60 pregões. A escala é a dos dias comuns: um, dois ou
 * três dias muito acima do pregão do meio são cortados, com o número escrito, em
 * vez de achatar os outros a um risco. Sem dia assim, o teto é o maior deles.
 */
export function sessionsTop(highs: readonly number[]): number {
  const sorted = [...highs].sort((a, b) => a - b);
  const highest = sorted.at(-1) ?? 0;
  const typical = sorted[Math.floor(sorted.length / 2)] ?? 0;
  const limit = Math.max(typical, FEW_PAPERS) * EXTREME_DAY;
  const common = sorted.findLast((high) => high <= limit) ?? 0;
  return Math.max(1, Math.min(highest, common * CUT_ROOM));
}

/** A barra de um lado do dia, em partes do teto: a inteira, a de Euforia ou Pânico e se foi cortada (aí a parte guarda a proporção). */
export function sessionBar(total: number, strong: number, top: number): { full: number; strong: number; cut: boolean } {
  const full = Math.min(total, top) / top;
  return { full, strong: total === 0 ? 0 : (full * strong) / total, cut: total > top };
}

/** O número de uma barra cortada: onde a barra está, quanto ela vale e a largura do texto. */
export type CountMark = { id: string; x: number; value: number; width: number };
export type CountPlace = { id: string; left: number; lane: number };

/** Quantos números cabem empilhados na ponta das barras. */
const COUNT_LANES = 3;
/** O fio de um número passa ao lado do número da faixa de baixo com esta folga. */
const COUNT_GAP = 4;

/** As barras cortadas em grupos: no mesmo grupo, os números centrados se encostariam. */
function crowds(marks: readonly CountMark[]): CountMark[][] {
  const groups: CountMark[][] = [];
  for (const mark of [...marks].sort((a, b) => a.x - b.x)) {
    const last = groups.at(-1);
    const previous = last?.at(-1);
    if (last && previous && mark.x - previous.x < Math.max(mark.width, previous.width) * 1.5 + 2 * COUNT_GAP) last.push(mark);
    else groups.push([mark]);
  }
  return groups;
}

/**
 * Onde vai o número de cada barra cortada: centrado nela. Dias vizinhos sobem
 * em degraus, da esquerda para a direita, e cada número termina antes do fio do
 * seguinte: nenhum encosta no outro nem fica sobre a barra do lado. Com mais de
 * três juntos, ficam os três maiores; os outros se leem na linha de baixo.
 */
export function placeCounts(width: number, marks: readonly CountMark[]): CountPlace[] {
  return crowds(marks).flatMap((crowd) => {
    const largest = new Set([...crowd].sort((a, b) => b.value - a.value).slice(0, COUNT_LANES));
    const kept = crowd.filter((mark) => largest.has(mark));
    return kept.map((mark, lane) => {
      const centered = Math.min(mark.x - mark.width / 2, width - mark.width);
      const next = kept[lane + 1];
      return { id: mark.id, lane, left: next ? Math.min(centered, next.x - COUNT_GAP - mark.width) : centered };
    });
  });
}

/* ---------- Os 60 pregões ---------- */

/** Quanto o preço ajustado andou desde o primeiro pregão da lista; `null` no dia sem negócio. */
export function accumulated(days: readonly MovementDay[]): Array<number | null> {
  const start = days.find((day) => day.adjusted_close !== null)?.adjusted_close ?? null;
  return days.map((day) => (start === null || day.adjusted_close === null ? null : (day.adjusted_close / start - 1) * 100));
}

export type Measured = { value: number | null; normal: number | null };

/** A medida de baixo em cada pregão, com o normal daquele dia. */
export function measured(day: MovementDay, measure: TimelineMeasure): Measured {
  if (measure === "trades") return { value: day.trades, normal: day.normal_trades };
  if (measure === "volume") return { value: day.volume, normal: day.normal_volume };
  return { value: day.issued_share_percent, normal: day.normal_issued_share_percent };
}

/** O teto das barras de baixo: o maior valor, ou 10 vezes o maior normal (um dia fora da curva não achata os outros 59). */
export function measureTop(items: readonly Measured[]): number {
  const known = (pick: (item: Measured) => number | null) => items.map(pick).filter((v): v is number => v !== null);
  const normal = Math.max(0, ...known((item) => item.normal));
  const highest = Math.max(normal, ...known((item) => item.value));
  if (highest <= 0) return 1;
  return normal > 0 ? Math.min(highest, normal * RATIO_CUT) : highest;
}

/** Os dias escritos no eixo: a primeira e a última pontas e, entre elas, passos iguais que cabem na largura. */
export function dateTicks(count: number, width: number, minimum = 64): number[] {
  if (count <= 1) return count === 1 ? [0] : [];
  const steps = Math.max(1, Math.min(count - 1, Math.floor(width / minimum)));
  return [...new Set(Array.from({ length: steps + 1 }, (_, index) => Math.round((index * (count - 1)) / steps)))];
}

/** Onde cada pregão cai num desenho de uma coluna por pregão. */
export type SessionFrame = { width: number; left: number; right: number; slot: number; center: (index: number) => number };

export function sessionFrame(count: number, width: number, left: number, right: number): SessionFrame {
  const slot = Math.max(width - left - right, 1) / Math.max(count, 1);
  return { width, left, right, slot, center: (index) => left + slot * (index + 0.5) };
}

/** O caminho da linha: os dias sem número são pulados, e a linha segue direto ao próximo. */
export function linePath(points: ReadonlyArray<{ x: number; y: number } | null>): string {
  return points
    .filter((point) => point !== null)
    .map((point, index) => `${index === 0 ? "M" : "L"}${point.x.toFixed(1)} ${point.y.toFixed(1)}`)
    .join("");
}

/** O degrau do normal: cada pregão tem o seu, e a linha anda com ele. */
export function stepPath(levels: ReadonlyArray<number | null>, slot: number, left: number, y: (value: number) => number): string {
  let path = "";
  let open = false;
  levels.forEach((level, index) => {
    if (level === null) {
      open = false;
      return;
    }
    const start = left + index * slot;
    const height = y(level).toFixed(1);
    path += `${open ? "L" : "M"}${start.toFixed(1)} ${height}L${(start + slot).toFixed(1)} ${height}`;
    open = true;
  });
  return path;
}

/* ---------- Os rótulos da régua ---------- */

const LABEL_GAP = 10;
/** O fio que sobe até a segunda faixa passa ao lado do rótulo da primeira, com esta folga. */
const LEADER_GAP = 7;

export type LabelBox = { id: string; x: number; width: number };
export type LabelPlace = { left: number; lane: 0 | 1 };

const within = (value: number, low: number, high: number) => Math.min(Math.max(value, low), Math.max(low, high));

function inTwoLanes(width: number, first: LabelBox, second: LabelBox): Record<string, LabelPlace> {
  const centered = (box: LabelBox) => within(box.x - box.width / 2, 0, width - box.width);
  if (first.x + second.x < width) {
    // Os dois na ponta esquerda: o da direita fica perto e deixa passar o fio do outro.
    return { [second.id]: { left: within(first.x + LEADER_GAP, 0, width - second.width), lane: 0 }, [first.id]: { left: centered(first), lane: 1 } };
  }
  return { [first.id]: { left: within(second.x - LEADER_GAP - first.width, 0, width - first.width), lane: 0 }, [second.id]: { left: centered(second), lane: 1 } };
}

/**
 * Dois rótulos na mesma beira da régua, cada um colado na sua marca: centrados;
 * se encostam, um para cada lado; se nem assim cabem (as duas marcas na mesma
 * ponta), o de fora vai para a segunda faixa, e o fio dele não cruza texto.
 */
export function placePair(width: number, boxes: readonly LabelBox[]): Record<string, LabelPlace> {
  const [first, second] = [...boxes].sort((a, b) => a.x - b.x);
  if (!first) return {};
  const centered = (box: LabelBox) => within(box.x - box.width / 2, 0, width - box.width);
  if (!second) return { [first.id]: { left: centered(first), lane: 0 } };
  if (centered(first) + first.width + LABEL_GAP <= centered(second)) {
    return { [first.id]: { left: centered(first), lane: 0 }, [second.id]: { left: centered(second), lane: 0 } };
  }
  const half = LABEL_GAP / 2;
  const seam = within((first.x + second.x) / 2, first.width + half, width - second.width - half);
  const fits = first.width + second.width + LABEL_GAP <= width && seam >= first.x - half && seam <= second.x + half;
  if (!fits) return inTwoLanes(width, first, second);
  return { [first.id]: { left: seam - half - first.width, lane: 0 }, [second.id]: { left: seam + half, lane: 0 } };
}

/**
 * Onde o nome da faixa cabe: no maior vão dela entre os traços da véspera e do
 * mercado; faixa estreita, ao lado dela, do lado de fora com mais lugar.
 */
export function placeBandName(width: number, band: { left: number; width: number }, ticks: readonly number[], name: number): number {
  const right = band.left + band.width;
  const edges = [band.left, ...ticks.filter((x) => x > band.left && x < right).sort((a, b) => a - b), right];
  let best = { from: band.left, room: 0 };
  edges.slice(1).forEach((edge, index) => {
    const from = edges[index] ?? 0;
    if (edge - from > best.room) best = { from, room: edge - from };
  });
  if (best.room >= name + LABEL_GAP) return best.from + (best.room - name) / 2;
  const clear = (from: number) => from >= 0 && from + name <= width && ticks.every((x) => x < from - 2 || x > from + name + 2);
  const after = right + LEADER_GAP;
  const before = band.left - LEADER_GAP - name;
  const roomAfter = width - right > band.left;
  const [favorite, other] = roomAfter ? [after, before] : [before, after];
  return clear(favorite) || !clear(other) ? within(favorite, 0, width - name) : other;
}
