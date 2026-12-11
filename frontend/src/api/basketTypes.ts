import type { Evidence, EvidenceReason } from "./autoAnswersTypes";
import type { YieldMark } from "./strategyTypes";
import type { AssetClass } from "./types";

/*
 * A cesta pelos seus critérios e a régua de quem está dentro e fora da
 * carteira (proposta §§ 4.3, 5.3, 6.2; frente H). Contrato combinado com a
 * H-back em `metas-pesquisa/contrato-f2.md`; a tela lê esta forma. Números em
 * JSON são números; percentuais de 0 a 100.
 */

/** Onde o papel é negociado. */
export type CriteriaMarket = "b3" | "us";

/**
 * De onde vem o candidato: as quatro origens da cesta (ação e unit, FII e ETF
 * da B3; ação, REIT e ETF dos EUA pela lista de estudo).
 */
export type CandidateOrigin = "b3_stock" | "b3_unit" | "b3_fund" | "b3_etf" | "us_stock" | "us_reit" | "us_etf";

/** Qual régua mediu: o questionário que vale para o papel ("7 critérios de FII", "9 de ETF"). */
export type CriteriaScale = "stocks" | "real_estate" | "etf" | "us_stocks" | "us_reits" | "us_etf";

/**
 * A contagem da régua: das perguntas da pessoa ligadas a uma regra automática,
 * quantas o dado público responde Sim, Não, quantas ficam sem dado (valem zero)
 * e quantas ficam fora da régua por motivo estrutural (§ 4.3.1).
 */
export type CriteriaCounts = { yes: number; no: number; no_data: number; out_of_scale: number };

/** Por que um papel fica fora da cesta (§ 4.3.4); a tabela mostra o excluído, com o motivo. */
export type BasketExclusion =
  | "no_calculable_score"
  | "insufficient_data"
  | "negative_calculable_score"
  | "negative_full_score"
  | "above_ceiling"
  | "ceiling_unavailable"
  | "no_price"
  | "low_liquidity"
  | "judicial_recovery"
  | "stopped"
  | "insufficient_history"
  /** Objetivo de renda: sem dado de provento para dizer se paga (`payer` = `unknown`). */
  | "no_income_data";

/** Por que um papel elegível ficou de fora na diversificação (§ 4.3.4, passo 4). */
export type BasketSkip =
  | { code: "same_issuer"; as: string }
  | { code: "segment_full"; segment: string }
  | { code: "index_taken"; as: string }
  | { code: "basket_full" };

/**
 * O estado da leitura do papel. Na B3, `pending` é o dado do universo ainda em
 * leitura; nos EUA, o da lista de estudo (`sec_disabled`: a leitura da SEC
 * está desligada no servidor; `no_sec_data`: a SEC não tem balanço do papel).
 */
export type CriteriaReading = "ready" | "pending" | "sec_disabled" | "no_sec_data";

/** Os ajustes da cesta, à vista no cabeçalho dela (`GET`/`PUT /settings/strategy`). */
export type BasketSettings = {
  /** K: quantos papéis por classe (3 a 10). */
  basket_size: number;
  /** Liquidez média de 30 pregões mínima, em R$ por dia (pode ser zero). */
  min_liquidity: number;
  /** No máximo quantos por subsetor (ações) ou por tipo e segmento (FIIs), 1 a 10. */
  max_per_segment: number;
};

/**
 * Se o papel paga proventos, pela regra única do servidor (`payer()` no
 * domínio): `pays` pagou nos 12 meses fechados; `young` paga há menos de um
 * ano; `stopped` já pagou e parou; `never_paid` nunca pagou; `unknown` não dá
 * para dizer (provento não lido, sem fonte). Só `pays` e `young` pagam.
 */
export type CandidatePayer = "pays" | "young" | "stopped" | "never_paid" | "unknown";

/** Os de quem paga, na leitura da tela (o servidor classifica; a tela só agrupa). */
export function paysIncome(payer: CandidatePayer | null): boolean {
  return payer === "pays" || payer === "young";
}

/** Uma linha da régua de uma classe (`GET /strategies/candidates`). */
export type Candidate = CriteriaCounts & {
  symbol: string;
  market: CriteriaMarket;
  name: string;
  asset_class: AssetClass;
  origin: CandidateOrigin;
  in_portfolio: boolean;
  /** O ativo na carteira (a aba Nota dele); `null` fora. */
  asset_id: string | null;
  scale: CriteriaScale;
  /** `S = sins − nãos`: a parte calculável da nota. */
  calculable_score: number;
  /** `(S + P⁻) ÷ (P⁺ + P⁻)`, de 0 a 100; `null` sem régua (`no_calculable_score`). */
  adherence_percent: number | null;
  /** Respondidas ÷ regras na régua, de 0 a 100. */
  coverage_percent: number;
  /** A nota completa, só na carteira (a da aba Nota). */
  full_score: number | null;
  /** O intervalo da nota completa possível `[S − r, S + r]`; `null` na carteira. */
  full_score_range: [number, number] | null;
  /** Quantas perguntas do questionário ainda sem resposta (`r`). */
  unanswered: number;
  /** Quantas perguntas o questionário dela tem para este papel. */
  questions: number;
  /** Liquidez média de 30 pregões, em R$ por dia. */
  liquidity: number | null;
  price: number | null;
  currency: "BRL" | "USD";
  /** Rendimento líquido pela média de até 5 anos e pelos 12 meses, % ao ano. */
  yield_percent: number | null;
  yield_12m_percent: number | null;
  /** Quantas janelas de 12 meses a média usa (0 a 5; `years` no servidor). */
  windows: number;
  /** A renda por cota ainda não foi lida: sem rendimento na conta, não sai da cesta. */
  income_pending: boolean;
  marks: YieldMark[];
  /** Está na cesta da classe. */
  selected: boolean;
  /** A posição na cesta (1 a K), só de quem entrou. */
  rank: number | null;
  excluded_reason: BasketExclusion | null;
  skipped: BasketSkip | null;
  reading: CriteriaReading;
  /** Se paga proventos (`null`: o servidor ainda não manda). */
  payer: CandidatePayer | null;
};

/**
 * As contagens da classe inteira, sem filtro nenhum (`facets`): os chips e a
 * frase de quantos ficaram fora continuam exatos com a página de 50.
 */
export type BasketFacets = {
  total: number;
  members: number;
  in_portfolio: number;
  /** Os que `answers=without_no` manteria: nenhum Não, mais membros e ativos da carteira (decisão do dono 2). */
  without_no: number;
  /** Os que `payer=paying` manteria: `pays` ou `young`, sem exceção para membro. */
  paying: number;
  /**
   * O que `answers=without_no` tira, por quê: com algum Não na régua, ou sem
   * régua (sem parte calculável). `with_no + no_criteria = total − without_no`.
   * Ausente no servidor de antes.
   */
  answers_out?: AnswersOut;
  /**
   * As réguas da classe inteira, uma por questionário, com o máximo de regras
   * de cada uma: a página vem cortada, e o título e o chip da classe leem
   * daqui. Ausente no servidor de antes (aí a conta sai das linhas).
   */
  scales?: Array<{ scale: CriteriaScale; rules: number }>;
  /** O mesmo, só entre os que `payer=paying` mantém (a frase da renda conta em sequência). */
  answers_out_paying?: AnswersOut;
  /** Quantos ficaram fora da cesta por motivo (`excluded_reason`), do maior para o menor. */
  reasons: Array<{ key: string; count: number }>;
};

/** Quem o filtro de respostas tira: com algum Não, ou sem régua. */
export type AnswersOut = { with_no: number; no_criteria: number };

/** A régua inteira de uma classe. */
export type CandidatesPage = {
  asset_class: AssetClass;
  objective_id: string | null;
  settings: BasketSettings;
  /** Quantos papéis a régua mediu (todas as páginas). */
  total: number;
  /** Quantos entraram na cesta. */
  members: number;
  /** Quantas linhas passam nos filtros, antes da página (sem filtro, `total`). */
  matched: number;
  /** As contagens da classe inteira (`null`: o servidor ainda não manda). */
  facets: BasketFacets | null;
  page: number;
  page_size: number;
  /** O dia dos preços e das respostas (`AAAA-MM-DD`). */
  as_of: string | null;
  rows: Candidate[];
  /**
   * O filtro que esta página respondeu (a régua da página Cesta põe): com as
   * linhas de antes na tela enquanto as novas chegam, a frase de status
   * descreve este, nunca o que a pessoa ainda está digitando.
   */
  filter?: RulerFilter;
};

/** Respostas: todas, ou só quem tem questionário calculável e nenhum Não (membros e carteira ficam sempre). */
export type RulerAnswers = "all" | "without_no";
/** Proventos: todos, ou só quem paga (sem exceção). */
export type RulerPayer = "all" | "paying";
/** Carteira: todos, só os da carteira, ou só os de fora. */
export type RulerHolding = "all" | "in" | "out";
/** Situação: todos, só os membros da cesta, ou só os de fora da cesta. */
export type RulerStatus = "all" | "members" | "excluded";
/**
 * A ordem da régua (`sort` e `direction` do `GET /strategies/candidates`,
 * § 6.1 da spec de ordenar): `rule` (a da regra da cesta, a padrão),
 * `symbol`, `no`, `adherence`, `full_score`, `yield`, `yield_12m` e
 * `liquidity`. A tela sempre manda os dois, inclusive na ordem padrão.
 */
export type RulerSort = { sort: string; direction: "asc" | "desc" };

/** A ordem padrão da régua: a da regra da cesta. */
export const RULE_ORDER: RulerSort = { sort: "rule", direction: "asc" };

/** Os filtros da régua (`GET /strategies/candidates`): combinam com E, no servidor. */
export type RulerFilter = {
  answers: RulerAnswers;
  payer: RulerPayer;
  holding: RulerHolding;
  status: RulerStatus;
  /** Um motivo de fora (`excluded_reason`), como os chips. */
  reason: string | null;
  /** Ticker ou nome, sem diferenciar maiúscula. */
  q: string;
};

/** Sem filtro nenhum: a régua inteira (o que o cliente antigo recebe). */
export const OPEN_FILTER: RulerFilter = { answers: "all", payer: "all", holding: "all", status: "all", reason: null, q: "" };

/**
 * Um membro da cesta de fora da carteira (`study` do `POST /plans`): sem valor
 * em reais, nunca no plano.
 */
export type StudyMember = {
  symbol: string;
  market: CriteriaMarket;
  name: string;
  asset_class: AssetClass;
  origin: CandidateOrigin;
  scale: CriteriaScale;
  adherence_percent: number;
  calculable_score: number;
  /** Respondidas pelo dado público e regras na régua ("N de M perguntas"). */
  answered: number;
  rules: number;
  /** Perguntas do questionário da pessoa para este papel (o M do aviso fixo). */
  questions: number;
  full_score_range: [number, number];
  unanswered: number;
  reading: CriteriaReading;
};

/** A régua de uma linha do Rastreador (`criteria` de cada linha de `/market/screen`). */
export type RowCriteria = CriteriaCounts & {
  adherence_percent: number | null;
  coverage_percent: number;
  /** Cobertura no mínimo (50% e 3 respondidas): sem isso, "dado insuficiente (2 de 9)". */
  sufficient: boolean;
  in_portfolio: boolean;
  full_score: number | null;
};

/** Uma pergunta ligada da pessoa na folha "De onde vem". */
export type CriteriaItem = {
  question_id: string;
  /** O texto da pergunta, como a pessoa escreveu. */
  prompt: string;
  rule: string;
  /** `null`: sem resposta (o motivo em `evidence.reason`). */
  answer: boolean | null;
  /** `false`: fora da régua por motivo estrutural (não conta nem no numerador nem no denominador). */
  in_scale: boolean;
  evidence: Evidence;
};

/** A folha de evidência (`GET /market/assets/{s}/criteria` e `GET /market/us/{s}/criteria`). */
export type AssetCriteria = CriteriaCounts & {
  symbol: string;
  market: CriteriaMarket;
  scale: CriteriaScale | null;
  in_portfolio: boolean;
  asset_id: string | null;
  adherence_percent: number | null;
  coverage_percent: number;
  sufficient: boolean;
  calculable_score: number;
  full_score: number | null;
  full_score_range: [number, number] | null;
  unanswered: number;
  questions: number;
  reading: CriteriaReading;
  /** Sem régua nenhuma: o motivo (não listado na B3, sem dado da CVM, BDR). */
  reason: EvidenceReason | null;
  items: CriteriaItem[];
  computed_at: string | null;
  /** ETF da B3 que não cabe em classe nenhuma: fica fora da cesta e da régua das classes. */
  off_class: OffClass | null;
};

/** Por que um ETF da B3 não cabe em classe nenhuma do Prumo (não há classe de metal, commodity nem moeda). */
export type OffClass = "precious_metal" | "commodity" | "currency";
