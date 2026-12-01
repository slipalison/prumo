import { useMemo, useState, type ReactNode } from "react";
import { PointedAssetContext } from "./pointedAsset";

/** Guarda o ativo apontado da página "de onde vem o risco" para as partes do risco, as bolhas e a tabela. */
export function PointedAssetProvider({ children }: Readonly<{ children: ReactNode }>) {
  const [key, set] = useState<string | null>(null);
  const value = useMemo(() => ({ key, set }), [key]);
  return <PointedAssetContext.Provider value={value}>{children}</PointedAssetContext.Provider>;
}
