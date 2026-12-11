import type { AssetResults, Change, Quarter } from "../../api/resultsTypes";
import type { SortSpec } from "../../lib/sort";
import { notApplicableReason, UNSUPPORTED_TEXT } from "../fundamentals/fundamentalsText";
import type { FundEntry } from "./FundMonths";
import type { CompanyEntry } from "./ResultsBubbles";
import { averageOf, percentOf } from "./resultsText";

/*
 * As ordens de Resultados trimestrais (docs/design.md, "Ordenar tabelas e
 * listas"; itens 23, 24 e 63 da spec de ordenar). Os cartões de oito
 * trimestres seguem a ordem das empresas, sem controle próprio (§ 7.4).
 */

const latestOf = (entry: CompanyEntry): Quarter | undefined => entry.company.quarters.at(-1);

/** A moeda dos valores da empresa: nunca se compara real com dólar (§ 2.5 da spec). */
const currencyOf = (entry: CompanyEntry) => entry.company.currency ?? "BRL";

/** A variação como número que ordena: o percentual, igual é zero; com rótulo ("saiu do prejuízo"), nenhum. */
const changeOf = (change: Change | null | undefined) => (change ? percentOf(change) : null);

/** O trimestre mais novo de cada empresa: abre pelo peso na carteira (a ordem de `split`). */
export const COMPANIES_SORT: SortSpec<CompanyEntry> = {
  id: "resultados.empresas",
  defaultLabel: "do maior peso na carteira para o menor",
  fields: [
    { key: "symbol", label: "Empresa", kind: "text", value: (entry) => entry.symbol },
    { key: "quarter", label: "Trimestre", kind: "date", value: (entry) => latestOf(entry)?.period_end ?? null },
    { key: "revenue", label: "Receita", kind: "number", value: (entry) => latestOf(entry)?.top_line.value ?? null, currency: currencyOf },
    { key: "revenue_yoy", label: "Variação da receita", kind: "number", value: (entry) => changeOf(entry.company.year_ago?.top_line) },
    {
      key: "revenue_qoq",
      label: "Variação da receita, trimestre anterior",
      kind: "number",
      value: (entry) => changeOf(entry.company.previous_quarter?.top_line),
    },
    { key: "profit", label: "Lucro líquido", kind: "number", value: (entry) => latestOf(entry)?.net_income.value ?? null, currency: currencyOf },
    { key: "profit_yoy", label: "Variação do lucro", kind: "number", value: (entry) => changeOf(entry.company.year_ago?.net_income) },
    {
      key: "profit_qoq",
      label: "Variação do lucro, trimestre anterior",
      kind: "number",
      value: (entry) => changeOf(entry.company.previous_quarter?.net_income),
    },
    {
      key: "margin",
      label: "Margem líquida",
      kind: "number",
      // "Não se aplica" (banco, seguradora, holding) é sem número, como a célula.
      value: (entry) =>
        notApplicableReason(entry.company.template, entry.company.holding) ? null : (latestOf(entry)?.net_margin.value ?? null),
    },
  ],
};

/** Os FIIs mês a mês: abrem na ordem da Carteira. */
export const FUNDS_SORT: SortSpec<FundEntry> = {
  id: "resultados.fiis",
  defaultLabel: "na ordem da Carteira",
  fields: [
    { key: "symbol", label: "Fundo", kind: "text", value: (row) => row.symbol },
    { key: "month", label: "Informe", kind: "date", value: (row) => row.fund.months.at(-1)?.reference_date ?? null },
    { key: "yield", label: "Rendimento do mês", kind: "number", value: (row) => row.fund.months.at(-1)?.dividend_yield.value ?? null },
    { key: "average", label: "Média do período", kind: "number", value: (row) => averageOf(row.fund.months.map((m) => m.dividend_yield.value)) },
    { key: "nav", label: "Valor patrimonial por cota", kind: "number", value: (row) => row.fund.months.at(-1)?.nav_per_share.value ?? null },
  ],
};

/** Os ativos sem resultados: abrem na ordem da Carteira. */
export const UNSUPPORTED_SORT: SortSpec<AssetResults> = {
  id: "resultados.sem-resultados",
  defaultLabel: "na ordem da Carteira",
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (asset) => asset.symbol },
    { key: "reason", label: "Motivo", kind: "text", value: (asset) => (asset.kind === "unsupported" ? UNSUPPORTED_TEXT[asset.reason] : null) },
  ],
};
