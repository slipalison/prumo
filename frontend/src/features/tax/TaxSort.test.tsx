import { screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import type { PendingTransfer, TaxMonth } from "../../api/taxTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp, renderScopedApp } from "../../test/render";
import { server } from "../../test/server";
import { sampleAbroad } from "../../test/taxAbroadHandlers";
import { sampleMonths } from "../../test/taxHandlers";

/*
 * Ordenar as tabelas e listas de Impostos (docs/design.md, "Ordenar tabelas e
 * listas"), com a carteira FICTÍCIA de test/taxHandlers.ts e
 * test/taxAbroadHandlers.ts: hoje é 25/11/2026; maio e setembro têm DARF a
 * pagar vencido, abril tem DARF pago.
 */

async function openTaxes() {
  const rendered = renderApp("impostos");
  await screen.findByRole("heading", { level: 1, name: "Quanto devo de imposto?" });
  await screen.findByRole("table", { name: /^DARF por mês em 2026/ });
  return rendered;
}

async function openDeclaration() {
  const rendered = renderApp("impostos/declaracao");
  await screen.findByRole("heading", { level: 1, name: "O que vai na declaração?" });
  await screen.findByRole("article", { name: "Bem: ITSA4" });
  return rendered;
}

/** O nome de cada linha da tabela (o `<th scope="row">`), de cima para baixo. */
const rowNames = (table: HTMLElement) => within(table).getAllByRole("rowheader").map((cell) => cell.textContent ?? "");

/** Nas linhas que começam pelo ícone do ativo (as letras dele), o símbolo que fecha o nome. */
const symbolsOf = (table: HTMLElement, symbols: readonly string[]) =>
  rowNames(table).map((name) => symbols.find((symbol) => name.endsWith(symbol)) ?? name);

const stored = (id: string) => window.localStorage.getItem(`prumo.sort.v1.${id}`);

describe("Impostos › ordenar", () => {
  it("DARF por mês: o padrão é o mês; Imposto do mês do maior ao menor, sem imposto no fim", async () => {
    const { user } = await openTaxes();
    const table = screen.getByRole("table", { name: /^DARF por mês em 2026/ });
    const panel = table.closest("section") as HTMLElement;
    expect(within(panel).getByRole("combobox", { name: "Ordenar por" })).toHaveDisplayValue("Mês (padrão)");
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(1);
    expect(rowNames(table).slice(0, 3)).toEqual(["janeiro", "fevereiro", "março"]);

    await user.click(within(table).getByRole("button", { name: "Imposto do mês" }));
    // Setembro (750 da cripto), maio (450), abril (10), março (6); os sem imposto depois, de janeiro em diante.
    expect(rowNames(table).slice(0, 6)).toEqual(["setembro", "maio", "abril", "março", "janeiro", "fevereiro"]);
    expect(stored("impostos.meses")).toBe('{"by":"tax","dir":"desc"}');

    // O "DARF" é um termo: o nome explica, a seta ao lado ordena.
    await user.click(within(table).getByRole("button", { name: "Ordenar por DARF" }));
    expect(rowNames(table).slice(0, 3)).toEqual(["setembro", "maio", "abril"]);

    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Mês (padrão)");
    expect(rowNames(table).slice(0, 3)).toEqual(["janeiro", "fevereiro", "março"]);
    expect(stored("impostos.meses")).toBeNull();
  });

  it("Situação: o que pede atenção primeiro, e marcar como pago não tira o mês do lugar", async () => {
    const { user } = await openTaxes();
    const table = screen.getByRole("table", { name: /^DARF por mês em 2026/ });
    const panel = table.closest("section") as HTMLElement;
    await user.click(within(table).getByRole("button", { name: "Situação" }));
    // Em atraso (maio, setembro), depois pago (abril), depois os meses sem DARF.
    expect(rowNames(table).slice(0, 4)).toEqual(["maio", "setembro", "abril", "janeiro"]);
    expect(within(panel).getByRole("button", { name: "Sentido: Pede atenção primeiro" })).toBeInTheDocument();

    await user.click(within(table).getByRole("button", { name: "Marcar o DARF 6015 de maio como pago" }));
    await within(table).findByRole("button", { name: "Desmarcar o DARF 6015 de maio" });
    expect(rowNames(table).slice(0, 3)).toEqual(["maio", "setembro", "abril"]);

    // Escolher a ordem de novo a refaz: maio, agora pago, vai para junto de abril.
    await user.click(within(panel).getByRole("button", { name: "Sentido: Pede atenção primeiro" }));
    await user.click(within(panel).getByRole("button", { name: "Sentido: Pede atenção por último" }));
    expect(rowNames(table).slice(0, 3)).toEqual(["setembro", "abril", "maio"]);
  });

  it("Como cada mês foi apurado: uma ordem só para as tabelas de todos os meses", async () => {
    const months = sampleMonths(2026);
    const at = (month: number) => months.months[month - 1] as TaxMonth;
    // Maio com day trade maior que as ações; agosto com lucro em ações e prejuízo de Fiagro.
    Object.assign(at(5).pools[1] ?? {}, { result: 5000, base: 5000, tax: 1000 });
    Object.assign(at(8).pools[0] ?? {}, { result: 200, base: 200, tax: 30 });
    server.use(
      http.get("/api/v1/tax/months", ({ request }) => {
        const year = Number(new URL(request.url).searchParams.get("year"));
        return HttpResponse.json(year === 2026 ? months : sampleMonths(year));
      }),
    );
    const { user } = await openTaxes();
    const panel = screen.getByRole("region", { name: "Como cada mês foi apurado" });
    await user.click(within(panel).getByText("Maio", { selector: "summary" }));
    await user.click(within(panel).getByText("Agosto", { selector: "summary" }));
    const may = within(panel).getByRole("table", { name: /^Apuração de maio/ });
    const august = within(panel).getByRole("table", { name: /^Apuração de agosto/ });
    // Um "Ordenar por" só, no alto do painel.
    expect(within(panel).getAllByRole("combobox", { name: "Ordenar por" })).toHaveLength(1);
    expect(rowNames(may)).toEqual(["Ações, ETF e BDR", "Day trade"]);

    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Resultado");
    expect(rowNames(may)).toEqual(["Day trade", "Ações, ETF e BDR"]);
    expect(rowNames(august)).toEqual(["Ações, ETF e BDR", "Fiagro"]);

    // O cabeçalho de agosto inverte a ordem de maio também.
    await user.click(within(august).getByRole("button", { name: "Resultado" }));
    expect(rowNames(august)).toEqual(["Fiagro", "Ações, ETF e BDR"]);
    expect(rowNames(may)).toEqual(["Ações, ETF e BDR", "Day trade"]);
    expect(may.querySelector("th[aria-sort]")).toHaveAttribute("aria-sort", "ascending");
    expect(stored("impostos.apuracao")).toBe('{"by":"result","dir":"asc"}');
  });

  it("Fora da conta: a mesma ordem no Imposto do mês e na Declaração, sem valor no fim", async () => {
    const { user, unmount } = await openTaxes();
    const months = screen.getByRole("list", { name: "Fora da conta" });
    const panel = months.closest("section") as HTMLElement;
    const select = within(panel).getByRole("combobox", { name: "Ordenar por" });
    expect(select).toHaveDisplayValue("Padrão: na ordem da apuração");
    expect(within(panel).queryByRole("button", { name: /^Sentido:/ })).not.toBeInTheDocument();
    expect(within(months).getAllByRole("listitem")[0]).toHaveTextContent("CDB Exemplo");

    await user.selectOptions(select, "Valor");
    expect(within(months).getAllByRole("listitem")[0]).toHaveTextContent("KNRI11");
    await user.click(within(panel).getByRole("button", { name: "Sentido: Maior primeiro" }));
    // Sem valor fica no fim também do menor para o maior.
    expect(within(months).getAllByRole("listitem")[0]).toHaveTextContent("KNRI11");
    expect(stored("impostos.fora-da-conta")).toBe('{"by":"amount","dir":"asc"}');
    unmount();

    await openDeclaration();
    const declaration = await screen.findByRole("list", { name: "Fora da conta" });
    expect(within(declaration).getAllByRole("listitem")[0]).toHaveTextContent("AAPL34");
    expect(within(declaration.closest("section") as HTMLElement).getByRole("combobox", { name: "Ordenar por" })).toHaveDisplayValue("Valor");
  });

  it("Transferências pendentes ordenam pelo sentido: saída antes da entrada, e o inverso", async () => {
    const pending: PendingTransfer[] = [
      {
        symbol: "FAKE3",
        date: "2026-08-10",
        quantity: 10,
        unit_cost: null,
        direction: "in",
        counterpart: "not_taxed",
        portfolio: "Minha carteira",
        counterpart_portfolio: "Reserva",
        counterpart_taxpayer: null,
      },
      {
        symbol: "FICT11",
        date: "2026-07-01",
        quantity: 50,
        unit_cost: 100,
        direction: "out",
        counterpart: "other_taxpayer",
        portfolio: "Minha carteira",
        counterpart_portfolio: "Da Ana",
        counterpart_taxpayer: "Ana",
      },
    ];
    server.use(
      http.get("/api/v1/tax/months", ({ request }) => {
        const year = Number(new URL(request.url).searchParams.get("year") ?? 2026);
        return HttpResponse.json({ ...sampleMonths(year), pending_transfers: pending });
      }),
    );
    const { user } = renderScopedApp("impostos");
    const panel = await screen.findByRole("region", { name: "2 transferências entre titulares sem imposto calculado" });
    const symbols = () => within(panel).getAllByRole("listitem").map((item) => /FAKE3|FICT11/.exec(item.textContent ?? "")?.[0]);
    expect(symbols()).toEqual(["FAKE3", "FICT11"]);
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Sentido");
    expect(symbols()).toEqual(["FICT11", "FAKE3"]);
    await user.click(within(panel).getByRole("button", { name: "Sentido: Na ordem do Prumo" }));
    expect(symbols()).toEqual(["FAKE3", "FICT11"]);
  });

  it("Declaração, resumo: Bens e Direitos pela ficha e os rendimentos dentro de cada grupo", async () => {
    const { user } = await openDeclaration();
    await user.click(screen.getByRole("button", { name: "Resumo" }));
    const goods = await screen.findByRole("table", { name: /^Bens e Direitos/ });
    const goodsOrder = () => symbolsOf(goods, ["BTC", "ITSA4"]);
    expect(goodsOrder()).toEqual(["BTC", "ITSA4"]);
    await user.click(within(goods).getByRole("button", { name: "Ficha" }));
    // "03 01" (ações) antes de "08 01" (cripto).
    expect(goodsOrder()).toEqual(["ITSA4", "BTC"]);
    expect(goods.querySelector("th[aria-sort]")).toHaveAttribute("aria-sort", "ascending");

    const income = screen.getByRole("table", { name: /^Rendimentos por fonte pagadora/ });
    const codes = () => rowNames(income).map((name) => /Código (\d+)/.exec(name)?.[1]);
    expect(codes()).toEqual(["09", "99", "20", "10"]);
    const section = income.closest("section") as HTMLElement;
    await user.selectOptions(within(section).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    expect(codes()).toEqual(["99", "20", "09", "10"]);
    // Do menor ao maior, o exclusivo (165) continua depois dos isentos: o grupo fica.
    await user.click(within(section).getByRole("button", { name: "Sentido: Maior primeiro" }));
    expect(codes()).toEqual(["09", "20", "99", "10"]);
    await user.selectOptions(within(section).getByRole("combobox", { name: "Ordenar por" }), "Padrão: pela ordem dos códigos da Receita");
    expect(codes()).toEqual(["09", "99", "20", "10"]);
    expect(stored("impostos.rendimentos")).toBeNull();
  });

  it("Ficha a ficha: os cartões de bens, de rendimentos e do exterior, e os DARFs do ano", async () => {
    const { user } = await openDeclaration();
    const goods = screen.getByRole("region", { name: "Bens e Direitos" });
    const cards = (root: HTMLElement, prefix: string) =>
      within(root)
        .getAllByRole("article")
        .map((card) => card.getAttribute("aria-label") ?? "")
        .filter((name) => name.startsWith(prefix))
        .map((name) => name.slice(prefix.length));
    expect(cards(goods, "Bem: ")).toEqual(["BTC", "ITSA4", "KNRI11", "XMPL3"]);
    await user.selectOptions(within(goods).getByRole("combobox", { name: "Ordenar por" }), "Situação em 31/12");
    // Vendido no ano (XMPL3) não tem situação em 31/12: fim.
    expect(cards(goods, "Bem: ")).toEqual(["ITSA4", "BTC", "KNRI11", "XMPL3"]);

    const incomes = screen.getByRole("region", { name: "Rendimentos" });
    const codes = () => cards(incomes, "Rendimento: código ").map((name) => name.slice(0, 2));
    expect(codes()).toEqual(["09", "20", "99", "10"]);
    await user.selectOptions(within(incomes).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    expect(codes()).toEqual(["99", "20", "09", "10"]);
    // Do menor ao maior, o exclusivo (165) fica na folha dele, depois dos isentos.
    await user.click(within(incomes).getByRole("button", { name: "Sentido: Maior primeiro" }));
    expect(codes()).toEqual(["09", "20", "99", "10"]);

    const abroad = await screen.findByRole("region", { name: "Bens e Direitos no exterior" });
    await within(abroad).findByRole("article", { name: "Bem no exterior: LOSS" });
    expect(cards(abroad, "Bem no exterior: ")).toEqual(["LOSS", "RLTY", "VOOX"]);
    await user.selectOptions(within(abroad).getByRole("combobox", { name: "Ordenar por" }), "Rendimento ou perda");
    expect(cards(abroad, "Bem no exterior: ")).toEqual(["VOOX", "RLTY", "LOSS"]);

    const darfs = screen.getByRole("table", { name: /^DARFs do ano/ });
    expect(rowNames(darfs)).toEqual(["abril de 2026", "maio de 2026", "setembro de 2026"]);
    await user.click(within(darfs).getByRole("button", { name: "Pago" }));
    expect(rowNames(darfs)).toEqual(["maio de 2026", "setembro de 2026", "abril de 2026"]);
    expect(stored("impostos.darfs")).toBe('{"by":"paid","dir":"asc"}');
  });

  it("Exterior: as vendas pela data da apuração; PTAX é um termo com a seta ao lado; Deduz até ordena pela mesma conta da célula", async () => {
    const { user } = await openDeclaration();
    const sales = await screen.findByRole("table", { name: /^Vendas no exterior em 2026/ });
    const saleOrder = () => symbolsOf(sales, ["LOSS", "VOOX"]);
    expect(saleOrder()).toEqual(["LOSS", "VOOX"]);
    await user.click(within(sales).getByRole("button", { name: "Ganho ou perda" }));
    expect(saleOrder()).toEqual(["VOOX", "LOSS"]);
    await user.click(within(sales).getByRole("button", { name: "Ordenar por PTAX" }));
    expect(saleOrder()).toEqual(["LOSS", "VOOX"]);
    expect(sales.querySelectorAll("button button")).toHaveLength(0);

    await user.click(screen.getByRole("button", { name: "2025" }));
    const incomes = await screen.findByRole("table", { name: /^Proventos do exterior em 2025/ });
    const incomeOrder = () => symbolsOf(incomes, ["XMPL", "RLTY", "TNOTE30"]);
    expect(incomeOrder()).toEqual(["XMPL", "RLTY", "TNOTE30"]);
    // Deduz até: o retido até 15% do bruto (81; 16,50; 0), do menor ao maior.
    await user.click(within(incomes).getByRole("button", { name: "Deduz até (15%)" }));
    await user.click(within(incomes).getByRole("button", { name: "Deduz até (15%)" }));
    expect(incomeOrder()).toEqual(["TNOTE30", "RLTY", "XMPL"]);
  });

  it("linhas iguais (dois lotes vendidos no mesmo dia, dois rendimentos iguais) têm chave própria, sem valor em dinheiro no DOM", async () => {
    const report = sampleAbroad(2026);
    const [loss, voox] = report.realizations;
    const [rlty] = report.incomes;
    if (!loss || !voox || !rlty) throw new Error("o exterior fictício mudou");
    report.realizations = [loss, { ...voox, quantity: 7 }, { ...voox, quantity: 7, foreign_proceeds: 300, proceeds: 1500, result: 800 }];
    report.incomes = [rlty, { ...rlty, foreign_tax: 60, credit_limit: 60 }];
    report.skipped = [
      { subject: "Bond Corporativo", date: "2026-05-04", reason: "value_only", amount: 100 },
      { subject: "Bond Corporativo", date: "2026-05-04", reason: "value_only", amount: 200 },
    ];
    server.use(http.get("/api/v1/tax/abroad/:year", ({ params }) => HttpResponse.json(Number(params.year) === 2026 ? report : sampleAbroad(Number(params.year)))));
    const months = sampleMonths(2026);
    months.skipped = [
      { subject: "KNRI11", date: "2026-03-10", reason: "amortization", amount: 10 },
      { subject: "KNRI11", date: "2026-03-10", reason: "amortization", amount: 25 },
    ];
    server.use(http.get("/api/v1/tax/months", () => HttpResponse.json(months)));
    const errors = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const keysOf = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>("[data-key]")].map((row) => row.dataset.key ?? "");
    const unique = (keys: string[]) => new Set(keys).size === keys.length;

    const { user, unmount } = await openTaxes();
    const domestic = screen.getByRole("list", { name: "Fora da conta" });
    await user.selectOptions(within(domestic.closest("section") as HTMLElement).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    expect(within(domestic).getAllByRole("listitem")).toHaveLength(2);
    expect(unique(keysOf(domestic))).toBe(true);
    unmount();

    await openDeclaration();
    const sales = await screen.findByRole("table", { name: /^Vendas no exterior em 2026/ });
    await user.click(within(sales).getByRole("button", { name: "Ganho ou perda" }));
    expect(within(sales).getAllByRole("rowheader")).toHaveLength(3);
    expect(unique(keysOf(sales))).toBe(true);
    const incomes = screen.getByRole("table", { name: /^Proventos do exterior em 2026/ });
    await user.click(within(incomes).getByRole("button", { name: "Retido nos EUA" }));
    expect(within(incomes).getAllByRole("rowheader")).toHaveLength(2);
    expect(unique(keysOf(incomes))).toBe(true);
    const abroadSkipped = screen.getByRole("list", { name: "Não calculado no exterior" });
    expect(unique(keysOf(abroadSkipped))).toBe(true);
    // A chave vai para o DOM (`data-key`): nada de bruto, valor ou quantidade nela.
    for (const key of [...keysOf(sales), ...keysOf(incomes), ...keysOf(abroadSkipped)]) expect(key).not.toMatch(/\b(600|1400|1500|100|200|7)\b/);
    expect(errors.mock.calls.flat().join(" ")).not.toMatch(/same key/);
    errors.mockRestore();
  });

  it("com o olho fechado, ordenar por valor funciona e nenhuma opção mostra R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openTaxes();
    const table = screen.getByRole("table", { name: /^DARF por mês em 2026/ });
    const panel = table.closest("section") as HTMLElement;
    const select = within(panel).getByRole("combobox", { name: "Ordenar por" });
    for (const option of within(select).getAllByRole("option")) expect(option.textContent).not.toMatch(/R\$/);
    await user.selectOptions(select, "Imposto do mês");
    expect(rowNames(table)[0]).toBe("setembro");
  });
});
