import type { Cdi12m, RealRate } from "./ceilingTypes";
import type { UsFundamentals } from "./usFundamentalsTypes";

/**
 * `GET /api/v1/fundamentals` (docs/api.md § Fundamentos): os indicadores da
 * CVM de cada ativo da carteira. Toda medida é `{ value, gap }`: o número ou
 * o motivo de não haver número — nunca um zero no lugar.
 */

/** Por que uma medida não tem número. */
export type FundamentalsGap =
  | "financial_template"
  | "unknown_template"
  | "not_reported"
  | "no_filing"
  | "non_positive_base"
  | "non_positive_endpoint"
  | "insufficient_history"
  | "no_quote"
  | "no_rental_property"
  | "no_quarterly_report"
  | "no_shares"
  /** Holding de participações: margens, dívida sobre EBITDA e CAGR da receita não se aplicam. */
  | "holding"
  /** O número informado está fora do possível (erro de preenchimento). */
  | "implausible"
  /** A taxa efetiva de IR da DRE fica fora de 0 a 100%: sem ROIC. */
  | "tax_rate_undefined"
  /** EUA: mais de uma classe de ação listada (BRK-A e BRK-B): o valor de mercado pelo preço de uma classe engana. */
  | "share_classes"
  /** EUA: emissor estrangeiro (20-F/40-F, ADR): a SEC não publica a razão ADR/ação. */
  | "foreign_issuer"
  /** A medida pede uma escolha da empresa que o dado estruturado não traz (o AFFO). */
  | "not_computable";

export type Figure = { value: number | null; gap: FundamentalsGap | null };

/** Plano de contas: o comercial tem todas as contas; banco e seguradora, só lucro e patrimônio. */
export type AccountTemplate = "commercial" | "bank" | "insurer" | "unknown";

export type FilingRef = {
  kind: "annual" | "quarterly";
  reference_date: string;
  version: number;
  scope: "consolidated" | "individual";
  column: "current" | "previous";
};

export type PeriodFigures = {
  period_start: string;
  period_end: string;
  template: AccountTemplate;
  sources: FilingRef[];
  revenue: Figure;
  net_income: Figure;
  equity: Figure;
  /** Patrimônio dos controladores: a base do ROE e do VPA. */
  equity_controlling: Figure;
  gross_debt: Figure;
  cash: Figure;
  net_debt: Figure;
  ebit: Figure;
  depreciation_amortization: Figure;
  ebitda: Figure;
  operating_cash_flow: Figure;
  roe: Figure;
  net_margin: Figure;
  ebitda_margin: Figure;
  net_debt_to_ebitda: Figure;
  net_debt_to_equity: Figure;
};

export type YearCount = { positive: number; known: number; window: number; gap: FundamentalsGap | null };

export type CompanyFundamentals = {
  /** `null` numa empresa dos EUA (o CIK vem em `us.cik`). */
  cvm_code: number | null;
  name: string;
  template: AccountTemplate;
  /** Holding de participações (setor de participações no cadastro da CVM e o lucro vindo da equivalência patrimonial). */
  holding: boolean;
  judicial_recovery: boolean | null;
  issuer_status: string | null;
  registration_status: string | null;
  latest_filing: FilingRef | null;
  synced_at: string | null;
  trailing: PeriodFigures | null;
  years: Array<{ year: number; figures: PeriodFigures | null }>;
  profitable_years: YearCount;
  positive_operating_cash_years: YearCount;
  revenue_cagr: Figure;
  earnings_cagr: Figure;
  /** Total de ações (ON + PN), da B3. */
  shares: number | null;
  /** LPA e VPA dos últimos 12 meses (`trailing`), em reais por ação. */
  earnings_per_share: Figure;
  book_value_per_share: Figure;
};

/**
 * O que o histórico de mercado de um FII dá (docs/fundamentos.md § FII
 * completo): razões em fração (0,1 = 10%), a liquidez em reais por dia.
 */
export type FundMarket = {
  /** Volume financeiro médio dos últimos 30 e 90 pregões. */
  liquidity_30d: Figure;
  liquidity_90d: Figure;
  /** Crescimento anual composto dos proventos por cota e da cota. */
  dividend_cagr_3y: Figure;
  dividend_cagr_5y: Figure;
  price_cagr_3y: Figure;
  price_cagr_5y: Figure;
  /** Proventos por cota dos últimos 365 dias sobre a cotação. */
  dividend_yield_12m: Figure;
  dividends_12m: number | null;
};

/** O caixa do informe da CVM e o histórico de mercado (a tabela de FIIs da Análise). */
export type FundIndicators = FundMarket & { cash_share: Figure };

/** As taxas ao lado do rendimento do FII: só contexto. */
export type Rates = { cdi_12m: Cdi12m | null; real_rate: RealRate | null };

export type FundFundamentals = {
  cnpj: string;
  name: string;
  reference_date: string;
  net_assets: Figure;
  shares: Figure;
  nav_per_share: Figure;
  price: number | null;
  price_to_book: Figure;
  vacancy: Figure;
  vacancy_reference_date: string | null;
  /** O informe trimestral mais novo, deixado de fora da vacância (quase todos os imóveis a 100%): `vacancy` é a do trimestre anterior. */
  vacancy_skipped: string | null;
  /** O ativo total e o caixa (disponibilidades e aplicações de liquidez) sobre ele. */
  total_assets: Figure;
  cash_share: Figure;
  /** O histórico de mercado; `null` sem leitura. */
  market: FundMarket | null;
  synced_at: string | null;
};

export type UnsupportedReason =
  | "not_listed_on_b3"
  | "exchange_traded_product"
  | "no_cvm_code"
  | "no_filings"
  | "fund_not_found"
  | "pending"
  /** EUA: a leitura da SEC está desligada (sem SEC_USER_AGENT). */
  | "sec_disabled"
  /** EUA: a SEC não tem o papel (fora da lista de tickers, sem balanço em XBRL). */
  | "not_in_sec";

/** Empresa dos EUA: o que só a SEC dá (docs/fundamentos.md, seção EUA); `null` na B3. */
type Base = { asset_id: string; symbol: string; us?: UsFundamentals | null };

export type AssetFundamentals =
  | (Base & { kind: "company"; company: CompanyFundamentals; fund: null; reason: null })
  | (Base & { kind: "fund"; company: null; fund: FundFundamentals; reason: null })
  | (Base & { kind: "unsupported"; company: null; fund: null; reason: UnsupportedReason });

export type Fundamentals = { assets: AssetFundamentals[]; rates: Rates };
