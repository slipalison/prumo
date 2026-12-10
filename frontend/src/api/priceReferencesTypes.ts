// Espelho do JSON de docs/api.md § Página do ativo: cadastro e referências de
// preço (`GET /market/assets/{symbol}/references` e `GET /market/us/{symbol}/references`).

import type { Ceiling, FundComposition, FundType, MarketRates, ReferenceGap, TargetYield } from "./ceilingTypes";
import type { Fx } from "./usFundamentalsTypes";

/**
 * Por que uma referência da página está sem valor: os motivos da Análise (o
 * `unit` incluso) e os da página (leitura pedida e ainda não feita, e os dos
 * EUA).
 */
export type PageReferenceGap =
  | ReferenceGap
  | "dividends_pending"
  | "fundamentals_pending"
  | "not_for_reit"
  | "foreign_issuer"
  | "share_classes";

export type PageRefValue = { value: number | null; gap: PageReferenceGap | null };

/** Uma janela de 12 meses do Bazin; `amount` nulo = a janela não entrou na média (o papel não existia). */
export type DividendWindow = { from: string; to: string; amount: number | null };

export type BazinDetail = PageRefValue & {
  annual_average: number | null;
  /** Quantas janelas entraram na média. */
  years: number | null;
  /** O rendimento-alvo da conta, em % ao ano. */
  target_yield: number;
  /** As cinco janelas, da mais nova para a mais velha. */
  windows: DividendWindow[];
};

export type GrahamDetail = PageRefValue & {
  /** 22,5 (15 × 1,5). */
  factor: number;
  /** LPA e VPA dos controladores; vêm mesmo quando o valor não sai (o LPA negativo é o motivo). */
  eps: number | null;
  bvps: number | null;
  period_end: string | null;
  shares: number | null;
};

export type CombinedDetail = PageRefValue & { source: "bazin" | "graham" | "nav" | "fund_yield" | null };

export type NavDetail = PageRefValue & {
  net_assets: number | null;
  shares: number | null;
  as_of: string | null;
  /** Preço ÷ VP; `null` sem preço ou sem VP. */
  price_to_book: number | null;
};

export type FundYieldDetail = PageRefValue & { dividends_12m: number | null; target: TargetYield | null };

export type StockReferences = { bazin: BazinDetail; graham: GrahamDetail; combined: CombinedDetail };

export type FundReferences = {
  fund_type: FundType | null;
  composition: FundComposition | null;
  nav: NavDetail;
  fund_yield: FundYieldDetail;
  combined: CombinedDetail;
};

/** As referências de um papel da B3 (ação, unit ou FII), na carteira ou não. */
export type MarketReferences = {
  symbol: string;
  kind: "stock" | "unit" | "fund";
  family: "stock" | "fund";
  currency: "BRL";
  price: number | null;
  price_as_of: string | null;
  bazin_yield: number;
  in_portfolio: boolean;
  asset_id: string | null;
  /** O teto escolhido na carteira do prefixo; `null` sem teto, fora da carteira e em "Todas". */
  ceiling: Ceiling | null;
  stock: StockReferences | null;
  fund: FundReferences | null;
  market: MarketRates;
};

export type UsGrahamDetail = GrahamDetail & {
  /** `ttm`: os quatro trimestres mais novos; `annual`: o LPA diluído do último 10-K. */
  eps_basis: "ttm" | "annual" | null;
};

/** As referências de um papel dos EUA, em dólar. */
export type UsReferences = {
  symbol: string;
  class: "intl_stocks" | "us_reits";
  currency: "USD";
  price: number | null;
  price_as_of: string | null;
  usd_brl: Fx | null;
  /** O rendimento-alvo do Bazin dos EUA, separado do da B3 (padrão 3% ao ano). */
  bazin_yield_us: number;
  in_portfolio: boolean;
  asset_id: string | null;
  /** O teto de valor próprio (nos EUA não há teto por método); `null` fora da carteira e em "Todas". */
  ceiling: Ceiling | null;
  sec_reason: "pending" | "sec_disabled" | "not_in_sec" | null;
  bazin: BazinDetail;
  graham: UsGrahamDetail;
  combined: CombinedDetail;
};
