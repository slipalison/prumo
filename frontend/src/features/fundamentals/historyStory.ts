import type { CompanyYear, FundYear, HoldingDiscount, StakeIssue, DiscountGap } from "../../api/fundamentalsHistoryTypes";
import type { Figure } from "../../api/fundamentalsTypes";
import { formatPercent } from "../../lib/format";

/**
 * Os títulos-conclusão do histórico ano a ano e do desconto de holding
 * (docs/design.md, "Título-conclusão"): fato com número e período, nunca
 * juízo. Sem dado para a conta, o título diz só o que o painel é.
 */

/** Como o número de um indicador se escreve. */
export type IndicatorUnit = "money" | "price" | "percent" | "multiple" | "ratio";

export type Indicator<Id extends string> = {
  id: Id;
  /** O nome curto, na linha da tabela e no seletor. */
  label: string;
  /** O sujeito da frase-conclusão, com o artigo ("O lucro", "A margem bruta"). */
  subject: string;
  /** O verbo de subir: valor "cresceu", razão "subiu". */
  up: "cresceu" | "subiu";
  unit: IndicatorUnit;
  /** Só conta como "cresceu" o ano com o número positivo (lucro que sai do prejuízo e fica negativo não cresceu). */
  positiveOnly?: boolean;
  /** O grupo da tabela. */
  group: string;
};

export type CompanyIndicatorId =
  | "revenue"
  | "net_income"
  | "gross_margin"
  | "ebit_margin"
  | "net_margin"
  | "roe"
  | "roic"
  | "net_debt_to_ebitda"
  | "payout"
  | "dividend_yield"
  | "price"
  | "market_cap"
  | "price_to_earnings"
  | "price_to_book"
  | "ev_to_ebit"
  | UsIndicatorId;

/** EUA: as linhas que só a SEC dá (fluxo de caixa livre, recompra, LPA, FFO). */
export type UsIndicatorId =
  | "free_cash_flow"
  | "net_buyback"
  | "diluted_eps"
  | "ffo"
  | "ffo_per_share"
  | "price_to_ffo"
  | "dividends_to_ffo";

const US_ID_SET: ReadonlySet<string> = new Set<UsIndicatorId>([
  "free_cash_flow",
  "net_buyback",
  "diluted_eps",
  "ffo",
  "ffo_per_share",
  "price_to_ffo",
  "dividends_to_ffo",
]);

/** As linhas de caixa e acionistas de uma empresa dos EUA. */
export const US_CASH_INDICATORS: readonly Indicator<CompanyIndicatorId>[] = [
  { id: "free_cash_flow", label: "Fluxo de caixa livre (FCF)", subject: "O fluxo de caixa livre", up: "cresceu", unit: "money", positiveOnly: true, group: "Caixa e acionistas" },
  { id: "net_buyback", label: "Recompra líquida", subject: "A recompra líquida", up: "cresceu", unit: "money", group: "Caixa e acionistas" },
  { id: "diluted_eps", label: "LPA diluído (reportado)", subject: "O LPA diluído", up: "cresceu", unit: "price", positiveOnly: true, group: "Caixa e acionistas" },
];

/** As linhas do FFO de um REIT dos EUA (o número principal dele). */
export const US_FFO_INDICATORS: readonly Indicator<CompanyIndicatorId>[] = [
  { id: "ffo", label: "FFO", subject: "O FFO", up: "cresceu", unit: "money", positiveOnly: true, group: "FFO (Nareit)" },
  { id: "ffo_per_share", label: "FFO por ação", subject: "O FFO por ação", up: "cresceu", unit: "price", positiveOnly: true, group: "FFO (Nareit)" },
  { id: "price_to_ffo", label: "P/FFO", subject: "O P/FFO", up: "subiu", unit: "multiple", group: "FFO (Nareit)" },
  { id: "dividends_to_ffo", label: "Dividendos ÷ FFO", subject: "A parte do FFO paga em dividendos", up: "subiu", unit: "percent", group: "FFO (Nareit)" },
];

export const COMPANY_INDICATORS: readonly Indicator<CompanyIndicatorId>[] = [
  { id: "revenue", label: "Receita líquida", subject: "A receita", up: "cresceu", unit: "money", positiveOnly: true, group: "Resultado" },
  { id: "net_income", label: "Lucro líquido", subject: "O lucro", up: "cresceu", unit: "money", positiveOnly: true, group: "Resultado" },
  { id: "gross_margin", label: "Margem bruta", subject: "A margem bruta", up: "subiu", unit: "percent", group: "Resultado" },
  { id: "ebit_margin", label: "Margem EBIT", subject: "A margem EBIT", up: "subiu", unit: "percent", group: "Resultado" },
  { id: "net_margin", label: "Margem líquida", subject: "A margem líquida", up: "subiu", unit: "percent", group: "Resultado" },
  { id: "roe", label: "ROE", subject: "O ROE", up: "subiu", unit: "percent", group: "Rentabilidade" },
  { id: "roic", label: "ROIC", subject: "O ROIC", up: "subiu", unit: "percent", group: "Rentabilidade" },
  { id: "net_debt_to_ebitda", label: "Dívida líquida/EBITDA", subject: "A dívida líquida sobre o EBITDA", up: "subiu", unit: "multiple", group: "Endividamento" },
  { id: "payout", label: "Payout", subject: "O payout", up: "subiu", unit: "percent", group: "Proventos" },
  { id: "dividend_yield", label: "Dividend yield", subject: "O dividend yield", up: "subiu", unit: "percent", group: "Proventos" },
  { id: "price", label: "Cotação no fim do ano", subject: "A cotação", up: "subiu", unit: "price", group: "Mercado" },
  { id: "market_cap", label: "Valor de mercado", subject: "O valor de mercado", up: "cresceu", unit: "money", group: "Mercado" },
  { id: "price_to_earnings", label: "P/L", subject: "O P/L", up: "subiu", unit: "multiple", group: "Mercado" },
  { id: "price_to_book", label: "P/VP", subject: "O P/VP", up: "subiu", unit: "ratio", group: "Mercado" },
  { id: "ev_to_ebit", label: "EV/EBIT", subject: "O EV/EBIT", up: "subiu", unit: "multiple", group: "Mercado" },
];

export type FundIndicatorId = "dividends_per_share" | "dividend_yield" | "price_to_book" | "nav_per_share" | "price" | "vacancy";

export const FUND_INDICATORS: readonly Indicator<FundIndicatorId>[] = [
  { id: "dividends_per_share", label: "Rendimento por cota", subject: "O rendimento por cota", up: "cresceu", unit: "price", positiveOnly: true, group: "Proventos" },
  { id: "dividend_yield", label: "Dividend yield", subject: "O dividend yield", up: "subiu", unit: "percent", group: "Proventos" },
  { id: "price", label: "Cotação no fim do ano", subject: "A cotação", up: "subiu", unit: "price", group: "Mercado" },
  { id: "nav_per_share", label: "Valor patrimonial por cota", subject: "O valor patrimonial por cota", up: "cresceu", unit: "price", group: "Mercado" },
  { id: "price_to_book", label: "P/VP", subject: "O P/VP", up: "subiu", unit: "ratio", group: "Mercado" },
  { id: "vacancy", label: "Vacância física", subject: "A vacância", up: "subiu", unit: "percent", group: "Imóveis" },
];

/**
 * As linhas do histórico da companhia: as da B3 e, nas dos EUA, as de caixa e
 * acionistas; no REIT, o FFO primeiro (o P/L engana com a depreciação).
 */
export function companyIndicators(us: boolean, reit: boolean): readonly Indicator<CompanyIndicatorId>[] {
  if (!us) return COMPANY_INDICATORS;
  return reit ? [...US_FFO_INDICATORS, ...COMPANY_INDICATORS, ...US_CASH_INDICATORS] : [...COMPANY_INDICATORS, ...US_CASH_INDICATORS];
}

/** O indicador de um exercício da companhia. */
export function companyFigure(year: CompanyYear, id: CompanyIndicatorId): Figure | null {
  if (US_ID_SET.has(id)) return year.us ? year.us[id as UsIndicatorId] : null;
  return year.figures ? year.figures[id as Exclude<CompanyIndicatorId, UsIndicatorId>] : null;
}

/** O indicador de um ano do FII. */
export function fundFigure(year: FundYear, id: FundIndicatorId): Figure {
  return year[id];
}

export type YearValue = { year: number; value: number | null };

/** Quantas comparações ano contra ano o título conta (os últimos cinco anos). */
export const TREND_WINDOW = 5;

/**
 * Em quantos dos últimos anos o indicador subiu contra o ano anterior: só
 * conta o par de anos seguidos com os dois números; `positiveOnly` (lucro,
 * receita) só conta como alta o ano com o número positivo. `null` sem nenhum
 * par para comparar.
 */
/** `last`: o ano mais novo de um par comparado. */
export function trend(values: readonly YearValue[], positiveOnly = false, window = TREND_WINDOW): { up: number; compared: number; last: number } | null {
  const sorted = [...values].sort((a, b) => a.year - b.year).slice(-(window + 1));
  let up = 0;
  let compared = 0;
  let last = 0;
  for (let i = 1; i < sorted.length; i++) {
    const before = sorted[i - 1];
    const now = sorted[i];
    if (before?.value == null || now?.value == null || now.year !== before.year + 1) continue;
    compared += 1;
    last = now.year;
    if (now.value > before.value && (!positiveOnly || now.value > 0)) up += 1;
  }
  return compared === 0 ? null : { up, compared, last };
}

/** O título-conclusão de um indicador ao longo dos anos: "O lucro cresceu em 4 dos últimos 5 anos". */
export function indicatorTitle<Id extends string>(indicator: Indicator<Id>, values: readonly YearValue[]): string {
  const t = trend(values, indicator.positiveOnly ?? false);
  if (!t) return `${indicator.label} por ano`;
  const { subject, up } = indicator;
  if (t.compared === 1) {
    const verb = t.up === 1 ? up : `não ${up}`;
    return `${subject} ${verb} em ${t.last} contra ${t.last - 1}`;
  }
  const span = `dos últimos ${t.compared} anos`;
  if (t.up === t.compared) return `${subject} ${up} em cada um ${span}`;
  if (t.up === 0) return `${subject} não ${up} em nenhum ${span}`;
  return `${subject} ${up} em ${t.up} ${span}`;
}

/** Os valores de um indicador da companhia, ano a ano (o ano sem balanço vem sem número). */
export function companyValues(years: readonly CompanyYear[], id: CompanyIndicatorId): YearValue[] {
  return years.map((y) => ({ year: y.year, value: companyFigure(y, id)?.value ?? null }));
}

export function fundValues(years: readonly FundYear[], id: FundIndicatorId): YearValue[] {
  return years.map((y) => ({ year: y.year, value: fundFigure(y, id).value }));
}

/** O texto de cada motivo para uma participação ficar fora da conta. */
export const STAKE_ISSUE_TEXT: Record<StakeIssue, string> = {
  not_listed: "sem ação negociada em bolsa",
  quantity_not_declared:
    "a posição acionária da CVM não traz a holding (participação abaixo de 5% de cada classe): sem a quantidade de ações, sem valor",
  position_mismatch: "as ações da posição acionária não fecham com o percentual que a holding declara",
  position_unverified: "sem o capital da investida ou o percentual declarado para conferir a quantidade",
  class_not_traded: "a holding tem ações de uma classe sem código de negociação único",
  no_quote: "sem cotação agora",
};

/** Por que o desconto não sai, em uma frase. */
export const DISCOUNT_GAP_TEXT: Record<DiscountGap, string> = {
  no_listed_stakes: "A holding não declara participação em companhia listada.",
  incomplete_stakes: "Alguma participação listada ficou fora da conta (o motivo está ao lado do nome): a soma seria menor que a verdadeira.",
  no_holding_value: "Sem o valor de mercado da holding (capital por classe, código de negociação ou cotação).",
};

/**
 * O título-conclusão do desconto: "A holding vale 18,4% menos que as
 * participações listadas" (positivo = desconto), "…mais…" (prêmio). Sem a
 * conta: o nome do painel.
 */
export function holdingTitle(h: HoldingDiscount | null): string {
  if (h?.discount == null) return "Desconto de holding";
  const pct = formatPercent(Math.abs(h.discount) * 100);
  if (Math.abs(h.discount) < 0.0005) return "A holding vale o mesmo que as participações listadas";
  return h.discount > 0
    ? `A holding vale ${pct} menos que as participações listadas`
    : `A holding vale ${pct} mais que as participações listadas`;
}
