import type { TaxpayerRef } from "./taxTypes";

/** O que a aplicação no exterior é, para a ficha de Bens e Direitos. */
export type AbroadKind = "stock" | "etf" | "reit" | "treasury";

/** O tipo de rendimento americano (retenção lá: 30% no dividendo e no REIT, nada no Treasury). */
export type UsIncome = "stock_dividend" | "reit_distribution" | "treasury_interest";

/** A PTAX de fechamento de um dia (reais por dólar); `day` é o dia da cotação usada. */
export type PtaxQuote = { day: string; buy: number; sell: number };

export type AbroadRealization = {
  symbol: string;
  date: string;
  kind: "sale" | "redemption" | "amortization";
  quantity: number;
  /** Na moeda do negócio, líquido das taxas. */
  foreign_proceeds: number;
  currency: string;
  /** A PTAX de venda usada; `null` em reais. */
  ptax: PtaxQuote | null;
  proceeds: number;
  cost: number;
  result: number;
};

export type AbroadIncome = {
  symbol: string;
  name: string;
  income: UsIncome;
  pay_date: string;
  /** Em reais, como foi lançado. */
  gross: number;
  foreign_tax: number;
  /** 15% do bruto: o teto da dedução quando o rendimento entra inteiro na base. */
  credit_limit: number;
  ptax: PtaxQuote | null;
};

export type AbroadSummary = {
  gains: number;
  losses: number;
  income: number;
  carried_in: number;
  base: number;
  rate: number;
  tax_before_credit: number;
  foreign_tax_paid: number;
  /** `null`: dedução pendente (ir.md § 5.20 ou retenção restituível). */
  credit: number | null;
  tax_due: number | null;
  carried_out: number;
};

export type AbroadHolding = { quantity: number; cost: number; foreign_cost: number | null };

export type AbroadAsset = {
  symbol: string;
  name: string;
  kind: AbroadKind;
  group: string;
  code: string;
  /** 249, Estados Unidos. */
  country_code: string;
  currency: string;
  previous: AbroadHolding;
  current: AbroadHolding;
  /** "Rendimento ou Perda" do quadro Aplicação Financeira. */
  result: number;
  foreign_tax: number;
  foreign_tax_deductible: number;
};

export type AbroadSkipReason =
  | "missing_ptax"
  | "unknown_cost"
  | "ledger_inconsistent"
  | "transfer_between_taxpayers"
  | "value_only"
  | "unclassified_payment";

export type AbroadSkipped = { subject: string; date: string | null; reason: AbroadSkipReason; amount: number | null };

export type AbroadNotice = "payment_in_reais" | "opening_at_recorded_rate" | "adjustment_keeps_cost" | "refundable_withholding";

/** As dúvidas de docs/ir.md § 5 (16 a 22) do exterior. */
export type AbroadDoubt =
  | "abroad_codes"
  | "abroad_ptax_previous_day"
  | "abroad_cost_quote"
  | "abroad_average_cost"
  | "abroad_credit_with_loss"
  | "abroad_foreign_tax_field"
  | "abroad_accrued_interest";

export type AbroadRule = { text: string; source: string };

/** `GET /tax/abroad/{year}`. */
export type TaxAbroad = {
  taxpayer: TaxpayerRef;
  year: number;
  covered_years: number[];
  since_year: number;
  rules: { rate: number; rate_source: string; items: AbroadRule[] };
  summary: AbroadSummary;
  realizations: AbroadRealization[];
  incomes: AbroadIncome[];
  assets: AbroadAsset[];
  skipped: AbroadSkipped[];
  notices: AbroadNotice[];
  doubts: AbroadDoubt[];
  /** O último dia com PTAX guardada; `null` enquanto a série não chegou. */
  ptax_through: string | null;
};
