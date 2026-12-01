import { matchRanges } from "./matchRanges";

/**
 * O texto com o trecho achado pela busca em destaque (`<mark>`). Sem busca, é
 * o texto puro, sem elemento nenhum em volta: nada muda para quem só lê o mapa.
 */
export function Highlight({ text, query }: Readonly<{ text: string; query: string }>) {
  const ranges = matchRanges(text, query);
  if (ranges.length === 0) return <>{text}</>;
  const parts: Array<string | { hit: string; at: number }> = [];
  let cursor = 0;
  for (const [from, to] of ranges) {
    if (from > cursor) parts.push(text.slice(cursor, from));
    parts.push({ hit: text.slice(from, to), at: from });
    cursor = to;
  }
  if (cursor < text.length) parts.push(text.slice(cursor));
  return (
    <>
      {parts.map((part) =>
        typeof part === "string" ? (
          part
        ) : (
          <mark key={part.at} className="hit">
            {part.hit}
          </mark>
        ),
      )}
    </>
  );
}
