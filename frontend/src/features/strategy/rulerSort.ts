import type { Candidate } from "../../api/basketTypes";
import type { SortSpec } from "../../lib/sort";

/*
 * A ordem da régua da Cesta (`cesta.regua`, § 6.1 da spec de ordenar): no
 * servidor, antes da página. As chaves são as do `sort` da rota. A tela não
 * reordena o que vem; os valores abaixo são os mesmos números que o servidor
 * compara, para quem ler a spec conferir.
 */
export const RULER_SORT: SortSpec<Candidate> = {
  id: "cesta.regua",
  defaultIs: { by: "rule", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (row) => row.symbol },
    { key: "no", label: "Respostas · não", kind: "number", value: (row) => row.no },
    { key: "adherence", label: "Aderência", kind: "number", value: (row) => row.adherence_percent },
    // Na carteira, a nota completa; fora dela, o teto do intervalo (o número da coluna).
    { key: "full_score", label: "Nota possível", kind: "number", value: (row) => (row.in_portfolio ? row.full_score : (row.full_score_range?.[1] ?? null)) },
    { key: "yield", label: "Rendimento, média", kind: "number", value: (row) => row.yield_percent },
    { key: "yield_12m", label: "Rendimento, 12 meses", kind: "number", value: (row) => row.yield_12m_percent },
    { key: "liquidity", label: "Liquidez", kind: "number", value: (row) => row.liquidity },
    // A posição na regra só o servidor sabe (membros, elegíveis, pulados e os de fora, cada grupo na ordem da caminhada).
    { key: "rule", label: "Regra da cesta", kind: "ordinal", phrases: ["Pela regra da cesta", "Pela regra, ao contrário"], value: () => null },
  ],
};
