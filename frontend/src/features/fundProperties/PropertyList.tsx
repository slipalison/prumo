import type { FundProperties, FundProperty } from "../../api/fundPropertiesTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { InfoTip } from "../../components/InfoTip";
import { formatPercent } from "../../lib/format";
import { useSort, useStableOrder } from "../../lib/useSort";
import { Dash } from "./Dash";
import { isRental, revenueUsable, sortedProperties } from "./fundPropertiesStory";
import { KIND_LABEL, formatArea, propertyAddress, propertyTitle } from "./fundPropertiesText";
import { propertiesSort } from "./propertiesSort";

type PropertyListProps = {
  properties: readonly FundProperty[];
  revenue: FundProperties["revenue"];
  /** Nome da tabela para o leitor de tela ("Imóveis de KNRI11"). */
  caption: string;
};

const percent = (fraction: number) => formatPercent(fraction * 100);

/**
 * Todos os imóveis do informe, sem cortar: nome (como o fundo escreveu, mais
 * fácil de ler) com o endereço embaixo, estado, área, vacância, inadimplência
 * e a parte da receita do fundo. Vacância, inadimplência e receita só existem
 * para o imóvel para renda acabado; nos outros tipos o tipo vem escrito sob o
 * nome e as colunas ficam em "—".
 */
export function PropertyList({ properties, revenue, caption }: Readonly<PropertyListProps>) {
  const usable = revenueUsable({ revenue });
  const spec = propertiesSort(usable);
  // A chave é a posição na lista do servidor, guardada antes de qualquer ordem: a linha é a mesma em toda ordem.
  const position = new Map(properties.map((row, at) => [row, at]));
  const rowKey = (p: FundProperty) => `${position.get(p) ?? 0}-${p.kind}`;
  const sort = useSort(spec, { count: properties.length });
  const rows = useStableOrder(sortedProperties(properties, usable), rowKey, spec, sort.state);
  return (
    <DataTable
      caption={caption}
      className="fund-properties__table"
      columns={propertyColumns(usable)}
      rows={rows}
      rowKey={rowKey}
      sorting={sort}
    />
  );
}

/** A parte de uma medida (vacância, inadimplência, receita) que só vale para o imóvel para renda. */
function share(p: FundProperty, value: number | null) {
  if (!isRental(p)) return <Dash reason="não se aplica a este tipo de imóvel" />;
  return value === null ? <Dash /> : percent(value);
}

/** As colunas da tabela; a da receita só traz número quando a soma dos imóveis faz sentido (`usable`). */
function propertyColumns(usable: boolean): DataColumn<FundProperty>[] {
  return [
    {
      key: "name",
      label: "Imóvel",
      rowHeader: true,
      sortBy: "name",
      cell: (p) => {
        const address = propertyAddress(p);
        return (
          <span className="fund-properties__name">
            <strong>{propertyTitle(p)}</strong>
            {address && <span className="fund-properties__address">{address}</span>}
            {!isRental(p) && <span className="fund-properties__kind">{KIND_LABEL[p.kind]}</span>}
          </span>
        );
      },
    },
    {
      key: "state",
      label: "UF",
      sortBy: "state",
      cell: (p) => p.state ?? <Dash reason="o endereço não diz o estado" />,
    },
    {
      key: "area",
      label: "Área",
      align: "end",
      sortBy: "area",
      cell: (p) => (p.area === null ? <Dash /> : formatArea(p.area)),
    },
    {
      key: "vacancy",
      label: "Vacância",
      align: "end",
      sortBy: "vacancy",
      cell: (p) => share(p, p.vacancy),
    },
    {
      key: "delinquency",
      label: "Inadimplência",
      align: "end",
      sortBy: "delinquency",
      cell: (p) => share(p, p.delinquency),
    },
    {
      key: "revenue",
      label: "% da receita",
      // O ⓘ fica ao lado do botão de ordenar (um botão não vai dentro do outro); o espaço o separa do nome
      // quando a tabela tem uma linha só e o cabeçalho não ordena.
      headerInfo: (
        <>
          {" "}
          <InfoTip label="Sobre a parte da receita" align="end">
            A parte da receita do fundo que vem do imóvel, como o fundo declarou. Só aparece quando a soma dos imóveis faz
            sentido: abaixo de 100% é normal (o resto vem de aplicações), e o fundo que não preenche fica sem número.
          </InfoTip>
        </>
      ),
      align: "end",
      sortBy: "revenue",
      cell: (p) => (usable ? share(p, p.revenue_share) : <Dash />),
    },
  ];
}
