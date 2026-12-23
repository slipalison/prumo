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
  /** O nome de cada um, pelo código, como a carteira ou o mercado o escreve. */
  names: Readonly<Record<string, string>>;
  seals: Readonly<Record<string, Seal>>;
  isPending: boolean;
  /** Alguma das leituras falhou: a tela segue sem os ativos da pessoa. */
  isError: boolean;
  refetch: () => void;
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
  const names = useMemo(
    () =>
      Object.fromEntries([
        ...(follows.data?.follows ?? []).flatMap((f) => (f.asset?.name ? [[f.symbol, f.asset.name]] : [])),
        ...(portfolio.data?.assets ?? []).flatMap((a) => (a.symbol ? [[a.symbol, a.display_name]] : [])),
      ]) as Record<string, string>,
    [portfolio.data, follows.data],
  );
  const asked = useMemo(() => sealSymbols([...symbols, ...extra]), [symbols, extra]);
  const listed = !portfolio.isPending && !follows.isPending;
  const query = useSeals(asked, enabled && listed);
  return {
    symbols,
    names,
    seals: query.data?.seals ?? {},
    isPending: !listed || (asked.length > 0 && query.isPending),
    isError: portfolio.isError || follows.isError || query.isError,
    refetch: () => {
      if (portfolio.isError) void portfolio.refetch();
      if (follows.isError) void follows.refetch();
      if (query.isError) void query.refetch();
    },
  };
}
