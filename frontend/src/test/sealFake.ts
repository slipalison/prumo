import {
  COMPANY_CRITERIA,
  FUND_CRITERIA,
  SEAL_GRADES,
  type Seal,
  type SealBrief,
  type SealCalculated,
  type SealCoverage,
  type SealCriterion,
  type SealCriterionCode,
  type SealFact,
  type SealFacets,
  type SealFundSegment,
  type SealGrade,
  type SealGradeEntry,
  type SealHistory,
  type SealKind,
  type SealLevelCode,
  type SealLimit,
  type SealLimitKey,
  type SealPatch,
  type SealScope,
  type SealSector,
  type SealSegmentStability,
  type SealSettings,
  type SealState,
} from "../api/sealTypes";

/*
 * O Selo Prumo do banco falso (docs/selo.md): os fatos de cada papel são
 * INVENTADOS; o estado, o nível e a nota saem dos limites e das notas em
 * memória, pela regra do contrato. Mudar um limite ou uma nota muda os selos
 * na leitura seguinte, como no servidor. A nota de estabilidade calculada sai
 * da mesma regra, sobre uma bolsa inventada (20,16% dos anos com prejuízo da
 * operação) e os anos de cada papel.
 */

const COMPUTED_AT = "2026-12-22T21:00:00Z";
const YEARS = [2016, 2017, 2018, 2019, 2020, 2021, 2022, 2023, 2024, 2025];

/** `"cash"`: EBITDA zero ou negativo com caixa líquido; `"burn"`: com dívida líquida. */
type DebtYear = number | null | "cash" | "burn";

/** As três leituras do tag along declarado (PN e unit fora do Novo Mercado e do Nível 2). */
export type TagAlongSeed = {
  /** O percentual do Formulário de Referência de 2022; `null`: sem linha para o papel; `"not_read"`: formulário ainda não lido. */
  declared: number | null | "not_read";
  /** A resposta do informe de governança; `"silent"`: entregue sem ela; `null`: sem informe recente. */
  report: "yes" | "partially" | "no" | "silent" | "not_read" | null;
  /** A lista da B3; `"stale"`: a última lida tem mais de uma semana; `"not_read"`: nenhuma lida. */
  itag: "listed" | "not_listed" | "stale" | "not_read";
};

/**
 * Os treze casos do tag along declarado, com o número da demonstração
 * (`?selo=tag-along-<n>`). Os que têm letra são a outra frase do mesmo caso.
 */
export const TAG_ALONG_CASES = {
  "1": { declared: 100, report: "yes", itag: "listed" },
  "2": { declared: 100, report: "yes", itag: "not_listed" },
  "3": { declared: 100, report: "partially", itag: "not_listed" },
  "4": { declared: 300, report: "yes", itag: "listed" },
  "5": { declared: 80, report: "no", itag: "not_listed" },
  "5b": { declared: 80, report: "partially", itag: "not_listed" },
  "6": { declared: 0, report: "no", itag: "not_listed" },
  "7": { declared: 80, report: "yes", itag: "not_listed" },
  "8": { declared: 0, report: "partially", itag: "not_listed" },
  "9": { declared: 0, report: "no", itag: "listed" },
  "10": { declared: 100, report: null, itag: "not_listed" },
  "10b": { declared: 100, report: "silent", itag: "not_listed" },
  "11": { declared: 100, report: "yes", itag: "stale" },
  "12": { declared: null, report: "no", itag: "not_listed" },
  "13": { declared: "not_read", report: "not_read", itag: "not_listed" },
  "13b": { declared: 100, report: "not_read", itag: "not_read" },
} as const satisfies Record<string, TagAlongSeed>;

/** Os anos da empresa na conta da estabilidade. */
export type StabilitySeed = {
  /** Os anos com prejuízo da operação. */
  lossYears: number[];
  measuredYears: number;
  /** Falta algum dos anos das crises (2015, 2016 e 2020)? Então o histórico não conta. */
  crisisMissing?: boolean;
};

export type CompanySeed = {
  kind: "company";
  /** Lucro dos controladores por exercício (R$ mi), do mais velho ao mais novo; `null` sem o número. */
  profits: Array<number | null>;
  listedYears: number | null;
  debt: DebtYear[] | "financial_template" | "holding";
  stale?: boolean;
  governance: "novo_mercado" | "level_2" | "level_1" | "basic" | null;
  share: "common" | "preferred" | "unit";
  /** Sem elas, o selo é de antes de o Prumo ler o declarado: os três fatos não vêm. */
  tagAlong?: TagAlongSeed;
  place: { sector: string; subsector: string; segment: string } | null;
  /** Sem ela: 16 anos medidos, nenhum com prejuízo da operação. */
  stability?: StabilitySeed;
};

export type FundSeed = {
  kind: "fund";
  vacancy: number | string;
  properties: number | string;
  /** % do patrimônio, e quanto há em "outros valores a pagar" (R$) e o que ele somaria (%). */
  leverage: { without: number; withThem: number; other: number } | string;
  /** `null`: o administrador não declara. */
  segment: string | null;
};

type Seed = CompanySeed | FundSeed | { kind: "none"; reason: string };

const paper: Seed = { kind: "none", reason: "paper_fund" };
const etf: Seed = { kind: "none", reason: "etf" };
const steady = (value: number) => YEARS.map((_, i) => value * (1 + i * 0.12));
const GOOD_PROFITS = steady(620);

const place = (sector: string, subsector: string, segment: string) => ({ sector, subsector, segment });

const SEEDS: Record<string, Seed> = {
  // Atende a tudo: o segmento é Intermediário, e o histórico limpo sobe a nota um degrau.
  FORT3: {
    kind: "company",
    profits: GOOD_PROFITS,
    listedYears: 28,
    debt: [0.4, 0.2, -0.1, 0.6, 0.4],
    governance: "novo_mercado",
    share: "common",
    place: place("Bens Industriais", "Máquinas e Equipamentos", "Motores, Compressores e Outros"),
  },
  // Dívida entre os dois limites; o maior exercício é o de 2024.
  ALFA4: {
    kind: "company",
    profits: steady(1400),
    listedYears: 28,
    debt: [1.2, 1.8, 1.9, 2.4, 2.1],
    governance: "level_2",
    share: "preferred",
    place: place("Utilidade Pública", "Energia Elétrica", "Energia Elétrica"),
    stability: { lossYears: [2015, 2020], measuredYears: 16 },
  },
  // Dois que não atendem: prejuízos e um ano sem geração de caixa.
  BETA3: {
    kind: "company",
    profits: [180, 210, 90, -40, -320, -110, 60, -85, -210, -140],
    listedYears: 19,
    debt: [2.8, 3.4, 4.1, "burn", 5.2],
    governance: "novo_mercado",
    share: "common",
    place: place("Consumo Cíclico", "Tecidos, Vestuário e Calçados", "Vestuário"),
    stability: { lossYears: [2015, 2016, 2020, 2021, 2024], measuredYears: 16 },
  },
  // Banco: a dívida não se aplica; ON fora do Novo Mercado tem o mínimo da lei.
  DELT3: {
    kind: "company",
    profits: steady(18_000),
    listedYears: 30,
    debt: "financial_template",
    governance: "basic",
    share: "common",
    place: place("Financeiro", "Intermediários Financeiros", "Bancos"),
  },
  GAMA11: {
    kind: "company",
    profits: steady(900),
    listedYears: 20,
    debt: [2.6, 2.9, 3.1, 3.6, 3.1],
    governance: "level_2",
    share: "unit",
    place: place("Utilidade Pública", "Energia Elétrica", "Energia Elétrica"),
    stability: { lossYears: [2014, 2015, 2016, 2020], measuredYears: 16 },
  },
  // PN do Nível 1: o tag along depende do declarado, e as fontes não combinam.
  HOLD4: {
    kind: "company",
    profits: steady(4_200),
    listedYears: 30,
    debt: "holding",
    governance: "level_1",
    share: "preferred",
    tagAlong: TAG_ALONG_CASES["7"],
    place: place("Financeiro", "Holdings Diversificadas", "Holdings Diversificadas"),
  },
  // Parou de entregar balanço.
  RECU3: {
    kind: "company",
    profits: [],
    listedYears: 14,
    debt: [],
    stale: true,
    governance: null,
    share: "common",
    place: place("Consumo Cíclico", "Construção Civil", "Incorporações"),
    stability: { lossYears: [2014, 2015, 2016, 2017, 2020], measuredYears: 13 },
  },
  // Seis anos em bolsa, com lucro em tudo o que a CVM tem.
  NOVA3: {
    kind: "company",
    profits: [40, 62, 75, 90, 104, 120],
    listedYears: 6,
    debt: [-0.6, "cash", -0.2, 0.3, null],
    governance: "novo_mercado",
    share: "common",
    place: place("Tecnologia da Informação", "Programas e Serviços", "Programas e Serviços"),
    stability: { lossYears: [], measuredYears: 6, crisisMissing: true },
  },
  // Onze anos medidos, sem os de 2015 e 2016: o histórico não entra na conta.
  CURT3: {
    kind: "company",
    profits: steady(310),
    listedYears: 16,
    debt: [1.1, 1.4, 0.9, 1.2, 1.3],
    governance: "novo_mercado",
    share: "common",
    place: place("Materiais Básicos", "Siderurgia e Metalurgia", "Siderurgia"),
    stability: { lossYears: [2012], measuredYears: 11, crisisMissing: true },
  },
  // Nenhuma empresa do segmento na conta e nenhum ano medido dela.
  AERF3: {
    kind: "company",
    profits: [55, 70, 82],
    listedYears: 3,
    debt: [0.8, 0.6, 0.5],
    governance: "novo_mercado",
    share: "common",
    place: place("Bens Industriais", "Material de Transporte", "Material Aeronáutico e de Defesa"),
    stability: { lossYears: [], measuredYears: 0, crisisMissing: true },
  },
  // A B3 não classifica: sem segmento não há conta, e só a nota da pessoa vale.
  SOLO3: {
    kind: "company",
    profits: steady(95),
    listedYears: 12,
    debt: [0.7, 0.9, 1.1, 1, 0.8],
    governance: "novo_mercado",
    share: "common",
    place: null,
  },
  ITSA4: {
    kind: "company",
    profits: steady(9_000),
    listedYears: 31,
    debt: "holding",
    governance: "level_1",
    share: "preferred",
    place: place("Financeiro", "Holdings Diversificadas", "Holdings Diversificadas"),
  },
  FAKE11: { kind: "fund", vacancy: 5, properties: 18, leverage: { without: 12, withThem: 12.1, other: 2_000_000 }, segment: "Logística" },
  TIJO11: { kind: "fund", vacancy: 21, properties: 4, leverage: { without: 18, withThem: 18, other: 0 }, segment: "Lajes Corporativas" },
  HIBR11: { kind: "fund", vacancy: 8, properties: 9, leverage: { without: 12, withThem: 19, other: 40_000_000 }, segment: "Multicategoria" },
  KNRI11: { kind: "fund", vacancy: 4.2, properties: 21, leverage: { without: 3, withThem: 3, other: 0 }, segment: "Multicategoria" },
  HGLG11: { kind: "fund", vacancy: 3.1, properties: 27, leverage: { without: 18, withThem: 18, other: 0 }, segment: "Logística" },
  BTLG11: { kind: "fund", vacancy: 2.4, properties: 32, leverage: { without: 9, withThem: 9, other: 0 }, segment: "Logística" },
  TRXF11: { kind: "fund", vacancy: "no_quarterly_report", properties: "no_quarterly_report", leverage: { without: 22, withThem: 22, other: 0 }, segment: null },
  PAPL11: paper,
  MXRF11: paper,
  FOFS11: { kind: "none", reason: "fund_of_funds" },
  FOFF11: { kind: "none", reason: "fund_of_funds" },
  NOVO11: { kind: "none", reason: "unknown_fund_type" },
  BOVA11: etf,
  IVVB11: etf,
  FICB11: etf,
  FICU11: etf,
  HASH11: etf,
};

/* ---------- O catálogo ---------- */

/** A parte dos anos com prejuízo da operação na bolsa inventada (na tela, 20,2%; a metade, 10,1%). */
export const MARKET_LOSS_PERCENT = 20.16;

/** A conta de um segmento: a parte dos anos no prejuízo, quantas empresas entraram e se é essencial. */
type Stats = [lossPercent: number, companies: number, essential?: "essential"];

/** A nota do segmento, pela regra de docs/selo.md ("A nota do segmento"). */
function segmentGrade(loss: number, essential: boolean): SealGrade {
  if (loss > MARKET_LOSS_PERCENT) return "unstable";
  return loss <= MARKET_LOSS_PERCENT / 2 || essential ? "perennial" : "intermediate";
}

function stabilityOf([loss_percent, companies, mark]: Stats): SealSegmentStability {
  const essential = mark === "essential";
  return { grade: segmentGrade(loss_percent, essential), loss_percent, essential, companies };
}

const segments = (sector: string, list: ReadonlyArray<[subsector: string, name: string, count: number, stats: Stats, ...examples: string[]]>): SealSector => ({
  name: sector,
  count: list.reduce((sum, [, , count]) => sum + count, 0),
  segments: list.map(([subsector, name, count, stats, ...examples]) => ({
    key: `${sector}|${subsector}|${name}`,
    subsector,
    name,
    count,
    examples,
    calculated: stabilityOf(stats),
  })),
});

const SECTORS: SealSector[] = [
  segments("Bens Industriais", [
    ["Máquinas e Equipamentos", "Motores, Compressores e Outros", 6, [14.2, 3], "FORT3"],
    ["Máquinas e Equipamentos", "Máquinas e Equipamentos Industriais", 9, [16.4, 11], "MAQF3", "INDF4"],
    ["Transporte", "Transporte Ferroviário", 5, [8.9, 4], "TREF3"],
    ["Transporte", "Exploração de Rodovias", 11, [7.4, 12], "RODF3", "VIAF3"],
    ["Construção e Engenharia", "Construção Pesada", 8, [24.6, 15], "OBRF3"],
    ["Material de Transporte", "Material Aeronáutico e de Defesa", 2, [17.3, 0], "AERF3"],
  ]),
  segments("Comunicações", [
    ["Telecomunicações", "Telecomunicações", 7, [21.7, 16], "TELF3", "FONF4"],
    ["Mídia", "Publicidade e Propaganda", 3, [18.1, 1], "PUBF3"],
  ]),
  segments("Consumo Cíclico", [
    ["Tecidos, Vestuário e Calçados", "Vestuário", 9, [22.6, 13], "BETA3"],
    ["Construção Civil", "Incorporações", 28, [29.6, 31], "RECU3", "LARF3"],
    ["Comércio", "Eletrodomésticos", 4, [25.3, 6], "CASF3"],
    ["Diversos", "Serviços Educacionais", 7, [15.8, 8], "EDUF3"],
    ["Viagens e Lazer", "Viagens e Turismo", 5, [27.9, 5], "VOAF3"],
  ]),
  segments("Consumo não Cíclico", [
    ["Alimentos Processados", "Carnes e Derivados", 6, [11.9, 10], "CARF3"],
    ["Agropecuária", "Agricultura", 11, [19.4, 12], "AGRF3"],
    ["Bebidas", "Cervejas e Refrigerantes", 2, [6.1, 3], "BEBF3"],
    ["Comércio e Distribuição", "Alimentos", 8, [9.2, 9, "essential"], "MERF3"],
  ]),
  segments("Financeiro", [
    ["Intermediários Financeiros", "Bancos", 20, [6.8, 24], "DELT3", "BANF4"],
    ["Holdings Diversificadas", "Holdings Diversificadas", 8, [20.9, 12], "HOLD4", "ITSA4"],
    ["Previdência e Seguros", "Seguradoras", 7, [5.6, 9], "SEGF3"],
    ["Exploração de Imóveis", "Exploração de Imóveis", 14, [12.7, 17], "SHOF3"],
    ["Serviços Financeiros Diversos", "Gestão de Recursos e Investimentos", 9, [16.9, 10], "GESF3"],
    ["Serviços Financeiros Diversos", "Serviços Financeiros Diversos", 5, [10.12, 6], "BOLF3"],
  ]),
  segments("Materiais Básicos", [
    ["Mineração", "Minerais Metálicos", 8, [23.4, 11], "MINF3"],
    ["Siderurgia e Metalurgia", "Siderurgia", 9, [20.24, 9], "ACOF4", "CURT3"],
    ["Madeira e Papel", "Papel e Celulose", 7, [9.7, 8], "CELF3"],
  ]),
  segments("Outros", [["Outros", "Outros", 12, [26.2, 7]]]),
  segments("Petróleo, Gás e Biocombustíveis", [["Petróleo, Gás e Biocombustíveis", "Exploração, Refino e Distribuição", 13, [31.7, 10], "PETF3"]]),
  segments("Saúde", [
    ["Medicamentos e Outros Produtos", "Medicamentos e Outros Produtos", 6, [8.3, 9, "essential"], "REMF3"],
    ["Serviços Médico-Hospitalares, Análises e Diagnósticos", "Serviços Médico-Hospitalares, Análises e Diagnósticos", 13, [9.8, 14, "essential"], "HOSF3"],
  ]),
  segments("Tecnologia da Informação", [
    ["Programas e Serviços", "Programas e Serviços", 11, [34.8, 14], "NOVA3"],
    ["Computadores e Equipamentos", "Computadores e Equipamentos", 4, [28.4, 6], "COMF3"],
  ]),
  segments("Utilidade Pública", [
    ["Energia Elétrica", "Energia Elétrica", 48, [13.9, 45, "essential"], "ALFA4", "GAMA11"],
    ["Água e Saneamento", "Água e Saneamento", 7, [5.3, 9, "essential"], "AGUF3"],
    ["Gás", "Gás", 5, [22.3, 4, "essential"], "GASF3"],
  ]),
];

/** Quantas ações a B3 não classifica: existem na bolsa, mas não têm segmento nem calculada. */
const UNCLASSIFIED = 2;

const FUND_SEGMENTS: SealFundSegment[] = [
  { key: "Hospital", name: "Hospital", count: 6, examples: ["HOSF11"] },
  { key: "Hotel", name: "Hotel", count: 8, examples: ["HOTF11"] },
  { key: "Lajes Corporativas", name: "Lajes Corporativas", count: 41, examples: ["TIJO11", "LAJF11"] },
  { key: "Logística", name: "Logística", count: 32, examples: ["FAKE11", "GALF11"] },
  { key: "Multicategoria", name: "Multicategoria", count: 45, examples: ["HIBR11", "MULF11"] },
  { key: "Residencial", name: "Residencial", count: 12, examples: ["RESF11"] },
  { key: "Shoppings", name: "Shoppings", count: 26, examples: ["SHPF11"] },
  { key: "none", name: null, count: 39, examples: [] },
];

/* ---------- Os limites ---------- */

type LimitSpec = Omit<SealLimit, "value" | "custom">;

const limit = (
  key: SealLimitKey,
  criterion: SealCriterionCode,
  kind: SealKind,
  role: "met" | "caution",
  bound: "max" | "min",
  unit: SealLimit["unit"],
  [base, min, max, integer = false]: [number, number, number, boolean?],
): LimitSpec => ({ key, criterion, kind, role, bound, unit, default: base, min, max, integer });

const LIMITS: LimitSpec[] = [
  limit("profit_met_years", "profit", "company", "met", "min", "years", [10, 1, 10, true]),
  limit("profit_caution_years", "profit", "company", "caution", "min", "years", [8, 0, 10, true]),
  limit("listed_met_years", "profit", "company", "met", "min", "years", [10, 0, 30, true]),
  limit("listed_caution_years", "profit", "company", "caution", "min", "years", [5, 0, 30, true]),
  limit("debt_met_max", "debt", "company", "met", "max", "multiple", [2, 0, 20]),
  limit("debt_caution_max", "debt", "company", "caution", "max", "multiple", [3, 0, 20]),
  limit("tag_along_met_min", "tag_along", "company", "met", "min", "percent", [100, 0, 100]),
  limit("tag_along_caution_min", "tag_along", "company", "caution", "min", "percent", [80, 0, 100]),
  limit("vacancy_met_max", "vacancy", "fund", "met", "max", "percent", [5, 0, 100]),
  limit("vacancy_caution_max", "vacancy", "fund", "caution", "max", "percent", [10, 0, 100]),
  limit("properties_met_min", "properties", "fund", "met", "min", "count", [10, 1, 200, true]),
  limit("properties_caution_min", "properties", "fund", "caution", "min", "count", [5, 0, 200, true]),
  limit("leverage_met_max", "leverage", "fund", "met", "max", "percent", [15, 0, 200]),
  limit("leverage_caution_max", "leverage", "fund", "caution", "max", "percent", [25, 0, 200]),
];

/* ---------- O estado ---------- */

/**
 * `pending`: nada calculado ainda; `no-data`: nenhum dado público chegou (tudo
 * incompleto); `stability-not-read`: só faltam os balanços da estabilidade.
 */
export type SealScenario = "normal" | "pending" | "no-data" | "stability-not-read";

type State = {
  limits: Map<SealLimitKey, number>;
  grades: Map<string, SealGradeEntry>;
  seeds: Record<string, Seed>;
  scenario: SealScenario;
};

const fresh = (): State => ({ limits: new Map(), grades: new Map(), seeds: { ...SEEDS }, scenario: "normal" });

let state = fresh();

export function resetSealFake() {
  state = fresh();
}

export function setSealScenario(scenario: SealScenario) {
  state.scenario = scenario;
}

/** Troca (ou acrescenta) os fatos de um papel. */
export function setSealSeed(symbol: string, seed: Seed) {
  state.seeds[symbol] = seed;
}

/** Troca só as leituras do tag along declarado de uma empresa. */
export function setTagAlong(symbol: string, tagAlong: TagAlongSeed) {
  const seed = state.seeds[symbol];
  if (seed?.kind === "company") state.seeds[symbol] = { ...seed, tagAlong };
}

export function companySeed(over: Partial<CompanySeed> = {}): CompanySeed {
  return { ...(SEEDS.FORT3 as CompanySeed), ...over };
}

const gradeKey = (scope: SealScope, key: string) => `${scope}:${key}`;

/** Dá (ou tira, com `null`) uma nota direto no banco falso. */
export function setSealGrade(scope: SealScope, key: string, grade: SealGrade | null) {
  if (grade) state.grades.set(gradeKey(scope, key), { scope, key, grade });
  else state.grades.delete(gradeKey(scope, key));
}

/** Os balanços de todos os anos já chegaram, e a conta da estabilidade existe? */
const stabilityReady = () => state.scenario !== "no-data" && state.scenario !== "stability-not-read";

const valueOf = (key: SealLimitKey) => state.limits.get(key) ?? LIMITS.find((l) => l.key === key)?.default ?? 0;

/* ---------- Os critérios ---------- */

const base = (criterion: SealCriterionCode, source: string): SealCriterion => ({
  criterion,
  state: "missing",
  reason: null,
  value: null,
  unit: null,
  limits: null,
  facts: [],
  period: null,
  source,
  note: null,
});

const between = (value: number, met: number, caution: number, bound: "max" | "min"): SealState => {
  const ok = (edge: number) => (bound === "max" ? value <= edge : value >= edge);
  if (ok(met)) return "met";
  return ok(caution) ? "caution" : "unmet";
};

const years = (count: number) => YEARS.slice(-count);
const span = (count: number) => (count > 0 ? { from: String(years(count)[0]), to: "2025" } : null);

function profitOf(seed: CompanySeed): SealCriterion {
  const limits = { met: valueOf("profit_met_years"), caution: valueOf("profit_caution_years"), listed_met: valueOf("listed_met_years"), listed_caution: valueOf("listed_caution_years") };
  const count = seed.profits.length;
  const listed = seed.listedYears;
  const found: SealCriterion = {
    ...base("profit", "cvm_annual"),
    unit: "years",
    limits,
    facts: seed.profits.map((value, i) => ({ label: String(years(count)[i]), value: value === null ? null : String(value * 1_000_000), unit: "brl", key: false })),
    period: span(count),
    listed_years: listed,
    listed_since: listed === null ? null : `${2026 - listed}-04-20`,
  };
  if (seed.stale) return { ...found, reason: "stale_data", period: { from: "2013", to: "2022" } };
  if (listed === null) return { ...found, reason: "no_listing_date" };
  const good = seed.profits.filter((v) => v !== null && v > 0).length;
  const bad = seed.profits.filter((v) => v !== null && v <= 0).length;
  if (listed < limits.listed_caution) return { ...found, value: good, state: "unmet", note: "recently_listed" };
  if (good >= limits.met && listed >= limits.listed_met) return { ...found, value: good, state: "met" };
  if (good >= limits.caution) return { ...found, value: good, state: "caution" };
  if (bad === 0 && good > 0) return { ...found, value: good, state: "caution", note: "recently_listed" };
  if (10 - bad < limits.caution) return { ...found, value: good, state: "unmet" };
  return { ...found, reason: "insufficient_history" };
}

/** O exercício que decide, e o estado dele: sem geração de caixa com dívida vale mais que qualquer múltiplo. */
function debtOf(seed: CompanySeed): SealCriterion {
  const limits = { met: valueOf("debt_met_max"), caution: valueOf("debt_caution_max") };
  const found: SealCriterion = { ...base("debt", "cvm_annual"), unit: "multiple", limits };
  if (typeof seed.debt === "string") return { ...found, state: "not_applicable", reason: seed.debt, limits: null, unit: null };
  if (seed.stale) return { ...found, reason: "stale_data", period: { from: "2018", to: "2022" } };
  const list = seed.debt;
  const facts = (key: number) => list.map((v, i) => ({ label: String(years(list.length)[i]), value: typeof v === "number" ? String(v) : null, unit: "multiple", key: i === key }));
  const period = span(list.length);
  const burn = list.indexOf("burn");
  if (burn >= 0) return { ...found, state: "unmet", facts: facts(burn), period, note: "negative_ebitda" };
  const numbers = list.map((v) => (typeof v === "number" ? v : Number.NEGATIVE_INFINITY));
  const top = Math.max(...numbers);
  const key = numbers.indexOf(top);
  if (list.includes(null) && top <= limits.caution) return { ...found, facts: facts(-1), period, reason: "missing_figure" };
  if (top === Number.NEGATIVE_INFINITY) return { ...found, state: "met", facts: facts(list.indexOf("cash")), period, note: "negative_ebitda" };
  return { ...found, state: between(top, limits.met, limits.caution, "max"), value: top, facts: facts(key), period };
}

const FORM_DAY = "2022-11-10";
const REPORT_DAY = "2026-07-29";
const INDEX_DAYS: Record<TagAlongSeed["itag"], string | undefined> = { listed: "2026-12-22", not_listed: "2026-12-22", stale: "2026-12-09", not_read: undefined };

/** Um fato com o dia da leitura; sem a leitura, o campo não vem. */
const dated = (fact: Omit<SealFact, "key">, date: string | undefined): SealFact => ({ ...fact, key: fact.label === "declared", ...(date ? { date } : {}) });

function reportFact(report: TagAlongSeed["report"]): SealFact {
  const read = report !== null && report !== "not_read";
  return dated({ label: "governance_report", value: report === "silent" ? null : report, unit: "text" }, read ? REPORT_DAY : undefined);
}

/** O que falta para o percentual declarado valer, pela tabela de docs/selo.md; `null` quando tudo combina. */
function declaredGap(declared: number, { report, itag }: TagAlongSeed): string | null {
  if (report === "not_read") return "tag_along_not_read";
  if (report === null || report === "silent") return "no_governance_report";
  if (declared >= 100) return report === "no" ? "tag_along_conflict" : null;
  if (declared > 0) return report === "yes" ? "tag_along_conflict" : null;
  return report === "no" && itag !== "listed" ? null : "tag_along_conflict";
}

/** O papel que depende do estatuto: as três leituras à vista e o que elas dizem juntas. */
function declaredOf(found: SealCriterion, seed: TagAlongSeed): SealCriterion {
  const { declared, report, itag } = seed;
  const number = typeof declared === "number" ? declared : null;
  const readings = [
    dated({ label: "declared", value: number === null ? null : String(number), unit: "percent" }, number === null ? undefined : FORM_DAY),
    reportFact(report),
    dated({ label: "itag", value: itag === "stale" ? "not_read" : itag, unit: "text" }, INDEX_DAYS[itag]),
  ];
  if (number === null) {
    const facts = [...found.facts, ...readings.map((fact) => ({ ...fact, key: false }))];
    return { ...found, facts, reason: declared === null ? "no_tag_along_data" : "tag_along_not_read" };
  }
  const facts = [...found.facts.map((fact) => ({ ...fact, key: false })), ...readings];
  const read: SealCriterion = { ...found, facts, source: "cvm_reference_form", period: { from: FORM_DAY, to: FORM_DAY } };
  const reason = declaredGap(number, seed);
  if (reason) return { ...read, reason };
  const value = Math.min(number, 100);
  return { ...read, value, state: between(value, found.limits?.met ?? 0, found.limits?.caution ?? 0, "min") };
}

function tagAlongOf(seed: CompanySeed): SealCriterion {
  const limits = { met: valueOf("tag_along_met_min"), caution: valueOf("tag_along_caution_min") };
  const found: SealCriterion = { ...base("tag_along", "b3_governance"), unit: "percent", limits };
  if (seed.governance === null) return { ...found, reason: "no_governance_data" };
  const facts = [
    { label: "governance", value: seed.governance, unit: "text", key: true },
    { label: "share_type", value: seed.share, unit: "text", key: false },
  ];
  const full = seed.governance === "novo_mercado" || seed.governance === "level_2";
  if (!full && seed.share !== "common") return seed.tagAlong ? declaredOf({ ...found, facts }, seed.tagAlong) : { ...found, facts, reason: "no_tag_along_data" };
  const value = full ? 100 : 80;
  return { ...found, facts, value, state: between(value, limits.met, limits.caution, "min"), note: full ? null : "legal_minimum" };
}

type Place = { sector: string | null; subsector: string | null; segment: string | null; key: string | null };

/** Onde o papel está: a classificação da B3, ou o segmento do FII. Empresa sem classificação não tem chave. */
function placeOf(seed: CompanySeed | FundSeed): Place {
  if (seed.kind === "fund") return { sector: null, subsector: null, segment: seed.segment, key: seed.segment ?? "none" };
  if (!seed.place) return { sector: null, subsector: null, segment: null, key: null };
  const { sector, subsector, segment } = seed.place;
  return { sector, subsector, segment, key: `${sector}|${subsector}|${segment}` };
}

/** A nota que vale: a do ativo, a do segmento, a do setor, nessa ordem. */
function winnerOf(symbol: string, kind: SealKind, where: Place): SealGradeEntry | undefined {
  const scopes: Array<[SealScope, string | null]> = [
    ["asset", symbol],
    [kind === "fund" ? "fund_segment" : "segment", where.key],
    ["sector", where.sector],
  ];
  return scopes.map(([scope, key]) => (key === null ? undefined : state.grades.get(gradeKey(scope, key)))).find((g) => g !== undefined);
}

const GRADE_STATE: Record<SealGrade, SealState> = { perennial: "met", intermediate: "caution", unstable: "unmet" };

/** O que os anos da empresa dizem contra os da bolsa (docs/selo.md, "O histórico da empresa"). */
function historyOf({ lossYears, measuredYears, crisisMissing }: StabilitySeed): SealHistory {
  if (measuredYears < 10 || crisisMissing) return "short";
  if (lossYears.length === 0) return "clean";
  return (lossYears.length / measuredYears) * 100 > MARKET_LOSS_PERCENT ? "worse" : "mixed";
}

const HISTORY_STEP: Record<SealHistory, number> = { clean: -1, worse: 1, mixed: 0, short: 0 };
const NO_LOSSES: StabilitySeed = { lossYears: [], measuredYears: 16 };

/** A nota calculada de uma ação: a do segmento e o degrau do histórico. */
function calculatedOf(seed: CompanySeed | FundSeed, where: Place): SealCalculated | null {
  const segment = SECTORS.flatMap((sector) => sector.segments).find((s) => s.key === where.key)?.calculated;
  if (seed.kind === "fund" || !segment || !stabilityReady()) return null;
  const own = seed.stability ?? NO_LOSSES;
  const history = historyOf(own);
  const at = Math.min(Math.max(SEAL_GRADES.indexOf(segment.grade) + HISTORY_STEP[history], 0), SEAL_GRADES.length - 1);
  return {
    grade: SEAL_GRADES[at] ?? segment.grade,
    segment_grade: segment.grade,
    history,
    segment_loss_percent: segment.loss_percent,
    market_loss_percent: MARKET_LOSS_PERCENT,
    segment_companies: segment.companies,
    essential: segment.essential,
    loss_years: own.lossYears.length,
    measured_years: own.measuredYears,
    loss_year_list: own.lossYears,
    period: { from: "2010", to: "2025" },
  };
}

/** A nota da pessoa, quando há; senão a calculada; senão o motivo de não haver nenhuma. */
function segmentCriterion(symbol: string, seed: CompanySeed | FundSeed): SealCriterion {
  const where = placeOf(seed);
  const winner = winnerOf(symbol, seed.kind, where);
  const calculated = calculatedOf(seed, where);
  const found = { ...base("segment", "person"), sector: where.sector, subsector: where.subsector, segment: where.segment, segment_key: where.key, calculated };
  if (winner) return { ...found, state: GRADE_STATE[winner.grade], grade: winner.grade, grade_scope: winner.scope };
  if (calculated) return { ...found, source: "calculated", state: GRADE_STATE[calculated.grade], grade: calculated.grade, grade_scope: null, period: calculated.period };
  const waiting = seed.kind === "company" && where.key !== null;
  return { ...found, reason: waiting ? "stability_not_read" : "segment_not_graded", grade: null, grade_scope: null };
}

function measured(criterion: "vacancy" | "properties", value: number | string): SealCriterion {
  const vacancy = criterion === "vacancy";
  const limits = vacancy
    ? { met: valueOf("vacancy_met_max"), caution: valueOf("vacancy_caution_max") }
    : { met: valueOf("properties_met_min"), caution: valueOf("properties_caution_min") };
  const unit = vacancy ? "percent" : "count";
  const found: SealCriterion = { ...base(criterion, "cvm_fund_quarterly"), unit, limits };
  if (typeof value === "string") return { ...found, reason: value };
  const period = { from: "2026-09-30", to: "2026-09-30" };
  return { ...found, value, state: between(value, limits.met, limits.caution, vacancy ? "max" : "min"), facts: [{ label: criterion, value: String(value), unit, key: true }], period };
}

function leverageOf(seed: FundSeed): SealCriterion {
  const limits = { met: valueOf("leverage_met_max"), caution: valueOf("leverage_caution_max") };
  const found: SealCriterion = { ...base("leverage", "cvm_fund_monthly"), unit: "percent", limits, period: { from: "2026-11-30", to: "2026-11-30" } };
  if (typeof seed.leverage === "string") return { ...found, reason: seed.leverage, period: null };
  const { without, withThem, other } = seed.leverage;
  const facts = [
    { label: "without_other_payables", value: String(without), unit: "percent", key: true },
    { label: "with_other_payables", value: String(withThem), unit: "percent", key: false },
    { label: "other_payables", value: String(other), unit: "brl", key: false },
  ];
  const alone = between(without, limits.met, limits.caution, "max");
  if (alone !== between(withThem, limits.met, limits.caution, "max")) return { ...found, facts, reason: "debt_may_be_elsewhere" };
  return { ...found, facts, value: without, state: alone, note: other > 0 ? "other_payables" : null };
}

function criteriaOf(symbol: string, seed: CompanySeed | FundSeed): SealCriterion[] {
  if (seed.kind === "company") return [profitOf(seed), debtOf(seed), tagAlongOf(seed), segmentCriterion(symbol, seed)];
  return [measured("vacancy", seed.vacancy), measured("properties", seed.properties), leverageOf(seed), segmentCriterion(symbol, seed)];
}

/** Sem dado público nenhum: os três critérios da CVM e da B3 vazios, cada um com o seu motivo. */
function withoutData(criterion: SealCriterion): SealCriterion {
  const reasons: Partial<Record<SealCriterionCode, string>> = {
    profit: "insufficient_history",
    debt: "missing_figure",
    tag_along: "no_governance_data",
    vacancy: "no_quarterly_report",
    properties: "no_properties",
    leverage: "no_monthly_report",
  };
  const reason = reasons[criterion.criterion];
  if (!reason) return criterion;
  const empty = base(criterion.criterion, criterion.source ?? "");
  return { ...empty, unit: criterion.unit, limits: criterion.limits, reason, listed_years: null, listed_since: null };
}

/* ---------- O nível ---------- */

const countsOf = (criteria: readonly SealCriterion[]) => {
  const counts = { met: 0, caution: 0, unmet: 0, missing: 0, not_applicable: 0 };
  for (const c of criteria) counts[c.state] += 1;
  return counts;
};

function levelOf(counts: ReturnType<typeof countsOf>): SealLevelCode {
  if (counts.unmet >= 2) return "not_met";
  if (counts.missing > 0) return "incomplete";
  if (counts.unmet === 1 || counts.caution >= 2) return "attention";
  return counts.caution === 1 ? "caveat" : "all_met";
}

const B3_TICKER = /^[A-Z][A-Z0-9]{3}\d{1,2}$/;

const noSeal = (symbol: string, reason: string, kind: SealKind | null = null): Seal => ({
  symbol,
  kind,
  level: "none",
  reason,
  counts: countsOf([]),
  criteria: [],
  computed_at: null,
});

/** O selo de um papel agora, com os limites e as notas em memória. */
export function fakeSeal(raw: string): Seal {
  const symbol = raw.trim().toUpperCase();
  const seed = state.seeds[symbol];
  if (!seed) return noSeal(symbol, B3_TICKER.test(symbol) ? "no_data" : "not_b3");
  if (seed.kind === "none") return noSeal(symbol, seed.reason);
  if (state.scenario === "pending") return noSeal(symbol, "pending", seed.kind);
  const full = criteriaOf(symbol, seed);
  const criteria = state.scenario === "no-data" ? full.map(withoutData) : full;
  const counts = countsOf(criteria);
  return { symbol, kind: seed.kind, level: levelOf(counts), reason: null, counts, criteria, computed_at: COMPUTED_AT };
}

/** O selo resumido da linha do Rastreador. */
export function fakeBrief(symbol: string): SealBrief {
  const { level, reason, counts, criteria } = fakeSeal(symbol);
  return { level, reason, counts, states: Object.fromEntries(criteria.map((c) => [c.criterion, c.state])) };
}

/** Quantos papéis em cada nível, com as seis chaves. */
export function fakeFacets(symbols: readonly string[]): SealFacets {
  const facets: SealFacets = { all_met: 0, caveat: 0, attention: 0, not_met: 0, incomplete: 0, none: 0 };
  for (const symbol of symbols) facets[fakeSeal(symbol).level] += 1;
  return facets;
}

/* ---------- Os ajustes ---------- */

/** Os papéis com nota só deles que nenhuma nota de setor ou de segmento já conta. */
function gradedAlone(kind: SealKind): number {
  const alone = [...state.grades.values()].filter(({ scope, key }) => {
    const seed = scope === "asset" ? state.seeds[key] : undefined;
    if (seed?.kind !== kind) return false;
    const where = placeOf(seed);
    return !state.grades.has(gradeKey("sector", where.sector ?? "")) && !state.grades.has(gradeKey(kind === "fund" ? "fund_segment" : "segment", where.key ?? ""));
  });
  return alone.length;
}

function coverage(): SealCoverage {
  const graded = (scope: SealScope, key: string) => state.grades.has(gradeKey(scope, key));
  const sum = (list: ReadonlyArray<{ count: number }>) => list.reduce((total, item) => total + item.count, 0);
  const companies = SECTORS.flatMap((s) => s.segments.map((segment) => ({ ...segment, sector: s.name })));
  const classified = sum(SECTORS);
  return {
    companies: classified + UNCLASSIFIED,
    companies_graded: sum(companies.filter((s) => graded("sector", s.sector) || graded("segment", s.key))) + gradedAlone("company"),
    companies_calculated: stabilityReady() ? classified : 0,
    funds: sum(FUND_SEGMENTS),
    funds_graded: sum(FUND_SEGMENTS.filter((s) => graded("fund_segment", s.key))) + gradedAlone("fund"),
  };
}

/** O catálogo de agora: sem os balanços, os segmentos vêm sem a calculada. */
function sectorsNow(): SealSector[] {
  if (stabilityReady()) return SECTORS;
  return SECTORS.map((sector) => ({ ...sector, segments: sector.segments.map((segment) => ({ ...segment, calculated: null })) }));
}

export function fakeSealSettings(): SealSettings {
  return {
    limits: LIMITS.map((spec) => {
      const value = valueOf(spec.key);
      return { ...spec, value, custom: value !== spec.default };
    }),
    grades: [...state.grades.values()],
    catalog: { sectors: sectorsNow(), fund_segments: FUND_SEGMENTS, market_loss_percent: stabilityReady() ? MARKET_LOSS_PERCENT : null },
    coverage: coverage(),
  };
}

const knownKey = (scope: SealScope, key: string): boolean => {
  if (scope === "sector") return SECTORS.some((s) => s.name === key);
  if (scope === "segment") return SECTORS.some((s) => s.segments.some((segment) => segment.key === key));
  if (scope === "fund_segment") return FUND_SEGMENTS.some((s) => s.key === key);
  return fakeSeal(key).level !== "none";
};

const specOf = (key: string) => LIMITS.find((l) => l.key === key);

/** Um limite pedido: a recusa, ou o valor que entra em `next` (gravar o padrão tira a linha). */
function applyLimit(next: Map<SealLimitKey, number>, key: string, value: number | null): string | null {
  const spec = specOf(key);
  if (!spec) return `Limite desconhecido: ${key}.`;
  if (value === null || value === spec.default) {
    next.delete(spec.key);
    return null;
  }
  const fits = value >= spec.min && value <= spec.max && (!spec.integer || Number.isInteger(value));
  if (!fits) return `${key} vai de ${spec.min} a ${spec.max}.`;
  next.set(spec.key, value);
  return null;
}

/** O primeiro par que se inverteu, se algum. */
function invertedPair(next: ReadonlyMap<SealLimitKey, number>): string | null {
  const at = (spec: LimitSpec) => next.get(spec.key) ?? spec.default;
  for (const [i, met] of LIMITS.entries()) {
    const caution = LIMITS[i + 1];
    if (met.role !== "met" || !caution) continue;
    const inverted = met.bound === "max" ? at(met) > at(caution) : at(met) < at(caution);
    if (inverted) return `Os limites de ${met.criterion} se inverteram.`;
  }
  return null;
}

/** Grava o pedido inteiro ou nada; devolve a mensagem da recusa. */
export function patchSeal(patch: SealPatch): string | null {
  const next = new Map(state.limits);
  const grades = patch.grades ?? [];
  const refusals = [
    ...Object.entries(patch.limits ?? {}).map(([key, value]) => applyLimit(next, key, value)),
    invertedPair(next),
    ...grades.map(({ scope, key, grade }) => (grade !== null && !knownKey(scope, key) ? `Não há ${scope} com a chave ${key}.` : null)),
  ];
  const refusal = refusals.find((message) => message !== null);
  if (refusal) return refusal;
  state.limits = next;
  for (const { scope, key, grade } of grades) setSealGrade(scope, key, grade);
  return null;
}

const GRADE_CYCLE: SealGrade[] = ["perennial", "intermediate", "unstable"];

/** Nota da pessoa em todos os setores: quem as deu antes de haver calculada. */
export function gradeEverySector() {
  for (const [i, sector] of SECTORS.entries()) setSealGrade("sector", sector.name, GRADE_CYCLE[i % 3] ?? "perennial");
}

/** Nota da pessoa em todos os segmentos de FII. */
export function gradeEveryFundSegment() {
  for (const [i, segment] of FUND_SEGMENTS.entries()) setSealGrade("fund_segment", segment.key, GRADE_CYCLE[i % 3] ?? "perennial");
}

/** Todos os setores e segmentos com nota (a demonstração "completa"). */
export function gradeEverything() {
  gradeEverySector();
  gradeEveryFundSegment();
}

/** Os códigos dos critérios de cada tipo, para os testes que varrem todos. */
export const CRITERIA_OF: Record<SealKind, readonly SealCriterionCode[]> = { company: COMPANY_CRITERIA, fund: FUND_CRITERIA };
