import type { Universe } from "../../api/marketTypes";
import type {
  Seal,
  SealCalculated,
  SealCoverage,
  SealCriterion,
  SealFundSegment,
  SealGrade,
  SealGradeChange,
  SealGradeEntry,
  SealKind,
  SealScope,
  SealSector,
  SealSegmentStability,
  SealSettings,
} from "../../api/sealTypes";
import { joinNames, plural } from "../../lib/format";
import { SEAL_ASSETS_HREF, SEAL_COMPARE_HREF, SEAL_FUNDS_HREF, SEAL_GRADES_HREF } from "./sealLinks";
import { segmentOf } from "./sealStory";
import { awaitsPerson, counted, GRADE_TEXT, gradeWord, NO_SEGMENT } from "./sealText";
import { gradeCounts } from "./stabilityStory";

/*
 * As notas de estabilidade: qual vale para cada ativo, de onde ela vem e
 * quantas faltam. A regra é a do servidor: das notas da pessoa, vale a mais
 * específica (ativo, segmento, setor); sem nenhuma, a calculada. Aqui ela serve
 * para a tela responder no toque, antes de o servidor responder.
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

/** Uma nota da pessoa e onde ela foi dada. */
export type ScopeGrade = { scope: SealScope; key: string; grade: SealGrade };

/** A nota do Prumo: não é um escopo (não se dá nem se tira), é o que vale quando a pessoa não deu nenhuma. */
export type CalculatedGrade = { scope: "calculated"; grade: SealGrade };

/** A nota que vale, com a origem dela. */
export type ValidGrade = ScopeGrade | CalculatedGrade;

/** A nota da pessoa que vale para o ativo: a do escopo mais específico que tem uma. */
export function personGrade(options: readonly ScopeOption[], index: GradeIndex): ScopeGrade | null {
  for (const { scope, key } of [...options].reverse()) {
    const grade = gradeAt(index, scope, key);
    if (grade) return { scope, key, grade };
  }
  return null;
}

/** A nota que vale para o ativo agora: a da pessoa ou, sem nenhuma, a calculada. */
export function effectiveGrade(options: readonly ScopeOption[], index: GradeIndex, calculated: SealCalculated | null | undefined): ValidGrade | null {
  return personGrade(options, index) ?? (calculated ? { scope: "calculated", grade: calculated.grade } : null);
}

/**
 * A calculada de um escopo: a da empresa em "só este ativo", a do segmento em
 * "segmento". O setor não tem uma só: as dos segmentos dele são várias.
 */
export function calculatedAt(scope: SealScope, calculated: SealCalculated | null | undefined): CalculatedGrade | null {
  if (!calculated) return null;
  if (scope === "asset") return { scope: "calculated", grade: calculated.grade };
  return scope === "segment" ? { scope: "calculated", grade: calculated.segment_grade } : null;
}

/** A nota que um escopo tem sem a própria: a da pessoa mais específica entre os mais amplos ou, sem nenhuma, a calculada. */
export function inheritedGrade(
  options: readonly ScopeOption[],
  scope: SealScope,
  index: GradeIndex,
  calculated: SealCalculated | null | undefined,
): ValidGrade | null {
  const at = options.findIndex((o) => o.scope === scope);
  return personGrade(options.slice(0, Math.max(at, 0)), index) ?? calculatedAt(scope, calculated);
}

/** A nota de um escopo mais específico, que vence a deste; `null` quando nenhuma vence. */
export function winningOver(options: readonly ScopeOption[], scope: SealScope, index: GradeIndex): ScopeGrade | null {
  const at = options.findIndex((o) => o.scope === scope);
  return personGrade(options.slice(at + 1), index);
}

const SCOPE_WORD: Record<SealScope, string> = { sector: "setor", segment: "segmento", fund_segment: "segmento", asset: "ativo" };

/** O que a pílula tracejada é, no escopo em que ela aparece: "Calculada para FORT3: Estável", "Igual ao setor: Intermediário". */
export function inheritedText(from: ValidGrade, at: Pick<ScopeOption, "scope" | "key">): string {
  if (from.scope !== "calculated") return `Igual ao ${SCOPE_WORD[from.scope]}: ${GRADE_TEXT[from.grade]}`;
  return `Calculada para ${at.scope === "asset" ? at.key : "o segmento"}: ${GRADE_TEXT[from.grade]}`;
}

/** O que valia num escopo antes de ele ter nota própria, como a linha de "Gravado" o escreve depois de "antes:". */
export function beforeText(from: ValidGrade | null, scope: SealScope, calculated: boolean): string {
  if (from && from.scope !== "calculated") return `${GRADE_TEXT[from.grade]}, a do ${SCOPE_WORD[from.scope]}`;
  if (from && scope === "asset") return "calculada";
  // O segmento e o setor cobrem várias empresas: a calculada de cada uma pode ser outra.
  return calculated ? "calculadas" : gradeWord(null);
}

/**
 * O botão que tira a nota da pessoa diz para onde ela volta, pela ordem ativo ›
 * segmento › setor › calculada: prometer a calculada com uma nota de setor no
 * caminho seria mentira.
 */
export function backText(from: ValidGrade | null, scope: SealScope, calculated: boolean): string {
  if (from && from.scope !== "calculated") return `Voltar à do ${SCOPE_WORD[from.scope]} (${GRADE_TEXT[from.grade]})`;
  if (from && scope === "asset") return `Voltar à calculada (${GRADE_TEXT[from.grade]})`;
  return calculated ? "Voltar às calculadas" : "Tirar a nota";
}

/** O nome à vista de um escopo: a última parte da chave do segmento, "Sem segmento declarado" no `none`. */
export function scopeName(scope: SealScope, key: string): string {
  if (scope === "segment") return key.split("|").at(-1) ?? key;
  return scope === "fund_segment" && key === "none" ? NO_SEGMENT : key;
}

/** "Calculada pelo Prumo" · "Sua nota, pelo setor Financeiro" · "Sua nota, só para AAAA4". */
export function gradeOriginText(valid: ValidGrade): string {
  if (valid.scope === "calculated") return "Calculada pelo Prumo";
  const { scope, key } = valid;
  if (scope === "asset") return `Sua nota, só para ${key}`;
  if (scope === "fund_segment" && key === "none") return "Sua nota, para os FIIs sem segmento declarado";
  return `Sua nota, pelo ${SCOPE_WORD[scope]} ${scopeName(scope, key)}`;
}

/** Ao lado da origem, com a nota da pessoa valendo: o que a calculada diz. */
export function besideCalculatedText(valid: ValidGrade, calculated: SealCalculated | null | undefined): string {
  if (!calculated || valid.scope === "calculated") return "";
  return valid.grade === calculated.grade ? `A calculada também é ${GRADE_TEXT[valid.grade]}.` : `A calculada é ${GRADE_TEXT[calculated.grade]}.`;
}

/**
 * A nota e a origem na linha de uma tabela: "Estável, calculada", "Instável,
 * sua", "Instável, sua, pelo setor". `at` é o escopo da linha: a nota dada nele
 * mesmo não repete onde foi dada.
 */
export const gradeWithOrigin = (valid: ValidGrade, at: SealScope) => `${GRADE_TEXT[valid.grade]}, ${originWord(valid, at)}`;

/** Só a origem: "calculada", "sua" ou "sua, pelo setor". */
export function originWord(valid: ValidGrade, at: SealScope): string {
  if (valid.scope === "calculated") return "calculada";
  return valid.scope === at ? "sua" : `sua, pelo ${SCOPE_WORD[valid.scope]}`;
}

/** O que continua valendo quando a gravação falha: "Continua valendo a calculada (Estável)." */
export function stillText(valid: ValidGrade | null): string {
  if (!valid) return "";
  return valid.scope === "calculated" ? `Continua valendo a calculada (${GRADE_TEXT[valid.grade]}).` : `Continua valendo a sua nota, ${GRADE_TEXT[valid.grade]}.`;
}

/** O mesmo na linha de um setor ou de um segmento, que cobre várias empresas. */
export function keptText(own: SealGrade | null, from: ValidGrade | null, calculated: boolean): string {
  if (own) return `Continua valendo a sua nota, ${GRADE_TEXT[own]}.`;
  if (from) return stillText(from);
  return calculated ? "Continuam valendo as calculadas." : "";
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

/** A conta existe? Sem os balanços de todos os anos, nenhuma ação tem a calculada. */
export const hasCalculated = ({ catalog }: SealSettings) => catalog.market_loss_percent !== null;

/** Quantos papéis a nota alcança e o que ela põe de lado: a consequência, dita antes do toque. */
export function scopeReach(settings: SealSettings, at: Pick<ScopeOption, "scope" | "key">, calculated: boolean): string {
  return reachText(at, countOf(settings, at.scope, at.key), calculated);
}

/** A mesma frase para quem já tem a contagem à mão (a comparação dos segmentos). */
export function reachText({ scope, key }: Pick<ScopeOption, "scope" | "key">, count: number | null, calculated: boolean): string {
  if (scope === "asset") return calculated ? `Vale só para ${key}, no lugar da calculada.` : `Vale só para ${key}.`;
  if (scope === "fund_segment" && key === "none") return `${NO_SEGMENT}: vale para ${undeclaredFunds(count)} nesse caso.`;
  if (scope === "fund_segment") {
    const funds = count === null ? "os FIIs" : counted(count, FUND_FORMS);
    return `${key}: vale para ${funds} do segmento.`;
  }
  const shares = count === null ? "as ações" : counted(count, SHARE_FORMS);
  const reach = `${scopeName(scope, key)}: vale para ${shares} do ${SCOPE_WORD[scope]}`;
  if (!calculated) return `${reach}.`;
  return count === 1 ? `${reach}, no lugar da calculada.` : `${reach}, no lugar das calculadas. O histórico de cada empresa deixa de contar.`;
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

/**
 * De quem é a nota de um ativo: da pessoa, do Prumo, de ninguém ainda
 * (`missing`: só a pessoa pode dar) ou a caminho (`waiting`: os balanços ainda
 * não chegaram, e não há o que pedir à pessoa).
 */
export type GradeOwner = "person" | "calculated" | "waiting" | "missing";

export type SegmentTask = {
  /** Quantos ativos da pessoa podem ter selo, e de quem é a nota de cada um. */
  assets: number;
  owners: Record<GradeOwner, number>;
  /** As notas que só a pessoa pode dar, pelo nome: segmentos de FII (`none`: o que não declara) e ações que a B3 não classifica. */
  fundSegments: string[];
  unclassified: string[];
};

/**
 * Que notas de estabilidade faltam para os ativos da pessoa: uma por segmento
 * de FII e uma por ação que a B3 não classifica. As outras ações têm a
 * calculada, ou vão ter: nenhuma delas é tarefa.
 */
export function segmentTask(assets: readonly OwnAsset[], ownerOf: (asset: OwnAsset) => GradeOwner): SegmentTask {
  const fundSegments = new Set<string>();
  const unclassified: string[] = [];
  const owners: Record<GradeOwner, number> = { person: 0, calculated: 0, waiting: 0, missing: 0 };
  for (const asset of assets) {
    const owner = ownerOf(asset);
    owners[owner] += 1;
    if (owner !== "missing") continue;
    if (asset.kind === "fund") fundSegments.add(asset.criterion.segment_key ?? "none");
    else unclassified.push(asset.symbol);
  }
  return { assets: assets.length, owners, fundSegments: [...fundSegments], unclassified };
}

/** Por que um ativo não tem nota calculada: é FII, a B3 não o classifica, ou os balanços ainda não chegaram. */
export type NoGrade = "fund" | "unclassified" | "waiting";

/** `null` quando ele tem a calculada. */
export function noGradeReason(kind: SealKind | null, criterion: SealCriterion): NoGrade | null {
  if (criterion.calculated) return null;
  if (kind === "fund") return "fund";
  return criterion.sector ? "waiting" : "unclassified";
}

/** De quem é a nota, pelas notas à mão na tela (responde no toque). */
export function ownerFromGrades({ symbol, kind, criterion }: OwnAsset, index: GradeIndex): GradeOwner {
  const valid = effectiveGrade(scopesOf(symbol, criterion, kind), index, criterion.calculated);
  if (valid) return valid.scope === "calculated" ? "calculated" : "person";
  return noGradeReason(kind, criterion) === "waiting" ? "waiting" : "missing";
}

/** De quem é a nota, pelo que o selo diz (a Carteira, que não lê as notas). */
function ownerFromSeal({ criterion }: OwnAsset): GradeOwner {
  if (criterion.state === "missing") return awaitsPerson(criterion) ? "missing" : "waiting";
  return criterion.source === "calculated" ? "calculated" : "person";
}

export const taskFromGrades = (assets: readonly OwnAsset[], index: GradeIndex): SegmentTask => segmentTask(assets, (a) => ownerFromGrades(a, index));

export const taskFromSeals = (seals: Readonly<Record<string, Seal>>): SegmentTask => segmentTask(ownAssets(seals), ownerFromSeal);

export const gradesLeft = (task: SegmentTask) => task.fundSegments.length + task.unclassified.length;

/* ---------- As frases do que falta ---------- */

const NOTE_FORMS: [string, string] = ["nota de estabilidade", "notas de estabilidade"];

const yourAssets = (count: number) => (count === 1 ? "o seu ativo" : `os seus ${count} ativos`);
const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** O título dos Ajustes: o tamanho do que falta, ou que nada falta. */
export function taskTitle(task: SegmentTask): string {
  if (task.owners.waiting > 0) return "A nota de estabilidade das ações ainda está em cálculo";
  if (task.assets === 0) return "A nota de estabilidade das ações já vem calculada";
  const whose = yourAssets(task.assets);
  const left = gradesLeft(task);
  if (left === 0) return `${sentence(whose)} ${plural(task.assets, ["tem", "têm"])} nota de estabilidade`;
  const lead = `${plural(left, ["Falta", "Faltam"])} ${counted(left, NOTE_FORMS)}`;
  // As notas são por segmento e a barra embaixo conta ativos: os dois números, para um não parecer erro do outro.
  const { missing } = task.owners;
  return missing < task.assets ? `${lead}, para ${missing} dos seus ${task.assets} ativos` : `${lead} para ${whose}`;
}

/** A linha embaixo do título: de quem são as notas. */
export function taskSubtitle(task: SegmentTask): string {
  if (task.owners.waiting > 0) return "O Prumo está lendo os balanços de todos os anos desde 2010. A leitura continua sozinha, e você já pode dar as suas.";
  if (task.assets === 0) return "Troque a que você não aceitar. Nos FIIs, a nota é sua.";
  if (gradesLeft(task) > 0) return "As das ações já vêm calculadas; as dos FIIs são suas.";
  const { calculated, person } = task.owners;
  const parts = [calculated > 0 ? `${counted(calculated, ["calculada", "calculadas"])} pelo Prumo` : "", person > 0 ? counted(person, ["sua", "suas"]) : ""];
  return `${sentence(parts.filter(Boolean).join(" e "))}.`;
}

/** Uma parte da barra do alto dos Ajustes, com o rótulo escrito embaixo dela. */
export type TaskPart = { owner: GradeOwner; count: number; label: string };

/** De quem são as notas dos ativos da pessoa, em partes; a zerada some. */
export function taskParts({ owners }: SegmentTask): TaskPart[] {
  const parts: TaskPart[] = [
    { owner: "calculated", count: owners.calculated, label: counted(owners.calculated, ["calculada", "calculadas"]) },
    { owner: "person", count: owners.person, label: counted(owners.person, ["sua", "suas"]) },
    { owner: "waiting", count: owners.waiting, label: `${owners.waiting} em cálculo` },
    { owner: "missing", count: owners.missing, label: `${owners.missing} sem nota` },
  ];
  return parts.filter(({ count }) => count > 0);
}

const PART_SPOKEN: Record<GradeOwner, [string, string]> = {
  calculated: ["tem a nota calculada", "têm a nota calculada"],
  person: ["tem a sua", "têm a sua"],
  waiting: ["ainda está em cálculo", "ainda estão em cálculo"],
  missing: ["está sem nota", "estão sem nota"],
};

/** A barra inteira numa frase: "Dos seus 14 ativos, 9 têm a nota calculada, 3 têm a sua e 2 estão sem nota." */
export function taskSummary(task: SegmentTask): string {
  const parts = taskParts(task);
  const [first] = parts;
  if (task.assets === 1 && first) return `O seu ativo ${PART_SPOKEN[first.owner][0]}.`;
  const spoken = parts.map(({ owner, count }) => `${count} ${plural(count, PART_SPOKEN[owner])}`);
  return `Dos seus ${task.assets} ativos, ${joinNames(spoken)}.`;
}

/** "2 segmentos de FII e 1 ação sem classificação na B3" (o que tem zero não aparece). */
function leftText(task: SegmentTask): string {
  const groups: Array<[string[], [string, string]]> = [
    [task.fundSegments, ["segmento de FII", "segmentos de FII"]],
    [task.unclassified, ["ação sem classificação na B3", "ações sem classificação na B3"]],
  ];
  return joinNames(groups.filter(([names]) => names.length > 0).map(([names, forms]) => counted(names.length, forms)));
}

/** A única nota que falta, pelo nome: "a de Logística, nos FIIs". */
function onlyLeft({ fundSegments: [fund], unclassified: [symbol] }: SegmentTask): string {
  if (fund === "none") return "a dos FIIs sem segmento declarado";
  return fund ? `a de ${fund}, nos FIIs` : `a de ${symbol}, que a B3 não classifica`;
}

/**
 * O aviso da Carteira: quantas notas de estabilidade faltam e onde; com uma só,
 * qual é. Diz "na sua carteira" porque não conta os seguidos, que os Ajustes
 * somam. Não promete o selo completo: com todas dadas ainda pode faltar dado
 * público.
 */
export function noticeText(task: SegmentTask): string {
  const left = gradesLeft(task);
  if (left === 1) return `Selo Prumo: falta 1 nota de estabilidade na sua carteira, ${onlyLeft(task)}.`;
  return `Selo Prumo: faltam ${left} notas de estabilidade na sua carteira, em ${leftText(task)}.`;
}

/** Onde se dão as notas que faltam: o painel dos FIIs, a tabela dos ativos ou, com as duas, o alto da página. */
export function taskHref({ fundSegments, unclassified }: SegmentTask): string {
  if (unclassified.length === 0) return SEAL_FUNDS_HREF;
  return fundSegments.length === 0 ? SEAL_ASSETS_HREF : SEAL_GRADES_HREF;
}

/** O título da tabela dos ativos da pessoa conta as notas que valem: "Os seus 14 ativos: 5 Estável, 4 Intermediário e 2 sem nota". */
export function ownTitle(assets: readonly OwnAsset[], index: GradeIndex): string {
  if (assets.length === 0) return "Os seus ativos";
  const valid = assets.map((a) => effectiveGrade(scopesOf(a.symbol, a.criterion, a.kind), index, a.criterion.calculated)?.grade ?? null);
  const counts = gradeCounts(valid.filter((grade) => grade !== null));
  const none = valid.filter((grade) => grade === null).length;
  if (none > 0) counts.push(`${none} sem nota`);
  return `${sentence(yourAssets(assets.length))}: ${joinNames(counts)}`;
}

/** A B3 inteira: quantas ações têm a calculada e quantos papéis têm a nota da pessoa. */
export function coverageText({ coverage }: SealSettings): string {
  const { companies, companies_calculated: calculated, companies_graded: graded, funds, funds_graded: fundsGraded } = coverage;
  const own = (count: number, none: string) => (count === 0 ? `${none} tem a sua` : `${count} ${plural(count, ["tem", "têm"])} a sua`);
  return `Na B3 inteira: ${calculated} de ${companies} ações ${plural(calculated, ["tem", "têm"])} a calculada e ${own(graded, "nenhuma")}. Dos ${funds} FIIs, ${own(fundsGraded, "nenhum")}.`;
}

export type CountsHint = { text: string; /** O caminho para as notas, quando ele ajuda a entender a contagem. */ link: { text: string; href: string } | null };

const ONLY_UNREAD = "só chega a Incompleto ou a Não atende";

function stockHint(base: string, { companies, companies_calculated: calculated }: SealCoverage): CountsHint {
  if (calculated === 0) return { text: `A nota de estabilidade das ações ainda está em cálculo: sem ela, o selo ${ONLY_UNREAD}.`, link: null };
  const left = companies - calculated;
  const outside = left > 0 ? ` ${left} ${plural(left, ["não tem segmento na B3 e depende", "não têm segmento na B3 e dependem"])} da sua nota.` : "";
  return { text: `${base} A nota de estabilidade é calculada; a sua, quando há, vale no lugar.${outside}`, link: { text: "Ver as notas", href: SEAL_COMPARE_HREF } };
}

function fundHint(base: string, { funds, funds_graded: graded }: SealCoverage): CountsHint {
  const left = funds - graded;
  if (left <= 0) return { text: base, link: null };
  const link = { text: "Dar as notas", href: SEAL_FUNDS_HREF };
  if (graded === 0) return { text: `Sem a sua nota de estabilidade, o selo do FII ${ONLY_UNREAD}.`, link };
  const [are, reach] = left === 1 ? ["está", "só chega"] : ["estão", "só chegam"];
  return { text: `${base} Dos ${funds} que podem ter selo, ${left} ${are} sem a sua nota de estabilidade e ${reach} a Incompleto ou a Não atende.`, link };
}

/**
 * A linha embaixo das fichas do Rastreador: o que as contagens contam e de onde
 * vem a nota de estabilidade de cada universo. Sem a cobertura (as notas ainda
 * não chegaram), só o que se conta.
 */
export function countsHint(universe: Universe, coverage: SealCoverage | undefined): CountsHint {
  const base = `Quantos papéis em ${universe === "funds" ? "todos os FIIs" : "todas as ações"}, antes dos outros filtros.`;
  if (!coverage) return { text: base, link: null };
  return universe === "funds" ? fundHint(base, coverage) : stockHint(base, coverage);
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
  /** A conta do segmento de empresa; `null` no setor, no FII e enquanto os balanços não chegam. */
  calculated: SealSegmentStability | null;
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
    calculated: null,
    segments: sector.segments.map((segment) => ({
      id: rowId("segment", segment.key),
      scope: "segment",
      key: segment.key,
      name: segment.name,
      count: segment.count,
      own: ownIn(assets, (a) => a.criterion.segment_key === segment.key && a.kind === "company"),
      examples: segment.examples ?? [],
      subsector: segment.subsector,
      calculated: segment.calculated ?? null,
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
    calculated: null,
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
 * classificação não tem linha de segmento; a dela é a de "Os seus ativos").
 */
export function missingRows(task: SegmentTask): ReadonlySet<string> {
  return new Set(task.fundSegments.map((key) => rowId("fund_segment", key)));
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
  return `${own.length === 1 ? "seu" : "seus"}: ${names.join(", ")}${rest}`;
}

const SEGMENT_FORMS: [string, string] = ["segmento", "segmentos"];

/** "Vale para 5 segmentos, no lugar das calculadas. 1 segmento e 1 ativo têm nota sua e ficam com ela." */
function sectorOwnText(covered: number, apart: readonly string[], one: boolean, calculated: boolean): string {
  const instead = calculated ? `, no lugar ${plural(covered, ["da calculada", "das calculadas"])}` : "";
  const reach = covered === 0 ? "Não vale para nenhum segmento agora." : `Vale para ${counted(covered, SEGMENT_FORMS)}${instead}.`;
  if (apart.length === 0) return `Sua nota. ${reach}`;
  return `Sua nota. ${reach} ${joinNames(apart)} ${one ? "tem nota sua e fica" : "têm nota sua e ficam"} com ela.`;
}

/**
 * O que vale dentro de um setor: sem a nota da pessoa nele, quantas calculadas
 * de cada; com ela, quantos segmentos ela cobre e quem fica de fora por ter
 * nota própria. `alone` são os ativos com nota só deles.
 */
export function sectorCoverText(row: GradeRow, index: GradeIndex, alone: readonly OwnAsset[]): string {
  const own = row.segments.filter((s) => gradeAt(index, "segment", s.key) !== null);
  const free = row.segments.filter((s) => gradeAt(index, "segment", s.key) === null);
  const calculated = free.flatMap((s) => (s.calculated ? [s.calculated.grade] : []));
  if (gradeAt(index, "sector", row.key) === null) {
    const counts = gradeCounts(calculated).join(" · ");
    if (!counts) return own.length > 0 ? `${own.length} com a sua nota` : "";
    return own.length > 0 ? `Calculadas: ${counts} · ${own.length} com a sua nota` : `Calculadas: ${counts}`;
  }
  const assets = alone.filter((a) => a.criterion.sector === row.key && gradeAt(index, "asset", a.symbol) !== null).length;
  const apart = [own.length > 0 ? counted(own.length, SEGMENT_FORMS) : "", assets > 0 ? counted(assets, ["ativo", "ativos"]) : ""].filter(Boolean);
  return sectorOwnText(free.length, apart, own.length + assets === 1, calculated.length > 0);
}

/** A linha sob as pílulas do setor na seção do ativo: "Calculadas neste setor: 2 Estável · 3 Intermediário". */
export function sectorCountsText({ catalog }: SealSettings, sector: string): string {
  const grades = (catalog.sectors.find((s) => s.name === sector)?.segments ?? []).flatMap((s) => (s.calculated ? [s.calculated.grade] : []));
  return grades.length > 0 ? `Calculadas neste setor: ${gradeCounts(grades).join(" · ")}` : "";
}

/* ---------- As notas da pessoa em ações ---------- */

/**
 * As notas da pessoa que cobrem uma calculada: de setor, de segmento e de ação
 * que a B3 classifica. Ficam de fora as dos FIIs e as das empresas sem
 * classificação, que não têm calculada para onde voltar.
 */
export function stockGrades(grades: readonly SealGradeEntry[], seals: Readonly<Record<string, Seal>>): SealGradeEntry[] {
  const classified = new Set(ownAssets(seals).filter((a) => a.kind === "company" && a.criterion.sector).map((a) => a.symbol));
  return grades.filter(({ scope, key }) => scope === "sector" || scope === "segment" || (scope === "asset" && classified.has(key)));
}

/** "Você tem 7 notas em ações: 5 de setor, 1 de segmento e 1 de ativo." */
export function stockGradesText(grades: readonly SealGradeEntry[]): string {
  const groups = (["sector", "segment", "asset"] as const)
    .map((scope) => ({ word: SCOPE_WORD[scope], count: grades.filter((g) => g.scope === scope).length }))
    .filter(({ count }) => count > 0);
  const [first, ...rest] = groups;
  if (grades.length === 1 && first) return `Você tem 1 nota em ações, de ${first.word}.`;
  if (first && rest.length === 0) return `Você tem ${grades.length} notas em ações, todas de ${first.word}.`;
  const parts = groups.map(({ word, count }) => `${count} de ${word}`);
  return `Você tem ${grades.length} notas em ações: ${joinNames(parts)}.`;
}

/* ---------- A mudança ---------- */

export type GradeStep = { patch: SealGradeChange; undo: SealGradeChange; before: string };

/**
 * Uma nota nova (ou `null`, que a tira) e o que o Desfazer devolve. `rest` é o
 * que valia sem nota própria ("calculada"), para a linha dizer o que saiu.
 */
export function gradeStep(index: GradeIndex, scope: SealScope, key: string, grade: SealGrade | null, rest = gradeWord(null)): GradeStep {
  const before = gradeAt(index, scope, key);
  return { patch: { scope, key, grade }, undo: { scope, key, grade: before }, before: before ? GRADE_TEXT[before] : rest };
}
