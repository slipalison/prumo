import { describe, expect, it } from "vitest";
import type { ContributionItem } from "../../api/contributionsTypes";
import { createMoney } from "../../lib/money";
import { itemDetail, itemKindLabel, itemValue, originText, type ItemContext } from "./contributionsText";

/*
 * Os textos dos itens de Carteira › Aportes (a lista e a tabela por
 * lançamento). FICTÍCIO.
 */

const money = createMoney(false);
const hidden = createMoney(true);
/** O espaço fixo que o Intl põe depois do símbolo vira espaço comum, para comparar. */
const plain = (text: string) => text.replaceAll(" ", " ");

function item(patch: Partial<ContributionItem> = {}): ContributionItem {
  return {
    transaction_id: "t-1",
    asset_id: "a-knri",
    symbol: "KNRI11",
    display_name: "Kinea Renda Imobiliária",
    asset_class: "br_reits",
    unit: "unit",
    listed_on_b3: true,
    treasury: false,
    kind: "buy",
    quantity: 5,
    unit_price: 140,
    currency: "BRL",
    fx_rate: null,
    fees: 0.4,
    value: 700.4,
    origin: "b3",
    matched_b3: false,
    contribution_id: null,
    transfer: null,
    ...patch,
  };
}

const context = (names: Record<string, string> | null): ItemContext => ({
  portfolioName: names ? (id) => names[id] ?? null : null,
  assetOf: () => null,
  objectiveOf: () => null,
});

describe("o detalhe do item: quantidade, preço, câmbio e taxas na moeda do lançamento", () => {
  it("em reais: a quantidade com o nome da unidade, o preço e as taxas", () => {
    expect(plain(itemDetail(item(), money))).toBe("5 cotas × R$ 140,00 · taxas R$ 0,40");
    expect(itemDetail(item({ fees: 0 }), hidden)).toBe("•• cotas × R$ ••••");
  });

  it("em dólar: o preço e as taxas em US$, o câmbio em reais", () => {
    const usd = item({ symbol: "XREIT", asset_class: "us_reits", listed_on_b3: false, currency: "USD", unit_price: 1_012.5, fx_rate: 5.42, fees: 1.5, quantity: 2 });
    expect(plain(itemDetail(usd, money))).toBe("2 cotas × US$ 1.012,50 · câmbio R$ 5,42 · taxas US$ 1,50");
    expect(itemDetail(usd, hidden)).toBe("•• cotas × US$ •••• · câmbio R$ •••• · taxas US$ ••••");
  });

  it("em outra moeda: o código antes do número, com a vírgula do português", () => {
    const eur = item({ symbol: "EUFUND", asset_class: "intl_stocks", listed_on_b3: false, currency: "EUR", unit_price: 1_250.5, fx_rate: 6.1, fees: 0, quantity: 4 });
    expect(plain(itemDetail(eur, money))).toBe("4 ações × EUR 1.250,50 · câmbio R$ 6,10");
    expect(itemDetail(eur, hidden)).toBe("•• ações × EUR •••• · câmbio R$ ••••");
  });

  it("renda fixa por valor e lançamento sem preço", () => {
    const byValue = item({ symbol: null, asset_class: "fixed_income", unit: "value", listed_on_b3: false, quantity: 5_000, unit_price: 1, value: 5_000 });
    expect(plain(itemDetail(byValue, money))).toBe("R$ 5.000,00 aplicados");
    expect(plain(itemDetail({ ...byValue, kind: "redemption", value: -2_000 }, money))).toBe("R$ 2.000,00");
    expect(itemDetail({ ...byValue, value: null }, money)).toBe("sem valor");
    expect(itemDetail(item({ kind: "opening", unit_price: null, quantity: 500 }), money)).toBe("500 · sem preço médio");
  });
});

describe("o valor, a origem e o tipo do item", () => {
  it("o valor com o sinal do servidor; sem preço, um traço", () => {
    expect(plain(itemValue({ value: 700.4 }, money))).toBe("R$ 700,40");
    expect(plain(itemValue({ value: -300 }, money))).toBe("−R$ 300,00");
    expect(itemValue({ value: -300 }, hidden)).toBe("R$ ••••");
    expect(itemValue({ value: null }, money)).toBe("—");
  });

  it("a origem: o Aportar conferido na B3 diz isso; várias origens, juntas", () => {
    expect(originText(["aportar"], true)).toBe("Aportar · conferido na B3");
    expect(originText(["aportar"], false)).toBe("Aportar");
    expect(originText(["b3", "manual"], false)).toBe("B3 · Manual");
  });

  it("a transferência em Todas diz de onde para onde; fora dela, entre carteiras", () => {
    const transfer = item({ kind: "transfer", transfer: { from_portfolio_id: "p-1", to_portfolio_id: "p-2" } });
    expect(itemKindLabel(transfer, context({ "p-1": "Minha carteira", "p-2": "Reserva" }))).toBe("Transferência de Minha carteira para Reserva");
    expect(itemKindLabel(transfer, context({}))).toBe("Transferência de outra carteira para outra carteira");
    expect(itemKindLabel(transfer, context(null))).toBe("Transferência entre carteiras");
    expect(itemKindLabel(item(), context(null))).toBe("Compra");
  });
});
