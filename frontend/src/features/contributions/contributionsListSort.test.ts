import { describe, expect, it } from "vitest";
import type { ContributionDay, ContributionEntry } from "../../api/contributionsTypes";
import { directionPhrase, firstDirection, sortRows, type SortSpec } from "../../lib/sort";
import { daysSort, entriesSort } from "./contributionsListSort";

/*
 * As duas listas de Carteira › Aportes são ordenadas pelo servidor; a tela só
 * descreve a ordem. Estes testes conferem a descrição contra o contrato
 * (docs/api.md, `GET /contributions/days` e `/contributions/entries`): o que
 * cada chave compara e o sentido quando `direction` falta. FICTÍCIO.
 */

const NAMES: Record<string, string> = { "p-b": "Aposentadoria", "p-a": "Reserva" };
const portfolioName = (id: string) => NAMES[id] ?? null;

/** A coluna "sem `direction`" das tabelas do contrato. */
const DAYS_DEFAULT = { date: "desc", bought: "desc", net: "desc", items: "desc", portfolio: "asc" };
const ENTRIES_DEFAULT = {
  date: "desc",
  symbol: "asc",
  asset_class: "asc",
  kind: "asc",
  quantity: "desc",
  unit_price: "desc",
  fees: "desc",
  value: "desc",
  origin: "asc",
  portfolio: "asc",
};

function firstDirections<T>(spec: SortSpec<T>): Record<string, string> {
  return Object.fromEntries(spec.fields.map((field) => [field.key, firstDirection(field)]));
}

let next = 0;
function item(patch: Partial<ContributionEntry>): ContributionEntry {
  next += 1;
  return {
    transaction_id: `t-${next}`,
    asset_id: "a-knri",
    symbol: "KNRI11",
    display_name: "KNRI11",
    asset_class: "br_reits",
    unit: "unit",
    listed_on_b3: true,
    treasury: false,
    kind: "buy",
    quantity: 1,
    unit_price: 100,
    currency: "BRL",
    fx_rate: null,
    fees: 0,
    value: 100,
    origin: "b3",
    matched_b3: false,
    contribution_id: null,
    transfer: null,
    date: "2026-03-02",
    portfolio_id: "p-a",
    ...patch,
  };
}

function day(patch: Partial<ContributionDay>): ContributionDay {
  next += 1;
  return {
    key: `d-${next}`,
    date: "2026-03-02",
    portfolio_id: "p-a",
    kind: "contribution",
    bought: 100,
    withdrawn: 0,
    net: 100,
    fees: 0,
    origins: ["b3"],
    sold_same_day: false,
    registrations: [],
    items: [],
    ...patch,
  };
}

const by = <T>(rows: readonly T[], spec: SortSpec<T>, key: string, dir: "asc" | "desc") => sortRows(rows, spec, { by: key, dir });

describe("Aportes › a ordem das listas é a do servidor", () => {
  it("cada chave abre no sentido que o servidor usa sem `direction`; a carteira só em Todas", () => {
    expect(firstDirections(daysSort(portfolioName))).toEqual(DAYS_DEFAULT);
    expect(firstDirections(entriesSort(portfolioName))).toEqual(ENTRIES_DEFAULT);
    expect(daysSort(null).fields.map((f) => f.key)).not.toContain("portfolio");
    expect(entriesSort(null).fields.map((f) => f.key)).not.toContain("portfolio");
  });

  it("o tipo segue a ordem do contrato (a dos filtros); a transferência inteira de Todas vai para o fim nos dois sentidos", () => {
    const spec = entriesSort(portfolioName);
    const kinds = ["transfer", "transfer_out", "opening", "sell", "transfer_in", "amortization", "buy", "redemption"] as const;
    const rows = kinds.map((kind) => item({ kind }));
    expect(by(rows, spec, "kind", "asc").map((e) => e.kind)).toEqual(["buy", "sell", "redemption", "amortization", "opening", "transfer_in", "transfer_out", "transfer"]);
    expect(by(rows, spec, "kind", "desc").map((e) => e.kind)).toEqual(["transfer_out", "transfer_in", "opening", "amortization", "redemption", "sell", "buy", "transfer"]);
  });

  it("a classe segue a ordem fixa das classes, e a origem a dos filtros (B3, Manual, Aportar)", () => {
    const spec = entriesSort(null);
    const classes = (["crypto", "fixed_income", "br_reits", "intl_fixed_income", "us_reits", "br_stocks", "intl_stocks"] as const).map((asset_class) => item({ asset_class }));
    expect(by(classes, spec, "asset_class", "asc").map((e) => e.asset_class)).toEqual(["br_stocks", "br_reits", "intl_stocks", "us_reits", "crypto", "fixed_income", "intl_fixed_income"]);
    const origins = (["aportar", "b3", "manual"] as const).map((origin) => item({ origin }));
    expect(by(origins, spec, "origin", "asc").map((e) => e.origin)).toEqual(["b3", "manual", "aportar"]);
    expect(by(origins, spec, "origin", "desc").map((e) => e.origin)).toEqual(["aportar", "manual", "b3"]);
  });

  it("preço e taxas comparam em reais; sem preço vai para o fim", () => {
    const spec = entriesSort(null);
    const usd = item({ symbol: "IVVB11", currency: "USD", fx_rate: 5, unit_price: 30, fees: 2 });
    const brl = item({ symbol: "BOVA11", unit_price: 120, fees: 9 });
    const opening = item({ symbol: "HGLG11", kind: "opening", unit_price: null, fees: 0 });
    expect(by([brl, opening, usd], spec, "unit_price", "desc").map((e) => e.symbol)).toEqual(["IVVB11", "BOVA11", "HGLG11"]);
    expect(by([brl, opening, usd], spec, "unit_price", "asc").map((e) => e.symbol)).toEqual(["BOVA11", "IVVB11", "HGLG11"]);
    expect(by([brl, opening, usd], spec, "fees", "desc").map((e) => e.symbol)).toEqual(["IVVB11", "BOVA11", "HGLG11"]);
  });

  it("o ativo pelo símbolo, ou pelo nome sem símbolo; quantidade e valor como chegam", () => {
    const spec = entriesSort(null);
    const rows = [
      item({ symbol: "KNRI11", quantity: 3, value: -50 }),
      item({ symbol: null, display_name: "CDB Banco Exemplo 2028", quantity: 1, value: 500 }),
      item({ symbol: "BOVA11", quantity: 10, value: 1200 }),
    ];
    expect(by(rows, spec, "symbol", "asc").map((e) => e.symbol ?? e.display_name)).toEqual(["BOVA11", "CDB Banco Exemplo 2028", "KNRI11"]);
    expect(by(rows, spec, "quantity", "desc").map((e) => e.quantity)).toEqual([10, 3, 1]);
    expect(by(rows, spec, "value", "desc").map((e) => e.value)).toEqual([1200, 500, -50]);
  });

  it("a carteira compara pelo nome, não pelo id; o bloco sem carteira (transferência de Todas) vai para o fim", () => {
    const days = [day({ portfolio_id: "p-a" }), day({ portfolio_id: null, kind: "transfer", bought: null, net: null }), day({ portfolio_id: "p-b" })];
    const spec = daysSort(portfolioName);
    expect(by(days, spec, "portfolio", "asc").map((d) => d.portfolio_id)).toEqual(["p-b", "p-a", null]);
    expect(by(days, spec, "portfolio", "desc").map((d) => d.portfolio_id)).toEqual(["p-a", "p-b", null]);
    // Saldo inicial e transferência não têm valor do dia: ficam no fim por Valor e por Líquido.
    expect(by(days, spec, "bought", "desc").map((d) => d.portfolio_id)).toEqual(["p-a", "p-b", null]);
    expect(by(days, spec, "net", "asc").map((d) => d.portfolio_id)).toEqual(["p-a", "p-b", null]);
    const rows = [item({ portfolio_id: "p-a" }), item({ portfolio_id: "p-b" })];
    expect(by(rows, entriesSort(portfolioName), "portfolio", "asc").map((e) => e.portfolio_id)).toEqual(["p-b", "p-a"]);
  });

  it("por Itens, o dia com mais lançamentos primeiro", () => {
    const days = [day({ items: [item({})] }), day({ items: [item({}), item({}), item({})] }), day({ items: [item({}), item({})] })];
    expect(by(days, daysSort(null), "items", "desc").map((d) => d.items.length)).toEqual([3, 2, 1]);
  });

  it("por Data, o dia; sem ordem escolhida, o mais novo primeiro nas duas listas", () => {
    const dates = ["2026-03-02", "2026-11-10", "2025-12-20"];
    const days = dates.map((date) => day({ date }));
    expect(sortRows(days, daysSort(null), null).map((d) => d.date)).toEqual(["2026-11-10", "2026-03-02", "2025-12-20"]);
    expect(by(days, daysSort(null), "date", "asc").map((d) => d.date)).toEqual(["2025-12-20", "2026-03-02", "2026-11-10"]);
    const entries = dates.map((date) => item({ date }));
    expect(sortRows(entries, entriesSort(null), null).map((e) => e.date)).toEqual(["2026-11-10", "2026-03-02", "2025-12-20"]);
  });

  it("as frases das ordens fixas dizem a ordem que é, nunca 'De A a Z'", () => {
    const spec = entriesSort(null);
    const phrases = (key: string) => {
      const field = spec.fields.find((f) => f.key === key);
      if (!field) throw new Error(key);
      return [directionPhrase(field, "asc"), directionPhrase(field, "desc")];
    };
    expect(phrases("asset_class")).toEqual(["Na ordem das classes", "Na ordem inversa das classes"]);
    expect(phrases("kind")).toEqual(["Na ordem dos tipos", "Na ordem inversa dos tipos"]);
    expect(phrases("origin")).toEqual(["Na ordem das origens", "Na ordem inversa das origens"]);
    expect(phrases("symbol")).toEqual(["De A a Z", "De Z a A"]);
  });
});
