import type { Seal, SealBrief, SealCriterion, SealCriterionCode, SealState } from "../../api/sealTypes";
import { isoDay } from "../../lib/dates";
import { formatMultiple, joinNames } from "../../lib/format";
import type { Money } from "../../lib/money";
import {
  awaitsPerson,
  counted,
  CRITERION_IN_TEXT,
  CRITERION_NAME,
  DECLARED_IN,
  factNumber,
  factOf,
  FORM_READING,
  governanceText,
  GRADE_TEXT,
  INDEX_ANSWER,
  INDEX_READING,
  levelText,
  limitLine,
  limitText,
  listedText,
  NO_PERCENT,
  NO_SEGMENT,
  noneText,
  readsDeclared,
  REASON_SHORT,
  reasonText,
  REPORT_ANSWER,
  REPORT_NONE,
  REPORT_READING,
  REPORT_SILENT,
  reportYear,
  stateText,
  valueText,
  type ReadingAnswer,
} from "./sealText";

/*
 * As frases do Selo Prumo, montadas a partir do selo que o servidor mandou.
 * Funções puras: nada aqui decide estado nem nível, só escreve o que veio.
 */

/* ---------- A frase do nível ---------- */

const inState = (criteria: readonly SealCriterion[], state: SealState) => criteria.filter((c) => c.state === state);

const namesOf = (criteria: readonly SealCriterion[]) => joinNames(criteria.map((c) => CRITERION_IN_TEXT[c.criterion]));

/** As formas de um grupo de critérios na frase: "1 fica em atenção: a", "2 não atendem: a e b". */
const PART_VERB: Record<"met" | "caution" | "unmet", [string, string]> = {
  met: ["atende", "atendem"],
  caution: ["fica em atenção", "ficam em atenção"],
  unmet: ["não atende", "não atendem"],
};

/**
 * "2 critérios atendem e 1 fica em atenção: dívida líquida/EBITDA". Grupo vazio
 * não aparece; com nomes no meio da frase, o ponto e vírgula separa um grupo do
 * outro ("e" sozinho deixaria os nomes de um correrem para o outro).
 */
function partsText(criteria: readonly SealCriterion[]): string {
  const groups = (["met", "caution", "unmet"] as const).map((state) => ({ state, list: inState(criteria, state) })).filter((g) => g.list.length > 0);
  const parts = groups.map(({ state, list }, index) => {
    const verb = PART_VERB[state][list.length === 1 ? 0 : 1];
    // "critérios" uma vez só, no primeiro grupo da frase.
    const count = index === 0 ? counted(list.length, ["critério", "critérios"]) : String(list.length);
    const names = state === "met" ? "" : `: ${namesOf(list)}`;
    return `${count} ${verb}${names}`;
  });
  const namesInside = groups.slice(0, -1).some((g) => g.state !== "met");
  return parts.join(namesInside ? "; " : " e ");
}

/** O que falta: a nota da pessoa primeiro (é o que ela resolve), depois o dado público, a estabilidade não lida entre eles. */
function missingSubject(criteria: readonly SealCriterion[]): { text: string; many: boolean } | null {
  const missing = inState(criteria, "missing");
  if (missing.length === 0) return null;
  const data = missing.filter((c) => !awaitsPerson(c));
  const noun = data.length === 1 ? "o dado de" : "os dados de";
  const parts = [data.length < missing.length ? "a sua nota de estabilidade" : "", data.length > 0 ? `${noun} ${namesOf(data)}` : ""].filter(Boolean);
  return { text: parts.join(" e "), many: parts.length > 1 || data.length > 1 };
}

function notApplicableText(criteria: readonly SealCriterion[]): string {
  const out = inState(criteria, "not_applicable");
  if (out.length === 0) return "";
  const names = joinNames(out.map((c, i) => (i === 0 ? CRITERION_NAME[c.criterion] : CRITERION_IN_TEXT[c.criterion])));
  return out.length === 1 ? `${names} não se aplica e fica fora da conta.` : `${names} não se aplicam e ficam fora da conta.`;
}

/** O que falta sem mudar o nível (dois que não atendem já decidem). */
function keptText(missing: { text: string; many: boolean } | null): string {
  if (!missing) return "";
  const [lead, changes] = missing.many ? ["Faltam", "mudam"] : ["Falta", "muda"];
  return `${lead} ${missing.text}, que não ${changes} o nível.`;
}

/** A frase embaixo do nível: quantos critérios em cada estado, quais, e o que falta. */
export function sealHeadline(seal: Pick<Seal, "level" | "reason" | "criteria">): string {
  const { level, criteria } = seal;
  if (level === "none") return noneText(seal.reason).sentence;
  const notApplicable = notApplicableText(criteria);
  const missing = missingSubject(criteria);
  const parts = partsText(criteria);
  const join = (...sentences: string[]) => sentences.filter(Boolean).join(" ");
  if (level === "all_met") return join(`Os ${inState(criteria, "met").length} critérios atendem.`, notApplicable);
  if (level === "incomplete" && missing) {
    const lead = `${missing.many ? "Faltam" : "Falta"} ${missing.text}.`;
    return join(lead, parts ? `Até aqui, ${parts}.` : "", notApplicable);
  }
  return join(parts ? `${parts}.` : "", keptText(missing), notApplicable);
}

/** Os estados de um selo, do inteiro ou do resumido da linha do Rastreador. */
export function statesOf(seal: Seal | SealBrief): Partial<Record<SealCriterionCode, SealState>> {
  if ("states" in seal) return seal.states;
  return Object.fromEntries(seal.criteria.map((c) => [c.criterion, c.state]));
}

/**
 * "falta a estabilidade", "falta dado" ou "falta a estabilidade e dado"; vazio
 * fora do incompleto. Serve à nota que só a pessoa dá e à que o Prumo ainda não
 * leu: a linha do Rastreador não diz qual das duas é.
 */
export function incompleteShort(seal: Seal | SealBrief): string {
  if (seal.level !== "incomplete") return "";
  const states = statesOf(seal);
  const stability = states.segment === "missing";
  const data = Object.entries(states).some(([criterion, state]) => criterion !== "segment" && state === "missing");
  if (stability && data) return "falta a estabilidade e dado";
  if (stability) return "falta a estabilidade";
  return data ? "falta dado" : "";
}

/** O que falta neste selo é a nota da pessoa? A que o Prumo ainda não leu não é tarefa dela. */
export function needsGrade(seal: Seal | undefined): boolean {
  return seal !== undefined && seal.level !== "none" && seal.criteria.some(awaitsPerson);
}

/* ---------- Cada critério ---------- */

export function segmentOf(seal: Seal): SealCriterion | undefined {
  return seal.criteria.find((c) => c.criterion === "segment");
}

/** Onde o ativo está: "Financeiro › Intermediários Financeiros › Bancos", ou o segmento do FII. */
export function segmentPath(criterion: SealCriterion): string[] {
  const steps = [criterion.sector, criterion.subsector, criterion.segment].filter((s): s is string => Boolean(s));
  const distinct = steps.filter((step, i) => step !== steps[i - 1]);
  if (distinct.length > 0) return distinct;
  // `"none"`: o FII cujo administrador não declara; sem chave, a empresa que a B3 não classifica.
  return [criterion.segment_key ? NO_SEGMENT : "Sem classificação na B3"];
}

export type Figure = { main: string; detail: string };

const YEAR = /^\d{4}$/;

/** Os fatos por exercício (o ano no rótulo), do mais velho ao mais novo. */
export function yearFacts(criterion: SealCriterion): Array<{ year: number; value: number | null; key: boolean }> {
  return criterion.facts
    .filter((fact) => YEAR.test(fact.label))
    .map((fact) => ({ year: Number(fact.label), value: factNumber(criterion, fact.label), key: fact.key }));
}

function profitFigure(criterion: SealCriterion): Figure | null {
  if (criterion.value === null) return null;
  const total = yearFacts(criterion).length || 10;
  return { main: `${criterion.value} de ${counted(total, ["ano", "anos"])} com lucro`, detail: listedText(criterion.listed_years) };
}

function debtFigure(criterion: SealCriterion): Figure | null {
  const years = yearFacts(criterion);
  const deciding = years.find((y) => y.key);
  const when = deciding ? ` (${deciding.year})` : "";
  if (criterion.note === "negative_ebitda") return { main: "EBITDA zero ou negativo", detail: `o exercício que decide${when}` };
  const main = valueText(criterion);
  if (main === null) return null;
  const span = years.length > 0 ? `o maior dos ${counted(years.length, ["exercício", "exercícios"])}${when}` : `o maior dos exercícios${when}`;
  return { main, detail: (criterion.value ?? 0) < 0 ? `caixa líquido, ${span}` : span };
}

/** Embaixo do tag along: de quando é o número declarado e quando foi conferido ou, sem ele, o nível e o tipo do papel. */
function tagAlongDetail(criterion: SealCriterion): string {
  if (!readsDeclared(criterion)) return governanceText(criterion);
  const year = reportYear(criterion);
  return year ? `${DECLARED_IN} e conferido em ${year}` : `${DECLARED_IN} e conferido depois`;
}

const VALUE_DETAIL: Partial<Record<SealCriterionCode, string>> = { vacancy: "da área sem inquilino", leverage: "do patrimônio líquido" };

/** O número grande de cada critério e o que ele mede; `null` quando o motivo entra no lugar. */
export function figureOf(criterion: SealCriterion): Figure | null {
  if (criterion.criterion === "segment") return criterion.grade ? { main: GRADE_TEXT[criterion.grade], detail: "" } : null;
  if (criterion.state === "missing" || criterion.state === "not_applicable") return null;
  if (criterion.criterion === "profit") return profitFigure(criterion);
  if (criterion.criterion === "debt") return debtFigure(criterion);
  const main = valueText(criterion);
  if (main === null) return null;
  if (criterion.criterion === "properties") return { main: `${main} ${criterion.value === 1 ? "imóvel" : "imóveis"}`, detail: "" };
  if (criterion.criterion === "tag_along") return { main, detail: tagAlongDetail(criterion) };
  return { main, detail: VALUE_DETAIL[criterion.criterion] ?? "" };
}

/** O múltiplo de cada exercício em texto; o que decide vai marcado (`key`). */
export function debtYears(criterion: SealCriterion): Array<{ year: number; text: string; key: boolean }> {
  const negative = criterion.note === "negative_ebitda";
  return yearFacts(criterion).map(({ year, value, key }) => {
    if (value !== null) return { year, text: formatMultiple(value), key };
    return { year, text: negative && key ? "EBITDA zero ou negativo" : "sem número", key };
  });
}

/* ---------- As leituras do tag along declarado ---------- */

/** Uma leitura: a fonte com o dia dela e a resposta. */
export type Reading = ReadingAnswer & { source: string };

const TIMES = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });

/** "3 vezes", "1,5 vez": quantas vezes o preço pago ao controlador. */
function timesText(percent: number): string {
  const times = Math.round(percent / 10) / 10;
  return `${TIMES.format(times)} ${times < 2 ? "vez" : "vezes"}`;
}

/**
 * O que o formulário traz. Só aparece quando diz algo que o número no alto não
 * disse: não há número, ou ele não é o que valeu (300% conta como 100%). Com o
 * formulário ainda não lido, nada: "sem percentual" falaria de um documento que
 * o Prumo não abriu.
 */
function declaredReading(criterion: SealCriterion): Reading | null {
  const fact = factOf(criterion, "declared");
  const declared = factNumber(criterion, "declared");
  const missing = criterion.state === "missing";
  const said = missing ? criterion.reason === "tag_along_not_read" && fact?.value === null : declared === criterion.value;
  if (fact === undefined || said) return null;
  if (fact.value === null) return { source: FORM_READING, ...NO_PERCENT };
  if (declared === null || declared < 0) return null;
  return { source: FORM_READING, word: limitText(declared, "percent"), rest: declaredRest(declared) };
}

function declaredRest(declared: number): string {
  if (declared === 0) return ": sem tag along para este papel";
  const paid = " do preço por ação pago ao controlador";
  return declared > 100 ? `${paid} (${timesText(declared)}). No selo, conta como 100%` : paid;
}

function reportReading(criterion: SealCriterion): Reading | null {
  const fact = factOf(criterion, "governance_report");
  if (fact === undefined) return null;
  const silent = fact.date ? REPORT_SILENT : REPORT_NONE;
  const answer = fact.value === null ? silent : REPORT_ANSWER[fact.value];
  return answer ? { source: datedSource(REPORT_READING, fact.date), ...answer } : null;
}

function indexReading(criterion: SealCriterion): Reading | null {
  const fact = factOf(criterion, "itag");
  const answer = INDEX_ANSWER[fact?.value ?? ""];
  if (!answer) return null;
  if (fact?.value !== "not_read") return { source: datedSource(INDEX_READING, fact?.date), ...answer };
  // A data é a da última lista lida, não a de hoje: vai na resposta.
  return fact.date ? { source: INDEX_READING, word: "Não lida agora", rest: `: a última leitura foi em ${isoDay(fact.date, true)}` } : { source: INDEX_READING, ...answer };
}

const datedSource = (source: string, date: string | undefined) => (date ? `${source} · ${isoDay(date, true)}` : source);

/** A lista que fica no lugar do desenho: o que cada fonte diz do número declarado. Valor que a tela não conhece não vira linha. */
export function tagAlongReadings(criterion: SealCriterion): { title: string; lines: Reading[] } | null {
  if (!readsDeclared(criterion)) return null;
  const form = declaredReading(criterion);
  const lines = [form, reportReading(criterion), indexReading(criterion)].filter((line): line is Reading => line !== null);
  if (lines.length === 0) return null;
  const others = form === null && criterion.state !== "missing";
  return { title: others ? "O que as outras fontes dizem" : "O que cada fonte diz", lines };
}

/** O resumo das barras do lucro para o leitor de tela: a conclusão e o que falta. */
export function profitSummary(criterion: SealCriterion): string {
  const years = yearFacts(criterion);
  const profits = years.filter((y) => y.value !== null && y.value > 0).length;
  const losses = years.filter((y) => y.value !== null && y.value <= 0).map((y) => String(y.year));
  const unknown = years.filter((y) => y.value === null).map((y) => String(y.year));
  const parts = [`Lucro em ${profits} de ${counted(years.length, ["exercício", "exercícios"])}`];
  if (losses.length > 0) parts.push(`sem lucro em ${joinNames(losses)}`);
  if (unknown.length > 0) parts.push(`sem número em ${joinNames(unknown)}`);
  return `${parts.join("; ")}.`;
}

/* ---------- A régua de faixas ---------- */

export type BandState = "met" | "caution" | "unmet";
export type Band = { state: BandState; from: number; to: number };
export type BandModel = {
  /** As faixas da esquerda para a direita, em % do eixo. */
  bands: Band[];
  /** Os limites escritos embaixo (um só quando são iguais), em % do eixo. */
  ticks: Array<{ at: number; text: string }>;
  /** A marca do valor: onde fica, e se passou da ponta (a seta diz que continua). */
  marker: { at: number; beyond: boolean };
};

/**
 * O eixo do zero até o dobro do limite maior, com a marca do valor. Quem vai
 * além encosta na ponta com uma seta; negativo (caixa líquido) fica no zero: o
 * número de verdade está escrito acima da régua.
 */
export function bandModel(criterion: SealCriterion): BandModel | null {
  const { limits, value, unit } = criterion;
  if (!limits || value === null) return null;
  const less = limits.met <= limits.caution && criterion.criterion !== "properties";
  const low = Math.min(limits.met, limits.caution);
  const high = Math.max(limits.met, limits.caution);
  const top = high > 0 ? high * 2 : Math.max(value, 1);
  const at = (n: number) => Math.min(Math.max((n / top) * 100, 0), 100);
  const states: BandState[] = less ? ["met", "caution", "unmet"] : ["unmet", "caution", "met"];
  const edges = [0, at(low), at(high), 100];
  const bands = states.map((state, i) => ({ state, from: edges[i] ?? 0, to: edges[i + 1] ?? 100 })).filter((band) => band.to > band.from);
  const ticks = low === high ? [{ at: at(low), text: limitText(low, unit) }] : [low, high].map((n) => ({ at: at(n), text: limitText(n, unit) }));
  return { bands, ticks, marker: { at: at(value), beyond: value > top } };
}

/** A régua inteira numa frase ("2,40×: na faixa de atenção, de 2× a 3×"). */
export function bandSummary(criterion: SealCriterion): string {
  const { limits, unit, state } = criterion;
  const value = valueText(criterion);
  if (!limits || value === null) return "";
  const met = limitText(limits.met, unit);
  const caution = limitText(limits.caution, unit);
  const less = criterion.criterion !== "properties";
  const [from, to] = less ? [met, caution] : [caution, met];
  if (state === "met") return `${value}: na faixa que atende, ${less ? "até" : "a partir de"} ${met}.`;
  if (state === "caution") return `${value}: na faixa de atenção, de ${from} a ${to}.`;
  return `${value}: na faixa que não atende, ${less ? "acima" : "abaixo"} de ${caution}.`;
}

/* ---------- Comparar ---------- */

export type CompareCell = { state: SealState; label: string; detail: string };

/** A célula de Comparar: o estado e, embaixo, o número ou o motivo curto. */
export function compareCell(seal: Seal, criterion: SealCriterionCode): CompareCell | null {
  const found = seal.criteria.find((c) => c.criterion === criterion);
  if (!found) return null;
  return { state: found.state, label: stateText(found), detail: compareDetail(found) };
}

function compareDetail(criterion: SealCriterion): string {
  if (criterion.criterion === "segment") return stabilityDetail(criterion);
  if (criterion.state === "missing" || criterion.state === "not_applicable") return REASON_SHORT[criterion.reason ?? ""] ?? "";
  if (criterion.criterion === "profit") return `${criterion.value ?? 0} de ${yearFacts(criterion).length || 10}`;
  const main = figureOf(criterion)?.main ?? "";
  // O número declarado nunca aparece sem a data, em tela nenhuma.
  return main && readsDeclared(criterion) ? `${main}, ${DECLARED_IN}` : main;
}

/**
 * "Estável, calculada", "Instável, sua" ou, com as duas em desacordo, "Instável,
 * sua (calculada: Estável)". A que só a pessoa dá não tem motivo: o estado já diz.
 */
function stabilityDetail(criterion: SealCriterion): string {
  const { grade, calculated, source } = criterion;
  if (!grade) return awaitsPerson(criterion) ? "" : (REASON_SHORT[criterion.reason ?? ""] ?? "");
  if (source === "calculated") return `${GRADE_TEXT[grade]}, calculada`;
  const other = calculated && calculated.grade !== grade ? ` (calculada: ${GRADE_TEXT[calculated.grade]})` : "";
  return `${GRADE_TEXT[grade]}, sua${other}`;
}

/** O limite no nome da linha de Comparar: a mesma frase da seção, em minúscula. */
export function compareLimit(seals: readonly Seal[], criterion: SealCriterionCode): string {
  const line = seals.flatMap((seal) => seal.criteria).find((c) => c.criterion === criterion && (c.limits !== null || c.criterion === "segment"));
  const text = line ? limitLine(line) : "";
  return text.charAt(0).toLocaleLowerCase("pt-BR") + text.slice(1);
}

/* ---------- Anúncios ---------- */

/** De onde é a nota para a qual o ativo voltou, quando a pessoa tirou a dela: "à nota calculada, Estável". */
function backTo({ grade, source, grade_scope: scope }: SealCriterion): string {
  if (!grade) return "";
  if (source === "calculated") return `à nota calculada, ${GRADE_TEXT[grade]}`;
  if (scope === "sector") return `à nota do setor, ${GRADE_TEXT[grade]}`;
  return scope === "asset" ? "" : `à nota do segmento, ${GRADE_TEXT[grade]}`;
}

/**
 * O que o leitor de tela ouve depois de gravar na seção de um ativo: o nível de
 * agora e, quando a pessoa tirou a nota, para qual ela voltou.
 */
export function savedAnnouncement(symbol: string, seal: Seal | undefined, { undone = false, cleared = false } = {}): string {
  const lead = undone ? "Desfeito." : "Gravado.";
  if (seal?.symbol !== symbol) return lead;
  const level = levelText(seal.level, seal.reason);
  const segment = segmentOf(seal);
  const back = cleared && !undone && segment ? backTo(segment) : "";
  return back ? `${lead} ${symbol} voltou ${back}. O selo agora: ${level}.` : `${lead} O selo de ${symbol} agora: ${level}.`;
}

/** O motivo do critério, quando ele ocupa o lugar do número. O da estabilidade tem coluna própria na seção. */
export function reasonLine(criterion: SealCriterion, money: Money): string {
  if (criterion.criterion === "segment") return "";
  return criterion.state === "missing" || criterion.state === "not_applicable" ? reasonText(criterion, money) : "";
}
