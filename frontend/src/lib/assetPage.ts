import type { Asset } from "../api/types";
import { isB3Ticker } from "./assetClasses";

/**
 * Quem tem página no Prumo e para onde leva o toque no nome de um ativo da
 * carteira (docs/design.md, "Da Carteira para a página do ativo"). A regra mora
 * aqui, e só aqui: a lista, a folha, a Composição e o Início perguntam a ela.
 */
export type PageAsset = Pick<Asset, "id" | "symbol" | "asset_class" | "listed_on_b3" | "treasury" | "tax_instrument_default" | "questionnaire">;

/** O endereço da página de um ativo do mercado, sem o `#/` (o que `navigate` recebe). */
export function assetPath(symbol: string): string {
  return `mercado/ativo/${encodeURIComponent(symbol.toUpperCase())}`;
}

/**
 * O código que o servidor aceita na página dos EUA (`valid_us_symbol`), menos o
 * que tem cara de papel da B3: a rota escolhe a página pelo formato, e ele cairia
 * na outra.
 */
function isUsTicker(symbol: string): boolean {
  return /^[A-Z][A-Z0-9.-]{0,11}$/.test(symbol.toUpperCase()) && !isB3Ticker(symbol);
}

/** Ação, unit ou fundo imobiliário: o que está na tabela do mercado da B3. ETF, BDR e Fiagro não estão, seja qual for a classe. */
function hasB3Page(asset: PageAsset): boolean {
  const listed = asset.tax_instrument_default === "stock" || asset.tax_instrument_default === "real_estate_fund";
  return listed && !asset.questionnaire?.etf;
}

/**
 * O link da página do ativo (`#/mercado/ativo/FORT3`), ou `null` quando o Prumo
 * não tem página para ele. Cripto nunca tem: "BTC" também é código de papel nos
 * EUA, e o link abriria outro ativo. Na dúvida, `null`: um link que falta
 * incomoda menos que um que dá erro.
 */
export function assetPage(asset: PageAsset): string | null {
  const { symbol } = asset;
  if (symbol === null || asset.treasury) return null;
  if (asset.listed_on_b3) return isB3Ticker(symbol) && hasB3Page(asset) ? `#/${assetPath(symbol)}` : null;
  const abroad = asset.asset_class === "intl_stocks" || asset.asset_class === "us_reits";
  return abroad && isUsTicker(symbol) ? `#/${assetPath(symbol)}` : null;
}

/** A folha do ativo na Carteira (`#/carteira?ativo=FAKE11`), pelo ticker ou, sem ele, pelo id. */
export function assetSheetHref(asset: Pick<Asset, "id" | "symbol">): string {
  return `#/carteira?${new URLSearchParams({ ativo: asset.symbol ?? asset.id }).toString()}`;
}

/** A página do ativo, se houver; senão a folha dele na Carteira. Nunca devolve link morto. */
export function assetHref(asset: PageAsset): string {
  return assetPage(asset) ?? assetSheetHref(asset);
}

/**
 * O mesmo papel em duas grafias: sem caixa, e com o ponto ou o traço da classe
 * da ação dos EUA (`XMP.B` no cadastro, `XMP-B` na SEC), como o servidor compara.
 */
export function sameTicker(held: string | null, wanted: string): boolean {
  const plain = (symbol: string) => symbol.toUpperCase().replaceAll(".", "-");
  return held !== null && plain(held) === plain(wanted);
}

/** O tipo de ativo sem página, para a folha dizer o motivo com o nome certo. */
export type PagelessKind = "etf" | "bdr" | "agribusiness_fund" | "crypto" | "fixed_income" | "other";

/** Pelo instrumento fiscal: em renda fixa ele é "sem regra", e o que a B3 negocia ali é ETF. */
const LISTED_KINDS: Partial<Record<Asset["tax_instrument_default"], PagelessKind>> = {
  etf: "etf",
  unsupported: "etf",
  bdr: "bdr",
  agribusiness_fund: "agribusiness_fund",
};

/** O tipo de um papel da B3 sem página: o que se sabe do ETF primeiro (o BDR de ETF é BDR), depois o instrumento. */
function listedKind(asset: PageAsset): PagelessKind {
  const venue = asset.questionnaire?.etf?.venue;
  if (venue) return venue === "bdr" ? "bdr" : "etf";
  return LISTED_KINDS[asset.tax_instrument_default] ?? "other";
}

/** Por que o ativo não tem página; `null` quando tem. */
export function pagelessKind(asset: PageAsset): PagelessKind | null {
  if (assetPage(asset) !== null) return null;
  if (asset.treasury) return "fixed_income";
  if (asset.listed_on_b3) return listedKind(asset);
  if (asset.asset_class === "crypto") return "crypto";
  if (asset.asset_class === "fixed_income" || asset.asset_class === "intl_fixed_income") return "fixed_income";
  return "other";
}
