import { useEffect, useState } from "react";

/**
 * Se a janela casa com a media query agora, e de novo a cada mudança. Para o
 * que o CSS sozinho não resolve (o destaque que desliza precisa saber em qual
 * item mora). Sem `matchMedia` (teste), vale `fallback`.
 */
export function useMediaQuery(query: string, fallback = false): boolean {
  const [matches, setMatches] = useState(() =>
    typeof window.matchMedia === "function" ? window.matchMedia(query).matches : fallback,
  );
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return undefined;
    const media = window.matchMedia(query);
    const update = () => setMatches(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [query]);
  return matches;
}
