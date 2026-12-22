import { Term } from "../../components/Term";

/**
 * O cabeçalho da coluna do ativo quando o selo fica embaixo do nome: "Ativo ·
 * Selo". O selo não é coluna nem ordem; o nome sublinhado diz o que ele é.
 */
export function AssetSealHead() {
  return (
    <>
      Ativo · <Term id="selo-prumo">Selo</Term>
    </>
  );
}
