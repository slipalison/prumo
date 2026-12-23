import type { Asset } from "../../api/types";
import { paysDividends } from "../../lib/typicalMonths";

/**
 * As abas da folha do ativo (docs/design.md § 2, "Folha do ativo"): cada parte
 * tem nome à vista, uma aberta por vez, e o endereço guarda a aberta
 * (`?aba=`), para o mapa de "Tudo" apontar direto.
 */
export type AssetTab = "posicao" | "titulo" | "nota" | "lancamentos" | "movimento" | "selo" | "fundamentos" | "proventos" | "noticias" | "imoveis";

export const ASSET_TAB_LABEL: Readonly<Record<AssetTab, string>> = {
  posicao: "Posição",
  titulo: "Título",
  nota: "Nota",
  lancamentos: "Lançamentos",
  movimento: "Movimento",
  selo: "Selo",
  fundamentos: "Fundamentos",
  proventos: "Proventos",
  noticias: "Notícias",
  imoveis: "Imóveis",
};

const ORDER: readonly AssetTab[] = ["posicao", "titulo", "nota", "lancamentos", "movimento", "selo", "fundamentos", "proventos", "noticias", "imoveis"];

type TabTarget = Pick<Asset, "asset_class" | "symbol" | "listed_on_b3" | "treasury">;

/**
 * As abas que valem para o ativo, pela classe e pelo cadastro (nunca pelo dado
 * que ainda vai chegar: a linha de abas não pisca enquanto carrega). Posição,
 * Nota e Lançamentos valem para todos; o resto, onde a seção tem fonte.
 */
export function assetTabs(asset: TabTarget): AssetTab[] {
  const covered = asset.asset_class === "br_stocks" || asset.asset_class === "br_reits";
  const has: Record<AssetTab, boolean> = {
    posicao: true,
    // O Treasury americano: cupom, vencimento, preço limpo e sujo, YTM e duration.
    titulo: asset.treasury && asset.asset_class === "intl_fixed_income",
    nota: true,
    lancamentos: true,
    // ETF e BDR também: a aba diz por que a regra não vale para eles.
    movimento: covered && asset.symbol !== null,
    selo: covered && asset.symbol !== null,
    fundamentos: covered && asset.symbol !== null,
    proventos: asset.symbol !== null && paysDividends({ symbol: asset.symbol, assetClass: asset.asset_class, listedOnB3: asset.listed_on_b3 }),
    noticias: asset.symbol !== null && asset.listed_on_b3 && !asset.treasury,
    imoveis: asset.asset_class === "br_reits" && asset.symbol !== null,
  };
  return ORDER.filter((tab) => has[tab]);
}

/** `?aba=fundamentos` → `"fundamentos"`; qualquer outra coisa, `null`. */
export function parseAssetTab(value: string | null | undefined): AssetTab | null {
  return ORDER.find((tab) => tab === value) ?? null;
}

/** A aba que abre: a pedida, se o ativo a tem; senão a Nota (quem abriu para dar nota) ou a Posição. */
export function openingTab(available: readonly AssetTab[], wanted: AssetTab | null, rating: boolean): AssetTab {
  if (wanted && available.includes(wanted)) return wanted;
  return rating ? "nota" : "posicao";
}
