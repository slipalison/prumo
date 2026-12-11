import type { GlossaryEntry } from "../../lib/glossary";
import type { SortSpec } from "../../lib/sort";
import type { SearchResult } from "./featureMap";

/*
 * A ordem de Tudo › Todas as funções e do Glossário (docs/design.md, "Ordenar
 * tabelas e listas"). As duas listas têm busca: com texto na busca, a ordem
 * padrão é a da busca (o que responde melhor primeiro) e a opção vira
 * "Padrão: pela busca"; sem texto, o padrão é o agrupado (as áreas do menu, os
 * assuntos). Escolher o nome ordena de A a Z e desfaz os grupos: cada item diz
 * o que o grupo dizia. A escolha lembrada é a mesma com e sem busca.
 */

/** Com busca, o padrão é a ordem da busca. */
const BY_SEARCH = "pela busca";

export function featuresSortSpec(searching: boolean): SortSpec<SearchResult> {
  return {
    id: "tudo.funcoes",
    defaultLabel: searching ? BY_SEARCH : "pelas áreas do menu",
    fields: [{ key: "label", label: "Nome", kind: "text", value: (feature) => feature.label }],
  };
}

export function glossarySortSpec(searching: boolean): SortSpec<GlossaryEntry> {
  return {
    id: "tudo.glossario",
    defaultLabel: searching ? BY_SEARCH : "por assunto",
    fields: [{ key: "term", label: "Termo", kind: "text", value: (entry) => entry.term }],
  };
}
