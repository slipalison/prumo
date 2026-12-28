import { useCallback, useEffect, useState } from "react";
import { replaceHash } from "../../lib/historyEntry";
import { hashQuery } from "../../lib/route";
import { readAddress, writeAddress, type PageAddress } from "./movementFilter";
import { MOVEMENTS_HREF } from "./movementLinks";

const isHere = (hash: string) => hash === MOVEMENTS_HREF || hash.startsWith(`${MOVEMENTS_HREF}?`);

/**
 * O recorte da página, junto do endereço: quem chega por um link já encontra a
 * lista filtrada, e voltar do papel devolve a lista como estava. Mexer num
 * filtro troca o endereço sem entrada nova no histórico.
 */
export function usePageAddress(): { address: PageAddress; change: (over: Partial<PageAddress>) => void } {
  const [address, setAddress] = useState(() => readAddress(hashQuery(window.location.hash)));

  useEffect(() => {
    const follow = () => {
      if (isHere(window.location.hash)) setAddress(readAddress(hashQuery(window.location.hash)));
    };
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  }, []);

  useEffect(() => {
    if (!isHere(window.location.hash)) return;
    const query = writeAddress(hashQuery(window.location.hash), address).toString();
    const target = query === "" ? MOVEMENTS_HREF : `${MOVEMENTS_HREF}?${query}`;
    if (target !== window.location.hash) replaceHash(target);
  }, [address]);

  const change = useCallback((over: Partial<PageAddress>) => setAddress((now) => ({ ...now, ...over })), []);
  return { address, change };
}
