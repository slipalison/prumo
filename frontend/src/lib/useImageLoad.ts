import { useCallback, useState } from "react";

type ImageLoad = {
  /** A imagem falhou (ou respondeu 404): quem usa mostra o que está por baixo. */
  failed: boolean;
  loaded: boolean;
  /** Já estava em cache no primeiro quadro: aparece sem o esmaecer. */
  instant: boolean;
  ref: (node: HTMLImageElement | null) => void;
  onLoad: () => void;
  onError: () => void;
};

/**
 * O estado de uma imagem que entra por cima de um desenho próprio (o logo sobre
 * as iniciais, a capa da matéria sobre a do Prumo). É por endereço: uma imagem
 * nova tem nova chance depois de um erro.
 */
export function useImageLoad(src: string): ImageLoad {
  const [failed, setFailed] = useState<string | null>(null);
  const [loaded, setLoaded] = useState<string | null>(null);
  const [instant, setInstant] = useState<string | null>(null);

  // A imagem que já estava em cache vem completa no primeiro quadro: aparece
  // sem o fade (que faria o desenho de baixo piscar ao voltar para uma tela).
  const ref = useCallback(
    (node: HTMLImageElement | null) => {
      if (!node?.complete || node.naturalWidth === 0) return;
      setLoaded(src);
      setInstant(src);
    },
    [src],
  );

  return {
    failed: failed === src,
    loaded: loaded === src,
    instant: instant === src,
    ref,
    onLoad: () => setLoaded(src),
    onError: () => setFailed(src),
  };
}
