import { Term } from "../../components/Term";

/**
 * O que vem depois de "Ativo" no cabeçalho quando o selo fica embaixo do nome:
 * "Ativo ↕ · Selo". Vai no lugar do ⓘ, depois do botão de ordenar: a seta fica
 * colada em "Ativo", porque o selo não é coluna nem ordem.
 */
export function AssetSealHead() {
  return (
    <span>
      {" · "}
      <Term id="selo-prumo">Selo</Term>
    </span>
  );
}
