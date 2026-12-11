import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { SortSpec } from "../lib/sort";
import { useSort } from "../lib/useSort";
import { DataTable, type DataColumn } from "./DataTable";
import { InfoTip } from "./InfoTip";

/*
 * As peças de ordenar vistas de fora, sem tela: o cabeçalho, o "Ordenar por",
 * a legenda. As telas testam o uso; aqui fica o desenho que todas dividem.
 */

type Row = { id: string; name: string; income: number };

const SPEC: SortSpec<Row> = {
  id: "teste.pecas",
  defaultIs: { by: "name", dir: "asc" },
  fields: [
    { key: "name", label: "Ativo", kind: "text", value: (row) => row.name },
    { key: "income", label: "Renda a mais por mês", kind: "number", value: (row) => row.income },
  ],
};

const COLUMNS: DataColumn<Row>[] = [
  {
    key: "name",
    label: "Ativo",
    header: "Ativo",
    headerInfo: <InfoTip label="Sobre o ativo">O código na B3.</InfoTip>,
    rowHeader: true,
    sortBy: "name",
    cell: (row) => row.name,
  },
  { key: "income", label: "Renda a mais por mês", header: "Renda a mais por mês", headerSub: "média · 12 meses", align: "end", sortBy: "income", cell: (row) => row.income },
];

const ROWS: Row[] = [
  { id: "a", name: "ALFA3", income: 10 },
  { id: "b", name: "BETA4", income: 20 },
];

function Table({ rows }: Readonly<{ rows: Row[] }>) {
  const sort = useSort(SPEC, { count: rows.length });
  return <DataTable caption="Ativos" columns={COLUMNS} rows={rows} rowKey={(row) => row.id} sorting={sort} />;
}

/** O cabeçalho da coluna `index` (a tabela tem as duas colunas). */
const head = (index: number): HTMLElement => {
  const cell = screen.getAllByRole("columnheader")[index];
  if (!cell) throw new Error(`sem a coluna ${index}`);
  return cell;
};

describe("cabeçalho de coluna", () => {
  it("separa a linha de baixo do nome no texto, com e sem ordem", () => {
    const { unmount } = render(<Table rows={ROWS} />);
    expect(head(1)).toHaveTextContent(/^Renda a mais por mês média · 12 meses$/);
    expect(screen.getByRole("columnheader", { name: "Renda a mais por mês média · 12 meses" })).toBeInTheDocument();
    unmount();
    render(<Table rows={ROWS.slice(0, 1)} />);
    expect(head(1)).toHaveTextContent(/^Renda a mais por mês média · 12 meses$/);
  });

  it("põe o ⓘ no mesmo lugar, com o mesmo vão, ordenando ou não", () => {
    const { unmount } = render(<Table rows={ROWS} />);
    const sorting = head(0);
    expect(within(sorting).getByRole("button", { name: "Ativo" }).closest(".sort-head__row")?.querySelector(".sort-head__info")).not.toBeNull();
    unmount();
    // Uma linha só: sem botão de ordenar, mas o nome e o ⓘ no mesmo desenho (nada de espaço à mão).
    render(<Table rows={ROWS.slice(0, 1)} />);
    const plain = head(0);
    expect(within(plain).queryByRole("button", { name: "Ativo" })).not.toBeInTheDocument();
    const info = within(plain).getByRole("button", { name: "Sobre o ativo" });
    expect(info.closest(".sort-head__info")?.previousElementSibling).toHaveClass("sort-head__name");
    expect(plain.querySelector(".sort-head.is-static")).not.toBeNull();
  });
});
