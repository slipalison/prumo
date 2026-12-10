import type { QuestionnaireProgress } from "./answersTypes";
import type { RowCriteria } from "./basketTypes";
import type { AssetFundamentals, Rates } from "./fundamentalsTypes";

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
  | "net_assets";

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
  sort?: Indicator | SortField | null;
  direction?: "asc" | "desc";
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
};

export type Facet = { name: string; count: number };

export type ScreenPage = {
  as_of: string | null;
  computed_at: string | null;
  total: number;
  page: number;
  page_size: number;
  rows: MarketRow[];
  facets: { sectors: Facet[]; segments: Facet[]; universe: number };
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
