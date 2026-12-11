import type { FundReference, StockReference } from "../../api/ceilingTypes";
import { FUND_TYPE_LABEL } from "../../lib/ceilingText";
import type { SortSpec } from "../../lib/sort";

/*
 * A ordem das duas tabelas de Análise › Referências de preço (docs/design.md,
 * "Ordenar tabelas e listas"). O padrão é a ordem em que o servidor manda, a
 * dos ativos da Carteira; cada tabela lembra a sua. "Teto" (o botão de
 * escolher) não ordena.
 */

const IN_PORTFOLIO_ORDER = "na ordem da Carteira";

export const STOCK_REFERENCES_SORT: SortSpec<StockReference> = {
  id: "analise.referencias.acoes",
  defaultLabel: IN_PORTFOLIO_ORDER,
  fields: [
    { key: "label", label: "Ativo", kind: "text", value: (item) => item.label },
    { key: "bazin", label: "Bazin", kind: "number", value: (item) => item.bazin.value },
    { key: "graham", label: "Graham", kind: "number", value: (item) => item.graham.value },
    { key: "combined", label: "Pelas duas", kind: "number", value: (item) => item.combined.value },
    { key: "ceiling", label: "Seu teto", kind: "number", value: (item) => item.ceiling?.value ?? null },
    { key: "price", label: "Hoje", kind: "number", value: (item) => item.unit_price },
  ],
};

export const FUND_REFERENCES_SORT: SortSpec<FundReference> = {
  id: "analise.referencias.fiis",
  defaultLabel: IN_PORTFOLIO_ORDER,
  fields: [
    { key: "label", label: "FII", kind: "text", value: (item) => item.label },
    // Sem tipo vai para o fim (o texto da célula é "Sem tipo", não um tipo).
    { key: "fund_type", label: "Tipo", kind: "text", value: (item) => (item.fund_type ? FUND_TYPE_LABEL[item.fund_type] : null) },
    { key: "nav", label: "VP", kind: "number", value: (item) => item.nav.value },
    { key: "yield", label: "Rendimento", kind: "number", value: (item) => item.fund_yield.value },
    { key: "combined", label: "Pelas duas", kind: "number", value: (item) => item.combined.value },
    { key: "ceiling", label: "Seu teto", kind: "number", value: (item) => item.ceiling?.value ?? null },
    { key: "price", label: "Hoje", kind: "number", value: (item) => item.unit_price },
  ],
};
