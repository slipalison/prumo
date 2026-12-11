import {
  OPEN_FILTER,
  paysIncome,
  type AssetCriteria,
  type AnswersOut,
  type BasketExclusion,
  type BasketFacets,
  type BasketSettings,
  type BasketSkip,
  type Candidate,
  type CandidateOrigin,
  type CandidatePayer,
  type CandidatesPage,
  type CriteriaItem,
  type CriteriaReading,
  type CriteriaScale,
  type RowCriteria,
  type RulerFilter,
  type RulerSort,
  type StudyMember,
} from "../api/basketTypes";
import type { EvidenceReason } from "../api/autoAnswersTypes";
import { scalesOf } from "../features/strategy/basketStory";
import type { BasketClassMembers, YieldMark } from "../api/strategyTypes";
import type { AssetClass } from "../api/types";

/*
 * A cesta pelos seus critérios no banco falso (testes e demonstração): a régua
 * de cada papel sai da contagem do semente, com as fórmulas da proposta
 * (§ 4.3.1: S, aderência, cobertura, intervalo da nota completa) e a regra de
 * seleção do § 4.3.4 (exclusões com motivo, ordem determinística, um por
 * emissor, teto por segmento, K por classe). Tickers e números FICTÍCIOS; os
 * papéis da carteira são os do banco falso de sempre.
 */

export type CandidateSeed = {
  symbol: string;
  name: string;
  asset_class: AssetClass;
  origin: CandidateOrigin;
  scale: CriteriaScale;
  yes: number;
  no: number;
  noData: number;
  out?: number;
  /** Quantas das regras na régua podem dizer Sim e quantas podem dizer Não (P⁺, P⁻). */
  canYes: number;
  canNo: number;
  questions: number;
  inPortfolio?: { asset_id: string; full_score: number; answered: number };
  liquidity: number | null;
  price: number | null;
  yield: number | null;
  yield12: number | null;
  windows: number;
  marks?: YieldMark[];
  /** Subsetor (ações), tipo e segmento (FIIs) ou índice (ETF): o teto da diversificação. */
  segment: string;
  /** Emissor: os quatro primeiros caracteres na B3; o CIK nos EUA. */
  issuer?: string;
  recovery?: boolean;
  reading?: CriteriaReading;
  /** Sem régua nenhuma: o motivo (BDR, sem dado da CVM). */
  reason?: EvidenceReason;
};

const B3_STOCKS: CandidateSeed[] = [
  {
    symbol: "ITSA4", name: "ITAUSA", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 6, no: 1, noData: 1, out: 1, canYes: 7, canNo: 7, questions: 20,
    inPortfolio: { asset_id: "a-itsa", full_score: 9, answered: 20 },
    liquidity: 410_000_000, price: 10.2, yield: 7.1, yield12: 7.8, windows: 5, segment: "Holdings Diversificadas",
  },
  {
    symbol: "FORT3", name: "FORTE INDÚSTRIA", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 7, no: 1, noData: 1, canYes: 8, canNo: 8, questions: 20, liquidity: 185_000_000, price: 42, yield: 4.6, yield12: 5.0, windows: 5,
    segment: "Motores, Compressores e Outros",
  },
  {
    symbol: "ALFA4", name: "ALFA ENERGIA", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 6, no: 1, noData: 2, canYes: 8, canNo: 8, questions: 20, liquidity: 64_000_000, price: 11.5, yield: 8.8, yield12: 9.2, windows: 5,
    segment: "Energia Elétrica",
  },
  {
    symbol: "ALFA3", name: "ALFA ENERGIA ON", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 6, no: 1, noData: 2, canYes: 8, canNo: 8, questions: 20, liquidity: 12_000_000, price: 12.1, yield: 8.4, yield12: 8.9, windows: 5,
    segment: "Energia Elétrica",
  },
  {
    symbol: "GAMA11", name: "GAMA TRANSMISSÃO", asset_class: "br_stocks", origin: "b3_unit", scale: "stocks",
    yes: 6, no: 2, noData: 1, canYes: 8, canNo: 8, questions: 20, liquidity: 88_000_000, price: 36.4, yield: 9.6, yield12: 9.9, windows: 5,
    segment: "Energia Elétrica",
  },
  {
    symbol: "VOLT3", name: "VOLT DISTRIBUIÇÃO", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 5, no: 2, noData: 2, canYes: 8, canNo: 8, questions: 20, liquidity: 40_000_000, price: 22, yield: 7.4, yield12: 3.9, windows: 5,
    marks: [{ code: "cut", value: 47 }], segment: "Energia Elétrica",
  },
  {
    symbol: "DELT3", name: "DELTA BANCO", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 5, no: 0, noData: 2, out: 2, canYes: 6, canNo: 6, questions: 20, liquidity: 410_000_000, price: 30.2, yield: 7.2, yield12: 7.8, windows: 5,
    segment: "Bancos",
  },
  {
    symbol: "BOVX11", name: "ETF IBOVESPA FICTÍCIO", asset_class: "br_stocks", origin: "b3_etf", scale: "etf",
    yes: 4, no: 0, noData: 1, out: 1, canYes: 5, canNo: 5, questions: 10, liquidity: 320_000_000, price: 128, yield: 0, yield12: 0, windows: 0,
    marks: [{ code: "never_paid" }], segment: "Ibovespa",
  },
  {
    symbol: "HOLD4", name: "HOLD PARTICIPAÇÕES", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 3, no: 3, noData: 1, out: 2, canYes: 6, canNo: 6, questions: 20, liquidity: 150_000_000, price: 9.9, yield: 6.9, yield12: 7.1, windows: 5,
    segment: "Holdings Diversificadas",
  },
  {
    symbol: "BETA3", name: "BETA VAREJO", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 1, no: 4, noData: 2, canYes: 8, canNo: 8, questions: 20, liquidity: 21_000_000, price: 7.8, yield: 1.2, yield12: 1.1, windows: 5,
    segment: "Tecidos, Vestuário e Calçados",
  },
  {
    symbol: "RECU3", name: "RECUPERA SA", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 2, no: 1, noData: 3, canYes: 8, canNo: 8, questions: 20, liquidity: 900_000, price: 0.84, yield: 0, yield12: 0, windows: 5,
    marks: [{ code: "stopped" }], segment: "Construção Civil", recovery: true,
  },
  {
    symbol: "NOVA3", name: "NOVA TECNOLOGIA", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 1, no: 0, noData: 8, canYes: 8, canNo: 8, questions: 20, liquidity: 2_400_000, price: 18.3, yield: null, yield12: null, windows: 0,
    marks: [{ code: "history_pending" }], segment: "Programas e Serviços", reading: "pending",
  },
  {
    symbol: "BDRX34", name: "BDR FICTÍCIO", asset_class: "br_stocks", origin: "b3_stock", scale: "stocks",
    yes: 0, no: 0, noData: 0, out: 9, canYes: 0, canNo: 0, questions: 20, liquidity: 5_000_000, price: 54, yield: 1.1, yield12: 1.0, windows: 5,
    segment: "Exterior", reason: "not_listed_on_b3",
  },
];

const B3_FUNDS: CandidateSeed[] = [
  {
    symbol: "KNRI11", name: "KINEA RENDA IMOBILIÁRIA", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 5, no: 1, noData: 1, canYes: 6, canNo: 7, questions: 18, inPortfolio: { asset_id: "a-knri", full_score: 8, answered: 18 },
    liquidity: 9_500_000, price: 150, yield: 8.2, yield12: 8.6, windows: 5, segment: "Tijolo · Híbrido",
  },
  {
    symbol: "HGLG11", name: "CSHG LOGÍSTICA", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 5, no: 1, noData: 1, canYes: 6, canNo: 7, questions: 18, inPortfolio: { asset_id: "a-hglg", full_score: -2, answered: 18 },
    liquidity: 11_000_000, price: 140.8, yield: 8.0, yield12: 8.3, windows: 5, segment: "Tijolo · Logística",
  },
  {
    symbol: "FAKE11", name: "FII FAKE LOGÍSTICA", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 6, no: 0, noData: 1, canYes: 6, canNo: 7, questions: 18, liquidity: 12_000_000, price: 95, yield: 11.1, yield12: 12.6, windows: 5,
    marks: [{ code: "grew", value: 22 }], segment: "Tijolo · Logística",
  },
  {
    symbol: "LOGI11", name: "FII LOGÍSTICA SUL", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 5, no: 0, noData: 2, canYes: 6, canNo: 7, questions: 18, liquidity: 4_200_000, price: 88, yield: 9.4, yield12: 9.8, windows: 5,
    segment: "Tijolo · Logística",
  },
  {
    symbol: "ARMZ11", name: "FII ARMAZÉNS", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 5, no: 0, noData: 2, canYes: 6, canNo: 7, questions: 18, liquidity: 2_800_000, price: 72, yield: 9.1, yield12: 9.3, windows: 4,
    marks: [{ code: "short_history", value: 4 }], segment: "Tijolo · Logística",
  },
  {
    symbol: "PAPL11", name: "FII PAPEL RECEBÍVEIS", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 4, no: 1, noData: 2, canYes: 6, canNo: 7, questions: 18, liquidity: 18_500_000, price: 9.6, yield: 12.4, yield12: 13.6, windows: 5,
    segment: "Papel · Títulos e Valores Mobiliários",
  },
  {
    symbol: "HIBR11", name: "FII HÍBRIDO RENDA", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 4, no: 1, noData: 2, canYes: 6, canNo: 7, questions: 18, liquidity: 5_600_000, price: 101.2, yield: 10.1, yield12: 10.6, windows: 5,
    segment: "Híbrido · Multicategoria",
  },
  {
    symbol: "TIJO11", name: "FII TIJOLO LAJES", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 3, no: 2, noData: 2, canYes: 6, canNo: 7, questions: 18, liquidity: 3_100_000, price: 61.5, yield: 8.8, yield12: 9.4, windows: 5,
    segment: "Tijolo · Lajes Corporativas",
  },
  {
    symbol: "FOFS11", name: "FII FUNDO DE FUNDOS", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 3, no: 1, noData: 1, out: 2, canYes: 4, canNo: 5, questions: 18, liquidity: 600_000, price: 82.4, yield: 10.6, yield12: 11.8, windows: 5,
    segment: "Fundo de fundos · Multicategoria",
  },
  {
    symbol: "NOVO11", name: "FII NOVO", asset_class: "br_reits", origin: "b3_fund", scale: "real_estate",
    yes: 2, no: 0, noData: 4, canYes: 6, canNo: 7, questions: 18, liquidity: 150_000, price: 10.1, yield: 0, yield12: 0.6, windows: 0,
    marks: [{ code: "insufficient_history" }], segment: "Sem tipo", reading: "pending",
  },
];

const INTL: CandidateSeed[] = [
  {
    symbol: "ACME", name: "ACME CORP (EUA)", asset_class: "intl_stocks", origin: "us_stock", scale: "us_stocks",
    yes: 5, no: 1, noData: 1, out: 2, canYes: 6, canNo: 6, questions: 20, liquidity: 2_100_000_000, price: 182.5, yield: 1.1, yield12: 1.2, windows: 5,
    segment: "SIC 35", issuer: "0000001",
  },
  {
    symbol: "WIDG", name: "WIDGET TOTAL MARKET ETF (EUA)", asset_class: "intl_stocks", origin: "us_etf", scale: "us_etf",
    yes: 5, no: 0, noData: 1, out: 2, canYes: 6, canNo: 6, questions: 10, liquidity: 4_800_000_000, price: 268, yield: 1.0, yield12: 1.1, windows: 5,
    segment: "Índice amplo dos EUA", issuer: "0000002",
  },
  {
    symbol: "IVVX11", name: "ETF S&P 500 FICTÍCIO (B3)", asset_class: "intl_stocks", origin: "b3_etf", scale: "etf",
    yes: 4, no: 0, noData: 1, out: 1, canYes: 5, canNo: 5, questions: 10, liquidity: 95_000_000, price: 342, yield: 0, yield12: 0, windows: 0,
    marks: [{ code: "never_paid" }], segment: "S&P 500",
  },
  {
    symbol: "SECX", name: "SEC DESLIGADA INC (EUA)", asset_class: "intl_stocks", origin: "us_stock", scale: "us_stocks",
    yes: 0, no: 0, noData: 0, out: 9, canYes: 0, canNo: 0, questions: 20, liquidity: 900_000_000, price: 51, yield: 2.2, yield12: 2.4, windows: 5,
    segment: "SIC 73", issuer: "0000003", reading: "sec_disabled", reason: "sec_disabled",
  },
  {
    symbol: "PEND", name: "PENDENTE HOLDINGS (EUA)", asset_class: "intl_stocks", origin: "us_stock", scale: "us_stocks",
    yes: 0, no: 0, noData: 7, out: 2, canYes: 6, canNo: 6, questions: 20, liquidity: null, price: null, yield: null, yield12: null, windows: 0,
    marks: [{ code: "history_pending" }], segment: "SIC 28", issuer: "0000004", reading: "pending",
  },
];

const US_REITS: CandidateSeed[] = [
  {
    symbol: "RLTY", name: "REALTY TRUST (EUA)", asset_class: "us_reits", origin: "us_reit", scale: "us_reits",
    yes: 4, no: 1, noData: 1, out: 1, canYes: 5, canNo: 6, questions: 18, liquidity: 380_000_000, price: 58.3, yield: 3.9, yield12: 4.1, windows: 5,
    segment: "REIT sem tipo", issuer: "0000005",
  },
];

/** Todas as sementes, por classe (as quatro origens). */
export const CANDIDATE_SEEDS: Record<AssetClass, CandidateSeed[]> = {
  br_stocks: B3_STOCKS,
  br_reits: B3_FUNDS,
  intl_stocks: INTL,
  us_reits: US_REITS,
  crypto: [],
  fixed_income: [],
  intl_fixed_income: [],
};

export const DEFAULT_SETTINGS: BasketSettings = { basket_size: 5, min_liquidity: 1_000_000, max_per_segment: 2 };

const round1 = (v: number) => Math.round(v * 10) / 10;

/** Quem está na régua: as que respondem e as sem dado (as de fora da régua não contam). */
const rulesOf = (seed: CandidateSeed) => seed.yes + seed.no + seed.noData;

function adherenceOf(seed: CandidateSeed): number | null {
  const scale = seed.canYes + seed.canNo;
  if (rulesOf(seed) === 0 || scale === 0) return null;
  return round1(((seed.yes - seed.no + seed.canNo) / scale) * 100);
}

function coverageOf(seed: CandidateSeed): number {
  const rules = rulesOf(seed);
  return rules === 0 ? 0 : round1(((seed.yes + seed.no) / rules) * 100);
}

/** Cobertura no mínimo: 50% e 3 respondidas. */
function sufficient(seed: CandidateSeed): boolean {
  return rulesOf(seed) > 0 && coverageOf(seed) >= 50 && seed.yes + seed.no >= 3;
}

/** Perguntas que só a pessoa responde: o questionário menos o que o dado público respondeu. */
function unansweredOf(seed: CandidateSeed): number {
  return Math.max(0, seed.questions - seed.yes - seed.no);
}

/**
 * Se o papel paga proventos, como `payer()` do servidor (`domain/strategy/payer.rs`):
 * sem leitura do provento, `unknown`; a marca `never_paid` ou `stopped` vence;
 * 12 meses acima de zero paga (`young` se o histórico é curto); zero sem marca
 * de dúvida parou.
 */
export function payerOf(seed: CandidateSeed): CandidatePayer {
  if (seed.yield === null && seed.yield12 === null) return "unknown";
  const has = (code: string) => (seed.marks ?? []).some((m) => m.code === code);
  if (has("never_paid")) return "never_paid";
  if (has("stopped")) return "stopped";
  if ((seed.yield12 ?? 0) <= 0) return has("no_source_history") || has("sources_disagree") ? "unknown" : "stopped";
  return has("insufficient_history") ? "young" : "pays";
}

/** O motivo de renda que tira da cesta num objetivo de renda: só quem paga fica (o novo sai pelo histórico curto). */
function incomeExclusion(payer: CandidatePayer): BasketExclusion | null {
  switch (payer) {
    case "pays":
      return null;
    case "young":
      return "insufficient_history";
    case "unknown":
      return "no_income_data";
    default:
      return "stopped";
  }
}

function exclusionOf(seed: CandidateSeed, settings: BasketSettings, income: boolean): BasketExclusion | null {
  const s = seed.yes - seed.no;
  if (rulesOf(seed) === 0) return "no_calculable_score";
  if (!sufficient(seed)) return "insufficient_data";
  if (s < 0) return "negative_calculable_score";
  if (seed.inPortfolio && seed.inPortfolio.full_score < 0) return "negative_full_score";
  if (seed.price === null) return "no_price";
  if ((seed.liquidity ?? 0) < settings.min_liquidity) return "low_liquidity";
  if (seed.recovery) return "judicial_recovery";
  return income ? incomeExclusion(payerOf(seed)) : null;
}

/** O emissor da regra "um por emissor": os quatro primeiros caracteres na B3; o CIK nos EUA. */
const issuerOf = (seed: CandidateSeed) => seed.issuer ?? seed.symbol.slice(0, 4);

/** A ordem da regra (§ 4.3.4, passo 3): aderência ↓, cobertura ↓, carteira antes, liquidez ↓, ticker ↑. */
function byRule(a: CandidateSeed, b: CandidateSeed): number {
  return (
    (adherenceOf(b) ?? -1) - (adherenceOf(a) ?? -1) ||
    coverageOf(b) - coverageOf(a) ||
    Number(Boolean(b.inPortfolio)) - Number(Boolean(a.inPortfolio)) ||
    (b.liquidity ?? 0) - (a.liquidity ?? 0) ||
    a.symbol.localeCompare(b.symbol)
  );
}

function candidateOf(seed: CandidateSeed, excluded: BasketExclusion | null, skipped: BasketSkip | null, rank: number | null): Candidate {
  const s = seed.yes - seed.no;
  const unanswered = unansweredOf(seed);
  return {
    symbol: seed.symbol,
    market: seed.origin.startsWith("us_") ? "us" : "b3",
    name: seed.name,
    asset_class: seed.asset_class,
    origin: seed.origin,
    in_portfolio: Boolean(seed.inPortfolio),
    asset_id: seed.inPortfolio?.asset_id ?? null,
    scale: seed.scale,
    yes: seed.yes,
    no: seed.no,
    no_data: seed.noData,
    out_of_scale: seed.out ?? 0,
    calculable_score: s,
    adherence_percent: adherenceOf(seed),
    coverage_percent: coverageOf(seed),
    full_score: seed.inPortfolio?.full_score ?? null,
    full_score_range: seed.inPortfolio ? null : [s - unanswered, s + unanswered],
    unanswered,
    questions: seed.questions,
    liquidity: seed.liquidity,
    price: seed.price,
    currency: seed.origin.startsWith("us_") ? "USD" : "BRL",
    yield_percent: seed.yield,
    yield_12m_percent: seed.yield12,
    windows: seed.windows,
    income_pending: false,
    marks: seed.marks ?? [],
    selected: rank !== null,
    rank,
    excluded_reason: excluded,
    skipped,
    reading: seed.reading ?? "ready",
    payer: payerOf(seed),
  };
}

/** O passo 4: quem é pulado por emissor, por segmento ou porque a cesta já tem K. */
function skipOf(seed: CandidateSeed, taken: readonly CandidateSeed[], settings: BasketSettings): BasketSkip | null {
  if (taken.length >= settings.basket_size) return { code: "basket_full" };
  const sameIssuer = taken.find((t) => issuerOf(t) === issuerOf(seed));
  if (sameIssuer) return { code: "same_issuer", as: sameIssuer.symbol };
  if (seed.scale === "etf" || seed.scale === "us_etf") {
    const sameIndex = taken.find((t) => t.segment === seed.segment && (t.scale === "etf" || t.scale === "us_etf"));
    if (sameIndex) return { code: "index_taken", as: sameIndex.symbol };
    return null;
  }
  if (taken.filter((t) => t.segment === seed.segment).length >= settings.max_per_segment) return { code: "segment_full", segment: seed.segment };
  return null;
}

/** A régua inteira de uma classe, na ordem da regra, com quem entrou, quem foi pulado e quem ficou fora. */
export function selectBasket(seeds: readonly CandidateSeed[], settings: BasketSettings, income: boolean): Candidate[] {
  const ordered = [...seeds].sort(byRule);
  const taken: CandidateSeed[] = [];
  const rows: Candidate[] = [];
  for (const seed of ordered) {
    const excluded = exclusionOf(seed, settings, income);
    if (excluded) {
      rows.push(candidateOf(seed, excluded, null, null));
      continue;
    }
    const skipped = skipOf(seed, taken, settings);
    if (skipped) {
      rows.push(candidateOf(seed, null, skipped, null));
      continue;
    }
    taken.push(seed);
    rows.push(candidateOf(seed, null, null, taken.length));
  }
  return rows;
}

/** O que a consulta pede além da classe: os filtros, a ordem (`null`: a da regra) e a página (sem ela, a régua inteira numa página). */
export type RulerQuery = { filter: RulerFilter; page: number; pageSize: number; sort?: RulerSort | null };

const OPEN_QUERY: RulerQuery = { filter: OPEN_FILTER, page: 1, pageSize: 500 };

/** As chaves de `sort` da régua e a primeira direção de cada uma (sem `direction`), como o servidor (§ 6.1). */
export const RULER_SORT_KEYS: Readonly<Record<string, RulerSort["direction"]>> = {
  rule: "asc",
  symbol: "asc",
  no: "desc",
  adherence: "desc",
  full_score: "desc",
  yield: "desc",
  yield_12m: "desc",
  liquidity: "desc",
};

/** Tem régua: alguma parte calculável (o servidor manda `criteria` nulo para quem não tem). */
const hasRuler = (row: Candidate) => row.excluded_reason !== "no_calculable_score";

/**
 * Passa no filtro de respostas: com régua e nenhum Não, ou membro, ou da
 * carteira (decisão do dono 2). Sem régua não é "sem nenhum Não": sai, e a
 * frase conta à parte (`answers_out.no_criteria`).
 */
function keepsAnswers(row: Candidate, filter: RulerFilter): boolean {
  return filter.answers === "all" || row.selected || row.in_portfolio || (hasRuler(row) && row.no === 0);
}

/** O que o filtro de respostas tira, por quê: com algum Não ou sem régua. */
function answersOut(rows: readonly Candidate[]): AnswersOut {
  const out = rows.filter((r) => !keepsAnswers(r, { ...OPEN_FILTER, answers: "without_no" }));
  return { with_no: out.filter(hasRuler).length, no_criteria: out.filter((r) => !hasRuler(r)).length };
}

/** Os filtros da régua, com E, como o servidor (contrato do brief de 2026-12-09). */
function keeps(row: Candidate, filter: RulerFilter): boolean {
  const q = filter.q.trim().toLowerCase();
  return (
    keepsAnswers(row, filter) &&
    (filter.payer === "all" || paysIncome(row.payer)) &&
    (filter.holding === "all" || (filter.holding === "in") === row.in_portfolio) &&
    (filter.status === "all" || (filter.status === "members") === row.selected) &&
    (filter.reason === null || (!row.selected && !row.skipped && row.excluded_reason === filter.reason)) &&
    (q === "" || row.symbol.toLowerCase().includes(q) || row.name.toLowerCase().includes(q))
  );
}

/** O grupo da linha na ordem da regra: membros, elegíveis que sobraram (cesta cheia), pulados, de fora. */
function ruleGroup(row: Candidate): number {
  if (row.selected) return 0;
  if (row.skipped?.code === "basket_full") return 1;
  return row.skipped ? 2 : 3;
}

/** Texto como o servidor compara: sem acento nem caixa, com os números em ordem natural (BOVA9 antes de BOVA10). */
const naturalText = new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true });

/** O número que cada chave compara, como o servidor: sem régua, `no`, aderência e nota possível são nulos. */
function sortValue(row: Candidate, key: string, position: number): number | string | null {
  switch (key) {
    case "rule":
      return position;
    case "symbol":
      return row.symbol;
    case "no":
      return hasRuler(row) ? row.no : null;
    case "adherence":
      return row.adherence_percent;
    case "full_score":
      if (!hasRuler(row)) return null;
      return row.in_portfolio ? row.full_score : (row.full_score_range?.[1] ?? null);
    case "yield":
      return row.yield_percent;
    case "yield_12m":
      return row.yield_12m_percent;
    default:
      return row.liquidity;
  }
}

/**
 * A ordem da régua, como o servidor: primeiro a da regra (`rule_positions`),
 * os grupos na ordem acima e dentro de cada um a da caminhada (aderência,
 * cobertura, carteira antes, liquidez, ticker), que é a de `selectBasket`.
 * Com `sort`, a ordem pedida sobre ela (estável: o empate fica na ordem da
 * regra), com o nulo no fim nos dois sentidos. Antes da página.
 */
function ordered(rows: readonly Candidate[], sort: RulerSort | null): Candidate[] {
  const byRule = [...rows].sort((a, b) => ruleGroup(a) - ruleGroup(b));
  if (!sort) return byRule;
  const sign = sort.direction === "asc" ? 1 : -1;
  const keyed = byRule.map((row, position) => ({ row, value: sortValue(row, sort.sort, position) }));
  keyed.sort((a, b) => {
    if (a.value === null || b.value === null) return a.value === b.value ? 0 : a.value === null ? 1 : -1;
    const diff = typeof a.value === "string" && typeof b.value === "string" ? naturalText.compare(a.value, b.value) : Number(a.value) - Number(b.value);
    return sign * diff;
  });
  return keyed.map((entry) => entry.row);
}

/** As contagens da classe inteira, sem filtro (`facets`): cada chip conta o que ele manteria, como o servidor. */
export function facetsOf(rows: readonly Candidate[]): BasketFacets {
  const reasons = new Map<string, number>();
  for (const r of rows) {
    if (!r.selected && !r.skipped && r.excluded_reason) reasons.set(r.excluded_reason, (reasons.get(r.excluded_reason) ?? 0) + 1);
  }
  return {
    total: rows.length,
    members: rows.filter((r) => r.selected).length,
    in_portfolio: rows.filter((r) => r.in_portfolio).length,
    without_no: rows.filter((r) => keepsAnswers(r, { ...OPEN_FILTER, answers: "without_no" })).length,
    paying: rows.filter((r) => paysIncome(r.payer)).length,
    answers_out: answersOut(rows),
    answers_out_paying: answersOut(rows.filter((r) => paysIncome(r.payer))),
    reasons: [...reasons].map(([key, count]) => ({ key, count })).sort((a, b) => b.count - a.count || a.key.localeCompare(b.key)),
    scales: scalesOf(rows),
  };
}

/** A página do `GET /strategies/candidates` para uma classe: filtra, ordena e corta a página. */
export function candidatesPage(
  assetClass: AssetClass,
  seeds: readonly CandidateSeed[],
  settings: BasketSettings,
  objectiveId: string | null,
  income: boolean,
  query: RulerQuery = OPEN_QUERY,
): CandidatesPage {
  const rows = selectBasket(seeds, settings, income);
  const matched = ordered(
    rows.filter((r) => keeps(r, query.filter)),
    query.sort ?? null,
  );
  const start = (query.page - 1) * query.pageSize;
  return {
    asset_class: assetClass,
    objective_id: objectiveId,
    settings,
    total: rows.length,
    members: rows.filter((r) => r.selected).length,
    matched: matched.length,
    facets: facetsOf(rows),
    page: query.page,
    page_size: query.pageSize,
    as_of: seeds.length > 0 ? "2026-12-04" : null,
    rows: query === OPEN_QUERY ? rows : matched.slice(start, start + query.pageSize),
  };
}

/** Os membros de fora da carteira (`study` do `POST /plans`), sem valor. */
export function studyOf(rows: readonly Candidate[]): StudyMember[] {
  return rows
    .filter((r) => r.selected && !r.in_portfolio && r.adherence_percent !== null && r.full_score_range !== null)
    .map((r) => ({
      symbol: r.symbol,
      market: r.market,
      name: r.name,
      asset_class: r.asset_class,
      origin: r.origin,
      scale: r.scale,
      adherence_percent: r.adherence_percent ?? 0,
      calculable_score: r.calculable_score,
      answered: r.yes + r.no,
      rules: r.yes + r.no + r.no_data,
      questions: r.questions,
      full_score_range: r.full_score_range ?? [0, 0],
      unanswered: r.unanswered,
      reading: r.reading,
    }));
}

/** A régua de uma linha do Rastreador, pela semente do mesmo papel. */
export function rowCriteriaOf(seed: CandidateSeed): RowCriteria {
  return {
    yes: seed.yes,
    no: seed.no,
    no_data: seed.noData,
    out_of_scale: seed.out ?? 0,
    adherence_percent: adherenceOf(seed),
    coverage_percent: coverageOf(seed),
    sufficient: sufficient(seed),
    in_portfolio: Boolean(seed.inPortfolio),
    full_score: seed.inPortfolio?.full_score ?? null,
  };
}

/** Uma semente pelo símbolo, em qualquer classe. */
export function seedOf(symbol: string): CandidateSeed | undefined {
  return Object.values(CANDIDATE_SEEDS)
    .flat()
    .find((s) => s.symbol === symbol.toUpperCase());
}

/** As perguntas fictícias de cada régua (o texto é de exemplo, como a pessoa escreveria). */
const PROMPTS: Record<CriteriaScale, Array<{ rule: string; prompt: string }>> = {
  stocks: [
    { rule: "roe_above_5_history", prompt: "A empresa teve ROE acima de 5% nos últimos anos, sem ano negativo?" },
    { rule: "growth_5y_above_5", prompt: "Receita ou lucro cresceram mais de 5% ao ano?" },
    { rule: "net_debt_ebitda_below_2_5y", prompt: "A dívida ficou abaixo de 2 vezes o EBITDA nos últimos 5 anos?" },
    { rule: "founded_30_years", prompt: "A empresa existe há mais de 30 anos?" },
    { rule: "dividend_history_5y", prompt: "Pagou proventos em cada um dos últimos 5 anos?" },
    { rule: "state_control", prompt: "A empresa é livre de controle estatal?" },
    { rule: "profit_4_of_5_years", prompt: "Deu lucro em 4 dos últimos 5 anos?" },
    { rule: "roe_average_5y_above_10", prompt: "O ROE médio passou de 10%?" },
    { rule: "net_debt_ebitda_below_2", prompt: "A dívida está abaixo de 2 vezes o EBITDA hoje?" },
  ],
  real_estate: [
    { rule: "vacancy_below_10", prompt: "A vacância está abaixo de 10%?" },
    { rule: "price_to_book_below_1", prompt: "O P/VP está abaixo de 1?" },
    { rule: "liquidity_above_1m", prompt: "Negocia mais de R$ 1 milhão por dia?" },
    { rule: "more_than_5_properties", prompt: "Tem mais de 5 imóveis?" },
    { rule: "consistent_income_4y", prompt: "Pagou rendimento quase todo mês nos últimos 4 anos?" },
    { rule: "yield_vs_type_median", prompt: "O DY está na mediana dos fundos do mesmo tipo ou acima?" },
    { rule: "single_property_dependence", prompt: "O fundo não depende de um imóvel só?" },
  ],
  etf: [
    { rule: "etf_fee_max", prompt: "A taxa total é de até 0,30% ao ano?" },
    { rule: "etf_tracking_12m", prompt: "Ficou até 1 p.p. atrás do índice em 12 meses?" },
    { rule: "etf_net_assets_min", prompt: "O patrimônio passa de 100 milhões?" },
    { rule: "etf_age_min", prompt: "Existe há 3 anos ou mais?" },
    { rule: "etf_volume_30d_min", prompt: "Negocia mais de R$ 1 milhão por dia?" },
    { rule: "etf_holdings_min", prompt: "Tem pelo menos 50 ativos na carteira?" },
  ],
  us_stocks: [],
  us_reits: [],
  us_etf: [],
};

/** As réguas dos EUA usam as mesmas perguntas (a fonte é que muda: SEC, Yahoo). */
function promptsOf(scale: CriteriaScale) {
  if (scale === "us_stocks") return PROMPTS.stocks;
  if (scale === "us_reits") return PROMPTS.real_estate;
  if (scale === "us_etf") return PROMPTS.etf;
  return PROMPTS[scale];
}

const YES_EVIDENCE = { source: "cvm_annual", period: { from: "2021", to: "2025" }, facts: [{ label: "ROE médio", value: "0.162", unit: "percent", key: true }], reason: null } as const;
const NO_EVIDENCE = { source: "cvm_annual", period: { from: "2021", to: "2025" }, facts: [{ label: "Dívida líquida/EBITDA", value: "2.6", unit: "multiple", key: true }], reason: null } as const;

/** A folha "De onde vem" de uma semente: Sim, Não, sem dado e fora da régua, na ordem das perguntas. */
export function assetCriteriaOf(seed: CandidateSeed): AssetCriteria {
  const prompts = promptsOf(seed.scale);
  const us = seed.origin.startsWith("us_");
  const plan: Array<{ answer: boolean | null; inScale: boolean }> = [
    ...Array.from({ length: seed.yes }, () => ({ answer: true, inScale: true })),
    ...Array.from({ length: seed.no }, () => ({ answer: false, inScale: true })),
    ...Array.from({ length: seed.noData }, () => ({ answer: null, inScale: true })),
    ...Array.from({ length: seed.out ?? 0 }, () => ({ answer: null, inScale: false })),
  ];
  const blankReason: EvidenceReason = seed.reading === "pending" ? "pending" : "missing_figure";
  const outReason: EvidenceReason = seed.reason ?? (us ? "no_control_data_us" : "not_applicable");
  const items: CriteriaItem[] = plan.map((step, i) => {
    const prompt = prompts[i % Math.max(1, prompts.length)] ?? { rule: `rule_${i}`, prompt: `Pergunta ${i + 1}` };
    let evidence: CriteriaItem["evidence"];
    if (step.answer === true) evidence = { ...YES_EVIDENCE, source: us ? "sec_annual" : "cvm_annual", facts: [...YES_EVIDENCE.facts], period: { ...YES_EVIDENCE.period } };
    else if (step.answer === false) evidence = { ...NO_EVIDENCE, source: us ? "sec_annual" : "cvm_annual", facts: [...NO_EVIDENCE.facts], period: { ...NO_EVIDENCE.period } };
    else evidence = { source: "none", period: null, facts: [], reason: step.inScale ? blankReason : outReason };
    return { question_id: `q-${seed.symbol.toLowerCase()}-${i}`, prompt: prompt.prompt, rule: prompt.rule, answer: step.answer, in_scale: step.inScale, evidence };
  });
  const unanswered = unansweredOf(seed);
  const s = seed.yes - seed.no;
  return {
    symbol: seed.symbol,
    market: us ? "us" : "b3",
    scale: seed.scale,
    in_portfolio: Boolean(seed.inPortfolio),
    asset_id: seed.inPortfolio?.asset_id ?? null,
    yes: seed.yes,
    no: seed.no,
    no_data: seed.noData,
    out_of_scale: seed.out ?? 0,
    adherence_percent: adherenceOf(seed),
    coverage_percent: coverageOf(seed),
    sufficient: sufficient(seed),
    calculable_score: s,
    full_score: seed.inPortfolio?.full_score ?? null,
    full_score_range: seed.inPortfolio ? null : [s - unanswered, s + unanswered],
    unanswered,
    questions: seed.questions,
    reading: seed.reading ?? "ready",
    reason: null,
    items,
    computed_at: "2026-12-04T23:00:00Z",
    off_class: null,
  };
}

/** Quantos membros a cesta de uma classe tem, quantos estão fora da carteira e quantos a régua mediu (a célula do quadro). */
export function basketMembersOf(assetClass: AssetClass, seeds: readonly CandidateSeed[], settings: BasketSettings, income = false): BasketClassMembers {
  const rows = selectBasket(seeds, settings, income);
  const chosen = rows.filter((r) => r.selected);
  return { asset_class: assetClass, members: chosen.length, outside: chosen.filter((r) => !r.in_portfolio).length, total: rows.length };
}
