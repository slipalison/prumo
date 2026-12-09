import type { Evidence } from "./autoAnswersTypes";
import type {
  AssetCriteria,
  BasketSkip,
  Candidate,
  CandidateOrigin,
  CandidatesPage,
  CriteriaCounts,
  CriteriaItem,
  CriteriaMarket,
  CriteriaScale,
  RowCriteria,
  StudyMember,
} from "./basketTypes";
import type { WireAssetCriteria, WireBasket, WireCandidate, WireCandidatesPage, WireCriteria, WireKind, WireQuestion, WireScale, WireSkip, WireStudy } from "./basketWire";
import type { BasketClassMembers } from "./strategyTypes";
import type { AssetClass } from "./types";

/*
 * Da cesta e da régua como o servidor as manda (`basketWire.ts`, contrato da
 * H-back) para a forma que as telas leem (`basketTypes.ts`). Nada aqui
 * calcula número novo: só reorganiza (a origem sai do mercado e do tipo; a
 * régua dos EUA, do mercado e da família; as perguntas sem resposta, do
 * questionário menos as respondidas).
 */

const NO_COUNTS: CriteriaCounts = { yes: 0, no: 0, no_data: 0, out_of_scale: 0 };

/** O tipo de quem está só na carteira sem tipo conhecido (`kind: null`): a família da classe. */
function kindOf(kind: WireKind | null, assetClass: AssetClass): WireKind {
  if (kind) return kind;
  if (assetClass === "br_reits") return "fund";
  if (assetClass === "us_reits") return "reit";
  return "stock";
}

/** As quatro origens da cesta, pelo mercado, pelo tipo e pela classe. */
export function originOf(market: CriteriaMarket, wireKind: WireKind | null, assetClass: AssetClass): CandidateOrigin {
  const kind = kindOf(wireKind, assetClass);
  if (market === "us") {
    if (kind === "etf") return "us_etf";
    return kind === "reit" || assetClass === "us_reits" ? "us_reit" : "us_stock";
  }
  const b3: Record<WireKind, CandidateOrigin> = { stock: "b3_stock", unit: "b3_unit", fund: "b3_fund", etf: "b3_etf", reit: "b3_fund" };
  return b3[kind];
}

/** A régua: na B3 a família que o servidor manda; nos EUA, a mesma família no questionário dos EUA. */
export function scaleOf(market: CriteriaMarket, scale: WireScale): CriteriaScale {
  if (market === "b3") return scale;
  const us: Record<WireScale, CriteriaScale> = { stocks: "us_stocks", real_estate: "us_reits", etf: "us_etf" };
  return us[scale];
}

/** A régua de quem não tem questionário: a família do tipo do papel (só para o nome). */
function fallbackScale(market: CriteriaMarket, kind: WireKind | null, assetClass: AssetClass): CriteriaScale {
  const family: Record<WireKind, WireScale> = { stock: "stocks", unit: "stocks", fund: "real_estate", reit: "real_estate", etf: "etf" };
  return scaleOf(market, family[kindOf(kind, assetClass)]);
}

function countsOf(criteria: WireCriteria | null): CriteriaCounts {
  if (!criteria) return NO_COUNTS;
  return { yes: criteria.yes, no: criteria.no, no_data: criteria.no_data, out_of_scale: criteria.out_of_scale };
}

function rangeOf(criteria: WireCriteria | null): [number, number] | null {
  const range = criteria?.full_score_range ?? null;
  return range ? [range.min, range.max] : null;
}

/** As perguntas que só a pessoa responde: o questionário menos o que o dado respondeu. */
function unansweredOf(criteria: WireCriteria | null): number {
  return criteria ? Math.max(0, criteria.questions - criteria.answered) : 0;
}

function skipOf(row: WireCandidate): BasketSkip | null {
  if (row.status === "eligible") return { code: "basket_full" };
  const skip: WireSkip | null = row.skipped_reason;
  if (!skip) return null;
  switch (skip.code) {
    case "same_issuer":
      return { code: "same_issuer", as: skip.same_issuer_as };
    case "segment_full":
      return { code: "segment_full", segment: skip.segment };
    case "same_index":
      return { code: "index_taken", as: skip.same_index_as };
  }
}

/** Uma linha da régua de uma classe. */
export function candidateOf(row: WireCandidate): Candidate {
  const c = row.criteria;
  return {
    ...countsOf(c),
    symbol: row.symbol,
    market: row.market,
    name: row.name,
    asset_class: row.asset_class,
    origin: originOf(row.market, row.kind, row.asset_class),
    in_portfolio: row.in_portfolio,
    asset_id: row.asset_id,
    scale: c ? scaleOf(row.market, c.scale) : fallbackScale(row.market, row.kind, row.asset_class),
    calculable_score: c?.calculable_score ?? 0,
    adherence_percent: c?.adherence_percent ?? null,
    coverage_percent: c?.coverage_percent ?? 0,
    full_score: c?.full_score ?? null,
    full_score_range: rangeOf(c),
    unanswered: unansweredOf(c),
    questions: c?.questions ?? 0,
    liquidity: row.liquidity,
    price: row.price,
    currency: row.market === "us" ? "USD" : "BRL",
    yield_percent: row.yield_percent,
    yield_12m_percent: row.yield_12m_percent,
    windows: row.years,
    income_pending: row.income_pending,
    marks: row.marks,
    selected: row.selected,
    rank: row.rank,
    excluded_reason: row.excluded_reason,
    skipped: skipOf(row),
    reading: row.reading ?? "ready",
    payer: row.payer ?? null,
  };
}

export function candidatesPageOf(page: WireCandidatesPage): CandidatesPage {
  return {
    asset_class: page.asset_class,
    objective_id: page.objective_id,
    settings: page.settings,
    total: page.total,
    members: page.members,
    // O servidor de antes não filtra: tudo o que ele manda passa.
    matched: page.matched ?? page.total,
    facets: page.facets ?? null,
    page: page.page,
    page_size: page.page_size,
    as_of: null,
    rows: page.rows.map(candidateOf),
  };
}

/** A régua de uma linha do Rastreador (`null`: sem questionário para o papel). */
export function rowCriteriaOf(criteria: WireCriteria | null | undefined): RowCriteria | null {
  if (!criteria) return null;
  return {
    ...countsOf(criteria),
    adherence_percent: criteria.adherence_percent,
    coverage_percent: criteria.coverage_percent ?? 0,
    sufficient: criteria.sufficient,
    in_portfolio: criteria.in_portfolio,
    full_score: criteria.full_score,
  };
}

/** Um membro de fora em "Para estudar". */
export function studyOf(row: WireStudy): StudyMember {
  const c = row.criteria;
  return {
    symbol: row.symbol,
    market: row.market,
    name: row.name,
    asset_class: row.asset_class,
    origin: originOf(row.market, row.kind, row.asset_class),
    scale: c ? scaleOf(row.market, c.scale) : fallbackScale(row.market, row.kind, row.asset_class),
    adherence_percent: c?.adherence_percent ?? 0,
    calculable_score: c?.calculable_score ?? 0,
    answered: c?.answered ?? 0,
    rules: c?.rules ?? 0,
    questions: c?.questions ?? 0,
    full_score_range: rangeOf(c) ?? [0, 0],
    unanswered: unansweredOf(c),
    reading: row.reading ?? "ready",
  };
}

/** Os membros por classe e quantos estão fora da carteira (a célula do quadro). */
export function basketMembersOf(basket: WireBasket | null | undefined): BasketClassMembers[] | null {
  if (!basket) return null;
  return basket.classes.map((c) => {
    const members = c.members.filter((m) => m.selected);
    return { asset_class: c.asset_class, members: members.length, outside: members.filter((m) => !m.in_portfolio).length, total: c.total };
  });
}

const EMPTY_EVIDENCE: Evidence = { source: "none", period: null, facts: [], reason: null };

function itemOf(q: WireQuestion): CriteriaItem {
  const evidence = q.evidence ?? EMPTY_EVIDENCE;
  return {
    question_id: q.question_id,
    prompt: q.prompt,
    rule: q.rule,
    answer: q.placement === "yes" || q.placement === "no" ? q.answer : null,
    in_scale: q.placement !== "out_of_scale",
    evidence: { ...evidence, reason: evidence.reason ?? q.reason },
  };
}

/** A data mais nova das respostas (`null` sem pergunta). */
function latest(questions: readonly WireQuestion[]): string | null {
  return questions.reduce<string | null>((max, q) => (q.computed_at && (!max || q.computed_at > max) ? q.computed_at : max), null);
}

/** A folha "De onde vem" e a seção da Página do ativo. */
export function assetCriteriaOf(data: WireAssetCriteria): AssetCriteria {
  const c = data.criteria;
  return {
    ...countsOf(c),
    symbol: data.symbol,
    market: data.market,
    scale: c ? scaleOf(data.market, c.scale) : null,
    in_portfolio: data.in_portfolio,
    asset_id: data.asset_id,
    adherence_percent: c?.adherence_percent ?? null,
    coverage_percent: c?.coverage_percent ?? 0,
    sufficient: c?.sufficient ?? false,
    calculable_score: c?.calculable_score ?? 0,
    full_score: c?.full_score ?? null,
    full_score_range: rangeOf(c),
    unanswered: unansweredOf(c),
    questions: c?.questions ?? data.manual_questions,
    reading: data.reading ?? "ready",
    reason: null,
    items: data.questions.map(itemOf),
    computed_at: latest(data.questions),
    off_class: data.off_class ?? null,
  };
}
