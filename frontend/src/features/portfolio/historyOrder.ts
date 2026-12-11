import type { Contribution } from "../../api/types";
import { plural } from "../../lib/format";
import { effectiveOrder, type SortSpec, type SortState } from "../../lib/sort";

/*
 * A ordem do Histórico de aportes (docs/design.md, "Ordenar tabelas e
 * listas"). O servidor ordena antes de cortar nos 200 (`GET /contributions`,
 * `sort` + `direction`): ordenar por valor traz os 200 maiores de todos, e o
 * subtítulo diz o recorte que a ordem escolheu.
 */

/** O teto do servidor: quantos aportes a lista traz, no máximo. */
export const HISTORY_CAP = 200;

/**
 * Os campos do histórico, na ordem em que aparecem na linha: a data, o valor
 * e, só em "Todas" (onde a linha diz a carteira), a carteira.
 */
export function historySortSpec(withPortfolio: boolean, nameOf: (id: string) => string | null): SortSpec<Contribution> {
  return {
    id: "carteira.aportes",
    defaultIs: { by: "created_at", dir: "desc" },
    fields: [
      { key: "created_at", label: "Data", kind: "date", when: "past", value: (c) => c.created_at },
      { key: "invested", label: "Valor investido", kind: "number", value: (c) => c.invested },
      ...(withPortfolio
        ? [{ key: "portfolio", label: "Carteira", kind: "text" as const, value: (c: Contribution) => (c.portfolio_id ? nameOf(c.portfolio_id) : null) }]
        : []),
    ],
  };
}

const AZ = { asc: "de A a Z", desc: "de Z a A" } as const;

/** O recorte no teto ("Os 200 maiores aportes") e a frase abaixo dele ("do maior para o menor"), por ordem. */
function phrasesOf(by: string, dir: "asc" | "desc"): { cut: string; phrase: string } {
  if (by === "invested") {
    return dir === "desc"
      ? { cut: `Os ${HISTORY_CAP} maiores aportes`, phrase: "do maior para o menor" }
      : { cut: `Os ${HISTORY_CAP} menores aportes`, phrase: "do menor para o maior" };
  }
  if (by === "portfolio") return { cut: `Os ${HISTORY_CAP} primeiros pela carteira, ${AZ[dir]}`, phrase: `pela carteira, ${AZ[dir]}` };
  return dir === "desc"
    ? { cut: `Os ${HISTORY_CAP} aportes mais recentes`, phrase: "do mais novo para o mais antigo" }
    : { cut: `Os ${HISTORY_CAP} aportes mais antigos`, phrase: "do mais antigo para o mais novo" };
}

/**
 * O subtítulo do histórico pela ordem da lista na tela (§ 6.4 da spec): no
 * teto, o recorte ("Os 200 maiores aportes"); abaixo dele, quantos e em que
 * ordem ("12 aportes registrados, do maior para o menor"). Nada enquanto
 * carrega ou com a lista vazia.
 */
export function historySubtitle(count: number | undefined, spec: SortSpec<Contribution>, shown: SortState): string | undefined {
  if (count === undefined || count === 0) return undefined;
  const order = effectiveOrder(spec, shown) ?? { by: "created_at", dir: "desc" as const };
  const { cut, phrase } = phrasesOf(order.by, order.dir);
  if (count >= HISTORY_CAP) return cut;
  return `${count} ${plural(count, ["aporte registrado", "aportes registrados"])}, ${phrase}`;
}
