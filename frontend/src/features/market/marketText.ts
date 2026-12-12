import type { Indicator, MarketKind, ReturnIndicator, Universe } from "../../api/marketTypes";
import type { SymbolSuggestion } from "../../api/types";
import { isoDay } from "../../lib/dates";
import { formatMultiple, formatPercent, formatSignedPercent, formatSignedPoints } from "../../lib/format";
import type { Money } from "../../lib/money";
import { GAP_TEXT, UNSUPPORTED_TEXT } from "../fundamentals/fundamentalsText";

/**
 * Em que unidade o indicador se escreve e se filtra. `return`: % com sinal e
 * 2 casas (o retorno no período); `points`: p.p. com sinal e 2 casas (a
 * diferença para a referência, que subtrai dois números escritos com 2).
 */
export type IndicatorUnit = "money" | "compact" | "percent" | "growth" | "multiple" | "return" | "points";

export type IndicatorMeta = {
  /** O nome curto (cabeçalho da coluna): sem ponto de abreviação, quebra em duas linhas se precisar. */
  label: string;
  /** O nome por extenso (filtro, leitor de tela). */
  long: string;
  unit: IndicatorUnit;
  /** O termo do glossário que explica o indicador (`Term`), no cabeçalho e no critério. */
  term?: string;
};

export const INDICATOR: Record<Indicator, IndicatorMeta> = {
  price: { label: "Preço", long: "Preço de fechamento", unit: "money" },
  liquidity: { label: "Liquidez", long: "Liquidez média diária (30 pregões)", unit: "compact", term: "liquidez" },
  price_to_earnings: { label: "P/L", long: "Preço sobre lucro (P/L)", unit: "multiple", term: "pl" },
  price_to_book: { label: "P/VP", long: "Preço sobre valor patrimonial (P/VP)", unit: "multiple", term: "pvp" },
  dividend_yield: { label: "DY 12m", long: "Rendimento de 12 meses (DY)", unit: "percent", term: "dy" },
  roe: { label: "ROE", long: "Retorno sobre o patrimônio (ROE)", unit: "percent", term: "roe" },
  net_margin: { label: "Margem líquida", long: "Margem líquida", unit: "percent", term: "margem" },
  ebitda_margin: { label: "Margem EBITDA", long: "Margem EBITDA", unit: "percent", term: "margem" },
  net_debt_to_ebitda: { label: "Dívida/\u200bEBITDA", long: "Dívida líquida sobre EBITDA", unit: "multiple", term: "divida-liquida" },
  net_debt_to_equity: { label: "Dívida/\u200bpatrimônio", long: "Dívida líquida sobre patrimônio líquido", unit: "multiple", term: "divida-liquida" },
  revenue_cagr: { label: "Receita 5 anos", long: "Receita, crescimento anual em 5 anos (CAGR)", unit: "growth", term: "cagr" },
  earnings_cagr: { label: "Lucro 5 anos", long: "Lucro, crescimento anual em 5 anos (CAGR)", unit: "growth", term: "cagr" },
  market_cap: { label: "Valor de mercado", long: "Valor de mercado (preço × total de ações)", unit: "compact", term: "valor-mercado" },
  vacancy: { label: "Vacância", long: "Vacância física", unit: "percent", term: "vacancia" },
  net_assets: { label: "Patrimônio", long: "Patrimônio líquido do fundo", unit: "compact", term: "patrimonio-liquido" },
  price_return: { label: "Valorização", long: "Valorização no período", unit: "return", term: "valorizacao" },
  total_return: { label: "Retorno total", long: "Retorno total no período", unit: "return", term: "retorno-total" },
  // O nome acompanha a referência escolhida ("Contra o Ibovespa"): a tela troca este pelo de `returnsText`.
  excess_return: { label: "Contra a referência", long: "Diferença para a referência (p.p.)", unit: "points", term: "contra-referencia" },
};

/** As três medidas do retorno no período, na ordem das colunas e das faixas. */
export const RETURN_INDICATORS: readonly ReturnIndicator[] = ["price_return", "total_return", "excess_return"];

export function isReturnIndicator(indicator: string): indicator is ReturnIndicator {
  return (RETURN_INDICATORS as readonly string[]).includes(indicator);
}

/** Os indicadores de cada tabela, na ordem das colunas e dos filtros. */
export const INDICATORS: Record<Universe, Indicator[]> = {
  stocks: [
    "price",
    "liquidity",
    "price_to_earnings",
    "price_to_book",
    "dividend_yield",
    "roe",
    "net_margin",
    "ebitda_margin",
    "net_debt_to_ebitda",
    "net_debt_to_equity",
    "revenue_cagr",
    "earnings_cagr",
    "market_cap",
  ],
  funds: ["price", "liquidity", "price_to_book", "dividend_yield", "vacancy", "net_assets"],
};

/**
 * As colunas do Rastreador: as da tabela do mercado com o retorno no período
 * logo depois do Preço (a valorização é o preço no tempo). A Página do ativo
 * fica com `INDICATORS`: o retorno só existe no pedido do Rastreador.
 */
export const SCREEN_INDICATORS: Record<Universe, Indicator[]> = {
  stocks: withReturns(INDICATORS.stocks),
  funds: withReturns(INDICATORS.funds),
};

function withReturns(order: readonly Indicator[]): Indicator[] {
  const at = order.indexOf("price") + 1;
  return [...order.slice(0, at), ...RETURN_INDICATORS, ...order.slice(at)];
}

/**
 * Os indicadores que levam a marca do termo: só o primeiro de cada termo na
 * ordem do bloco ("Margem líquida" leva "margem"; "Margem EBITDA", ao lado, não),
 * para o bloco não repetir a mesma explicação (docs/design.md, "Glossário").
 */
export function marked(order: readonly Indicator[]): Set<Indicator> {
  const seen = new Set<string>();
  const out = new Set<Indicator>();
  for (const indicator of order) {
    const term = INDICATOR[indicator].term;
    if (!term || seen.has(term)) continue;
    seen.add(term);
    out.add(indicator);
  }
  return out;
}

export const UNIVERSE_LABEL: Record<Universe, { plural: string; one: string }> = {
  stocks: { plural: "ações", one: "ação" },
  funds: { plural: "FIIs", one: "FII" },
};

export const KIND_LABEL: Record<MarketKind, string> = {
  stock: "Ação",
  unit: "Unit",
  fund: "FII",
};

/** O nome das listas de cada tabela (setor e segmento). */
export const LIST_LABEL: Record<Universe, { sectors: string; segments: string }> = {
  stocks: { sectors: "Setor da B3", segments: "Segmento da B3" },
  funds: { sectors: "Tipo pelo balanço", segments: "Segmento declarado" },
};

/** O valor de um indicador escrito na tela (R$ pelo olho de ocultar valores). */
export function formatIndicator(indicator: Indicator, value: number, money: Money): string {
  switch (INDICATOR[indicator].unit) {
    case "money":
      return money.brl(value);
    case "compact":
      return money.compact(value);
    case "percent":
      return formatPercent(value * 100, 2);
    case "growth":
      return `${formatSignedPercent(value * 100, 1)} a.a.`;
    case "multiple":
      return formatMultiple(value, 2);
    case "return":
      return formatSignedPercent(value * 100, 2);
    case "points":
      return formatSignedPoints(value * 100, 2);
  }
}

/** Percentual e pontos: a pessoa digita 12 (%), o servidor guarda 0,12 (fração). */
function inHundredths(indicator: Indicator): boolean {
  const unit = INDICATOR[indicator].unit;
  return unit === "percent" || unit === "growth" || unit === "return" || unit === "points";
}

/**
 * O número que a pessoa digita no filtro para o que o servidor guarda:
 * percentual em %, o resto como está.
 */
export function toCriterion(indicator: Indicator, typed: number): number {
  return inHundredths(indicator) ? typed / 100 : typed;
}

export function fromCriterion(indicator: Indicator, stored: number): number {
  return inHundredths(indicator) ? Math.round(stored * 100 * 1e6) / 1e6 : stored;
}

/** A unidade que o campo do filtro mostra ao lado do número. */
export function criterionUnit(indicator: Indicator): string {
  const unit = INDICATOR[indicator].unit;
  if (unit === "points") return "p.p.";
  if (unit === "percent" || unit === "growth" || unit === "return") return "%";
  if (unit === "multiple") return "×";
  return "R$";
}

/** O que a pessoa lê no lugar de um número que falta, pelo motivo do servidor. */
const MARKET_GAP_TEXT: Record<string, string> = {
  ...GAP_TEXT,
  non_positive_base: "prejuízo, patrimônio ou base zero ou negativa: a razão não tem sentido",
  unit: "unit: o preço é de uma cesta de ações, e o lucro e o patrimônio são por ação",
  no_dividend_data: "a página do emissor na B3 ainda não foi lida",
  no_trades: "sem negócio nos últimos pregões",
  no_price: "sem preço",
  pending: "balanços ainda não lidos da CVM",
  no_cvm_code: "a B3 não informa código CVM para este papel",
  no_filings: UNSUPPORTED_TEXT.no_filings,
  fund_not_found: UNSUPPORTED_TEXT.fund_not_found,
  not_listed_on_b3: UNSUPPORTED_TEXT.not_listed_on_b3,
  exchange_traded_product: UNSUPPORTED_TEXT.exchange_traded_product,
};

/**
 * Os motivos do retorno no período (docs/mercado.md, "Sem número"). O
 * `no_dividend_data` do DY fala da página do emissor; no retorno total, o
 * motivo é a leitura dos proventos do período.
 */
const RETURN_GAP_TEXT: Record<string, string> = {
  listed_after_base_date: "sem pregão até a data-base: começou a ser negociado depois dela",
  no_trade_near_base_date: "sem negócio nos 10 pregões até a data-base",
  history_pending: "histórico de pregões ainda em leitura",
  no_dividend_data: "proventos do período ainda sem leitura completa na B3",
  unadjusted_corporate_event: "cisão, resgate ou outro evento no período que o Prumo não ajusta",
  session_unavailable: "a B3 não tem mais o arquivo de um pregão do período",
  benchmark_unavailable: "a referência está sem número no período",
};

/** O texto de um motivo; nas três medidas do retorno, o mapa delas vem antes do geral. */
export function gapText(gap: string | undefined | null, indicator?: Indicator): string {
  if (!gap) return "sem número";
  const own = indicator && isReturnIndicator(indicator) ? RETURN_GAP_TEXT[gap] : undefined;
  return own ?? MARKET_GAP_TEXT[gap] ?? "sem número";
}

/** O motivo de um retorno sem número, como as frases da comparação o escrevem. */
export function returnGapText(gap: string | undefined | null): string {
  return gapText(gap, "total_return");
}

/** O endereço da página de um ativo do mercado. */
/** O nome do preço antigo (o do botão da marca): a data escrita e o porquê. */
export function stalePriceLabel(priceDate: string): string {
  return `Preço de ${isoDay(priceDate, true)}: fechamento de mais de 5 pregões antes do pregão da tabela`;
}

/** O que a marca do preço antigo explica: de quando é o preço e o que isso muda na linha. */
export function stalePriceTip(priceDate: string): string {
  return `O último fechamento do lote padrão é de ${isoDay(priceDate, true)}, mais de 5 pregões antes do pregão da tabela: o papel negociou pouco desde então. O preço e os indicadores que usam o preço são desse dia.`;
}

export function assetPath(symbol: string): string {
  return `mercado/ativo/${encodeURIComponent(symbol.toUpperCase())}`;
}

/** Só ações e FIIs da B3 entram no rastreador e nos seguidos: a busca do cadastro também traz EUA e cripto. */
export function opensMarketPage(suggestion: SymbolSuggestion): boolean {
  return suggestion.listed_on_b3 && (suggestion.suggested_class === "br_stocks" || suggestion.suggested_class === "br_reits");
}

/** A página do ativo cobre também ações e REITs dos EUA (os fundamentos da SEC). */
export function opensAssetPage(suggestion: SymbolSuggestion): boolean {
  const us = !suggestion.listed_on_b3 && (suggestion.suggested_class === "intl_stocks" || suggestion.suggested_class === "us_reits");
  return opensMarketPage(suggestion) || us;
}
