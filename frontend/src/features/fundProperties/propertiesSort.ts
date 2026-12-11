import type { FundProperty } from "../../api/fundPropertiesTypes";
import type { SortSpec } from "../../lib/sort";
import { isRental } from "./fundPropertiesStory";
import { propertyTitle } from "./fundPropertiesText";

/*
 * A ordem dos imóveis do FII (docs/design.md, "Ordenar tabelas e listas";
 * item 9 da spec de ordenar). Abre como `sortedProperties`: por tipo de
 * imóvel e, em cada tipo, pelo peso. Vacância, inadimplência e receita só
 * valem para o imóvel para renda: nos outros, a célula é "—" e o valor é nulo
 * (vai para o fim), pela mesma regra da célula. O nome é o que a célula
 * escreve (`propertyTitle`).
 */
export function propertiesSort(usable: boolean): SortSpec<FundProperty> {
  return {
    id: "ativo.imoveis",
    defaultLabel: "por tipo de imóvel e pelo peso",
    fields: [
      { key: "name", label: "Imóvel", kind: "text", value: (p) => propertyTitle(p) },
      { key: "state", label: "UF", kind: "text", value: (p) => p.state },
      { key: "area", label: "Área", kind: "number", value: (p) => p.area },
      { key: "vacancy", label: "Vacância", kind: "number", value: (p) => (isRental(p) ? p.vacancy : null) },
      { key: "delinquency", label: "Inadimplência", kind: "number", value: (p) => (isRental(p) ? p.delinquency : null) },
      { key: "revenue", label: "% da receita", kind: "number", value: (p) => (usable && isRental(p) ? p.revenue_share : null) },
    ],
  };
}
