import type { Asset, AssetClass } from "../../api/types";
import { isB3Ticker } from "../../lib/assetClasses";
import { iconClass } from "../../lib/assetIcon";
import { assetPage, assetPath } from "../../lib/assetPage";

/** Um papel citado numa manchete: o que a etiqueta e a capa do Prumo precisam dele. */
export type NewsSymbol = {
  symbol: string;
  assetClass: AssetClass | null;
  /** A página do ativo; `null` quando o Prumo não tem uma (a etiqueta é texto). */
  href: string | null;
};

export type SymbolReader = (symbol: string) => NewsSymbol;

/**
 * Lê os papéis de uma manchete: os da carteira, com a classe que a pessoa deu e
 * a regra de quem tem página (`lib/assetPage.ts`); os outros são os seguidos e
 * os do mercado, que o servidor só manda quando têm página.
 */
export function symbolReader(assets: readonly Asset[]): SymbolReader {
  const held = new Map(assets.flatMap((asset) => (asset.symbol === null ? [] : [[asset.symbol.toUpperCase(), asset] as const])));
  return (symbol) => {
    const asset = held.get(symbol.toUpperCase());
    if (asset) return { symbol, assetClass: asset.asset_class, href: assetPage(asset) };
    return { symbol, assetClass: iconClass({ symbol }), href: isB3Ticker(symbol) ? `#/${assetPath(symbol)}` : null };
  };
}
