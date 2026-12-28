import { uncoveredText } from "./newsStory";

/** A linha do fim da lista: os papéis de fora da B3, que não têm fonte de notícia, pelo nome. */
export function Uncovered({ symbols }: Readonly<{ symbols: readonly string[] }>) {
  const text = uncoveredText(symbols);
  return text === null ? null : <p className="field__hint">{text}</p>;
}
