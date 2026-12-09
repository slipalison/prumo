import type { AssetCriteria, BasketSkip, Candidate, CandidateOrigin, CandidatesPage, CriteriaCounts, CriteriaScale, StudyMember } from "../api/basketTypes";
import type {
  WireAssetCriteria,
  WireBasket,
  WireCandidate,
  WireCandidatesPage,
  WireCriteria,
  WireKind,
  WireScale,
  WireSkip,
  WireStatus,
  WireStudy,
} from "../api/basketWire";
import type { AssetClass } from "../api/types";

/*
 * O banco falso fala a forma do servidor (contrato da H-back): a cesta montada
 * em test/basketFake.ts (na forma da tela) vira aqui o JSON das rotas. O
 * adaptador (`api/basketAdapter.ts`) desfaz; o teste de ida e volta confere
 * que nada se perde. FICTÍCIO.
 */

const KIND: Record<CandidateOrigin, WireKind> = {
  b3_stock: "stock",
  b3_unit: "unit",
  b3_fund: "fund",
  b3_etf: "etf",
  us_stock: "stock",
  us_reit: "reit",
  us_etf: "etf",
};

const FAMILY: Record<CriteriaScale, WireScale> = {
  stocks: "stocks",
  real_estate: "real_estate",
  etf: "etf",
  us_stocks: "stocks",
  us_reits: "real_estate",
  us_etf: "etf",
};

type Measured = CriteriaCounts & {
  scale: CriteriaScale;
  calculable_score: number;
  adherence_percent: number | null;
  coverage_percent: number;
  in_portfolio: boolean;
  full_score: number | null;
  full_score_range: [number, number] | null;
  questions: number;
};

/** `CriteriaDto` de uma linha medida. */
export function wireCriteria(m: Measured): WireCriteria {
  const answered = m.yes + m.no;
  const rules = answered + m.no_data;
  return {
    scale: FAMILY[m.scale],
    yes: m.yes,
    no: m.no,
    no_data: m.no_data,
    out_of_scale: m.out_of_scale,
    rules,
    answered,
    calculable_score: m.calculable_score,
    adherence_percent: m.adherence_percent,
    coverage_percent: rules === 0 ? null : m.coverage_percent,
    sufficient: rules > 0 && answered >= 3 && answered * 2 >= rules,
    in_portfolio: m.in_portfolio,
    full_score: m.full_score,
    full_score_range: m.full_score_range ? { min: m.full_score_range[0], max: m.full_score_range[1] } : null,
    questions: m.questions,
  };
}

function statusOf(c: Candidate): WireStatus {
  if (c.selected) return "selected";
  if (c.skipped?.code === "basket_full") return "eligible";
  if (c.skipped) return "skipped";
  return "excluded";
}

function skipOf(skip: BasketSkip | null): WireSkip | null {
  if (!skip) return null;
  switch (skip.code) {
    case "same_issuer":
      return { code: "same_issuer", same_issuer_as: skip.as };
    case "segment_full":
      return { code: "segment_full", segment: skip.segment };
    case "index_taken":
      return { code: "same_index", same_index_as: skip.as };
    case "basket_full":
      return null;
  }
}

/** As janelas brutas por cota: o fake guarda só quantas; o servidor manda os cinco números. */
function windowsOf(years: number): Array<number | null> {
  return Array.from({ length: 5 }, (_, i) => (i < years ? 1 : null));
}

/** Uma linha de `/strategies/candidates`. */
export function wireCandidate(c: Candidate, members = 0): WireCandidate {
  return {
    symbol: c.symbol,
    market: c.market,
    name: c.name,
    kind: KIND[c.origin],
    asset_class: c.asset_class,
    in_portfolio: c.in_portfolio,
    asset_id: c.asset_id,
    needs_study: !c.in_portfolio,
    criteria: wireCriteria(c),
    liquidity: c.liquidity,
    price: c.price,
    price_date: c.price === null ? null : "2026-12-04",
    issuer: c.symbol.slice(0, 4),
    segment: c.skipped?.code === "segment_full" ? c.skipped.segment : null,
    yield_percent: c.yield_percent,
    yield_12m_percent: c.yield_12m_percent,
    windows: windowsOf(c.windows),
    years: c.windows,
    marks: c.marks,
    income_pending: c.income_pending,
    status: statusOf(c),
    selected: c.selected,
    rank: c.rank,
    excluded_reason: c.excluded_reason,
    skipped_reason: skipOf(c.skipped),
    weight_percent: c.selected && members > 0 ? Math.round((100 / members) * 100) / 100 : null,
    ...(c.reading === "ready" ? {} : { reading: c.reading }),
    ...(c.payer ? { payer: c.payer } : {}),
  };
}

export function wireCandidatesPage(page: CandidatesPage, income: boolean, preview = false): WireCandidatesPage {
  // Com a página cortada, os elegíveis saem das contagens da classe inteira.
  const excluded = page.facets ? page.facets.reasons.reduce((sum, r) => sum + r.count, 0) : page.rows.filter((r) => r.excluded_reason !== null).length;
  const eligible = page.total - excluded;
  return {
    asset_class: page.asset_class,
    objective_id: page.objective_id,
    income_objective: income,
    settings: page.settings,
    preview,
    criteria_count: Math.max(0, ...page.rows.map((r) => r.yes + r.no + r.no_data)),
    total: page.total,
    members: page.members,
    eligible,
    excluded: page.total - eligible,
    incomplete: page.members < page.settings.basket_size,
    matched: page.matched,
    ...(page.facets ? { facets: page.facets } : {}),
    page: page.page,
    page_size: page.page_size,
    rows: page.rows.map((r) => wireCandidate(r, page.members)),
  };
}

/** `basket` da entrada da cesta em `/objectives/{id}/strategies`. */
export function wireBasket(classes: ReadonlyArray<{ asset_class: AssetClass; share: number; page: CandidatesPage }>): WireBasket {
  const members = classes.flatMap((c) => c.page.rows.filter((r) => r.selected));
  return {
    in_portfolio: members.filter((m) => m.in_portfolio).length,
    outside: members.filter((m) => !m.in_portfolio).length,
    classes: classes.map((c) => ({
      asset_class: c.asset_class,
      share: c.share,
      total: c.page.total,
      eligible: c.page.rows.filter((r) => r.excluded_reason === null).length,
      incomplete: c.page.members < c.page.settings.basket_size,
      members: c.page.rows.filter((r) => r.selected).map((r) => wireCandidate(r, c.page.members)),
    })),
  };
}

/** Um membro de fora em `study` do `POST /plans`. */
export function wireStudy(c: Candidate): WireStudy {
  return {
    symbol: c.symbol,
    market: c.market,
    asset_class: c.asset_class,
    name: c.name,
    kind: KIND[c.origin],
    needs_study: true,
    criteria: wireCriteria(c),
    yield_percent: c.yield_percent,
    yield_12m_percent: c.yield_12m_percent,
    windows: windowsOf(c.windows),
    years: c.windows,
    marks: c.marks,
    income_pending: c.income_pending,
    ...(c.reading === "ready" ? {} : { reading: c.reading }),
  };
}

/** A folha "De onde vem" (`/market/assets/{s}/criteria`, `/market/us/{s}/criteria`). */
export function wireAssetCriteria(a: AssetCriteria, assetClass: AssetClass): WireAssetCriteria {
  return {
    symbol: a.symbol,
    market: a.market,
    asset_class: assetClass,
    in_portfolio: a.in_portfolio,
    asset_id: a.asset_id,
    needs_study: !a.in_portfolio,
    criteria: a.scale === null ? null : wireCriteria({ ...a, scale: a.scale }),
    questions: a.items.map((item) => ({
      question_id: item.question_id,
      checklist: a.scale ? FAMILY[a.scale] : "stocks",
      prompt: item.prompt,
      rule: item.rule,
      rule_label: item.rule,
      answer: item.answer,
      placement: placementOf(item.answer, item.in_scale),
      reason: item.answer === null ? item.evidence.reason : null,
      evidence: item.evidence,
      computed_at: a.computed_at,
    })),
    manual_questions: a.unanswered,
    ...(a.reading === "ready" ? {} : { reading: a.reading }),
    ...(a.off_class ? { off_class: a.off_class } : {}),
  };
}

function placementOf(answer: boolean | null, inScale: boolean): "yes" | "no" | "no_data" | "out_of_scale" {
  if (!inScale) return "out_of_scale";
  if (answer === null) return "no_data";
  return answer ? "yes" : "no";
}

/** Um membro de "Para estudar" (forma da tela) de volta ao `study` do servidor. */
export function wireStudyOf(m: StudyMember): WireStudy {
  const yes = (m.answered + m.calculable_score) / 2;
  const no = (m.answered - m.calculable_score) / 2;
  return {
    symbol: m.symbol,
    market: m.market,
    asset_class: m.asset_class,
    name: m.name,
    kind: KIND[m.origin],
    needs_study: true,
    criteria: wireCriteria({
      scale: m.scale,
      yes,
      no,
      no_data: m.rules - m.answered,
      out_of_scale: 0,
      calculable_score: m.calculable_score,
      adherence_percent: m.adherence_percent,
      coverage_percent: m.rules === 0 ? 0 : Math.round((m.answered / m.rules) * 10000) / 100,
      in_portfolio: false,
      full_score: null,
      full_score_range: m.full_score_range,
      questions: m.questions,
    }),
    yield_percent: null,
    yield_12m_percent: null,
    windows: windowsOf(0),
    years: 0,
    marks: [],
    income_pending: false,
    ...(m.reading === "ready" ? {} : { reading: m.reading }),
  };
}

/** O plano como o servidor o manda: `study` na forma do contrato. */
export function serverPlan<P extends { study?: StudyMember[] }>(plan: P): Omit<P, "study"> & { study?: WireStudy[] } {
  const { study, ...rest } = plan;
  return study === undefined ? rest : { ...rest, study: study.map(wireStudyOf) };
}

/** `basket` do caminho pela contagem (os testes de Estratégias dizem só quantos membros e quantos fora). */
export function wireBasketFromCounts(classes: ReadonlyArray<{ asset_class: AssetClass; share: number; members: number; outside: number; total: number }>): WireBasket {
  const stub = (assetClass: AssetClass, n: number, inPortfolio: boolean): WireCandidate => ({
    symbol: `${assetClass.slice(0, 2).toUpperCase()}${inPortfolio ? "C" : "F"}${n}`,
    market: "b3",
    name: "MEMBRO FICTICIO",
    kind: assetClass === "br_reits" ? "fund" : "stock",
    asset_class: assetClass,
    in_portfolio: inPortfolio,
    asset_id: inPortfolio ? `a-${n}` : null,
    needs_study: !inPortfolio,
    criteria: null,
    liquidity: null,
    price: null,
    price_date: null,
    issuer: null,
    segment: null,
    yield_percent: null,
    yield_12m_percent: null,
    windows: windowsOf(0),
    years: 0,
    marks: [],
    income_pending: false,
    status: "selected",
    selected: true,
    rank: n + 1,
    excluded_reason: null,
    skipped_reason: null,
    weight_percent: null,
  });
  const rows = (c: (typeof classes)[number]) =>
    Array.from({ length: c.members }, (_, n) => stub(c.asset_class, n, n >= c.outside));
  return {
    in_portfolio: classes.reduce((s, c) => s + c.members - c.outside, 0),
    outside: classes.reduce((s, c) => s + c.outside, 0),
    classes: classes.map((c) => ({ asset_class: c.asset_class, share: c.share, total: c.total, eligible: c.members, incomplete: false, members: rows(c) })),
  };
}
