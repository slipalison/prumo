import type { MarketClosure } from "./agendaTypes";

/*
 * O movimento do preço (docs/api.md § Movimentos): de quantos negócios saiu o
 * preço do dia e quanto o papel se afastou do que costuma. Percentual em pontos
 * nos campos `_percent` (−8.4 = −8,40%); razão ("vezes") sem sufixo. Dado que
 * falta é `null`, com o motivo no campo ao lado.
 */

/** O nome da leitura de um pregão, de mais para menos negócios. */
export type Reading =
  | "euphoria"
  | "panic"
  | "backed"
  | "few_trades"
  | "fragile"
  | "with_market"
  | "common"
  | "no_reading"
  | "no_trade";

export type ReadingReason =
  | "few_trades_under_20"
  | "close_far_from_average"
  | "no_prior_trade"
  | "short_history"
  | "corporate_event"
  | "zero_normal_volume";

export type MovementGroup = "stocks" | "funds";
export type MovementKind = "stock" | "unit" | "fund";
export type MovementCoverage = "covered" | "etf" | "bdr" | "fiagro" | "crypto" | "us" | "other";
export type IssuedGap = "unit" | "share_class" | "unknown";
export type PeriodGap = "corporate_event" | "few_sessions" | "short_history";

/** Em que momento do dia a bolsa está, pelo relógio do servidor. */
export type SessionState = {
  state: "open" | "awaiting_file" | "idle";
  /** O dia de hoje em Brasília. */
  today: string;
  /** Por que hoje não tem pregão: `weekend` ou o feriado da agenda. */
  closure: "weekend" | MarketClosure | null;
  /** O último pregão com leitura; `null` enquanto a primeira não sai. */
  last_session: string | null;
  /** A primeira leitura ainda sendo calculada. */
  computing: { sessions_read: number; sessions_needed: number } | null;
};

export type MovementNote = { type: "ex_income"; amount: number } | { type: "split" | "reverse_split" | "bonus" };

export type MovementPeriod = {
  /** O pregão de partida; `null` quando não há um, com o motivo em `gap`. */
  from: string | null;
  change_percent: number | null;
  beyond_market_percent: number | null;
  times_usual: number | null;
  unusual: boolean | null;
  volume_ratio: number | null;
  gap: PeriodGap | null;
};

export type PeriodDays = "5" | "20";
export type MovementPeriods = Partial<Record<PeriodDays, MovementPeriod>>;

/** Um pregão do papel, com a leitura e o que ela usou. */
export type MovementDay = {
  session: string;
  reading: Reading;
  reasons: ReadingReason[];
  last_trade_session: string | null;
  sessions_since_trade: number | null;
  last_trade_price: number | null;
  /** Dias com negócio nos últimos 60 pregões. */
  valid_days: number | null;
  close: number | null;
  average_price: number | null;
  previous_close: number | null;
  adjusted_close: number | null;
  change_percent: number | null;
  average_change_percent: number | null;
  market_change_percent: number | null;
  market_times_usual: number | null;
  beyond_market_percent: number | null;
  usual_move_percent: number | null;
  /** Em módulo. */
  times_usual: number | null;
  /** Quanto do caminho do fechamento o preço médio do dia andou (1 = junto). */
  follow_through: number | null;
  trades: number | null;
  normal_trades: number | null;
  volume: number | null;
  normal_volume: number | null;
  volume_ratio: number | null;
  quantity: number | null;
  normal_quantity: number | null;
  issued_share_percent: number | null;
  normal_issued_share_percent: number | null;
  issued_gap: IssuedGap | null;
  sector_change_percent: number | null;
  sector_papers: number | null;
  sibling: { change_percent: number | null; reading: Reading } | null;
  periods: MovementPeriods;
  notes: MovementNote[];
};

/** O pregão em andamento (ou fechado, sem o arquivo da B3): nunca leva o nome de uma leitura. */
export type MovementLive = {
  status: "live" | "no_trade" | "not_tracked" | "offline";
  /** A hora do último negócio, de hoje ou de antes: sem negócio hoje, o preço e a hora são os do último. */
  as_of: string | null;
  price: number | null;
  /** Contra o último fechamento; `null` sem negócio hoje. */
  change_percent: number | null;
  previous_close: number | null;
  previous_session: string | null;
  /** Títulos negociados até agora. */
  quantity: number | null;
  normal_quantity: number | null;
  usual_move_percent: number | null;
  issued_share_percent: number | null;
  normal_issued_share_percent: number | null;
  /** O que entrou na abertura de hoje, já descontado em `change_percent`. */
  notes: MovementNote[];
};

export type AssetMovement = {
  symbol: string;
  coverage: MovementCoverage;
  group: MovementGroup | null;
  kind: MovementKind | null;
  share_class: string | null;
  session_state: SessionState;
  sector: { name: string; papers: number } | null;
  sibling: { symbol: string } | null;
  judicial_recovery: boolean;
  /** Quantos dias fora do comum a metade do grupo teve em 60 pregões. */
  typical_unusual_days: number | null;
  /** Do mais velho ao mais novo, até 60, com os dias sem leitura e sem negócio. */
  days: MovementDay[];
  live: MovementLive | null;
};

export type NewsScope = "asset" | "sector";
export type NewsWindow = "near" | "30d";

export type MovementHeadline = {
  title: string;
  /** O veículo; `null` quando a fonte não diz. */
  outlet: string | null;
  url: string;
  published_at: string;
  symbols: string[];
  /** −1 véspera, 0 no dia, 1 um pregão depois. */
  sessions_from: number;
};

export type MovementDocumentType = "material_fact" | "market_notice" | "shareholder_notice" | "meeting" | "results";

export type MovementDocument = {
  date: string;
  sessions_from: number;
  type: MovementDocumentType;
  /** O texto da fonte; pode faltar. */
  title: string | null;
  subject: string | null;
  symbol: string | null;
  issuer: string | null;
  url: string | null;
  is_clarification: boolean;
};

export type MovementNews = {
  from: string;
  to: string;
  headlines: {
    status: "ready" | "searching" | "failed";
    kept_since: string | null;
    checked_at: string | null;
    peers: string[];
    items: MovementHeadline[];
  };
  documents: {
    /** `searching`: o fundo ainda não foi lido no Fundos.NET; a busca já saiu. */
    status: "ready" | "searching" | "not_linked" | "failed";
    source: "cvm" | "fundosnet" | null;
    published_through: string | null;
    items: MovementDocument[];
  };
};

/** Um papel no pregão da página. */
export type MovementRow = {
  symbol: string;
  name: string | null;
  kind: MovementKind;
  group: MovementGroup;
  sector: string | null;
  in_portfolio: boolean;
  followed: boolean;
  reading: Reading;
  reasons: ReadingReason[];
  change_percent: number | null;
  average_change_percent: number | null;
  times_usual: number | null;
  trades: number | null;
  normal_trades: number | null;
  volume: number | null;
  normal_volume: number | null;
  volume_ratio: number | null;
  issued_share_percent: number | null;
  normal_issued_share_percent: number | null;
  issued_gap: IssuedGap | null;
  periods: MovementPeriods;
};

export type SessionCount = {
  unusual_up: number;
  unusual_down: number;
  unusual_flat: number;
  euphoria: number;
  panic: number;
};

export type MovementSession = { session: string } & Partial<Record<MovementGroup, SessionCount>>;

export type MovementGroupSummary = {
  group: MovementGroup;
  papers: number;
  with_reading: number;
  market_change_percent: number | null;
  market_times_usual: number | null;
  volume_ratio: number | null;
  strong_up: number;
  strong_down: number;
  strong_base: number;
  typical_unusual: number;
};

export type MovementSector = {
  group: MovementGroup;
  name: string;
  papers: number;
  /** `null` com menos de 5 papéis. */
  change_percent: number | null;
  volume_ratio: number | null;
  strong_up: number;
  strong_down: number;
  unusual: number;
};

export type UncoveredCount = { coverage: MovementCoverage; count: number };

/** Dos ativos da pessoa: quantos têm leitura e quantos são de tipos que ficam fora. */
export type MovementMarketOwned = { covered: number; uncovered: UncoveredCount[] };

export type MarketMovements = {
  session_state: SessionState;
  session: string | null;
  computed_at: string | null;
  /** Os 60 pregões, do mais velho ao mais novo. */
  sessions: MovementSession[];
  groups: MovementGroupSummary[];
  sectors: MovementSector[];
  rows: MovementRow[];
  owned: MovementMarketOwned;
};

/** Uma das maiores altas ou baixas da bolsa num pregão. */
export type MarketMover = {
  symbol: string;
  name: string | null;
  kind: MovementKind;
  change_percent: number;
  normal_volume: number;
  in_portfolio: boolean;
  followed: boolean;
};

/** As pontas do último pregão com leitura (`GET /market/movers`), sem baixar o pregão inteiro. */
export type MarketMovers = {
  /** `null`: ainda sem leitura nenhuma. */
  session: string | null;
  session_state: SessionState;
  /** O corte: só papel cujo volume normal, em R$ por dia, é desse tamanho ou maior. */
  min_normal_volume: number;
  /** Quantos papéis passaram no corte. */
  papers: number;
  up: MarketMover[];
  down: MarketMover[];
};

export type PortfolioMovementItem = {
  asset_id: string;
  symbol: string;
  reading: Reading;
  change_percent: number;
  times_usual: number;
};

/** Os ativos da carteira que se mexeram fora do comum no último pregão lido. */
export type PortfolioMovement = {
  session_state: SessionState;
  session: string | null;
  covered: number;
  uncovered: UncoveredCount[];
  with_market: number;
  market: Array<{ group: MovementGroup; change_percent: number | null; times_usual: number | null }>;
  items: PortfolioMovementItem[];
};
