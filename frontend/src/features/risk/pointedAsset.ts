import { createContext, useContext } from "react";

/**
 * O ativo apontado na página "de onde vem o risco": apontar a barra de um
 * ativo nas partes do risco, a bolha dele no risco × retorno ou a linha dele
 * na tabela acende os outros dois (docs/design.md, "Efeitos de gráfico"). É só
 * aparência: nenhum número muda, e fora da página (o painel montado sozinho)
 * apontar não liga nada. Quem guarda o apontado é o `PointedAssetProvider`.
 */
export type PointedAsset = { key: string | null; set: (key: string | null) => void };

export const PointedAssetContext = createContext<PointedAsset>({ key: null, set: () => {} });

export function usePointedAsset(): PointedAsset {
  return useContext(PointedAssetContext);
}
