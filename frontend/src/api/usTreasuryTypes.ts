// Espelho do JSON do Treasury americano de docs/api.md (§ Treasury americano).

/** O tipo do título: Bill (desconto, sem cupom), Note, Bond e TIPS (inflação). */
export type SecurityKind = "bill" | "note" | "bond" | "tips";

export type TreasurySecurity = {
  cusip: string;
  kind: SecurityKind;
  /** `Treasury Note 4,375% 30/11/2028`. */
  name: string;
  /** Cupom em % ao ano (zero no Bill). */
  coupon_rate: number;
  issue_date: string;
  dated_date: string;
  maturity: string;
  /** O prazo como o Tesouro americano escreve ("10-Year"). */
  term: string;
  /** Os próximos pagamentos de cupom (até 4). */
  next_coupon_dates: string[];
  /** TIPS: o CPI de referência da dated date. */
  ref_cpi_base: number | null;
};

/**
 * O título num dia, por US$ 100 de face. No TIPS, `clean`, `accrued` e `dirty`
 * são os reais e os `adjusted_*` multiplicam pelo index ratio.
 */
export type TreasuryValuation = {
  date: string;
  rate_source: "curve" | "price";
  curve: "nominal" | "real";
  /** O prazo ficou fora da curva e a taxa é a da ponta. */
  extrapolated: boolean;
  /** % ao ano, semestral; Bill: taxa de investimento; TIPS: real. */
  yield_percent: number;
  clean: number;
  accrued: number;
  dirty: number;
  index_ratio: number | null;
  /**
   * De onde veio o CPI de referência do dia: `official` (publicado pelo
   * Tesouro) ou `computed` (a regra do Tesouro com o CPI-U do BLS, até o
   * oficial sair); `null` fora do TIPS.
   */
  index_ratio_source: "official" | "computed" | null;
  adjusted_clean: number | null;
  adjusted_accrued: number | null;
  /** Um lote de US$ 100 de face, em dólares. */
  value_per_lot: number;
  current_yield: number | null;
  /** Em anos. */
  modified_duration: number | null;
  /** Bill: taxa de desconto (actual/360), em %. */
  discount_rate: number | null;
};

export type ValuationGap = "no_curve" | "missing_index_ratio" | "matured" | "out_of_range";

export type TreasuryLookup = {
  security: TreasurySecurity;
  valuation: TreasuryValuation | null;
  unavailable_reason: ValuationGap | null;
};

export type TreasuryCoupon = {
  pay_date: string;
  per_lot_usd: number;
  total_usd: number;
  total_brl: number | null;
  /** O IR retido lá fora: zero (portfolio interest). */
  withholding_rate: number;
};

export type TreasuryPosition = {
  lots: number;
  face_value: number;
  value_usd: number | null;
  fx_rate: number | null;
  value_brl: number | null;
  maturity_principal_usd: number;
};

export type AssetTreasury = TreasuryLookup & {
  position: TreasuryPosition;
  coupons: TreasuryCoupon[];
};

export type CreateTreasuryRequest = {
  cusip: string;
  /** Dólares, múltiplo de 100. */
  face_value?: number;
  /** `AAAA-MM-DD`. */
  purchase_date?: string;
  /** Preço limpo por US$ 100 de face (real no TIPS). */
  purchase_price?: number;
  /** Reais por dólar no dia da compra. */
  fx_rate?: number;
  score_override?: number;
  display_name?: string;
};
