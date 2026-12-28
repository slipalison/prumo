import type { AssetClass, ClassChecklistKind } from "../api/types";

export { ASSET_CLASSES } from "../api/types";

/** Como a classe é medida: cota inteira, fração (cripto) ou valor (renda fixa). */
export type UnitKind = "unit" | "fraction" | "value";

export type ClassMeta = {
  label: string;
  shortLabel: string;
  checklist: ClassChecklistKind | null;
  unit: UnitKind;
  /** Substantivo da unidade, singular e plural ("cota", "cotas"). */
  noun: [string, string];
};

export const CLASS_META: Record<AssetClass, ClassMeta> = {
  br_stocks: { label: "Ações Nacionais", shortLabel: "Ações BR", checklist: "stocks", unit: "unit", noun: ["ação", "ações"] },
  br_reits: { label: "Fundos Imobiliários", shortLabel: "FIIs", checklist: "real_estate", unit: "unit", noun: ["cota", "cotas"] },
  intl_stocks: { label: "Ações Internacionais", shortLabel: "Ações EUA", checklist: "stocks", unit: "unit", noun: ["ação", "ações"] },
  us_reits: { label: "REITs", shortLabel: "REITs", checklist: "real_estate", unit: "unit", noun: ["cota", "cotas"] },
  crypto: { label: "Criptomoedas", shortLabel: "Cripto", checklist: null, unit: "fraction", noun: ["unidade", "unidades"] },
  fixed_income: { label: "Renda Fixa", shortLabel: "Renda Fixa", checklist: null, unit: "value", noun: ["real", "reais"] },
  intl_fixed_income: {
    label: "Renda Fixa Internacional",
    shortLabel: "RF Intl.",
    checklist: null,
    unit: "value",
    noun: ["real", "reais"],
  },
};

/** Ações Nacionais e FIIs: o mercado delas já é a B3. */
export function isNativeB3(assetClass: AssetClass): boolean {
  return assetClass === "br_stocks" || assetClass === "br_reits";
}

/**
 * Se a classe aceita um ativo negociado na B3 fora do seu mercado natural —
 * ETF de bitcoin em Cripto, BDR em Ações EUA, ETF de IMA-B em Renda Fixa.
 */
export function acceptsB3Listing(assetClass: AssetClass): boolean {
  return !isNativeB3(assetClass);
}

/**
 * O título público com preço do próprio Tesouro, na Renda Fixa Internacional:
 * o Treasury americano, cadastrado pelo CUSIP e contado em lotes de US$ 100 de
 * face (docs/treasuries.md).
 */
export function isUsTreasury(asset: { asset_class: AssetClass; treasury: boolean }): boolean {
  return asset.treasury && asset.asset_class === "intl_fixed_income";
}

/** Onde o título é emitido: "Tesouro Direto" ou "Treasury americano". */
export function bondVenue(assetClass: AssetClass): string {
  return assetClass === "intl_fixed_income" ? "Treasury americano" : "Tesouro Direto";
}

/**
 * A unidade de um ativo: na B3 é cota inteira, seja qual for a classe; o
 * título do Tesouro Direto é fração (de título), mesmo dentro de Renda Fixa;
 * o Treasury americano é o lote inteiro de US$ 100 de face.
 */
export function unitOf(assetClass: AssetClass, listedOnB3: boolean, treasury = false): UnitKind {
  if (treasury) return assetClass === "intl_fixed_income" ? "unit" : "fraction";
  return listedOnB3 ? "unit" : CLASS_META[assetClass].unit;
}

/** O substantivo da unidade: ETF e BDR da B3 fora de Ações BR e FIIs são "cotas". */
export function nounOf(assetClass: AssetClass, listedOnB3: boolean, treasury = false): [string, string] {
  if (treasury && assetClass === "intl_fixed_income") return ["lote de US$ 100", "lotes de US$ 100"];
  if (treasury) return ["título", "títulos"];
  return listedOnB3 && acceptsB3Listing(assetClass) ? ["cota", "cotas"] : CLASS_META[assetClass].noun;
}

/** A chave de um título do Tesouro (`TD-IPCA-20350515`): não é um ticker que a pessoa leia. */
export function isTreasuryKey(symbol: string | null | undefined): boolean {
  return /^TD-[A-Z]+-\d{8}$/.test(symbol ?? "");
}

/**
 * Formato de ticker da B3 (4 letras e 1–2 dígitos: PETR4, IVVB11, AAPL34).
 * Cripto (BTC) e bolsa americana (VOO, AAPL) não têm dígito no fim.
 */
export function looksLikeB3Ticker(raw: string): boolean {
  return /^[A-Z0-9]{4}\d{1,2}F?$/.test(raw.trim().toUpperCase().replace(/\.SA$/, ""));
}

/**
 * O código de um papel no mercado à vista da B3: quatro letras ou números do
 * emissor e um ou dois dígitos (`FORT3`, `GAMA11`, `F4KE3`), sem ".SA" e sem o
 * "F" do fracionário. É o que decide, pelo endereço, se a página do ativo é a
 * da B3 ou a dos EUA; o servidor lê o emissor do mesmo jeito (`parse_ticker`).
 */
export function isB3Ticker(symbol: string): boolean {
  return /^[A-Z0-9]{4}\d{1,2}$/.test(symbol.toUpperCase());
}

/** Cor da classe como variável CSS — a mesma nos dois temas, com tons próprios. */
export function classColor(assetClass: AssetClass): string {
  return `var(--c-${assetClass})`;
}

export function isValueBased(assetClass: AssetClass): boolean {
  return CLASS_META[assetClass].unit === "value";
}

/**
 * Palpite local para quando a pessoa digita o ticker sem escolher sugestão:
 * B3 terminando em 11 costuma ser FII; 4 letras + 1–2 dígitos, ação da B3.
 * `null` quando não dá para dizer — a classe escolhida continua valendo.
 */
export function guessClassFromSymbol(raw: string): AssetClass | null {
  const symbol = raw.trim().toUpperCase().replace(/\.SA$/, "");
  if (/^[A-Z]{4}11$/.test(symbol)) return "br_reits";
  if (/^[A-Z]{4}\d{1,2}F?$/.test(symbol)) return "br_stocks";
  if (/^(BTC|ETH|SOL|USDT|USDC|BNB|XRP|ADA|DOGE)$/.test(symbol)) return "crypto";
  return null;
}

export const CHECKLIST_CLASSES: Record<ClassChecklistKind, AssetClass[]> = {
  stocks: ["br_stocks", "intl_stocks"],
  real_estate: ["br_reits", "us_reits"],
};
