import type { ReactNode } from "react";
import type { Asset } from "../api/types";
import { assetHref, type PageAsset } from "../lib/assetPage";
import { assetName } from "../lib/rating";

/**
 * O nome de um ativo da carteira como link: a página dele em Mercado ou, para o
 * que não tem página (ETF, BDR, Fiagro, cripto, renda fixa), a folha na
 * Carteira. A mesma cara do ticker em Rastreador e Seguidos: a tinta do texto,
 * em negrito, sublinhado ao passar o ponteiro. Numa linha com `asset-link-row`,
 * o alvo é a linha inteira.
 */
export function AssetLink({ asset, children }: Readonly<{ asset: PageAsset & Pick<Asset, "display_name">; children?: ReactNode }>) {
  return (
    <a className="market-asset__symbol" href={assetHref(asset)}>
      {children ?? assetName(asset)}
    </a>
  );
}
