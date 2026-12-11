import type { CashMovement } from "../../api/cashTypes";
import { plural } from "../../lib/format";
import { effectiveOrder, type SortSpec, type SortState } from "../../lib/sort";

/*
 * A ordem de "De onde vem esse caixa" (docs/design.md, "Ordenar tabelas e
 * listas"). O servidor ordena os movimentos antes de cortar nos 30 (`GET
 * /cash`, `sort` + `direction`; só `recent` muda): ordenar por valor traz os 30
 * maiores de todos, e a frase acima da lista diz o recorte.
 */

/** O teto do servidor: quantos movimentos a lista traz, no máximo. */
export const MOVEMENTS_CAP = 30;

/** O valor como a linha o escreve: entrada positiva, aporte negativo. */
export function signedAmount(movement: CashMovement): number {
  return movement.kind === "contribution" ? -movement.amount : movement.amount;
}

/** Os campos da linha, na ordem em que aparecem: data, tipo, ativo e valor. */
export const CASH_SORT: SortSpec<CashMovement> = {
  id: "aportar.caixa",
  defaultIs: { by: "date", dir: "desc" },
  fields: [
    { key: "date", label: "Data", kind: "date", when: "past", value: (m) => m.date },
    // A ordem de A a Z dos nomes que a linha escreve: Aporte, Provento, Venda.
    { key: "kind", label: "Tipo", kind: "ordinal", rank: ["contribution", "income", "sale"], value: (m) => m.kind, phrases: ["Pelo tipo, de A a Z", "Pelo tipo, de Z a A"] },
    { key: "label", label: "Ativo", kind: "text", value: (m) => m.label },
    { key: "amount", label: "Valor", kind: "number", value: signedAmount },
  ],
};

const AZ = { asc: "de A a Z", desc: "de Z a A" } as const;

/** O recorte no teto e a frase abaixo dele, por ordem (§ 6.4 da spec). */
function phrasesOf(by: string, dir: "asc" | "desc"): { cut: string; phrase: string } {
  if (by === "amount") {
    return dir === "desc"
      ? { cut: `Os ${MOVEMENTS_CAP} maiores, com as saídas no fim`, phrase: "do maior para o menor" }
      : { cut: `Os ${MOVEMENTS_CAP} menores, com as saídas primeiro`, phrase: "do menor para o maior" };
  }
  if (by === "kind") return { cut: `Os ${MOVEMENTS_CAP} primeiros pelo tipo, ${AZ[dir]}`, phrase: `pelo tipo, ${AZ[dir]}` };
  if (by === "label") return { cut: `Os ${MOVEMENTS_CAP} primeiros pelo ativo, ${AZ[dir]}`, phrase: `pelo ativo, ${AZ[dir]}` };
  return dir === "desc"
    ? { cut: `Os ${MOVEMENTS_CAP} movimentos mais recentes`, phrase: "do mais novo para o mais velho" }
    : { cut: `Os ${MOVEMENTS_CAP} movimentos mais antigos`, phrase: "do mais velho para o mais novo" };
}

/**
 * A frase acima dos movimentos, pela ordem da lista na tela: no teto, o
 * recorte ("Os 30 maiores, com as saídas no fim"); abaixo dele, quantos e em
 * que ordem ("3 movimentos, do maior para o menor"). Um só não tem ordem.
 */
export function movementsSubtitle(count: number, shown: SortState): string {
  const order = effectiveOrder(CASH_SORT, shown) ?? { by: "date", dir: "desc" as const };
  const { cut, phrase } = phrasesOf(order.by, order.dir);
  if (count >= MOVEMENTS_CAP) return cut;
  if (count < 2) return `${count} ${plural(count, ["movimento", "movimentos"])}`;
  return `${count} movimentos, ${phrase}`;
}
