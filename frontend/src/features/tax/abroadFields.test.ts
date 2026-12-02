import { describe, expect, it } from "vitest";
import type { AbroadAsset, TaxAbroad } from "../../api/taxAbroadTypes";
import { createMoney } from "../../lib/money";
import { sampleAbroad } from "../../test/taxAbroadHandlers";
import {
  abroadCsv,
  abroadDiscrimination,
  abroadFormatters,
  abroadTitle,
  financialFields,
  hasAbroad,
  MASK_USD,
  REAL_ABROAD,
  summaryRows,
} from "./abroadFields";

const money = createMoney(false);

function assetOf(year: number, symbol: string): AbroadAsset {
  const found = sampleAbroad(year).assets.find((a) => a.symbol === symbol);
  if (!found) throw new Error(`sem ${symbol} em ${year}`);
  return found;
}

function withSummary(report: TaxAbroad, summary: Partial<TaxAbroad["summary"]>): TaxAbroad {
  return { ...report, summary: { ...report.summary, ...summary } };
}

describe("abroadFields", () => {
  it("o título diz quanto vai na declaração, ou por que não vai", () => {
    const y2025 = sampleAbroad(2025);
    expect(abroadTitle(y2025, money)).toMatch(/^Exterior em 2025: R\$\s282,75 de imposto na declaração \(15% sobre R\$\s2\.535,00\)$/);
    expect(abroadTitle(sampleAbroad(2026), money)).toBe("Exterior em 2026: imposto pendente, falta confirmar a dedução do imposto pago lá");
    expect(abroadTitle(sampleAbroad(2024), money)).toBe("Exterior em 2024: nenhuma venda, provento ou bem nos EUA");
    expect(hasAbroad(sampleAbroad(2024))).toBe(false);
    const loss = withSummary(y2025, { tax_due: 0, tax_before_credit: 0, carried_out: 430 });
    expect(abroadTitle(loss, money)).toMatch(/^Exterior em 2025: sem imposto; R\$\s430,00 de prejuízo passam para 2026$/);
    const covered = withSummary(y2025, { tax_due: 0, tax_before_credit: 81, carried_out: 0 });
    expect(abroadTitle(covered, money)).toBe("Exterior em 2025: sem imposto, o pago nos EUA cobre os 15%");
    const nothing = withSummary(y2025, { tax_due: 0, tax_before_credit: 0, carried_out: 0 });
    expect(abroadTitle(nothing, money)).toBe("Exterior em 2025: sem imposto a pagar");
  });

  it("o Treasury é discriminado pelo valor de face e pelo CUSIP", () => {
    const reit = assetOf(2025, "RLTY");
    const bond: AbroadAsset = {
      ...reit,
      symbol: "91282CZZ7",
      name: "Treasury Note 4,5% 15/06/2029",
      kind: "treasury",
      group: "04",
      code: "02",
      current: { quantity: 50, cost: 26_375, foreign_cost: 5_075 },
    };
    expect(abroadDiscrimination(bond, 2025, REAL_ABROAD)).toBe(
      "US$ 5.000,00 de valor de face (Treasury Note 4,5% 15/06/2029, CUSIP 91282CZZ7, Estados Unidos). Custo de aquisição em dólar: US$ 5.075,00; em reais: R$ 26.375,00, pela PTAX de venda do dia de cada compra (Lei 14.754/2023, art. 15).",
    );
    expect(abroadDiscrimination(bond, 2025, abroadFormatters(createMoney(true)))).toMatch(/^US\$ •••• de valor de face/);
  });

  it("a discriminação traz o custo em dólar e em reais, e a posição do ano anterior quando vendeu", () => {
    const reit = assetOf(2025, "RLTY");
    const sold = assetOf(2025, "XMPL");
    expect(abroadDiscrimination(reit, 2025, REAL_ABROAD)).toBe(
      "4 cotas de REIT (Realty Exemplo Trust, código RLTY, Estados Unidos). Custo de aquisição em dólar: US$ 200,00; em reais: R$ 1.100,00, pela PTAX de venda do dia de cada compra (Lei 14.754/2023, art. 15).",
    );
    expect(abroadDiscrimination(sold, 2025, REAL_ABROAD)).toMatch(/^Sem posição em 31\/12\/2025\. Em 31\/12\/2024: 10 ações \(Exemplo Corp/);
    const inReais = { ...reit, currency: "BRL" };
    expect(abroadDiscrimination(inReais, 2025, REAL_ABROAD)).toContain("Custo de aquisição: R$ 1.100,00");
    const empty = { ...sold, previous: { quantity: 0, cost: 0, foreign_cost: 0 } };
    expect(abroadDiscrimination(empty, 2025, REAL_ABROAD)).toBe("Sem posição em 31/12/2025.");
  });

  it("o olho fechado mascara o dólar e o real", () => {
    const fmt = abroadFormatters(createMoney(true));
    expect(fmt.usd(200)).toBe(MASK_USD);
    const reit = assetOf(2025, "RLTY");
    expect(abroadDiscrimination(reit, 2025, fmt)).not.toMatch(/\d{2},\d{2}/);
    expect(financialFields(reit, fmt)[1]?.copy).toBe("33,00");
  });

  it("o quadro Aplicação Financeira só leva o imposto pago quando houve", () => {
    const treasury = assetOf(2025, "TNOTE30");
    expect(financialFields(treasury, REAL_ABROAD).map((f) => f.label)).toEqual(["Rendimento ou Perda"]);
  });

  it("o resumo diz o pendente e o prejuízo que passa adiante", () => {
    const rows = summaryRows(sampleAbroad(2026).summary, 2026, REAL_ABROAD);
    expect(rows.find((r) => r.label === "Imposto devido")).toEqual({ label: "Imposto devido", shown: "Pendente", pending: true });
    const carried = summaryRows({ ...sampleAbroad(2026).summary, carried_in: 100, carried_out: 50 }, 2026, REAL_ABROAD).map((r) => r.label);
    expect(carried).toContain("Prejuízo de antes de 2026");
    expect(carried).toContain("Prejuízo que passa para 2027");
    const noForeign = summaryRows({ ...sampleAbroad(2025).summary, foreign_tax_paid: 0, credit: 0 }, 2025, REAL_ABROAD).map((r) => r.label);
    expect(noForeign).not.toContain("Dedução do imposto pago no exterior");
  });

  it("o CSV vai para o Excel em português, com o valor de verdade", () => {
    const csv = abroadCsv(sampleAbroad(2025).assets, 2025);
    expect(csv.startsWith("﻿Ativo;Grupo;Código;Localização (país);Discriminação;Situação em 31/12/2024 (R$)")).toBe(true);
    expect(csv).toContain("RLTY;03;01;249;");
    expect(csv).toContain(";0,00;1100,00;110,00;33,00\r\n");
  });
});
