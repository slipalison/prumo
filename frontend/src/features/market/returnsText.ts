import type { BenchmarkReturn, Criteria, MarketRow, ReturnPeriod, ReturnWindow, Universe } from "../../api/marketTypes";
import type { SymbolSuggestion } from "../../api/types";
import { isoDay } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { opensMarketPage, returnGapText, UNIVERSE_LABEL } from "./marketText";

/*
 * O retorno no período do Rastreador (docs/design.md § 5.3, "Retorno no
 * período"): o período, as referências da comparação ("Comparar com"), o que
 * vai ao servidor e as frases que a tela escreve. Fato com número, nunca
 * conselho: as palavras são "acima", "abaixo" e "empatado".
 */

export const PERIODS: readonly ReturnPeriod[] = ["ytd", "12m"];
export const DEFAULT_PERIOD: ReturnPeriod = "12m";

/** A visão lembrada do período (`useViewChoice`): uma escolha só para as duas tabelas. */
export const PERIOD_VIEW = "mercado.rastreador.periodo";

export const PERIOD_LABEL: Record<ReturnPeriod, string> = { ytd: "No ano", "12m": "12 meses" };

/** O período no meio da frase: "Retorno no ano", "não tem retorno em 12 meses". */
const PERIOD_PHRASE: Record<ReturnPeriod, string> = { ytd: "no ano", "12m": "em 12 meses" };

/** O período como objeto da frase: "para ver o ano". */
const PERIOD_OBJECT: Record<ReturnPeriod, string> = { ytd: "o ano", "12m": "os 12 meses" };

/** As referências fixas, sempre nesta ordem: os índices amplos, os recortes, o de FII e a taxa. */
export const FIXED_REFERENCES: ReadonlyArray<{ code: string; name: string }> = [
  { code: "IBOV", name: "Ibovespa" },
  { code: "IBXX", name: "IBrX 100" },
  { code: "SMLL", name: "SMLL" },
  { code: "IDIV", name: "IDIV" },
  { code: "IFIX", name: "IFIX" },
  { code: "CDI", name: "CDI" },
];

/** O limite do `beat` no servidor. */
export const MAX_REFERENCES = 6;

/** A referência padrão de cada tabela (o servidor a escolhe sem `benchmark` nem `beat`). */
export const DEFAULT_REFERENCE: Record<Universe, string> = { stocks: "IBOV", funds: "IFIX" };

/**
 * Os nomes dos índices que o servidor aceita, já dobrados (`foldIndexName`):
 * a mesma lista de `ReferenceIndex::from_name` no backend (o teste confere as
 * duas). O filtro guardado pelo MCP pode vir com qualquer um deles.
 */
export const INDEX_NAMES: ReadonlyMap<string, string> = new Map([
  ["ibov", "IBOV"],
  ["ibovespa", "IBOV"],
  ["ifix", "IFIX"],
  ["smll", "SMLL"],
  ["small", "SMLL"],
  ["smallcap", "SMLL"],
  ["smallcaps", "SMLL"],
  ["idiv", "IDIV"],
  ["ibxx", "IBXX"],
  ["ibrx", "IBXX"],
  ["ibrx100", "IBXX"],
  ["cdi", "CDI"],
]);

/** O nome dobrado como o servidor dobra: sem espaço, hífen, sublinhado e ponto, em minúsculas (`IBrX-100` → `ibrx100`). */
function foldIndexName(text: string): string {
  return text.replaceAll(/[ ._-]/g, "").toLowerCase();
}

const FIXED_ORDER = new Map(FIXED_REFERENCES.map((ref, index) => [ref.code, index]));
const FIXED_NAME = new Map(FIXED_REFERENCES.map((ref) => [ref.code, ref.name]));

/**
 * O código de uma referência como a tela o guarda: o do índice (por qualquer
 * nome que o servidor aceita), `CDI` ou o ticker em maiúsculas. A regra é a do
 * servidor: primeiro o índice, depois o ticker.
 */
export function normalizeReference(text: string): string {
  return INDEX_NAMES.get(foldIndexName(text)) ?? text.trim().toUpperCase();
}

export function isFixedReference(code: string): boolean {
  return FIXED_ORDER.has(code);
}

/** "Ibovespa", "IBrX 100", "CDI" ou o ticker. */
export function referenceName(code: string): string {
  return FIXED_NAME.get(code) ?? code;
}

/** Índices e o CDI levam o artigo ("o Ibovespa"); papel não leva ("ITUB4"). */
export function withArticle(code: string): string {
  return isFixedReference(code) ? `o ${referenceName(code)}` : code;
}

/** Com "de" na frente: "do Ibovespa", "de ITUB4". */
function ofReference(code: string): string {
  return isFixedReference(code) ? `do ${referenceName(code)}` : `de ${code}`;
}

/** No começo da frase: "O SMLL", "ITUB4". */
function startingWith(code: string): string {
  return isFixedReference(code) ? `O ${referenceName(code)}` : code;
}

/** "a", "a e b", "a, b e c". */
export function joinNames(names: readonly string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} e ${names.at(-1)}`;
}

/** "o Ibovespa, o CDI e ITUB4": as referências na ordem das fichas. */
export function listReferences(codes: readonly string[]): string {
  return joinNames(codes.map(withArticle));
}

/** Na ordem das fichas: as fixas na ordem delas, depois os papéis na ordem em que entraram; sem repetir. */
export function orderReferences(codes: readonly string[]): string[] {
  const unique = [...new Set(codes)];
  const fixed = unique.filter(isFixedReference).sort((a, b) => (FIXED_ORDER.get(a) ?? 0) - (FIXED_ORDER.get(b) ?? 0));
  return [...fixed, ...unique.filter((code) => !isFixedReference(code))];
}

export function isDefaultOnly(universe: Universe, refs: readonly string[]): boolean {
  return refs.length === 1 && refs[0] === DEFAULT_REFERENCE[universe];
}

/** O que vai no pedido: nada com a padrão sozinha, `benchmark` com uma, `beat` com duas ou mais. */
export function referenceCriteria(universe: Universe, refs: readonly string[]): Pick<Criteria, "benchmark" | "beat"> {
  if (refs.length === 0 || isDefaultOnly(universe, refs)) return {};
  if (refs.length === 1) return { benchmark: refs[0] };
  return { beat: [...refs] };
}

/** As referências de um filtro guardado: `beat`, ou `benchmark`, ou a padrão da tabela. */
export function referencesOf(universe: Universe, criteria: Pick<Criteria, "benchmark" | "beat">): string[] {
  const listed = criteria.beat?.length ? criteria.beat : [criteria.benchmark ?? ""];
  const refs = orderReferences(listed.map(normalizeReference).filter((code) => code.length > 0)).slice(0, MAX_REFERENCES);
  return refs.length > 0 ? refs : [DEFAULT_REFERENCE[universe]];
}

export function periodOf(criteria: Pick<Criteria, "period">): ReturnPeriod {
  return criteria.period === "ytd" ? "ytd" : DEFAULT_PERIOD;
}

/* ---- O que fica lembrado no aparelho ---- */

const REFERENCES_STORE = "prumo.rastreador.referencias.v1.";
const STORE_SUFFIX: Record<Universe, string> = { stocks: "acoes", funds: "fiis" };

export function referencesStoreId(universe: Universe): string {
  return REFERENCES_STORE + STORE_SUFFIX[universe];
}

/** As referências lembradas da tabela; `null` sem nada (ou com algo que não vale, que é apagado). */
export function readReferences(universe: Universe): string[] | null {
  try {
    const raw = window.localStorage.getItem(referencesStoreId(universe));
    if (raw === null) return null;
    const parsed: unknown = JSON.parse(raw);
    const valid = Array.isArray(parsed) && parsed.length > 0 && parsed.every((code) => typeof code === "string" && code.trim().length > 0);
    if (valid) return orderReferences(parsed.map(normalizeReference)).slice(0, MAX_REFERENCES);
    window.localStorage.removeItem(referencesStoreId(universe));
    return null;
  } catch {
    forgetReferences(universe);
    return null;
  }
}

/** Grava as referências; a padrão sozinha não ocupa lugar (a chave sai). */
export function saveReferences(universe: Universe, refs: readonly string[]): void {
  try {
    if (isDefaultOnly(universe, refs)) window.localStorage.removeItem(referencesStoreId(universe));
    else window.localStorage.setItem(referencesStoreId(universe), JSON.stringify(refs));
  } catch {
    // Armazenamento bloqueado: a escolha vale até recarregar.
  }
}

export function forgetReferences(universe: Universe): void {
  try {
    window.localStorage.removeItem(referencesStoreId(universe));
  } catch {
    // Nada a apagar num armazenamento bloqueado.
  }
}

/* ---- Escolher ---- */

export type ReferenceChange = { refs: string[]; notice?: undefined } | { refs?: undefined; notice: string };

export const LIMIT_NOTICE = "Até 6 referências ao mesmo tempo: tire uma para pôr outra.";
export const NOT_A_REFERENCE = "Como referência, vale uma ação, unit, FII ou ETF da B3.";

function minimumNotice(code: string): string {
  return `Fica pelo menos uma referência: escolha outra antes de tirar ${withArticle(code)}.`;
}

/** Tocar numa ficha: entra ou sai; a única escolhida não sai, e a sétima não entra. */
export function toggleReference(refs: readonly string[], code: string): ReferenceChange {
  if (refs.includes(code)) {
    if (refs.length === 1) return { notice: minimumNotice(code) };
    return { refs: refs.filter((ref) => ref !== code) };
  }
  if (refs.length >= MAX_REFERENCES) return { notice: LIMIT_NOTICE };
  return { refs: orderReferences([...refs, code]) };
}

/**
 * Vale como referência uma ação, unit, FII ou ETF da B3. O ETF da B3 termina
 * em 11 (o BDR, em 32 a 39); quem decide se ele tem retorno é o servidor.
 */
export function acceptsAsReference(suggestion: SymbolSuggestion): boolean {
  if (!suggestion.listed_on_b3 || suggestion.treasury) return false;
  return opensMarketPage(suggestion) || /^[A-Z0-9]{4}11$/.test(suggestion.symbol.toUpperCase());
}

/** Um papel escolhido na busca: entra no fim, se valer e se não estiver. */
export function addReference(refs: readonly string[], suggestion: SymbolSuggestion): ReferenceChange {
  if (!acceptsAsReference(suggestion)) return { notice: NOT_A_REFERENCE };
  const code = normalizeReference(suggestion.symbol);
  if (refs.includes(code)) return { notice: `${code} já está na comparação.` };
  if (refs.length >= MAX_REFERENCES) return { notice: LIMIT_NOTICE };
  return { refs: orderReferences([...refs, code]) };
}

/* ---- Nomes da coluna, do Ordenar por e da faixa ---- */

/** A de maior retorno total no período; no empate, a primeira na ordem das fichas. */
export function topReference(benchmarks: readonly BenchmarkReturn[]): BenchmarkReturn | null {
  let top: BenchmarkReturn | null = null;
  let best = Number.NEGATIVE_INFINITY;
  for (const benchmark of benchmarks) {
    if (benchmark.total_return === null || benchmark.total_return <= best) continue;
    top = benchmark;
    best = benchmark.total_return;
  }
  return top;
}

export type ExcessNames = {
  /** O cabeçalho: "Contra o Ibovespa", "Contra ITUB4". */
  header: string;
  /** Embaixo do nome, com várias: "a maior de 3". */
  sub?: string;
  /** O campo do Ordenar por (e o nome da seta). */
  sort: string;
};

/** Os nomes da coluna Contra pela tabela que está na tela (as referências da resposta). */
export function excessNames(universe: Universe, benchmarks: readonly BenchmarkReturn[] | undefined): ExcessNames {
  const list = benchmarks && benchmarks.length > 0 ? benchmarks : null;
  if (!list || list.length === 1) {
    const code = normalizeReference(list?.[0]?.code ?? DEFAULT_REFERENCE[universe]);
    return { header: `Contra ${withArticle(code)}`, sort: `Diferença para ${withArticle(code)} (p.p.)` };
  }
  const top = topReference(list);
  const sub = `a maior de ${list.length}`;
  if (!top) return { header: "Contra a maior referência", sub, sort: "Diferença para a maior referência (p.p.)" };
  const name = withArticle(normalizeReference(top.code));
  return { header: `Contra ${name}`, sub, sort: `Diferença para a maior referência, ${name} (p.p.)` };
}

/** A legenda da faixa Contra pela escolha de agora (sem depender da resposta). */
export function excessRangeName(refs: readonly string[]): string {
  if (refs.length === 1) return `Diferença para ${withArticle(refs[0] ?? "")}`;
  return "Diferença para a maior referência";
}

/** A ajuda sob a faixa Contra: o que o zero quer dizer. */
export function excessRangeHint(refs: readonly string[]): string {
  if (refs.length === 1) return `Mínimo 0: acima ${ofReference(refs[0] ?? "")} ou empatado; máximo 0: abaixo ou empatado.`;
  return "Mínimo 0: acima de todas ou empatado com a maior; máximo 0: abaixo da maior ou empatado.";
}

/** O rótulo da ficha fixa: a padrão da tabela leva "· padrão". */
export function chipLabel(universe: Universe, code: string): string {
  const name = referenceName(code);
  return code === DEFAULT_REFERENCE[universe] ? `${name} · padrão` : name;
}

export function backToDefaultLabel(universe: Universe): string {
  return `Voltar ao padrão (${referenceName(DEFAULT_REFERENCE[universe])})`;
}

/** A linha de ajuda das fichas (as siglas viram `Term` uma vez cada). */
export const REFERENCES_HELP =
  "Uma ou mais, até 6. Com mais de uma, a coluna “Contra” mostra a diferença para a maior delas. SMLL: empresas menores · IDIV: as que mais distribuem proventos · IBrX 100: as 100 mais negociadas.";

/* ---- A janela ---- */

/** A janela comum com as datas que valem: a nominal, a base efetiva comum (`session`) e o pregão da tabela. */
type CommonWindow = { code: ReturnPeriod; base: string; session: string | null; end: string };

/**
 * A janela da resposta, só quando tem as duas datas. Sem janela (tabela ainda
 * não montada: o servidor manda `period: null`) ou com uma data nula, nada: a
 * tela não escreve data nenhuma, e nada quebra.
 */
function commonWindow(window: ReturnWindow | null | undefined): CommonWindow | null {
  if (!window?.base_date || !window.end_date) return null;
  return { code: window.code, base: window.base_date, session: window.base_session ?? null, end: window.end_date };
}

/** As datas da janela comum: a base efetiva (sem ela, a nominal) e o pregão da tabela. */
export function windowDates(window: ReturnWindow | null | undefined): { from: string; to: string } | null {
  const common = commonWindow(window);
  if (!common) return null;
  return { from: isoDay(common.session ?? common.base, true), to: isoDay(common.end, true) };
}

/**
 * A nota de data de uma linha que foge da janela comum: "desde 23/12/2025",
 * "até 05/12/2026" ou "de 23/12/2025 a 05/12/2026". Sem a base efetiva comum,
 * não há com o que comparar a base (só o fim vale).
 */
export function dateNote(dates: MarketRow["return_dates"], window: ReturnWindow | null | undefined): string | null {
  const common = commonWindow(window);
  if (!dates || !common) return null;
  const baseOff = common.session !== null && dates.base !== common.session;
  const endOff = dates.end !== common.end;
  const base = isoDay(dates.base, true);
  const end = isoDay(dates.end, true);
  if (baseOff && endOff) return `de ${base} a ${end}`;
  if (baseOff) return `desde ${base}`;
  if (endOff) return `até ${end}`;
  return null;
}

/* ---- O subtítulo da tabela (§ 3.2) ---- */

function percent(value: number): string {
  return formatSignedPercent(value * 100, 2);
}

/** O que falta ao índice ou ao CDI sem número. */
function missingReason(benchmark: BenchmarkReturn): string {
  return benchmark.kind === "rate" ? "a leitura das taxas do CDI ainda não terminou" : "a leitura do índice ainda não terminou";
}

/** "(até 09/12/2026, o último publicado)" quando o dado para antes do pregão da tabela (`end`). */
function asOfNote(benchmark: BenchmarkReturn, end: string): string | null {
  if (!benchmark.value_as_of || benchmark.value_as_of >= end) return null;
  const day = isoDay(benchmark.value_as_of, true);
  return benchmark.kind === "asset" ? `até ${day}` : `até ${day}, o último publicado`;
}

function singleReference(benchmark: BenchmarkReturn, end: string): string {
  const name = referenceName(normalizeReference(benchmark.code));
  if (benchmark.total_return === null) return `${name} sem número no período: ${missingReason(benchmark)}.`;
  const notes = [benchmark.kind === "asset" ? "retorno total" : null, asOfNote(benchmark, end)].filter((note): note is string => note !== null);
  const tail = notes.length > 0 ? ` (${notes.join(", ")})` : "";
  return `${name} no período: ${percent(benchmark.total_return)}${tail}.`;
}

function manyReferences(benchmarks: readonly BenchmarkReturn[], end: string): string {
  const top = topReference(benchmarks);
  const parts = benchmarks.map((benchmark) => {
    const name = referenceName(normalizeReference(benchmark.code));
    if (benchmark.total_return === null) return `${name} sem número`;
    const notes = [benchmark === top ? "a maior" : null, asOfNote(benchmark, end)].filter((note): note is string => note !== null);
    const tail = notes.length > 0 ? ` (${notes.join("; ")})` : "";
    return `${name} ${percent(benchmark.total_return)}${tail}`;
  });
  return `no período, ${joinNames(parts)}.`;
}

type Tally = { above: number; below: number; tied: number; missing: number };

/** Acima, abaixo, empatado ou sem número, com o arredondamento da célula (2 casas em p.p.). */
export function tallyExcess(rows: readonly Pick<MarketRow, "values">[]): Tally {
  const tally: Tally = { above: 0, below: 0, tied: 0, missing: 0 };
  for (const row of rows) {
    const value = row.values.excess_return;
    if (value === undefined) tally.missing += 1;
    else if (Math.abs(value * 100) < 0.005) tally.tied += 1;
    else if (value > 0) tally.above += 1;
    else tally.below += 1;
  }
  return tally;
}

type Side = "above" | "below" | "tied";

/** O lado da referência com várias: a régua é a maior delas. */
const MANY_SIDE: Record<Side, string> = { above: "de todas", below: "da maior", tied: "com a maior" };

/** "do Ibovespa", "com o Ibovespa"; com várias, "de todas", "da maior", "com a maior". */
function sideOf(refs: readonly string[], side: Side): string {
  const one = refs.length === 1 ? refs[0] : undefined;
  if (one === undefined) return MANY_SIDE[side];
  return side === "tied" ? `com ${withArticle(one)}` : ofReference(one);
}

function onlyRow(universe: Universe, tally: Tally, refs: readonly string[]): string {
  const subject = universe === "funds" ? "O FII da tabela ficou" : "O papel da tabela ficou";
  if (tally.missing === 1) return `${subject} sem número.`;
  if (tally.tied === 1) return `${subject} empatado ${sideOf(refs, "tied")}.`;
  if (tally.above === 1) return `${subject} acima ${sideOf(refs, "above")}.`;
  return `${subject} abaixo ${sideOf(refs, "below")}.`;
}

function verbOf(count: number): string {
  return count === 1 ? "ficou " : "ficaram ";
}

/** "Dos 32 papéis da tabela, 12 ficaram acima, 18 abaixo, 1 empatado e 1 sem número." */
export function tallySentence(universe: Universe, rows: readonly Pick<MarketRow, "values">[], refs: readonly string[]): string {
  if (rows.length === 0) return "";
  const tally = tallyExcess(rows);
  if (rows.length === 1) return onlyRow(universe, tally, refs);
  const many = refs.length > 1;
  const parts: string[] = [];
  // Com uma referência, a parte não repete o nome dela (o subtítulo acabou de dizer).
  const push = (count: number, word: string, side: Side | null) => {
    if (count === 0) return;
    const verb = parts.length === 0 ? verbOf(count) : "";
    const tail = many && side ? ` ${MANY_SIDE[side]}` : "";
    parts.push(`${count} ${verb}${word}${tail}`);
  };
  push(tally.above, "acima", "above");
  push(tally.below, "abaixo", "below");
  push(tally.tied, tally.tied === 1 ? "empatado" : "empatados", "tied");
  push(tally.missing, "sem número", null);
  const noun = universe === "funds" ? "FIIs" : "papéis";
  return `Dos ${rows.length} ${noun} da tabela, ${joinNames(parts)}.`;
}

export type ReturnsView = {
  universe: Universe;
  window: ReturnWindow | null | undefined;
  benchmarks: readonly BenchmarkReturn[] | undefined;
  rows: readonly Pick<MarketRow, "values">[];
};

/**
 * A segunda frase do subtítulo: a janela, o retorno de cada referência e
 * quantos papéis ficaram acima e abaixo. Sem janela (tabela ainda não
 * montada, servidor de antes), nada.
 */
export function returnsSentence({ universe, window, benchmarks, rows }: ReturnsView): string {
  const common = commonWindow(window);
  const dates = windowDates(window);
  if (!common || !dates || !benchmarks || benchmarks.length === 0) return "";
  const head = `Retorno ${PERIOD_PHRASE[common.code]}, de ${dates.from} a ${dates.to}; `;
  const refs = benchmarks.map((benchmark) => normalizeReference(benchmark.code));
  const body = benchmarks.length === 1 ? singleReference(benchmarks[0] as BenchmarkReturn, common.end) : manyReferences(benchmarks, common.end);
  // A referência sem número deixa toda linha sem número: a contagem só repetiria isso.
  const withoutNumber = benchmarks.some((benchmark) => benchmark.total_return === null);
  const tally = withoutNumber ? "" : tallySentence(universe, rows, refs);
  return [head + body, tally].filter((part) => part.length > 0).join(" ");
}

/* ---- A região de status (§ 3.6), quando a tabela nova chega ---- */

export function periodStatus(window: ReturnWindow | null | undefined): string {
  const common = commonWindow(window);
  const dates = windowDates(window);
  if (!common || !dates) return "";
  return `Retorno ${PERIOD_PHRASE[common.code]}, de ${dates.from} a ${dates.to}.`;
}

export function referencesStatus(benchmarks: readonly BenchmarkReturn[] | undefined): string {
  if (!benchmarks || benchmarks.length === 0) return "";
  const codes = benchmarks.map((benchmark) => normalizeReference(benchmark.code));
  const top = benchmarks.length === 1 ? benchmarks[0] : topReference(benchmarks);
  const total = top ? top.total_return : null;
  const value = total === null ? "sem número" : percent(total);
  if (benchmarks.length === 1) return `Comparando com ${listReferences(codes)}, ${value} no período.`;
  const topName = top ? withArticle(normalizeReference(top.code)) : "a maior";
  return `Comparando com ${listReferences(codes)}; a coluna Contra usa a maior, ${topName}, ${value}.`;
}

/* ---- Quando a comparação não vale (§ 3.4) ---- */

export const BENCHMARK_PROBLEMS = ["benchmark_unknown", "benchmark_without_return", "benchmark_unavailable"] as const;

/**
 * As recusas que devolvem a escolha do período e das referências: as da
 * referência e o dado inválido (`validation_failed`) do pedido que a escolha
 * mudou (uma comparação que o servidor não aceita, como o mesmo índice por
 * dois nomes). Sem isso, a escolha ficaria pendente e os controles, presos.
 */
export const LENS_REFUSALS = [...BENCHMARK_PROBLEMS, "validation_failed"] as const;

export type ReferenceFailure = { code: string; benchmark?: string; gap?: string };

/** Onde a escolha que falhou nasceu: cada uma pede uma frase. */
export type FailureOrigin =
  | { kind: "references"; shown: readonly string[] }
  | { kind: "period"; from: ReturnPeriod }
  | { kind: "saved"; name: string; fallback: readonly string[] }
  | { kind: "remembered"; fallback: string };

/** O motivo, curto: o texto do § 3.3 ou o fato do índice. */
/** O motivo dentro de uma frase que já tem dois-pontos: os dele viram vírgula. */
function inlineGap(gap: string | undefined): string {
  return returnGapText(gap).replace(": ", ", ");
}

function failureReason(failure: ReferenceFailure, code: string, period: ReturnPeriod): string {
  if (failure.code === "benchmark_unknown") return `${code} não está entre os papéis da B3 que o Prumo acompanha`;
  if (failure.code === "benchmark_unavailable") return `${withArticle(code)} está sem número ${PERIOD_PHRASE[period]} por enquanto`;
  return inlineGap(failure.gap);
}

/** O motivo, como fato da referência: "NOVO3 não tem retorno no ano: …". */
function failureFact(failure: ReferenceFailure, period: ReturnPeriod): string | null {
  if (!failure.benchmark) return null;
  const code = normalizeReference(failure.benchmark);
  if (failure.code === "benchmark_unknown") return `${code} não está entre os papéis da B3 que o Prumo acompanha`;
  if (failure.code === "benchmark_unavailable") {
    const source = code === "CDI" ? "a leitura das taxas do CDI" : "a leitura do índice na B3";
    return `${startingWith(code)} está sem número ${PERIOD_PHRASE[period]} por enquanto: ${source} ainda não terminou ou falhou`;
  }
  return `${code} não tem retorno ${PERIOD_PHRASE[period]}: ${inlineGap(failure.gap)}`;
}

/** O que a frase do filtro guardado diz da referência: "que não tem retorno no ano (motivo)". */
function savedFact(failure: ReferenceFailure, period: ReturnPeriod): string {
  if (failure.code === "benchmark_unknown") return "que não está entre os papéis da B3 que o Prumo acompanha";
  if (failure.code === "benchmark_unavailable") return `que está sem número ${PERIOD_PHRASE[period]} por enquanto`;
  return `que não tem retorno ${PERIOD_PHRASE[period]} (${inlineGap(failure.gap)})`;
}

/** A frase de uma escolha que o servidor recusou; a tela já voltou ao que a tabela mostra. */
export function failureNotice(failure: ReferenceFailure, period: ReturnPeriod, origin: FailureOrigin): string {
  const fact = failureFact(failure, period);
  const code = failure.benchmark ? normalizeReference(failure.benchmark) : null;
  switch (origin.kind) {
    case "saved": {
      // Sem o código (um dado inválido na comparação do filtro), a frase não nomeia a referência.
      const target = code ? ` compara com ${withArticle(code)}, ${savedFact(failure, period)}` : " traz uma comparação que não vale agora";
      return `O filtro “${origin.name}”${target}. A comparação ficou com ${listReferences(origin.fallback)}; o resto do filtro foi aplicado.`;
    }
    case "remembered": {
      const back = `Voltou ao padrão, ${withArticle(origin.fallback)}.`;
      if (!code) return `A comparação lembrada não vale agora. ${back}`;
      return `A comparação lembrada (com ${withArticle(code)}) não vale agora: ${failureReason(failure, code, period)}. ${back}`;
    }
    case "period":
      if (!fact || !code) return `Não deu para comparar com essa escolha agora. O período continua ${PERIOD_PHRASE[origin.from]}.`;
      return `${fact}. O período continua ${PERIOD_PHRASE[origin.from]}; para ver ${PERIOD_OBJECT[period]}, tire ${withArticle(code)} da comparação.`;
    case "references":
      return `${fact ?? "Não deu para comparar com essa escolha agora"}. A comparação continua com ${listReferences(origin.shown)}.`;
  }
}

/* ---- O aviso do histórico em leitura (§ 3.5) ---- */

/** A partir de que parte do universo pendente o aviso aparece. */
export const PENDING_SHARE = 0.05;

/**
 * "Histórico em leitura: 312 de 361 ações ainda estão sem retorno…", quando
 * 5% ou mais do universo da tabela espera o histórico de pregões.
 */
export function pendingNotice(universe: Universe, pending: number, universeSize: number, withReturnRange: boolean): string | null {
  if (universeSize === 0 || pending === 0 || pending / universeSize < PENDING_SHARE) return null;
  const verb = pending === 1 ? "está" : "estão";
  const head =
    `Histórico em leitura: ${pending} de ${universeSize} ${UNIVERSE_LABEL[universe].plural} ainda ${verb} sem retorno porque o Prumo está lendo os ` +
    "pregões dos últimos 13 meses. Na primeira leitura, isso leva algumas horas; os números aparecem sozinhos.";
  if (!withReturnRange) return head;
  return `${head} Com uma faixa de retorno, quem está sem número fica fora, a menos que você marque “incluir quem não tem o dado”.`;
}

/** Quantos papéis esperam o histórico: o número do servidor; sem ele, os da tabela que veio. */
export function pendingCount(rows: readonly Pick<MarketRow, "gaps">[], fromServer: number | undefined): number {
  return fromServer ?? rows.filter((row) => row.gaps.price_return === "history_pending").length;
}

/* ---- O filtro guardado ---- */

const SAVED_PERIOD: Record<ReturnPeriod, string> = { ytd: "no ano", "12m": "12 meses" };

/** "Bancos (ações, no ano)"; o filtro de antes do período, "Bancos (ações)". */
export function savedOptionLabel(name: string, criteria: Pick<Criteria, "universe" | "period">): string {
  const parts = [UNIVERSE_LABEL[criteria.universe].plural];
  if (criteria.period) parts.push(SAVED_PERIOD[criteria.period]);
  return `${name} (${parts.join(", ")})`;
}
