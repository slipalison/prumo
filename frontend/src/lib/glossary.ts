import { GLOSSARY } from "./glossaryTerms";

/**
 * O glossário do Prumo: toda sigla e todo jargão que a tela usa, com a mesma
 * explicação em todo o app (docs/design.md, "Glossário"). Cada termo diz **o
 * que é** e **como ler**, em uma frase cada, e nunca o que fazer com o
 * dinheiro: o Prumo informa, não recomenda.
 *
 * Os termos ficam em `glossaryTerms.ts`; aqui, a busca. Quem mostra é o `Term`
 * (`components/Term.tsx`), no ponteiro, no foco e no toque, e a página
 * Glossário (`#/tudo/glossario`). Termo novo é uma entrada na lista: o `Term`,
 * a página, a busca de "Tudo" e os rótulos comuns (`StatStrip`, `DataTable`)
 * saem dela.
 */

export type GlossaryGroup = "unidades" | "indices" | "ativos" | "carteira" | "renda" | "desempenho" | "risco" | "movimento" | "fundamentos" | "impostos";

export type GlossaryEntry = {
  /** A âncora do termo na página (`#/tudo/glossario?termo=<id>`) e a chave do `Term`. */
  id: string;
  /** Como o termo aparece na tela: "P/VP", "a.a.", "Volatilidade". */
  term: string;
  /** O nome por extenso, quando o termo é sigla: "preço sobre valor patrimonial". */
  name?: string;
  /** O que é, em uma frase. */
  what: string;
  /** Como ler o número, em uma frase. Sem conselho. */
  how: string;
  group: GlossaryGroup;
  /** Outras grafias que a tela usa para a mesma coisa ("dividend yield", "ao ano"). */
  aliases?: readonly string[];
  /** Palavras que só servem à busca: a grafia comum que não precisa de marca na tela ("ao ano"). */
  search?: readonly string[];
  /**
   * `false` para palavra comum demais para ser marcada sozinha num rótulo
   * ("nota", "classe", "caixa"): continua no glossário e no `Term` explícito.
   */
  auto?: boolean;
};

export const GLOSSARY_GROUPS: ReadonlyArray<{ id: GlossaryGroup; label: string }> = [
  { id: "unidades", label: "Unidades e taxas" },
  { id: "indices", label: "Índices de referência" },
  { id: "ativos", label: "Tipos de ativo" },
  { id: "carteira", label: "Carteira e aporte" },
  { id: "renda", label: "Renda" },
  { id: "desempenho", label: "Desempenho" },
  { id: "risco", label: "Risco" },
  { id: "movimento", label: "Movimento do preço" },
  { id: "fundamentos", label: "Fundamentos das empresas e dos fundos" },
  { id: "impostos", label: "Impostos" },
];

export { GLOSSARY };

const BY_ID = new Map(GLOSSARY.map((entry) => [entry.id, entry]));

/** O termo pela chave; `undefined` se a chave não existe. */
export function glossaryEntry(id: string): GlossaryEntry | undefined {
  return BY_ID.get(id);
}

const WORD = String.raw`\p{L}\p{N}`;

const escapeRegExp = (text: string) => text.replaceAll(/[.*+?^${}()|[\]\\/]/g, String.raw`\$&`);

/** As grafias de um termo, da mais longa para a mais curta (a longa vence quando uma contém a outra). */
function spellings(entry: GlossaryEntry): string[] {
  return [entry.term, ...(entry.aliases ?? [])].sort((a, b) => b.length - a.length);
}

/** Sigla: só maiúsculas, algarismos, barra, ponto e "&" ("PM", "P/VP", "S&P", "FIIs" com o "s" do plural). */
const ACRONYM = /^[A-Z0-9][A-Z0-9&/.]+s?$/;

/**
 * As grafias como palavra inteira: não casam no meio de outra palavra ("PM" em
 * "PMT", "DY" em "DYNAMO"). Ponto e barra fazem parte da grafia ("a.a.",
 * "P/VP"). `null` quando não há grafia para a expressão.
 */
function wholeWord(list: readonly string[], flags: string): RegExp | null {
  if (list.length === 0) return null;
  return new RegExp(String.raw`(?<![${WORD}])(?:${list.map(escapeRegExp).join("|")})(?![${WORD}])`, flags);
}

/**
 * Sigla só vale com a caixa exata ("DY", nunca "dy" no meio de um texto);
 * palavra vale com qualquer caixa ("Volatilidade", "VOLATILIDADE").
 */
function patterns(entry: GlossaryEntry): RegExp[] {
  const all = spellings(entry);
  const acronyms = wholeWord(all.filter((spelling) => ACRONYM.test(spelling)), "u");
  const words = wholeWord(all.filter((spelling) => !ACRONYM.test(spelling)), "iu");
  return [acronyms, words].filter((expression) => expression !== null);
}

const PATTERNS: ReadonlyArray<{ entry: GlossaryEntry; tests: RegExp[] }> = GLOSSARY.map((entry) => ({ entry, tests: patterns(entry) }));

type Found = { entry: GlossaryEntry; at: number; end: number };

/** Uma grafia dentro de outra mais longa ("margem" dentro de "dívida líquida/EBITDA") perde para a longa. */
const inside = (one: Found, other: Found) => other !== one && other.at <= one.at && other.end >= one.end && other.end - other.at > one.end - one.at;

/**
 * Os termos do glossário que um rótulo curto cita, na ordem em que aparecem
 * ("Volatilidade a.a." → volatilidade, a.a.). Só os que podem ser marcados
 * sozinhos (`auto`); palavra comum ("nota", "classe") fica de fora.
 */
export function termsIn(label: string): GlossaryEntry[] {
  const found: Found[] = [];
  for (const { entry, tests } of PATTERNS) {
    if (entry.auto === false) continue;
    // A grafia que começa antes é a que vale para a ordem; empatadas, a mais longa.
    const hits = tests.flatMap((test) => {
      const match = test.exec(label);
      return match ? [{ at: match.index, length: match[0].length }] : [];
    });
    const first = hits.sort((a, b) => a.at - b.at || b.length - a.length)[0];
    if (first) found.push({ entry, at: first.at, end: first.at + first.length });
  }
  return found
    .filter((one) => !found.some((other) => inside(one, other)))
    .sort((a, b) => a.at - b.at)
    .map((one) => one.entry);
}

/** Minúsculas e sem acento, para a busca ("correlacao" acha "Correlação"). */
export function fold(text: string): string {
  return text.normalize("NFD").replaceAll(/\p{M}/gu, "").toLowerCase();
}

/** Quão bem um termo responde à busca: 0 é a grafia exata; -1, não responde. */
function rank(entry: GlossaryEntry, needle: string): number {
  const names = [entry.term, ...(entry.aliases ?? []), ...(entry.search ?? []), entry.name ?? ""].map(fold);
  if (names.includes(needle)) return 0;
  if (names.some((name) => name.startsWith(needle))) return 1;
  if (names.some((name) => name.includes(needle))) return 2;
  return fold(`${entry.what} ${entry.how}`).includes(needle) ? 3 : -1;
}

/** Os termos que respondem a uma busca digitada: pela grafia, pelo nome e pelo que é. Sem busca, todos. */
export function searchGlossary(query: string): GlossaryEntry[] {
  const needle = fold(query.trim());
  if (needle === "") return [...GLOSSARY];
  return GLOSSARY.map((entry) => ({ entry, rank: rank(entry, needle) }))
    .filter((one) => one.rank >= 0)
    .sort((a, b) => a.rank - b.rank)
    .map((one) => one.entry);
}

/** O endereço do termo na página Glossário. */
export function glossaryHref(id: string): string {
  return `#/tudo/glossario?termo=${id}`;
}
