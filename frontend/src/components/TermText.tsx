import { Fragment, useId } from "react";
import { glossaryEntry } from "../lib/glossary";
import { markedPieces, termPieces, type TermMark, type TermPiece } from "../lib/termPieces";
import { Term } from "./Term";

type TermTextProps =
  | {
      /** Os pedaços já separados por `termPieces` (quem monta o bloco controla o que já foi marcado). */
      pieces: readonly TermPiece[];
      children?: undefined;
      seen?: undefined;
      text?: undefined;
      marks?: undefined;
    }
  | {
      /** A frase como a tela a escreve ("do valor em FIIs vem de fundos com P/VP de até 1,10"). */
      children: string;
      /**
       * Os termos que o bloco já marcou. Cada termo leva a marca só na primeira
       * vez em que o bloco o apresenta (docs/design.md, "Glossário e `Term`"):
       * quem monta o bloco cria um conjunto e o passa a todas as frases dele.
       */
      seen?: Set<string>;
      pieces?: undefined;
      text?: undefined;
      marks?: undefined;
    }
  | {
      /** Uma frase pronta (o subtítulo de um painel, a resposta do topo)… */
      text: string;
      /** …com os termos que a tela escolheu marcar nela (palavra comum que não se marca sozinha). */
      marks: readonly TermMark[];
      children?: undefined;
      seen?: undefined;
      pieces?: undefined;
    };

/**
 * Quem marcou cada termo de um conjunto `seen`. O conjunto é preenchido
 * durante o desenho; sem saber o dono, a frase que marcou o termo o perderia
 * ao ser desenhada de novo (o `StrictMode` desenha duas vezes, e um bloco que
 * guarda o conjunto entre desenhos também): quem já é dono continua marcando.
 */
const owners = new WeakMap<Set<string>, Map<string, string>>();

function claimedPieces(text: string, seen: Set<string> | undefined, me: string): TermPiece[] {
  if (!seen) return termPieces(text);
  let owned = owners.get(seen);
  if (!owned) {
    owned = new Map();
    owners.set(seen, owned);
  }
  const mine = owned;
  const takenByOthers = new Set([...seen].filter((id) => mine.get(id) !== me));
  const pieces = termPieces(text, takenByOthers);
  for (const piece of pieces) {
    if (typeof piece === "string") continue;
    seen.add(piece.id);
    mine.set(piece.id, me);
  }
  return pieces;
}

function piecesOf(props: Readonly<TermTextProps>, me: string): readonly TermPiece[] {
  if (props.pieces !== undefined) return props.pieces;
  if (props.marks !== undefined) return markedPieces(props.text, props.marks);
  return claimedPieces(props.children, props.seen, me);
}

/**
 * Uma frase que cita siglas no meio do texto: marca com `Term` só a sigla (ou
 * o jargão), não a frase inteira, e cada termo uma vez por bloco. É para o
 * texto que a tela escreve por extenso (a linha de uma regra, um aviso, um
 * critério); rótulo curto e cabeçalho de coluna já saem marcados por
 * `TermLabel`. Palavra comum demais para marcar sozinha ("nota", "classe")
 * não é marcada aqui: a tela a marca com `Term id` ou `TermById`.
 *
 * Três formas de uso, com o mesmo motor (`lib/termPieces.ts`): a frase como
 * filho, com o conjunto `seen` do bloco (as siglas se marcam sozinhas); os
 * `pieces` já calculados por quem monta o bloco; ou `text` + `marks`, quando a
 * tela escolhe os termos (palavra comum, como "teto" e "proventos").
 */
/** A pontuação que fecha o termo e vai com ele para a linha seguinte (`Term trailing`). */
const CLOSING = /^[)\]},.;:!?%»”’…]+/;

export function TermText(props: Readonly<TermTextProps>) {
  const me = useId();
  const pieces = piecesOf(props, me);
  return (
    <>
      {pieces.map((piece, index) => {
        if (typeof piece !== "string") {
          const next = pieces[index + 1];
          const trailing = typeof next === "string" ? CLOSING.exec(next)?.[0] : undefined;
          return (
            <Term key={`${piece.id}-${index}`} id={piece.id} trailing={trailing}>
              {piece.text}
            </Term>
          );
        }
        // A pontuação colada no termo de antes já foi com ele.
        const previous = pieces[index - 1];
        const text = previous !== undefined && typeof previous !== "string" ? piece.replace(CLOSING, "") : piece;
        // A ordem dos pedaços não muda entre uma renderização e outra.
        return <Fragment key={`t${index}`}>{text}</Fragment>;
      })}
    </>
  );
}

/** Um rótulo com a marca de um termo escolhido pela tela (`id`), quando ele existe no glossário. */
export function TermById({ id, children }: Readonly<{ id: string | undefined; children: string }>) {
  if (!id || !glossaryEntry(id)) return <>{children}</>;
  return <Term id={id}>{children}</Term>;
}
