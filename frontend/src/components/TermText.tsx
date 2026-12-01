import type { ReactNode } from "react";
import { termsIn, type GlossaryEntry } from "../lib/glossary";
import { Term } from "./Term";

type TermTextProps = {
  /** A frase como a tela a escreve ("do valor em FIIs vem de fundos com P/VP de até 1,10"), com palavras separadas por um espaço. */
  children: string;
  /**
   * Os termos que o bloco já marcou. Cada termo leva a marca só na primeira
   * vez em que o bloco o apresenta (docs/design.md, "Glossário e `Term`"):
   * quem monta o bloco cria um conjunto e o passa a todas as frases dele.
   */
  seen?: Set<string>;
};

/** O mais longo que uma grafia do glossário é, em palavras ("dívida líquida sobre patrimônio"). */
const MAX_WORDS = 4;

/** O termo cuja grafia é exatamente `text`: `termsIn` acha o termo dentro do texto, aqui ele tem de ser o texto todo. */
function spelledAs(text: string): GlossaryEntry | undefined {
  const lower = text.toLowerCase();
  return termsIn(text).find((entry) => [entry.term, ...(entry.aliases ?? [])].some((spelling) => spelling.toLowerCase() === lower));
}

/** A pontuação da frase colada ao fim de uma palavra ("ROE," "P/VP)"), que não faz parte do termo. */
const TRAILING = /[,;:!?)]+$/;

/**
 * Uma frase que cita siglas no meio do texto: marca com `Term` só a sigla (ou
 * o jargão), não a frase inteira. É para o texto que a tela escreve por
 * extenso (a linha de uma regra, um aviso); rótulo curto e cabeçalho de
 * coluna já saem marcados por `TermLabel`. Palavra comum demais para marcar
 * sozinha ("nota", "classe") não é marcada aqui: a tela a marca com `Term id`.
 */
export function TermText({ children, seen }: Readonly<TermTextProps>) {
  const words = children.split(" ");
  const out: ReactNode[] = [];
  let plain = "";
  let at = 0;
  while (at < words.length) {
    let size = 0;
    let entry: GlossaryEntry | undefined;
    let shown = "";
    for (let count = Math.min(MAX_WORDS, words.length - at); count >= 1 && !entry; count--) {
      const slice = words.slice(at, at + count).join(" ");
      // "p.p." termina em ponto e é o termo; "EBITDA." é o termo com o ponto da frase.
      const bare = slice.replace(TRAILING, "");
      shown = [bare, bare.replace(/\.$/, "")].find((candidate) => spelledAs(candidate)) ?? "";
      entry = shown ? spelledAs(shown) : undefined;
      if (entry) size = count;
    }
    const space = at === 0 ? "" : " ";
    if (entry && !seen?.has(entry.id)) {
      seen?.add(entry.id);
      out.push(plain + space);
      plain = "";
      out.push(
        <Term key={`${at}-${entry.id}`} id={entry.id}>
          {shown}
        </Term>,
      );
      // A pontuação que ficou colada ao termo volta ao texto corrido.
      plain = words.slice(at, at + size).join(" ").slice(shown.length);
      at += size;
    } else {
      plain += space + words[at];
      at += 1;
    }
  }
  if (plain) out.push(plain);
  return <>{out.filter((piece) => piece !== "")}</>;
}
