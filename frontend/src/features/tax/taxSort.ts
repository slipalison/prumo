import type { Pool, PoolResult, TaxMonth } from "../../api/taxTypes";
import type { SortSpec } from "../../lib/sort";
import { POOL_LABEL } from "./taxText";

/*
 * As ordens das listas de Impostos que mais de um arquivo usa (docs/design.md,
 * "Ordenar tabelas e listas"). As que só uma tela usa ficam nela.
 */

/** Os grupos de prejuízo na ordem do Prumo (a de `POOL_LABEL`): ações, day trade, FII, Fiagro. */
const POOL_ORDER = Object.keys(POOL_LABEL) as Pool[];

/** Os grupos que a conta de um mês mostra: os que tiveram resultado ou prejuízo a compensar. */
export function detailPools(month: TaxMonth): PoolResult[] {
  return month.pools.filter((p) => p.result !== 0 || p.loss_before !== 0);
}

/**
 * "Como cada mês foi apurado" (`impostos.apuracao`): uma ordem só para as
 * tabelas de todos os meses, com o "Ordenar por" no alto do painel. O padrão é
 * o grupo, na ordem do Prumo.
 */
export const APURACAO_SORT: SortSpec<PoolResult> = {
  id: "impostos.apuracao",
  defaultIs: { by: "pool", dir: "asc" },
  fields: [
    { key: "pool", label: "Grupo", kind: "ordinal", rank: POOL_ORDER, value: (p) => p.pool },
    { key: "result", label: "Resultado", kind: "number", value: (p) => p.result },
    { key: "loss_before", label: "Prejuízo antes", kind: "number", value: (p) => p.loss_before },
    { key: "loss_used", label: "Compensado", kind: "number", value: (p) => p.loss_used },
    { key: "base", label: "Base", kind: "number", value: (p) => p.base },
    { key: "rate", label: "Alíquota", kind: "number", value: (p) => p.rate },
    { key: "tax", label: "Imposto", kind: "number", value: (p) => p.tax },
    { key: "loss_after", label: "Prejuízo que fica", kind: "number", value: (p) => p.loss_after },
  ],
};

/** O que ficou fora da conta, no Brasil ou no exterior: o assunto, a data, o valor e o motivo. */
type SkippedItem<R extends string> = { subject: string; date: string | null; amount: number | null; reason: R };

/**
 * A ordem de uma lista de "fora da conta" (`impostos.fora-da-conta` no Imposto
 * do mês e na Declaração; `impostos.exterior.fora` no exterior). O padrão é a
 * ordem em que a apuração encontrou cada item.
 */
export function skippedSort<R extends string>(id: string, reasons: Readonly<Record<R, string>>): SortSpec<SkippedItem<R>> {
  return {
    id,
    defaultLabel: "na ordem da apuração",
    fields: [
      { key: "subject", label: "Assunto", kind: "text", value: (item) => item.subject },
      { key: "date", label: "Data", kind: "date", value: (item) => item.date },
      { key: "amount", label: "Valor", kind: "number", value: (item) => item.amount },
      { key: "reason", label: "Motivo", kind: "text", value: (item) => reasons[item.reason] },
    ],
  };
}
