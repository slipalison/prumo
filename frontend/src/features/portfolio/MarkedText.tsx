import { Term } from "../../components/Term";
import { splitTerms, type TermMark, type TermPiece } from "./termText";

/** Os pedaços de `splitTerms` na tela: o texto corrido como veio, o termo com a explicação do glossário. */
export function TermPieces({ pieces }: Readonly<{ pieces: readonly TermPiece[] }>) {
  return (
    <>
      {pieces.map((piece, index) =>
        typeof piece === "string" ? (
          piece
        ) : (
          // A posição é a identidade do pedaço: a frase não muda de ordem.
          <Term key={`${piece.id}-${index}`} id={piece.id}>
            {piece.text}
          </Term>
        ),
      )}
    </>
  );
}

/** Uma frase pronta com a primeira ocorrência de cada termo marcada. */
export function TermText({ text, marks }: Readonly<{ text: string; marks: readonly TermMark[] }>) {
  return <TermPieces pieces={splitTerms(text, marks)} />;
}
