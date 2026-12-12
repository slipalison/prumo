import { describe, expect, it } from "vitest";
import { addressOf, contributionsLink, customDatesError, hasFilter, readAddress, valueRangeError, withoutFilters } from "./contributionsAddress";

/* O recorte de Carteira › Aportes mora no endereço: lê, escreve e volta igual. */

describe("o recorte no endereço", () => {
  it("sem endereço: 12 meses, sem filtro, nada escrito", () => {
    expect(readAddress("#/carteira/aportes")).toEqual({ filters: { period: "12m" }, launch: false });
    expect(addressOf({ period: "12m" })).toBe("#/carteira/aportes");
  });

  it("ida e volta: o que a página escreve, ela lê igual", () => {
    const filters = { period: "custom" as const, from: "2026-03-01", to: "2026-06-30", asset_class: "br_reits" as const, symbol: "KNRI11", origin: ["b3", "aportar"] as const, min: 500, max: 3_000 };
    const hash = addressOf(filters);
    expect(hash).toBe("#/carteira/aportes?periodo=custom&de=2026-03-01&ate=2026-06-30&classe=br_reits&ativo=KNRI11&origem=b3%2Caportar&min=500&max=3000");
    expect(readAddress(hash).filters).toEqual(filters);
    // O ativo sem símbolo vai pelo id.
    const byId = { period: "all" as const, asset_id: "r-cdb" };
    expect(addressOf(byId)).toBe("#/carteira/aportes?periodo=all&ativo_id=r-cdb");
    expect(readAddress(addressOf(byId)).filters).toEqual(byId);
  });

  it("parâmetro estranho ou inválido fica de fora: a página abre no padrão dele", () => {
    const { filters } = readAddress("#/carteira/aportes?periodo=3y&classe=ouro&origem=fax,manual&min=-5&max=abc&ativo=%20knri11%20");
    expect(filters).toEqual({ period: "12m", symbol: "KNRI11", origin: ["manual"] });
    expect(readAddress("#/carteira/aportes?periodo=custom&de=ontem").filters).toEqual({ period: "custom" });
    expect(readAddress("#/carteira/aportes?ativo_id=%3Cscript%3E").filters).toEqual({ period: "12m" });
  });

  it("as datas só valem em 'Datas'", () => {
    expect(addressOf({ period: "2y", from: "2026-01-01" })).toBe("#/carteira/aportes?periodo=2y");
  });

  it("'lancar=1' abre o Lançar compra (a volta da escolha de carteira em Todas)", () => {
    expect(addressOf({ period: "12m" }, true)).toBe("#/carteira/aportes?lancar=1");
    expect(readAddress("#/carteira/aportes?lancar=1").launch).toBe(true);
  });

  it("os links das outras telas", () => {
    expect(contributionsLink.period("2y")).toBe("#/carteira/aportes?periodo=2y");
    expect(contributionsLink.asset({ id: "a-hglg", symbol: "HGLG11" })).toBe("#/carteira/aportes?periodo=all&ativo=HGLG11");
    expect(contributionsLink.asset({ id: "r-cdb", symbol: null })).toBe("#/carteira/aportes?periodo=all&ativo_id=r-cdb");
    expect(contributionsLink.aportar()).toBe("#/carteira/aportes?origem=aportar");
  });
});

describe("os filtros", () => {
  it("o período sozinho não conta como filtro; Limpar mantém o período", () => {
    expect(hasFilter({ period: "all" })).toBe(false);
    expect(hasFilter({ period: "all", min: 0 })).toBe(true);
    expect(hasFilter({ period: "all", origin: [] })).toBe(false);
    expect(hasFilter({ period: "all", asset_id: "r-cdb" })).toBe(true);
    expect(withoutFilters({ period: "all", asset_id: "r-cdb" })).toEqual({ period: "all" });
    expect(withoutFilters({ period: "custom", from: "2026-01-01", to: "2026-02-01", symbol: "BOVA11", max: 10 })).toEqual({ period: "custom", from: "2026-01-01", to: "2026-02-01" });
  });

  it("as datas de 'Datas' são conferidas antes de perguntar ao servidor", () => {
    const today = "2026-11-25";
    expect(customDatesError({ period: "12m" }, today)).toBeNull();
    expect(customDatesError({ period: "custom", to: "2026-02-01" }, today)?.field).toBe("from");
    expect(customDatesError({ period: "custom", from: "2026-01-01", to: "2026-12-01" }, today)).toEqual({ field: "to", message: "Escolha uma data até hoje." });
    expect(customDatesError({ period: "custom", from: "2026-03-01", to: "2026-02-01" }, today)?.message).toBe("A data de início vem antes da data de fim.");
    expect(customDatesError({ period: "custom", from: "2026-01-01", to: "2026-02-01" }, today)).toBeNull();
  });

  it("o valor inicial acima do final", () => {
    expect(valueRangeError({ period: "12m", min: 3_000, max: 500 })).toBe("O valor inicial fica acima do valor final.");
    expect(valueRangeError({ period: "12m", min: 500 })).toBeNull();
  });
});
