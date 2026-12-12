import { screen, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import type { ContributionFilters, ContributionsOverview } from "../../api/contributionsTypes";
import { CLASS_META } from "../../lib/assetClasses";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { assetShare, classShare, sampleOverview } from "../../test/contributionsOverview";
import { renderWithProviders } from "../../test/render";
import { DestinationPanel } from "./DestinationPanel";

/*
 * Para onde foi, de Carteira › Aportes, sozinho: ver por classe, ativo e
 * carteira, ordenar pela coluna, a rosca e o filtro que a linha liga.
 * FICTÍCIO.
 */

const read = (element: Element | null) => (element?.textContent ?? "").replaceAll("\u00a0", " ");

const NAMES: Record<string, string> = { "p-1": "Minha carteira", "p-2": "Reserva" };
const PORTFOLIOS = { names: (id: string) => NAMES[id] ?? id, colorOf: (id: string) => (id === "p-1" ? "var(--cat-1)" : "var(--cat-2)") };

/** Nove ativos (a rosca junta os dois menores em "Outros 2"): um sem código, um fracionado. */
const ASSETS = [
  assetShare("KNRI11", 3_000, 30, { contributions: 3, mean: 1_000, last: "2026-11-10", quantity: 20, purchase_average_price: 150 }),
  assetShare("HGLG11", 2_000, 20, { contributions: 2, mean: 1_000, last: "2026-02-10", quantity: 12, purchase_average_price: 160 }),
  assetShare(null, 1_500, 15, { asset_id: "a-ipca", asset_class: "fixed_income", display_name: "Tesouro IPCA+ 2035", unit: "value", quantity: null, purchase_average_price: null, last: "2026-05-12" }),
  assetShare("ITSA4", 1_000, 10, { asset_class: "br_stocks", quantity: 100, purchase_average_price: 10, last: "2026-09-08" }),
  assetShare("BOVA11", 800, 8, { asset_class: "br_stocks", quantity: 6, purchase_average_price: 133.33, last: "2026-03-02" }),
  assetShare("IVVB11", 600, 6, { asset_class: "intl_stocks", quantity: 2, purchase_average_price: 300, last: "2026-04-01" }),
  assetShare("HASH11", 500, 5, { asset_class: "crypto", quantity: 10, purchase_average_price: 50, last: "2026-06-01" }),
  assetShare("BTC", 400, 4, { asset_class: "crypto", unit: "fraction", listed_on_b3: false, quantity: 0.0125, purchase_average_price: 32_000, last: "2026-07-01" }),
  assetShare("MXRF11", 200, 2, { quantity: 20, purchase_average_price: 10, last: "2026-08-01" }),
];

function overview(patch: Partial<ContributionsOverview> = {}): ContributionsOverview {
  return sampleOverview({
    by_class: [
      classShare("br_reits", 5_200, 52, { contributions: 4, mean: 1_300, last: "2026-11-10" }),
      classShare("crypto", 2_300, 23, { contributions: 4, mean: 575, last: "2026-07-01" }),
      classShare("fixed_income", 1_500, 15, { contributions: 1, mean: 1_500, last: "2026-05-12" }),
      classShare("br_stocks", 1_000, 10, { contributions: 1, mean: null, last: null }),
    ],
    by_asset: ASSETS,
    ...patch,
  });
}

/** O painel com o filtro da página de verdade: tocar na linha liga e desliga, e cada pedido fica anotado. */
function Page({ data, portfolios, asked }: Readonly<{ data: ContributionsOverview; portfolios: typeof PORTFOLIOS | null; asked: Partial<ContributionFilters>[] }>) {
  const [filters, setFilters] = useState<ContributionFilters>({ period: "12m" });
  return (
    <DestinationPanel
      overview={data}
      filters={filters}
      portfolios={portfolios}
      onFilter={(patch) => {
        asked.push(patch);
        setFilters((current) => ({ ...current, ...patch }));
      }}
    />
  );
}

function show(data: ContributionsOverview = overview(), portfolios: typeof PORTFOLIOS | null = null) {
  const asked: Partial<ContributionFilters>[] = [];
  const rendered = renderWithProviders(<Page data={data} portfolios={portfolios} asked={asked} />);
  return { ...rendered, asked };
}

const table = () => screen.getByRole("table");
/** O nome de cada linha, de cima para baixo (sem o ícone do ativo). */
const names = () =>
  within(table())
    .getAllByRole("rowheader")
    .map((th) => read(th.querySelector(".contrib-dest__name")));
/** O centro da rosca: "Aportado" e o valor. */
const donutCenter = () => read(document.querySelector(".contrib-dest__donut .donut__number"));
const sortBy = (label: string) => within(within(table()).getByRole("columnheader", { name: new RegExp(`^${label}`) })).getByRole("button");

describe("Para onde foi: ver por e ordenar pela coluna", () => {
  it("por classe, do maior aportado; a última compra e a média sem dado ficam com traço", () => {
    show();
    expect(names()).toEqual(["Fundos Imobiliários", CLASS_META.crypto.label, "Renda Fixa", "Ações Nacionais"]);
    const stocks = within(table()).getByRole("row", { name: /^Ações Nacionais/ });
    expect(read(stocks)).toContain("— por aporte");
    expect(read(stocks)).toContain("última —");
  });

  it("por ativo, cada coluna ordena: nome, % do aportado, aportes, média, última compra, quantidade e preço médio", async () => {
    const { user } = show();
    await user.click(screen.getByRole("button", { name: "Ativo" }));
    expect(names()).toEqual(["KNRI11", "HGLG11", "Tesouro IPCA+ 2035", "ITSA4", "BOVA11", "IVVB11", "HASH11", "BTC", "MXRF11"]);
    await user.click(sortBy("Ativo"));
    expect(names()).toEqual(["BOVA11", "BTC", "HASH11", "HGLG11", "ITSA4", "IVVB11", "KNRI11", "MXRF11", "Tesouro IPCA+ 2035"]);
    await user.click(sortBy("% do aportado"));
    expect(names().slice(0, 2)).toEqual(["KNRI11", "HGLG11"]);
    await user.click(sortBy("Aportes"));
    expect(names().slice(0, 2)).toEqual(["KNRI11", "HGLG11"]);
    await user.click(sortBy("Por aporte, em média"));
    expect(names()[0]).toBe("Tesouro IPCA+ 2035");
    await user.click(sortBy("Última compra"));
    expect(names().slice(0, 3)).toEqual(["KNRI11", "ITSA4", "MXRF11"]);
    await user.click(sortBy("Quantidade comprada"));
    // O título por valor (sem quantidade) vai para o fim.
    expect(names()[0]).toBe("ITSA4");
    expect(names().at(-1)).toBe("Tesouro IPCA+ 2035");
    await user.click(sortBy("Preço médio das compras"));
    expect(names().slice(0, 3)).toEqual(["BTC", "IVVB11", "HGLG11"]);
    expect(names().at(-1)).toBe("Tesouro IPCA+ 2035");
    // A quantidade fracionária com as casas dela, e o título sem quantidade nem preço médio.
    expect(read(within(table()).getByRole("row", { name: /BTC/ }))).toContain("0,0125 comprados");
    const ipca = read(within(table()).getByRole("row", { name: /^Tesouro IPCA\+ 2035/ }));
    expect(ipca).toContain("— comprados");
    expect(ipca).toContain("preço médio das compras —");
  });

  it("em Todas, por carteira: o nome de cada uma, sem filtro para ligar", async () => {
    const data = overview({
      by_portfolio: [
        { portfolio_id: "p-1", bought: 6_000, share: 60, contributions: 4, mean: 1_500, last: "2026-11-10", withdrawn: 0 },
        { portfolio_id: "p-2", bought: 4_000, share: 40, contributions: 2, mean: 2_000, last: "2026-09-08", withdrawn: 500 },
      ],
    });
    const { user, asked } = show(data, PORTFOLIOS);
    await user.click(screen.getByRole("button", { name: "Carteira" }));
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Minha carteira recebeu 60% do que você aportou em 12 meses");
    expect(names()).toEqual(["Minha carteira", "Reserva"]);
    // A carteira não é filtro da página: a linha não é botão.
    expect(within(table()).queryByRole("button", { name: "Reserva" })).toBeNull();
    expect(asked).toEqual([]);
  });

  it("fora de Todas, o ver por carteira escolhido volta para classe", async () => {
    const data = overview({ by_portfolio: [{ portfolio_id: "p-1", bought: 10_000, share: 100, contributions: 6, mean: 1_666.67, last: "2026-11-10", withdrawn: 0 }] });
    const asked: Partial<ContributionFilters>[] = [];
    const { user, rerender } = renderWithProviders(<Page data={data} portfolios={PORTFOLIOS} asked={asked} />);
    await user.click(screen.getByRole("button", { name: "Carteira" }));
    expect(names()).toEqual(["Minha carteira"]);
    rerender(<Page data={data} portfolios={null} asked={asked} />);
    expect(names()).toEqual(["Fundos Imobiliários", CLASS_META.crypto.label, "Renda Fixa", "Ações Nacionais"]);
  });
});

describe("Para onde foi: o filtro e a rosca", () => {
  it("tocar na classe liga o filtro da página; tocar de novo desliga", async () => {
    const { user, asked } = show();
    const reits = () => within(table()).getByRole("button", { name: "Fundos Imobiliários" });
    await user.click(reits());
    expect(asked.at(-1)).toEqual({ asset_class: "br_reits", symbol: undefined, asset_id: undefined });
    expect(reits()).toHaveAttribute("aria-pressed", "true");
    await user.click(reits());
    expect(asked.at(-1)).toEqual({ asset_class: undefined, symbol: undefined, asset_id: undefined });
    expect(reits()).toHaveAttribute("aria-pressed", "false");
  });

  it("a rosca: as sete maiores e as outras juntas; a tabela vira a legenda e a escolha fica lembrada", async () => {
    const { user } = show();
    await user.click(screen.getByRole("button", { name: "Ativo" }));
    await user.click(screen.getByRole("button", { name: "Rosca" }));
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}aportes.destino`)).toBe("donut");
    const donut = screen.getByRole("img", { name: /^KNRI11 recebeu 30% do que você aportou em 12 meses; os três maiores, 65%\. / });
    const label = donut.getAttribute("aria-label") ?? "";
    expect(label).toContain("KNRI11 30,0%");
    expect(label).toMatch(/Outros 2 6,0%$/);
    expect(donutCenter()).toBe("R$ 10 mil");
    // Na rosca, as barras somem da tabela: a cor de cada linha é a da fatia.
    expect(table().querySelector(".contrib-dest__bar")).toBeNull();
    expect(table().querySelectorAll(".dot")).toHaveLength(9);
  });

  it("com o olho fechado, o centro da rosca não diz o valor", () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}aportes.destino`, "donut");
    show();
    expect(donutCenter()).toBe("R$ ••••");
  });

  it("sem compra no período: o aviso no lugar da tabela", () => {
    show(sampleOverview({ by_class: [], by_asset: [] }));
    expect(screen.getByText("Nenhum aporte nesse período.")).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
  });
});
