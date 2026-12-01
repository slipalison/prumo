import type { Change, CompanyResults, Quarter } from "../../api/resultsTypes";
import { joinNames, plural } from "../../lib/format";
import { changeView, comparisonOf, quarterShort, type BubbleMode } from "./resultsText";

/*
 * Os títulos-conclusão dos Resultados trimestrais (docs/design.md, "Gráficos
 * e números"): quantas empresas cresceram lucro e receita, e em quantas o
 * trimestre mais novo foi o de maior lucro. Fato, nunca ranking nem conselho:
 * nenhum título diz qual empresa é "melhor".
 */

/** O que a história precisa de cada empresa. */
export type StoryEntry = { symbol: string; company: CompanyResults };

/** A comparação, dita para quem lê: "contra um ano antes". */
export const AGAINST_TEXT: Record<BubbleMode, string> = {
  year_ago: "contra um ano antes",
  previous_quarter: "contra o trimestre anterior",
};

/**
 * A linha subiu? Percentual acima de zero sim; "saiu do prejuízo" (ou do
 * negativo) conta como subir; prejuízo menor ou maior, entrar no prejuízo e
 * ficar igual, não. Sem base ou sem número não dá para dizer (`null`).
 */
function grew(change: Change): boolean | null {
  switch (change.kind) {
    case "percent":
      return change.value === null ? null : change.value > 0;
    case "left_loss":
      return true;
    case "unchanged":
    case "entered_loss":
    case "smaller_loss":
    case "larger_loss":
      return false;
    case "no_base":
    case "missing":
      return null;
  }
}

export type GrowthTally = {
  /** As empresas em que as duas linhas têm como dizer se subiram. */
  judged: StoryEntry[];
  /** Quantas delas subiram lucro e receita. */
  both: number;
  /** Quem saiu do prejuízo e quem entrou nele, citados pelo nome. */
  leftLoss: string[];
  enteredLoss: string[];
};

/** A conta do título das bolhas, no modo escolhido. */
export function growthTally(entries: readonly StoryEntry[], mode: BubbleMode): GrowthTally {
  const tally: GrowthTally = { judged: [], both: 0, leftLoss: [], enteredLoss: [] };
  for (const entry of entries) {
    const comparison = comparisonOf(entry.company, mode);
    if (!comparison) continue;
    if (comparison.net_income.kind === "left_loss") tally.leftLoss.push(entry.symbol);
    if (comparison.net_income.kind === "entered_loss") tally.enteredLoss.push(entry.symbol);
    const profit = grew(comparison.net_income);
    const top = grew(comparison.top_line);
    if (profit === null || top === null) continue;
    tally.judged.push(entry);
    if (profit && top) tally.both += 1;
  }
  return tally;
}

/**
 * Uma empresa só: as duas variações escritas ("INDU3: lucro +25,0% e receita
 * +25,0%"); prejuízo diz o rótulo ("VARE3: saiu do prejuízo e receita +9,3%").
 */
function singlePhrase(entry: StoryEntry, mode: BubbleMode): string {
  const comparison = comparisonOf(entry.company, mode);
  if (!comparison) return entry.symbol;
  const profit = changeView(comparison.net_income, "profit").text;
  const top = changeView(comparison.top_line, "top").text;
  const numeric = comparison.net_income.kind === "percent" || comparison.net_income.kind === "unchanged";
  const profitPhrase = numeric ? `lucro ${profit}` : profit;
  return `${entry.symbol}: ${profitPhrase} e receita ${top}`;
}

/** A contagem: "4 de 5 empresas aumentaram lucro e receita", "As 5 empresas…", "Nenhuma das 5…". */
function countPhrase(tally: GrowthTally): string {
  const total = tally.judged.length;
  if (tally.both === total) return `As ${total} empresas aumentaram lucro e receita`;
  if (tally.both === 0) return `Nenhuma das ${total} empresas aumentou lucro e receita`;
  return `${tally.both} de ${total} empresas ${plural(tally.both, ["aumentou", "aumentaram"])} lucro e receita`;
}

/**
 * O título das bolhas: quantas empresas aumentaram lucro e receita no modo
 * escolhido ("4 de 5 empresas aumentaram lucro e receita contra um ano
 * antes"). Uma empresa só, as duas variações dela. Sem nenhuma com as duas
 * linhas comparáveis, só o rótulo.
 */
export function growthTitle(entries: readonly StoryEntry[], mode: BubbleMode): string {
  const tally = growthTally(entries, mode);
  const [only] = tally.judged;
  if (tally.judged.length === 0 || !only) return "Lucro × receita";
  if (tally.judged.length === 1) return `${singlePhrase(only, mode)} ${AGAINST_TEXT[mode]}`;
  return `${countPhrase(tally)} ${AGAINST_TEXT[mode]}`;
}

/** Quem saiu e quem entrou no prejuízo: "; VARE3 saiu do prejuízo". */
function lossNotes(tally: GrowthTally): string {
  const notes: string[] = [];
  if (tally.leftLoss.length > 0) {
    notes.push(`${joinNames(tally.leftLoss)} ${plural(tally.leftLoss.length, ["saiu", "saíram"])} do prejuízo`);
  }
  if (tally.enteredLoss.length > 0) {
    notes.push(`${joinNames(tally.enteredLoss)} ${plural(tally.enteredLoss.length, ["entrou", "entraram"])} no prejuízo`);
  }
  return notes.map((note) => `; ${note}`).join("");
}

/**
 * A resposta da tela, no topo: o mesmo título das bolhas contra um ano antes,
 * com quem saiu ou entrou no prejuízo ("No trimestre mais novo, 4 de 5
 * empresas aumentaram lucro e receita contra um ano antes; VARE3 saiu do
 * prejuízo."). `null` sem empresa comparável.
 */
export function resultsSummary(entries: readonly StoryEntry[]): string | null {
  const tally = growthTally(entries, "year_ago");
  const [only] = tally.judged;
  if (!only) return null;
  if (tally.judged.length === 1) return `${singlePhrase(only, "year_ago")} ${AGAINST_TEXT.year_ago}, no trimestre mais novo.`;
  const count = countPhrase(tally);
  return `No trimestre mais novo, ${count.charAt(0).toLowerCase()}${count.slice(1)} ${AGAINST_TEXT.year_ago}${lossNotes(tally)}.`;
}

/** O que as bolhas medem, sob o título. */
export function growthSubtitle(mode: BubbleMode): string {
  return `Variação do lucro (horizontal) e da receita (vertical) ${AGAINST_TEXT[mode]}; bolha = peso na carteira`;
}

/** Os trimestres com lucro conhecido, na ordem. */
const knownProfits = (quarters: readonly Quarter[]) =>
  quarters.map((q) => q.net_income.value).filter((v): v is number => v !== null);

/**
 * O trimestre mais novo teve o maior lucro da série? Só com o lucro dele
 * conhecido e positivo (prejuízo nunca é "o maior lucro"); empatar com o maior
 * conta. `null` com menos de dois trimestres para comparar.
 */
export function newestIsRecord(quarters: readonly Quarter[]): boolean | null {
  const newest = quarters.at(-1)?.net_income.value ?? null;
  if (newest === null || knownProfits(quarters).length < 2) return null;
  return newest > 0 && knownProfits(quarters).every((value) => value <= newest);
}

/**
 * O título dos oito trimestres, preso ao destaque (o trimestre mais novo): em
 * quantas empresas ele teve o maior lucro do período ("4 de 5 com o maior
 * lucro no trimestre mais novo"). Curto de propósito: o painel ocupa um terço
 * da largura e o título cabe numa linha.
 */
export function recordTitle(entries: readonly StoryEntry[]): string {
  const judged = entries.flatMap((entry) => {
    const record = newestIsRecord(entry.company.quarters);
    return record === null ? [] : [{ entry, record }];
  });
  const [only] = judged;
  if (!only) return "Lucro por trimestre";
  const count = judged.filter((item) => item.record).length;
  if (judged.length === 1) {
    return only.record
      ? `${only.entry.symbol} com o maior lucro no trimestre mais novo`
      : `${only.entry.symbol}: trimestre mais novo abaixo do maior lucro`;
  }
  if (count === judged.length) return `Todas as ${count} com o maior lucro no trimestre mais novo`;
  if (count === 0) return `Nenhuma das ${judged.length} com o maior lucro no trimestre mais novo`;
  return `${count} de ${judged.length} com o maior lucro no trimestre mais novo`;
}

/** O que os oito trimestres medem: "Lucro líquido por trimestre, de 4T24 a 3T26". */
export function recordSubtitle(entries: readonly StoryEntry[]): string {
  const quarters = entries.flatMap((entry) => entry.company.quarters);
  const sorted = [...quarters].sort((a, b) => a.period_end.localeCompare(b.period_end));
  const first = sorted[0];
  const last = sorted.at(-1);
  if (!first || !last || first.period_end === last.period_end) return "Lucro líquido por trimestre";
  return `Lucro líquido por trimestre, de ${quarterShort(first)} a ${quarterShort(last)}`;
}

/**
 * "O seu número" das bolhas: onde caiu a empresa que mais pesa na carteira
 * (a maior bolha), com as duas variações escritas ("ITSA4, a empresa que mais
 * pesa na carteira, teve lucro +25,0% e receita +10,0% contra um ano antes").
 * Fato, sem dizer se é bom. Sem empresa com as duas linhas comparáveis, nada.
 */
export function bubblesReading(entries: ReadonlyArray<StoryEntry & { weight: number | null }>, mode: BubbleMode): string | undefined {
  const judged = growthTally(entries, mode).judged as Array<StoryEntry & { weight: number | null }>;
  if (judged.length === 0) return undefined;
  const heaviest = [...judged].sort((a, b) => (b.weight ?? 0) - (a.weight ?? 0))[0];
  if (!heaviest) return undefined;
  const comparison = comparisonOf(heaviest.company, mode);
  if (!comparison) return undefined;
  const numeric = comparison.net_income.kind === "percent" || comparison.net_income.kind === "unchanged";
  const profit = changeView(comparison.net_income, "profit").text;
  const top = changeView(comparison.top_line, "top").text;
  const who = judged.length === 1 ? heaviest.symbol : `${heaviest.symbol}, a empresa que mais pesa na carteira,`;
  const both = numeric ? `teve lucro ${profit} e receita ${top}` : `${profit} e teve receita ${top}`;
  return `${who} ${both} ${AGAINST_TEXT[mode]}.`;
}
