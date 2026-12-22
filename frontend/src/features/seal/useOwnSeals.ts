import { useMemo } from "react";
import { useFollows } from "../../api/market";
import { usePortfolio } from "../../api/queries";
import { sealSymbols, useSeals } from "../../api/sealQueries";
import type { Seal } from "../../api/sealTypes";
import type { Asset } from "../../api/types";

/** O ativo da carteira pode ter linha de selo? Ações Nacionais e Fundos Imobiliários com código. */
export function sealable(asset: Pick<Asset, "asset_class" | "symbol">): boolean {
  return asset.symbol !== null && (asset.asset_class === "br_stocks" || asset.asset_class === "br_reits");
}

export type OwnSeals = {
  /** Os códigos da carteira e dos seguidos na B3, sem repetir. */
  symbols: string[];
  seals: Readonly<Record<string, Seal>>;
  isPending: boolean;
  /** Alguma das leituras falhou: a tela segue sem os ativos da pessoa. */
  isError: boolean;
};

/**
 * Os selos dos ativos da pessoa (a carteira de agora e os seguidos), num pedido
 * só. `extra`: outros códigos que a mesma tela mostra (as notas só de um
 * ativo); `enabled` espera quem os traz, para não pedir duas vezes.
 */
export function useOwnSeals(extra: readonly string[], enabled = true): OwnSeals {
  const portfolio = usePortfolio();
  const follows = useFollows();
  const symbols = useMemo(
    () => sealSymbols([...(portfolio.data?.assets ?? []).filter(sealable).map((a) => a.symbol), ...(follows.data?.follows ?? []).map((f) => f.symbol)]),
    [portfolio.data, follows.data],
  );
  const asked = useMemo(() => sealSymbols([...symbols, ...extra]), [symbols, extra]);
  const listed = !portfolio.isPending && !follows.isPending;
  const query = useSeals(asked, enabled && listed);
  return {
    symbols,
    seals: query.data?.seals ?? {},
    isPending: !listed || (asked.length > 0 && query.isPending),
    isError: portfolio.isError || follows.isError || query.isError,
  };
}
