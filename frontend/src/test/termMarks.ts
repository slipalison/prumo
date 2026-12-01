/*
 * As marcas do glossário (`Term`) de uma tela, para os testes de siglas
 * (docs/design.md, "Glossário e `Term`"): cada termo é marcado uma vez por
 * bloco (o cabeçalho da tela, cada painel), nunca em cada valor.
 */

/** Os blocos de uma tela: o cabeçalho e cada painel. */
function blocksOf(root: ParentNode): Element[] {
  return [...root.querySelectorAll(".page-header, .panel")];
}

/** O texto de cada marca de termo dentro de um bloco, sem as dos blocos de dentro. */
function marksOf(block: Element): string[] {
  return [...block.querySelectorAll("button.term")]
    .filter((mark) => mark.closest(".page-header, .panel") === block)
    .map((mark) => (mark.textContent ?? "").trim().toLocaleLowerCase("pt-BR"));
}

/** Os termos marcados duas vezes no mesmo bloco (vazio quando a tela segue a regra). */
export function repeatedMarks(root: ParentNode = document.body): string[] {
  return blocksOf(root).flatMap((block) => {
    const marks = marksOf(block);
    return marks.filter((mark, index) => marks.indexOf(mark) !== index);
  });
}
