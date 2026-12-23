import type { QuestionnaireProgress } from "./answersTypes";
import type { RowCriteria } from "./basketTypes";
import type { AssetFundamentals, Rates } from "./fundamentalsTypes";
import type { Reading, SessionState } from "./movementTypes";
import type { SealBrief, SealFacets } from "./sealTypes";

/**
 * Mercado (docs/api.md § Mercado, docs/mercado.md): o rastreador de ações e
 * FIIs da B3, a página de qualquer ativo, os seguidos e os filtros guardados.
 * Razões em fração (0,05 = 5%); toda medida é número em `values` ou motivo em
 * `gaps` — nunca um zero no lugar.
 */

export type MarketKind = "stock" | "unit" | "fund";

export type Universe = "stocks" | "funds";

export type Indicator =
  | "price"
  | "liquidity"
  | "price_to_earnings"
  | "price_to_book"
  | "dividend_yield"
  | "roe"
  | "net_margin"
  | "ebitda_margin"
  | "net_debt_to_ebitda"
  | "net_debt_to_equity"
  | "revenue_cagr"
  | "earnings_cagr"
  | "market_cap"
  | "vacancy"
  | "net_assets"
  | ReturnIndicator;

/**
 * O retorno no período (só no Rastreador, docs/api.md § Mercado): pelo preço,
 * com os proventos reinvestidos e a diferença para a referência, em fração
 * (0,04 = 4% ou 4 p.p.).
 */
export type ReturnIndicator = "price_return" | "total_return" | "excess_return";

/** `ytd`: no ano (desde o último pregão do ano anterior); `12m`: em 12 meses. */
export type ReturnPeriod = "ytd" | "12m";

/** `adherence`: a coluna Seus critérios, só quando a pessoa toca no cabeçalho (nunca o padrão). */
export type SortField = "symbol" | "name" | "sector" | "segment" | "criteria";

export type Range = { min?: number | null; max?: number | null };

/** Os critérios da pessoa: faixas, listas e a ordem que ela escolheu. */
export type Criteria = {
  universe: Universe;
  ranges?: Partial<Record<Indicator, Range>>;
  /** Indicadores em que quem não tem o número também passa. */
  include_missing?: Indicator[];
  /** Ações: setor da B3; FIIs: o tipo pelo balanço. */
  sectors?: string[];
  /** Ações: segmento da B3; FIIs: o segmento declarado. */
  segments?: string[];
  exclude_judicial_recovery?: boolean;
  /** Seus critérios: aderência mínima e cobertura mínima, de 0 a 100 (vazios por padrão). */
  adherence_min?: number | null;
  coverage_min?: number | null;
  /** Níveis do Selo Prumo (com `none`); vazia, sem filtro. Só filtra: a tabela nunca ordena por ele. */
  seals?: string[];
  sort?: Indicator | SortField | null;
  direction?: "asc" | "desc";
  /** O período do retorno; sem ele, 12 meses. */
  period?: ReturnPeriod;
  /** Uma referência que não é a padrão da tabela (índice, CDI ou ticker); nunca junto de `beat`. */
  benchmark?: string;
  /** Duas a seis referências: o `excess_return` mede contra a maior delas. */
  beat?: string[];
};

export type MarketRow = {
  symbol: string;
  kind: MarketKind;
  name: string;
  issuer: string;
  sector: string | null;
  subsector: string | null;
  segment: string | null;
  price: number;
  price_date: string;
  liquidity: number | null;
  sessions: number;
  values: Partial<Record<Indicator, number>>;
  gaps: Partial<Record<Indicator, string>>;
  judicial_recovery: boolean | null;
  followed: boolean;
  in_portfolio: boolean;
  /** A régua da pessoa (Seus critérios); ausente em servidor de antes dela, `null` sem régua. */
  criteria?: RowCriteria | null;
  /** Os pregões efetivos do retorno da linha (base e fim); `null` sem eles e fora do Rastreador. */
  return_dates?: { base: string; end: string } | null;
  /** O papel é uma das referências do pedido (fica na lista, com "· referência"; sai com faixa na Contra). */
  is_benchmark?: boolean;
  /** O fechamento (`price_date`) ficou mais de 5 pregões atrás do pregão da tabela; só no Rastreador. */
  stale_price?: boolean;
  /** O Selo Prumo da linha; `null` fora do Rastreador, ausente em servidor de antes dele. */
  seal?: SealBrief | null;
};

export type Facet = { name: string; count: number };

export type ScreenPage = {
  as_of: string | null;
  computed_at: string | null;
  total: number;
  page: number;
  page_size: number;
  rows: MarketRow[];
  /** `returns_pending`: papéis do universo (antes dos critérios) ainda à espera do histórico de pregões. */
  facets: { sectors: Facet[]; segments: Facet[]; universe: number; returns_pending?: number; seals?: SealFacets };
  /** A janela do retorno: a nominal e a base efetiva comum (`base_session`); `null` antes da primeira montagem. */
  period?: ReturnWindow | null;
  /** As referências do pedido, na ordem pedida (sem escolha, a padrão da tabela). */
  benchmarks?: BenchmarkReturn[];
};

/**
 * A janela do retorno. O servidor manda `period: null` sem janela; as datas
 * nulas (de um servidor de antes, num banco sem a tabela montada) contam como
 * sem janela também.
 */
export type ReturnWindow = { code: ReturnPeriod; base_date: string | null; base_session: string | null; end_date: string | null };

export type BenchmarkReturn = {
  /** `IBOV`, `IFIX`, `SMLL`, `IDIV`, `IBXX`, `CDI` ou o ticker. */
  code: string;
  label: string;
  kind: "index" | "rate" | "asset";
  /** Fração; `null` só na referência padrão sem número (com `gap`). */
  total_return: number | null;
  base_date: string | null;
  end_date: string | null;
  /** Até quando vai o dado (antes de `end_date` quando a fonte ainda não publicou o fim). */
  value_as_of: string | null;
  gap: string | null;
};

export type PriceNow = {
  price: number;
  /** `live`: cotação ao vivo; `close`: o fechamento da série diária da B3. */
  source: "live" | "close";
  as_of: string;
  previous_close: number | null;
  previous_date: string | null;
  day_change: number | null;
};

export type MarketAsset = MarketRow & {
  isin: string;
  now: PriceNow;
  asset_id: string | null;
  computed_at: string | null;
  /** A leitura do último pregão, para a faixa de números; ausente em servidor de antes dela. */
  movement?: { session: string; reading: Reading } | null;
  session_state?: SessionState;
};

export type Follow = {
  symbol: string;
  followed_at: string;
  asset: MarketAsset | null;
  /** O andamento do questionário; `null` na carteira (lá vale a aba Nota) ou fora da tabela; ausente em servidor de antes. */
  questionnaire?: QuestionnaireProgress | null;
};

export type Follows = { follows: Follow[]; computed_at: string | null };

export type SavedScreen = { id: string; name: string; criteria: Criteria; created_at: string };

export type SymbolFundamentals = { asset: AssetFundamentals; rates: Rates };
