import type { Universe } from "../../api/marketTypes";
import type {
  Seal,
  SealCoverage,
  SealCriterion,
  SealFundSegment,
  SealGrade,
  SealGradeChange,
  SealGradeEntry,
  SealKind,
  SealScope,
  SealSector,
  SealSettings,
} from "../../api/sealTypes";
import { joinNames } from "../../lib/format";
import { segmentOf } from "./sealStory";
import { counted, GRADE_TEXT, gradeWord, NO_SEGMENT } from "./sealText";

/*
 * As notas de segmento da pessoa: qual vale para cada ativo, de onde ela vem e
 * quantas faltam. A regra é a do servidor (vale a mais específica: ativo,
 * segmento, setor); aqui ela serve para a tela responder no toque, antes de o
 * servidor responder.
 */

export type GradeIndex = ReadonlyMap<string, SealGrade>;

const indexKey = (scope: SealScope, key: string) => `${scope}:${key}`;

export function gradeIndex(grades: readonly SealGradeEntry[]): GradeIndex {
  return new Map(grades.map((g) => [indexKey(g.scope, g.key), g.grade]));
}

export function gradeAt(index: GradeIndex, scope: SealScope, key: string): SealGrade | null {
  return index.get(indexKey(scope, key)) ?? null;
}

/**
 * O servidor conta papéis: a ON e a PN da mesma empresa valem dois. Daí "ações",
 * a palavra do Rastreador para os mesmos, e não "empresas".
 */
const SHARE_FORMS: [string, string] = ["ação", "ações"];
const FUND_FORMS: [string, string] = ["FII", "FIIs"];

/* ---------- Os escopos de um ativo ---------- */

export type ScopeOption = { scope: SealScope; key: string; label: string };

/** Onde a nota deste ativo pode valer, do mais amplo ao mais específico. */
export function scopesOf(symbol: string, criterion: SealCriterion, kind: SealKind | null): ScopeOption[] {
  const only: ScopeOption = { scope: "asset", key: symbol, label: `Só ${symbol}` };
  if (kind === "fund") {
    return criterion.segment_key ? [{ scope: "fund_segment", key: criterion.segment_key, label: "Segmento" }, only] : [only];
  }
  const options: ScopeOption[] = [];
  if (criterion.sector) options.push({ scope: "sector", key: criterion.sector, label: "Setor" });
  if (criterion.segment_key) options.push({ scope: "segment", key: criterion.segment_key, label: "Segmento" });
  return [...options, only];
}

export type ScopeGrade = { scope: SealScope; key: string; grade: SealGrade };

/** A nota que vale para o ativo agora: a do escopo mais específico que tem nota. */
export function effectiveGrade(options: readonly ScopeOption[], index: GradeIndex): ScopeGrade | null {
  for (const { scope, key } of [...options].reverse()) {
    const grade = gradeAt(index, scope, key);
    if (grade) return { scope, key, grade };
  }
  return null;
}

/** A nota que um escopo herda: a do mais específico entre os mais amplos que ele. */
export function inheritedGrade(options: readonly ScopeOption[], scope: SealScope, index: GradeIndex): ScopeGrade | null {
  const at = options.findIndex((o) => o.scope === scope);
  return effectiveGrade(options.slice(0, Math.max(at, 0)), index);
}

/** A nota de um escopo mais específico, que vence a deste; `null` quando nenhuma vence. */
export function winningOver(options: readonly ScopeOption[], scope: SealScope, index: GradeIndex): ScopeGrade | null {
  const at = options.findIndex((o) => o.scope === scope);
  return effectiveGrade(options.slice(at + 1), index);
}

const SCOPE_WORD: Record<SealScope, string> = { sector: "setor", segment: "segmento", fund_segment: "segmento", asset: "ativo" };

/** "Igual ao setor: Estável". */
export function inheritedText(from: ScopeGrade): string {
  return `Igual ao ${SCOPE_WORD[from.scope]}: ${GRADE_TEXT[from.grade]}`;
}

/** O nome à vista de um escopo: a última parte da chave do segmento, "Sem segmento declarado" no `none`. */
export function scopeName(scope: SealScope, key: string): string {
  if (scope === "segment") return key.split("|").at(-1) ?? key;
  return scope === "fund_segment" && key === "none" ? NO_SEGMENT : key;
}

/** "Sua nota, pelo setor Financeiro" · "Sua nota, só para AAAA4". */
export function gradeOriginText({ scope, key }: ScopeGrade): string {
  if (scope === "asset") return `Sua nota, só para ${key}`;
  if (scope === "fund_segment" && key === "none") return "Sua nota, para os FIIs sem segmento declarado";
  return `Sua nota, pelo ${SCOPE_WORD[scope]} ${scopeName(scope, key)}`;
}

/** A frase de quando uma nota mais específica vence: "Vale agora: Instável, a nota só de AAAA4." */
export function winnerText({ scope, key, grade }: ScopeGrade): string {
  const whose = scope === "asset" ? `a nota só de ${key}` : `a nota do ${SCOPE_WORD[scope]} ${scopeName(scope, key)}`;
  return `Vale agora: ${GRADE_TEXT[grade]}, ${whose}.`;
}

/** Os FIIs em que o administrador não diz o segmento: "os 12 FIIs", "o FII" ou, sem a contagem, "os FIIs". */
function undeclaredFunds(count: number | null): string {
  if (count === null) return "os FIIs";
  return count === 1 ? "o FII" : `os ${count} FIIs`;
}

/** Quantos papéis a nota alcança: a consequência, dita antes do toque. */
export function scopeReach(settings: SealSettings, { scope, key }: Pick<ScopeOption, "scope" | "key">): string {
  if (scope === "asset") return `Vale só para ${key}.`;
  const count = countOf(settings, scope, key);
  if (scope === "fund_segment" && key === "none") return `${NO_SEGMENT}: vale para ${undeclaredFunds(count)} nesse caso.`;
  if (scope === "fund_segment") {
    const funds = count === null ? "os FIIs" : counted(count, FUND_FORMS);
    return `${key}: vale para ${funds} do segmento.`;
  }
  const shares = count === null ? "as ações" : counted(count, SHARE_FORMS);
  return `${scopeName(scope, key)}: vale para ${shares} do ${SCOPE_WORD[scope]}.`;
}

function countOf({ catalog }: SealSettings, scope: SealScope, key: string): number | null {
  if (scope === "sector") return catalog.sectors.find((s) => s.name === key)?.count ?? null;
  if (scope === "segment") return catalog.sectors.flatMap((s) => s.segments).find((s) => s.key === key)?.count ?? null;
  return catalog.fund_segments.find((s) => s.key === key)?.count ?? null;
}

/* ---------- Os ativos da pessoa ---------- */

/** Um ativo da carteira ou dos seguidos que pode ter selo, com o critério de segmento dele. */
export type OwnAsset = { symbol: string; kind: SealKind; criterion: SealCriterion };

/** Os ativos da pessoa que podem ter selo (o `none` fica fora), na ordem dos códigos. */
export function ownAssets(seals: Readonly<Record<string, Seal>>): OwnAsset[] {
  const own: OwnAsset[] = [];
  for (const [symbol, seal] of Object.entries(seals)) {
    const criterion = segmentOf(seal);
    if (seal.level === "none" || !criterion || !seal.kind) continue;
    own.push({ symbol, kind: seal.kind, criterion });
  }
  return own.sort((a, b) => a.symbol.localeCompare(b.symbol));
}

export type SegmentTask = {
  /** Quantos ativos da pessoa podem ter selo, e quantos já têm nota de segmento. */
  assets: number;
  graded: number;
  /** O que falta, pelo nome: setores de empresa, segmentos de FII (`none`: o que não declara) e ações que a B3 não classifica. */
  sectors: string[];
  fundSegments: string[];
  unclassified: string[];
};

/**
 * Que notas de segmento faltam para os ativos da pessoa. Uma por setor
 * (empresa) e uma por segmento (FII) com ativo sem nota; ação sem classificação
 * conta como uma nota, só dela.
 */
export function segmentTask(assets: readonly OwnAsset[], hasGrade: (asset: OwnAsset) => boolean): SegmentTask {
  const sectors = new Set<string>();
  const fundSegments = new Set<string>();
  const unclassified: string[] = [];
  let graded = 0;
  for (const asset of assets) {
    if (hasGrade(asset)) graded += 1;
    else if (asset.kind === "fund") fundSegments.add(asset.criterion.segment_key ?? "none");
    else if (asset.criterion.sector) sectors.add(asset.criterion.sector);
    else unclassified.push(asset.symbol);
  }
  return { assets: assets.length, graded, sectors: [...sectors], fundSegments: [...fundSegments], unclassified };
}

/** A tarefa pelas notas à mão na tela (responde no toque). */
export function taskFromGrades(assets: readonly OwnAsset[], index: GradeIndex): SegmentTask {
  return segmentTask(assets, (a) => effectiveGrade(scopesOf(a.symbol, a.criterion, a.kind), index) !== null);
}

/** A tarefa pelo que o selo diz (a Carteira, que não lê as notas). */
export function taskFromSeals(seals: Readonly<Record<string, Seal>>): SegmentTask {
  return segmentTask(ownAssets(seals), (a) => a.criterion.state !== "missing");
}

export const gradesLeft = (task: SegmentTask) => task.sectors.length + task.fundSegments.length + task.unclassified.length;

/* ---------- As frases do que falta ---------- */

const yourAssets = (count: number) => (count === 1 ? "seu ativo" : `seus ${count} ativos`);

/** O título dos Ajustes: o tamanho do que falta, e só a frase quando nada falta. */
export function taskTitle(task: SegmentTask): string {
  if (task.assets === 0) return "Dê a nota de cada setor e de cada segmento";
  const whose = yourAssets(task.assets);
  const left = gradesLeft(task);
  if (left === 0) return task.assets === 1 ? "O seu ativo tem nota de segmento" : `Os ${whose} têm nota de segmento`;
  const missing = left === 1 ? "Falta 1 nota de segmento" : `Faltam ${left} notas de segmento`;
  return `${missing} para ${task.assets === 1 ? "o" : "os"} ${whose}`;
}

/** "4 setores de empresa e 3 segmentos de FII" (o que tem zero não aparece). */
export function leftText(task: SegmentTask, sectorForms: [string, string] = ["setor de empresa", "setores de empresa"]): string {
  const groups: Array<[string[], [string, string]]> = [
    [task.sectors, sectorForms],
    [task.fundSegments, ["segmento de FII", "segmentos de FII"]],
    [task.unclassified, ["ação sem classificação na B3", "ações sem classificação na B3"]],
  ];
  return joinNames(groups.filter(([names]) => names.length > 0).map(([names, forms]) => counted(names.length, forms)));
}

/** A única nota que falta, pelo nome: "a do setor Financeiro". */
function onlyLeft({ sectors: [sector], fundSegments: [fund], unclassified: [symbol] }: SegmentTask): string {
  if (sector) return `a do setor ${sector}`;
  if (fund === "none") return "a dos FIIs sem segmento declarado";
  return fund ? `a de ${fund}, nos FIIs` : `a de ${symbol}, que a B3 não classifica`;
}

/**
 * O aviso da Carteira: quantas notas de segmento faltam e onde; com uma só, qual
 * é. Diz "na sua carteira" porque não conta os seguidos, que os Ajustes somam. Não
 * promete o selo completo: com todas dadas ainda pode faltar dado público.
 */
export function noticeText(task: SegmentTask): string {
  const left = gradesLeft(task);
  if (left === 1) return `Selo Prumo: falta 1 nota de segmento na sua carteira, ${onlyLeft(task)}.`;
  return `Selo Prumo: faltam ${left} notas de segmento na sua carteira, em ${leftText(task, ["setor", "setores"])}.`;
}

export function taskSubtitle(task: SegmentTask, catalogSize: number): string {
  if (task.assets === 0) return `${catalogSize} notas cobrem a B3 inteira. Dê quantas quiser: sem a nota, o selo fica incompleto.`;
  if (gradesLeft(task) === 0) return "O que falta abaixo é de empresas e FIIs que você não tem nem segue.";
  return `${leftText(task)}, da sua carteira e dos seguidos. Sem a nota, o selo fica incompleto.`;
}

export function coverageText({ coverage }: SealSettings): string {
  const { companies, companies_graded: companiesGraded, funds, funds_graded: fundsGraded } = coverage;
  return `Na B3 inteira: ${companiesGraded} de ${companies} ações e ${fundsGraded} de ${funds} FIIs com nota.`;
}

export type CountsHint = { text: string; /** Leva ao caminho para as notas? */ toGrades: boolean };

/**
 * A linha embaixo das fichas do Rastreador: o que as contagens contam e, enquanto
 * faltar nota, por que tanto papel está Incompleto. Sem a cobertura (as notas
 * ainda não chegaram), só o que se conta.
 */
export function countsHint(universe: Universe, coverage: SealCoverage | undefined): CountsHint {
  const funds = universe === "funds";
  const text = `Quantos papéis em ${funds ? "todos os FIIs" : "todas as ações"}, antes dos outros filtros.`;
  if (!coverage) return { text, toGrades: false };
  const [total, graded] = funds ? [coverage.funds, coverage.funds_graded] : [coverage.companies, coverage.companies_graded];
  const left = total - graded;
  if (left <= 0) return { text, toGrades: false };
  if (graded === 0) return { text: "Sem a sua nota de segmento, o selo só chega a Incompleto ou a Não atende.", toGrades: true };
  const [are, reach] = left === 1 ? ["está", "chega"] : ["estão", "chegam"];
  return { text: `${text} Dos ${total} que podem ter selo, ${left} ${are} sem a sua nota de segmento e só ${reach} a Incompleto ou a Não atende.`, toGrades: true };
}

/* ---------- As linhas de nota ---------- */

export type GradeRow = {
  /** A chave da linha na tela (e onde a gravação dela aparece). */
  id: string;
  scope: SealScope;
  key: string;
  name: string;
  /** Os papéis que a nota alcança na B3. */
  count: number;
  /** Os ativos da pessoa nesta linha. */
  own: string[];
  examples: string[];
  segments: GradeRow[];
  /** O subsetor, na linha do segmento de empresa. */
  subsector: string;
};

export const rowId = (scope: SealScope, key: string) => `${scope}:${key}`;

const ownIn = (assets: readonly OwnAsset[], test: (a: OwnAsset) => boolean) => assets.filter(test).map((a) => a.symbol);

/** As linhas das empresas: um setor por linha, com os segmentos dele dentro. */
export function sectorRows(sectors: readonly SealSector[], assets: readonly OwnAsset[]): GradeRow[] {
  return sectors.map((sector) => ({
    id: rowId("sector", sector.name),
    scope: "sector",
    key: sector.name,
    name: sector.name,
    count: sector.count,
    own: ownIn(assets, (a) => a.criterion.sector === sector.name),
    examples: [],
    subsector: "",
    segments: sector.segments.map((segment) => ({
      id: rowId("segment", segment.key),
      scope: "segment",
      key: segment.key,
      name: segment.name,
      count: segment.count,
      own: ownIn(assets, (a) => a.criterion.segment_key === segment.key && a.kind === "company"),
      examples: segment.examples ?? [],
      subsector: segment.subsector,
      segments: [],
    })),
  }));
}

/** As linhas dos FIIs; "Sem segmento declarado" é a última do grupo dela. */
export function fundRows(segments: readonly SealFundSegment[], assets: readonly OwnAsset[]): GradeRow[] {
  const rows = segments.map<GradeRow>((segment) => ({
    id: rowId("fund_segment", segment.key),
    scope: "fund_segment",
    key: segment.key,
    name: segment.name ?? NO_SEGMENT,
    count: segment.count,
    own: ownIn(assets, (a) => a.kind === "fund" && a.criterion.segment_key === segment.key),
    examples: segment.examples ?? [],
    subsector: "",
    segments: [],
  }));
  return [...rows.filter((r) => r.key !== "none"), ...rows.filter((r) => r.key === "none")];
}

/** Os da pessoa primeiro; a ordem de dentro é a do catálogo. */
export function splitRows(rows: readonly GradeRow[]): { mine: GradeRow[]; others: GradeRow[] } {
  return { mine: rows.filter((r) => r.own.length > 0), others: rows.filter((r) => r.own.length === 0) };
}

/**
 * As linhas em que falta a nota: as mesmas que o título conta (a ação sem
 * classificação não tem linha de setor; a dela é a de "só para um ativo").
 */
export function missingRows(task: SegmentTask): ReadonlySet<string> {
  return new Set([...task.sectors.map((key) => rowId("sector", key)), ...task.fundSegments.map((key) => rowId("fund_segment", key))]);
}

const SHOWN = 4;

/** "63 ações · seus: AAAA4 (nota própria), BBBB3", "20 ações, como AAAA3 e BBBB4" ou só a contagem. */
export function rowDetail(row: GradeRow, index: GradeIndex): string {
  const forms = row.scope === "fund_segment" ? FUND_FORMS : SHARE_FORMS;
  if (row.key === "none") {
    const lead = `${counted(row.count, forms)} em que o administrador não diz o segmento. A nota vale para todos eles.`;
    return row.own.length > 0 ? `${lead} S${ownText(row.own, index).slice(1)}.` : lead;
  }
  const count = [row.subsector, counted(row.count, forms)].filter(Boolean).join(" · ");
  if (row.own.length > 0) return `${count} · ${ownText(row.own, index)}`;
  return row.examples.length > 0 ? `${count}, como ${joinNames(row.examples.slice(0, 2))}` : count;
}

/** Os ativos da pessoa na linha; quem tem nota só dele sai marcado, porque a da linha não vale para ele. */
function ownText(own: readonly string[], index: GradeIndex): string {
  const names = own.slice(0, SHOWN).map((symbol) => (gradeAt(index, "asset", symbol) ? `${symbol} (nota própria)` : symbol));
  const more = own.length - SHOWN;
  const rest = more > 0 ? ` e mais ${more}` : "";
  return `seus: ${names.join(", ")}${rest}`;
}

/** Quantos segmentos do setor têm nota própria: com o setor sem nota, também de quantos. */
export function exceptionsText(row: GradeRow, index: GradeIndex): string {
  const own = row.segments.filter((s) => gradeAt(index, "segment", s.key) !== null).length;
  if (own === 0) return "";
  const forms: [string, string] = ["segmento com nota própria", "segmentos com nota própria"];
  return gradeAt(index, "sector", row.key) ? counted(own, forms) : `${own} de ${counted(row.segments.length, forms)}`;
}

/* ---------- A mudança ---------- */

export type GradeStep = { patch: SealGradeChange; undo: SealGradeChange; before: string };

/** Uma nota nova (ou `null`, que a tira) e o que o Desfazer devolve. */
export function gradeStep(index: GradeIndex, scope: SealScope, key: string, grade: SealGrade | null): GradeStep {
  const before = gradeAt(index, scope, key);
  return { patch: { scope, key, grade }, undo: { scope, key, grade: before }, before: gradeWord(before) };
}
