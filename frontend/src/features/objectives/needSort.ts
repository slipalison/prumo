import type { ContributionRow, Projection, SensitivityRow } from "../../api/objectivesTypes";
import type { SortField, SortSpec } from "../../lib/sort";

/*
 * A ordem das tabelas "e se" de cada faixa de Objetivos (docs/design.md,
 * "Ordenar tabelas e listas"). As faixas dividem a ordem: o mesmo `id` em todas,
 * então ordenar numa reordena as outras. As colunas mudam de uma faixa para
 * outra (o capital só na renda, o aporte para o prazo só com prazo): o campo
 * existe onde a coluna existe, e a ordem lembrada de um campo ausente abre no
 * padrão sem se perder.
 */

/** As frases de "quando chega": a data mais perto vem primeiro. */
export const TIME_PHRASES = ["Mais cedo primeiro", "Mais tarde primeiro"] as const;

/**
 * Os meses até a meta numa projeção, o número que ordena "quando chega": já
 * chegou ("parte acima") vale 0; com data, os meses até ela; "não chega" e
 * "mais de 100 anos" não têm data e vão para o fim.
 */
export function etaMonths(projection: Projection | null | undefined): number | null {
  if (!projection) return null;
  if (projection.state === "reached") return 0;
  if (projection.state === "eta") return projection.months;
  return null;
}

/** O que a tabela "se a taxa for outra" mostra: o nome da taxa, se há capital (renda), o nome do aporte para o prazo (com prazo) e o da data. */
export type RateColumns = { rate: string; capital: boolean; required: string | null; eta: string };

/**
 * A ordem da tabela "se a rentabilidade (ou o rendimento) for outra"
 * (`objetivos.e-se-taxa`): da menor taxa para a maior, como a conta lê. A
 * linha da premissa move-se com a ordem.
 */
export function rateSortSpec(columns: RateColumns): SortSpec<SensitivityRow> {
  const fields: SortField<SensitivityRow>[] = [{ key: "rate", label: columns.rate, kind: "number", first: "asc", value: (row) => row.rate_percent }];
  if (columns.capital) fields.push({ key: "capital", label: "Capital à vista para a meta", kind: "number", value: (row) => row.capital });
  if (columns.required) {
    fields.push({ key: "required", label: columns.required, kind: "number", value: (row) => row.required_contribution?.amount ?? null });
  }
  fields.push({ key: "eta", label: columns.eta, kind: "number", first: "asc", phrases: TIME_PHRASES, value: (row) => etaMonths(row.eta) });
  return { id: "objetivos.e-se-taxa", defaultIs: { by: "rate", dir: "asc" }, fields };
}

/**
 * A ordem da tabela "se o aporte for outro" (`objetivos.e-se-aporte`): do
 * menor aporte para o maior. A linha do aporte de hoje move-se com a ordem.
 */
export function contributionSortSpec(etaLabel: string): SortSpec<ContributionRow> {
  return {
    id: "objetivos.e-se-aporte",
    defaultIs: { by: "amount", dir: "asc" },
    fields: [
      { key: "amount", label: "Aporte por mês", kind: "number", first: "asc", value: (row) => row.monthly_contribution },
      { key: "eta", label: etaLabel, kind: "number", first: "asc", phrases: TIME_PHRASES, value: (row) => etaMonths(row.eta) },
    ],
  };
}
