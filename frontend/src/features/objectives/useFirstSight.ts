import { useEffect, useState } from "react";

/** As conquistas que a pessoa já viu (o brilho de chegada passa uma vez só). */
const SEEN_KEY = "prumo.conquests.seen";

function seenConquests(): string[] {
  try {
    const parsed: unknown = JSON.parse(globalThis.localStorage?.getItem(SEEN_KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed.filter((id): id is string => typeof id === "string") : [];
  } catch {
    return [];
  }
}

/** A conquista é nova se a pessoa ainda não a viu; depois de mostrada, fica marcada como vista. */
export function useFirstSight(id: string): boolean {
  const [fresh] = useState(() => !seenConquests().includes(id));
  useEffect(() => {
    if (!fresh) return;
    try {
      globalThis.localStorage?.setItem(SEEN_KEY, JSON.stringify([...seenConquests(), id]));
    } catch {
      // Sem armazenamento (modo privado): o brilho volta na próxima visita, e só isso.
    }
  }, [fresh, id]);
  return fresh;
}
