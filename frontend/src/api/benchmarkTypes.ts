// Espelho do JSON de `/benchmark-objectives` (docs/api.md § Ganhar de um índice;
// método em docs/estrategias.md § "Ganhar de um índice").

/** Os índices que o objetivo aceita. */
export type BenchmarkIndex = "cdi" | "ipca" | "ibov" | "ifix" | "sp500_brl";

/** `percent_of`: X% do CDI (só o CDI); `spread`: o índice mais X pontos ao ano. */
export type BenchmarkRule = "percent_of" | "spread";

/** A janela principal do placar. */
export type BenchmarkWindowKey = "12m" | "24m" | "36m" | "60m" | "since_start" | "since_created";

/**
 * `scored`: tem placar; `short`: a série da carteira começa depois do começo
 * da janela; `no_index`: o índice não cobre a janela; `no_series`: a carteira
 * ainda não tem série.
 */
export type BenchmarkWindowState = "scored" | "short" | "no_index" | "no_series";

export type BenchmarkVerdict = "above" | "tie" | "below";

/** De onde veio cada lado do caminho dos próximos 12 meses. */
export type PathSource = "focus" | "informed" | "measured" | "fallback" | "missing";

export type BenchmarkShadow = {
  /** O patrimônio na base da janela. */
  start_value: number;
  /** O que você teria se cada real tivesse rendido o alvo. */
  value: number;
  /** O patrimônio no fim da janela. */
  market_value: number;
  /** Patrimônio − sombra; `null` com a sombra esgotada. */
  difference: number | null;
  /** O dia em que as retiradas passaram do saldo da sombra. */
  exhausted_on: string | null;
};

export type BenchmarkWindow = {
  window: BenchmarkWindowKey;
  state: BenchmarkWindowState;
  /** O começo pedido (`AAAA-MM-DD`): 12 meses antes de hoje, a primeira cota, a criação. */
  asked_from: string | null;
  /** A base e o fim de fato (as datas da cota). */
  from: string | null;
  to: string | null;
  days: number;
  portfolio_return_percent: number | null;
  index_return_percent: number | null;
  /** Até quando o índice estava publicado (o IPCA sai um mês depois). */
  index_as_of: string | null;
  /** A janela para no último dia com índice publicado (IPCA): carteira, índice e alvo na mesma data, antes de hoje. */
  cut_to_index: boolean;
  target_return_percent: number | null;
  excess_percent: number | null;
  /** Só em janela de mais de 365 dias. */
  excess_annual_percent: number | null;
  /** Só no CDI, com a carteira e o índice positivos (110 = 110% do CDI). */
  percent_of_index: number | null;
  verdict: BenchmarkVerdict | null;
  shadow: BenchmarkShadow | null;
  /** O retorno que a carteira precisa nos próximos 12 meses para empatar (só CDI e IPCA). */
  catch_up_12m_percent: number | null;
};

export type BenchmarkBreakEven = {
  /** O alvo dos próximos 12 meses pelo caminho do Focus. */
  target_12m_percent: number | null;
  /** Só a classe Renda Fixa; Treasuries e o resto ficam em `rest_needed_percent`. */
  fixed_share_percent: number;
  /** O que a renda fixa rende por premissa (padrão: 100% do CDI do Focus). */
  fixed_rate_percent: number | null;
  fixed_rate_informed: boolean;
  /** Quanto o resto da carteira precisa render nos 12 meses. */
  rest_needed_percent: number | null;
  all_fixed: boolean;
  /** `no_forward_path` (Ibovespa, IFIX, S&P 500) ou `no_forward_cdi`. */
  reason: "no_forward_path" | "no_forward_cdi" | null;
};

/** A conquista: o primeiro fim de mês fechado acima do alvo, com o alvo daquele dia. */
export type BenchmarkAchievement = {
  at: string;
  index_code: BenchmarkIndex;
  index_label: string;
  rule: BenchmarkRule;
  value: number;
  window: BenchmarkWindowKey;
  from: string;
  to: string;
  portfolio_return_percent: number;
  target_return_percent: number;
  excess_percent: number;
};

/** Uma linha da frequência histórica: outro índice contra o alvo, em janelas móveis. */
export type BenchmarkHistoryRow = {
  other: BenchmarkIndex;
  label: string;
  months: number;
  windows: number;
  above: number;
  min_percent: number | null;
  median_percent: number | null;
  max_percent: number | null;
  first_end: string | null;
  last_end: string | null;
  /** Desde quando há dado dos dois lados. */
  since: string | null;
};

export type BenchmarkObjective = {
  id: string;
  index_code: BenchmarkIndex;
  index_label: string;
  rule: BenchmarkRule;
  value: number;
  main_window: BenchmarkWindowKey;
  created_at: string;
  status: "active" | "achieved";
  achieved_at: string | null;
  achievement: BenchmarkAchievement | null;
  /** A primeira cota da carteira (`AAAA-MM-DD`). */
  series_start: string | null;
  windows: BenchmarkWindow[];
  break_even: BenchmarkBreakEven;
  /** Só na folha (`GET /benchmark-objectives/{id}`). */
  history?: BenchmarkHistoryRow[];
};

export type BenchmarkIndexBounds = { code: BenchmarkIndex; label: string; since: string | null; until: string | null };

export type BenchmarkForward = {
  cdi_12m_percent: number | null;
  ipca_12m_percent: number;
  cdi_source: PathSource;
  ipca_source: PathSource;
  survey_date: string | null;
};

export type BenchmarkListResponse = {
  indexes: BenchmarkIndexBounds[];
  forward: BenchmarkForward;
  fixed_share_percent: number;
  objectives: BenchmarkObjective[];
};

export type BenchmarkRequest = {
  index_code: BenchmarkIndex;
  rule: BenchmarkRule;
  value: number;
  main_window: BenchmarkWindowKey;
};

/** O efeito de um aporte num objetivo de índice (o `benchmark_effects` do `POST /plans`). */
export type BenchmarkEffect = {
  objective_id: string;
  scope: "portfolio" | "all";
  index_code: BenchmarkIndex;
  index_label: string;
  rule: BenchmarkRule;
  value: number;
  break_even_before: BenchmarkBreakEven;
  break_even_after: BenchmarkBreakEven;
};
