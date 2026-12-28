import type { AllocationAsset, AllocationPoint } from "../../api/allocationHistoryTypes";
import type { Asset, AssetClass } from "../../api/types";
import { CLASS_META } from "../../lib/assetClasses";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import { assetName } from "../../lib/rating";
import { direction, relationWord } from "../../lib/story";
import { isOnTarget, points as pointsText } from "./portfolioStory";

/*
 * As regras dos títulos e das contas da distância da meta no tempo, da
 * concentração e das posições no lucro e no prejuízo (docs/design.md,
 * "Gráficos e números"). Funções puras sobre o dado da tela: fato, nunca
 * conselho. Só percentuais, p.p. e contagens: nenhum R$ passa por aqui, então o
 * olho fechado não muda nada.
 */

/** Variação abaixo disto (em p.p. ou em ativos) é "o mesmo": não há o que contar. */
const SAME = 0.05;

// ───────────────────────── a grade de meses ─────────────────────────

/** Os meses de ponta a ponta, um por posição; o mês sem foto é `null` (a linha quebra, nada se inventa). */
export type MonthGrid = {
  /** Uma data por mês: a do ponto, ou o último dia do mês quando não houve foto. */
  dates: string[];
  cells: Array<AllocationPoint | null>;
};

const monthKey = (iso: string) => iso.slice(0, 7);

/** O mês corrido desde o ano 0 (janeiro = 0), para andar de mês em mês sem virar o ano à mão. */
const monthIndex = (iso: string) => Number(iso.slice(0, 4)) * 12 + Number(iso.slice(5, 7)) - 1;

function lastDayOf(year: number, month: number): string {
  const day = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

/**
 * Do primeiro ao último mês com foto, sem pular: cada mês traz o seu ponto, ou
 * `null` quando a carteira não tirou foto nele.
 */
export function monthGrid(points: readonly AllocationPoint[]): MonthGrid {
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last) return { dates: [], cells: [] };
  const byMonth = new Map(points.map((p) => [monthKey(p.date), p]));
  const dates: string[] = [];
  const cells: Array<AllocationPoint | null> = [];
  const end = monthIndex(last.date);
  for (let at = monthIndex(first.date); at <= end; at += 1) {
    const year = Math.floor(at / 12);
    const month = (at % 12) + 1;
    const point = byMonth.get(`${year}-${String(month).padStart(2, "0")}`) ?? null;
    dates.push(point?.date ?? lastDayOf(year, month));
    cells.push(point);
  }
  return { dates, cells };
}

// ───────────────────────── distância da meta ─────────────────────────

/** A fatia e a meta de uma classe num ponto; a classe que não veio tinha as duas em zero. */
export function classAt(point: AllocationPoint, assetClass: AssetClass): { percent: number; target: number } {
  const found = point.classes.find((c) => c.asset_class === assetClass);
  return { percent: found?.percent ?? 0, target: found?.target_percent ?? 0 };
}

/** A fatia e a meta de uma classe mês a mês; `null` no mês sem foto. */
export function classSeries(grid: MonthGrid, assetClass: AssetClass): { percent: Array<number | null>; target: Array<number | null> } {
  const at = grid.cells.map((cell) => (cell ? classAt(cell, assetClass) : null));
  return { percent: at.map((c) => c?.percent ?? null), target: at.map((c) => c?.target ?? null) };
}

/** A classe e a distância dela até a meta no ponto (`gap` = fatia − meta, em p.p.). */
export type ClassDistance = { assetClass: AssetClass; percent: number; target: number; gap: number };

/** As classes com meta no ponto, da mais longe da meta para a mais perto. */
export function classesWithTarget(point: AllocationPoint): ClassDistance[] {
  return point.classes
    .filter((c) => c.target_percent > 0)
    .map((c) => ({ assetClass: c.asset_class, percent: c.percent, target: c.target_percent, gap: c.percent - c.target_percent }))
    .sort((a, b) => Math.abs(b.gap) - Math.abs(a.gap));
}

/** As classes sem meta que têm fatia no ponto, da maior para a menor. */
export function classesWithoutTarget(point: AllocationPoint): Array<{ assetClass: AssetClass; percent: number }> {
  return point.classes
    .filter((c) => c.target_percent === 0 && c.percent > 0)
    .map((c) => ({ assetClass: c.asset_class, percent: c.percent }))
    .sort((a, b) => b.percent - a.percent);
}

/**
 * A distância somada até as metas: Σ |fatia − meta| ÷ 2, em p.p. É o quanto da
 * carteira teria de mudar de lugar para cada classe chegar na meta (o que sobra
 * numa classe falta na outra, por isso a metade).
 */
export function summedDistance(point: AllocationPoint): number {
  return point.classes.reduce((sum, c) => sum + Math.abs(c.percent - c.target_percent), 0) / 2;
}

/** A distância somada mês a mês; `null` no mês sem foto. */
export function distanceSeries(grid: MonthGrid): Array<number | null> {
  return grid.cells.map((cell) => (cell ? summedDistance(cell) : null));
}

const label = (assetClass: AssetClass) => CLASS_META[assetClass].label;

/** Sem dois fins de mês de foto não há caminho para contar. */
export function hasHistory(points: readonly AllocationPoint[]): boolean {
  return points.length >= 2;
}

/**
 * A conclusão por classe: a classe mais longe da meta no último mês e o que
 * ela fez desde o primeiro ("Renda Fixa foi de 78,2% para 69,8% desde nov/2025;
 * a meta é 35,0%"). Todas as classes com meta a até 0,5 p.p.: "Todas as classes
 * com meta estão na meta". Sem dois meses, ou sem meta, só o nome do gráfico.
 */
export function distanceTitle(points: readonly AllocationPoint[]): string {
  const plain = "Distância da meta ao longo do tempo";
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last || !hasHistory(points)) return plain;
  const lead = classesWithTarget(last)[0];
  if (!lead) return plain;
  if (isOnTarget(lead.gap)) return "Todas as classes com meta estão na meta";
  const before = classAt(first, lead.assetClass).percent;
  const since = isoMonthLabel(first.date);
  const target = `a meta é ${formatPercent(lead.target)}`;
  if (Math.abs(lead.percent - before) < SAME) return `${label(lead.assetClass)} segue em ${formatPercent(lead.percent)} desde ${since}; ${target}`;
  return `${label(lead.assetClass)} foi de ${formatPercent(before)} para ${formatPercent(lead.percent)} desde ${since}; ${target}`;
}

/** A conclusão da soma: "A distância somada até as metas caiu de 52,0 para 38,0 p.p. desde nov/2025". */
export function sumTitle(points: readonly AllocationPoint[]): string {
  const plain = "Distância somada até as metas";
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last || !hasHistory(points)) return plain;
  const before = summedDistance(first);
  const now = summedDistance(last);
  const since = isoMonthLabel(first.date);
  if (Math.abs(now - before) < SAME) return `A distância somada até as metas segue em ${pointsText(now)} desde ${since}`;
  const verb = now < before ? "caiu" : "subiu";
  return `A distância somada até as metas ${verb} de ${pointsText(before).replace(" p.p.", "")} para ${pointsText(now)} desde ${since}`;
}

/**
 * De que meta o desenho fala: a de cada mês quando já está registrada, a de
 * hoje antes disso. `recordedFrom` é o dia do primeiro registro (`null`: nenhum).
 */
export function targetsNote(recordedFrom: string | null, firstDate: string, lastDate: string): string {
  if (recordedFrom === null) return "contra a meta de hoje";
  if (recordedFrom <= firstDate) return "contra a meta de cada mês";
  if (recordedFrom > lastDate) return `contra a meta de hoje; o histórico das metas começa em ${isoDay(recordedFrom, true)}`;
  return `contra a meta de cada mês desde ${isoDay(recordedFrom, true)}; antes, a de hoje`;
}

// ───────────────────────── concentração ─────────────────────────

/** A concentração de uma carteira: o número efetivo de ativos, a maior posição e quantas há. */
export type Concentration = {
  /** 1 ÷ Σ peso²: quantos ativos de mesmo peso dariam esta concentração. */
  effective: number;
  /** A maior posição, em % da carteira (0–100). */
  largest: number;
  count: number;
};

/**
 * A concentração dos pesos dados (qualquer escala: eles são normalizados).
 * Valor zero ou negativo não é posição. Sem posição, `null`.
 */
export function concentrationOf(weights: readonly number[]): Concentration | null {
  const held = weights.filter((w) => Number.isFinite(w) && w > 0);
  const total = held.reduce((sum, w) => sum + w, 0);
  if (held.length === 0 || total <= 0) return null;
  const squares = held.reduce((sum, w) => sum + (w / total) ** 2, 0);
  return { effective: 1 / squares, largest: (Math.max(...held) / total) * 100, count: held.length };
}

/** A concentração mês a mês, dos pesos de cada ativo; `null` no mês sem foto. */
export function concentrationSeries(grid: MonthGrid): Array<Concentration | null> {
  return grid.cells.map((cell) => (cell ? concentrationOf(cell.assets.map((a) => a.percent)) : null));
}

/** `3,1` (uma casa, sem o %), pelo formatador de percentual. */
export function plainNumber(value: number): string {
  return formatPercent(value, 1).replace("%", "");
}

const activeWord = (effective: number) => plural(Math.round(effective * 10) / 10, ["ativo", "ativos"]);

/**
 * O número de hoje contra o do começo do histórico, escrito sem seta (a palavra
 * diz o sentido): "0,7 acima de nov/2025", ou "o mesmo de nov/2025".
 */
export function againstStart(now: number, start: number, format: (magnitude: number) => string, since: string, same: string): string {
  const diff = now - start;
  const dir = direction(diff, SAME);
  if (dir === "flat") return `${same} de ${since}`;
  return `${format(Math.abs(diff))} ${relationWord(dir)} de ${since}`;
}

/** Um ativo da carteira para a barra: o nome e o peso em %. */
export type Holding = {
  id: string;
  name: string;
  percent: number;
  /** O ativo na carteira de hoje, para o nome levar a ele; a foto de um mês passado não o traz. */
  asset?: Asset;
};

/** Os ativos com valor, do maior para o menor, a partir da carteira de hoje. */
export function holdingsOf(assets: readonly Asset[]): Holding[] {
  const held = assets.filter((a) => a.current_value > 0);
  const total = held.reduce((sum, a) => sum + a.current_value, 0);
  if (total <= 0) return [];
  return held
    .map((a) => ({ id: a.id, name: assetName(a), percent: (a.current_value / total) * 100, asset: a }))
    .sort((a, b) => b.percent - a.percent);
}

/** Os ativos de um ponto, com o nome do cadastro (o ativo que saiu do cadastro não tem nome e fica de fora). */
export function holdingsAt(point: AllocationPoint, catalog: readonly AllocationAsset[]): Holding[] {
  const byId = new Map(catalog.map((a) => [a.asset_id, a]));
  return point.assets.flatMap((share) => {
    const asset = byId.get(share.asset_id);
    return asset ? [{ id: share.asset_id, name: assetName({ symbol: asset.symbol, display_name: asset.name }), percent: share.percent }] : [];
  });
}

/**
 * A conclusão de hoje: "A carteira equivale a 3,1 ativos de mesmo peso; o
 * maior, Tesouro IPCA+ 2035, é 69,8%". Um ativo só: "A carteira tem um ativo
 * só: …". Sem posição, `null`.
 */
export function concentrationTitle(holdings: readonly Holding[]): string | null {
  const stats = concentrationOf(holdings.map((h) => h.percent));
  const largest = holdings[0];
  if (!stats || !largest) return null;
  if (stats.count === 1) return `A carteira tem um ativo só: ${largest.name}`;
  return `A carteira equivale a ${plainNumber(stats.effective)} ${activeWord(stats.effective)} de mesmo peso; o maior, ${largest.name}, é ${formatPercent(largest.percent)}`;
}

/** Com o tempo: "A carteira equivale a 3,1 ativos de mesmo peso; eram 2,4 em nov/2025". */
export function concentrationTimeTitle(series: ReadonlyArray<Concentration | null>, dates: readonly string[]): string {
  const plain = "Concentração da carteira ao longo do tempo";
  const firstIndex = series.findIndex((c) => c !== null);
  const first = series[firstIndex];
  const known = series.filter((c): c is Concentration => c !== null);
  const last = known.at(-1);
  if (!first || !last || known.length < 2) return plain;
  const since = isoMonthLabel(dates[firstIndex] ?? "");
  const now = `A carteira equivale a ${plainNumber(last.effective)} ${activeWord(last.effective)} de mesmo peso`;
  if (Math.abs(last.effective - first.effective) < SAME) return `${now}, como em ${since}`;
  return `${now}; eram ${plainNumber(first.effective)} em ${since}`;
}

// ───────────────────────── posições no lucro e no prejuízo ─────────────────────────

/** Uma posição medida: a variação desde o preço médio, em % e em R$. */
export type PositionResult = { id: string; name: string; assetClass: AssetClass; percent: number; gain: number; asset: Asset };

export type PositionCounts = {
  /** No lucro (variação > 0). */
  profit: number;
  /** No prejuízo (variação < 0). */
  loss: number;
  /** Sem variação (arredonda para 0,00%). */
  flat: number;
  /** Com cotação, mas sem custo conhecido: nada a medir. */
  noCost: number;
  /** Sem cotação: o valor atual não existe. */
  noPrice: number;
};

export type PositionsReading = {
  counts: PositionCounts;
  /** As que têm preço médio e cotação, da maior variação para a menor (em %). */
  measured: PositionResult[];
};

/**
 * As posições da carteira (quantidade acima de zero) divididas pelo que se sabe
 * delas. Quem não tem preço médio (ou cotação) conta à parte: nunca é lucro nem
 * prejuízo. Ativo da lista ainda não comprado (quantidade 0) não é posição.
 */
export function readPositions(assets: readonly Asset[]): PositionsReading {
  const counts: PositionCounts = { profit: 0, loss: 0, flat: 0, noCost: 0, noPrice: 0 };
  const measured: PositionResult[] = [];
  for (const asset of assets) {
    if (asset.quantity <= 0) continue;
    if (asset.price_source === "missing") {
      counts.noPrice += 1;
      continue;
    }
    if (asset.return_percent === null || asset.unrealized_gain === null) {
      counts.noCost += 1;
      continue;
    }
    measured.push({
      id: asset.id,
      name: assetName(asset),
      assetClass: asset.asset_class,
      percent: asset.return_percent,
      gain: asset.unrealized_gain,
      asset,
    });
    if (Math.abs(asset.return_percent) < 0.005) counts.flat += 1;
    else if (asset.return_percent > 0) counts.profit += 1;
    else counts.loss += 1;
  }
  measured.sort((a, b) => b.percent - a.percent);
  return { counts, measured };
}

/** O que sobra de fora da conta, escrito: "; 2 sem preço médio; 1 sem cotação". */
function leftOut(counts: PositionCounts): string {
  const parts = [
    counts.noCost > 0 ? `${counts.noCost} sem preço médio` : "",
    counts.noPrice > 0 ? `${counts.noPrice} sem cotação` : "",
  ].filter(Boolean);
  return parts.length > 0 ? `; ${parts.join("; ")}` : "";
}

/**
 * "9 de 11 posições estão no lucro; 1 sem preço médio": só as posições com
 * preço médio e cotação entram na conta (as outras são ditas à parte). Nada a
 * medir: "Sem preço médio para medir o lucro das posições". Sem posição, `null`.
 */
export function positionsTitle(counts: PositionCounts): string | null {
  const measured = counts.profit + counts.loss + counts.flat;
  const rest = leftOut(counts);
  if (measured === 0) {
    if (counts.noCost > 0) return "Sem preço médio para medir o lucro das posições";
    return counts.noPrice > 0 ? "Sem cotação para medir o lucro das posições" : null;
  }
  if (counts.profit === 0) {
    return measured === 1 ? `A única posição medida não está no lucro${rest}` : `Nenhuma das ${measured} posições medidas está no lucro${rest}`;
  }
  if (counts.profit === measured) {
    return measured === 1 ? `A única posição medida está no lucro${rest}` : `Todas as ${measured} posições medidas estão no lucro${rest}`;
  }
  return `${counts.profit} de ${measured} ${plural(measured, ["posição", "posições"])} ${counts.profit === 1 ? "está" : "estão"} no lucro${rest}`;
}

/** O que o painel das posições mede, sob o título. */
export const POSITIONS_SUBTITLE = "Variação de cada posição desde o preço médio, em % e em R$; só as com preço médio e cotação entram na conta";
