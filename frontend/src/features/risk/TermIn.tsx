import { Term } from "../../components/Term";

type TermInProps = {
  /** A frase inteira, como a regra da tela a montou. */
  text: string;
  /** O trecho da frase que cita o termo ("Ibovespa", "correlação"). */
  word: string;
  /** A chave do termo no glossário, quando o trecho não é a grafia dele. */
  id?: string;
};

/**
 * Uma frase montada por regra (o resumo da tela, o subtítulo de um painel) com
 * o termo do glossário marcado na primeira vez em que aparece (docs/design.md,
 * "Glossário e `Term`": uma marca por bloco, onde o termo é apresentado). A
 * frase que não cita o trecho sai como veio.
 */
export function TermIn({ text, word, id }: Readonly<TermInProps>) {
  const at = text.indexOf(word);
  if (at < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, at)}
      <Term id={id}>{word}</Term>
      {text.slice(at + word.length)}
    </>
  );
}
