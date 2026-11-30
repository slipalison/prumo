import { describe, expect, it } from "vitest";
import type { IrpfIncome, PoolSheet, ProgramAsset, ProgramMonth } from "../../api/taxTypes";
import { createMoney } from "../../lib/money";
import {
  assetFields,
  assetsCsv,
  csvCell,
  csvText,
  darfsCsv,
  discrimination,
  fieldAmount,
  incomeCsv,
  incomeFields,
  incomeRows,
  MAX_DISCRIMINATION,
  paidExchangeDarf,
  REAL,
  variableBlocks,
  variableIncomeCsv,
} from "./programFields";

/* Carteira FICTÍCIA: nada aqui é dado real. */

const HIDDEN = createMoney(true);

function asset(overrides: Partial<ProgramAsset> = {}): ProgramAsset {
  return {
    symbol: "XMPL3",
    instrument: "stock",
    group: "03",
    code: "01",
    label: "Acoes",
    code_source: "x",
    country_code: "105",
    listed: true,
    cnpj: "00.000.000/0001-91",
    name: "EMPRESA EXEMPLO S.A.",
    payer_source: "cvm_company",
    previous: { quantity: 100, total_cost: 1500, average_price: 15 },
    current: { quantity: 2500, total_cost: 25000, average_price: 10 },
    ...overrides,
  };
}

const pool = (overrides: Partial<PoolSheet> = {}): PoolSheet => ({
  result: 0,
  loss_before: 0,
  base: 0,
  loss_after: 0,
  rate: 0.15,
  tax: 0,
  ...overrides,
});

function month(overrides: Partial<ProgramMonth> = {}): ProgramMonth {
  return {
    month: 5,
    has_entries: true,
    common: pool(),
    day_trade: pool({ rate: 0.2 }),
    real_estate_fund: pool({ rate: 0.2 }),
    agribusiness_fund: pool({ rate: 0.2 }),
    withholding: { origin: "rule", informed: null, common: 0, day_trade: 0, real_estate_fund: 0, agribusiness_fund: 0 },
    fund_day_trade: false,
    darfs: [],
    ...overrides,
  };
}

describe("valor de campo", () => {
  it("é só dígitos e vírgula, com o hífen comum no negativo", () => {
    expect(fieldAmount(25000)).toBe("25000,00");
    expect(fieldAmount(1.2)).toBe("1,20");
    expect(fieldAmount(0.005)).toBe("0,01");
    expect(fieldAmount(-1234.5)).toBe("-1234,50");
    expect(fieldAmount(0)).toBe("0,00");
  });
});

describe("discriminação", () => {
  it("sai do dado: quantidade, emissor, CNPJ, código de negociação e custo", () => {
    expect(discrimination(asset(), 2026, REAL)).toBe(
      "2.500 ações (EMPRESA EXEMPLO S.A., CNPJ 00.000.000/0001-91, código de negociação XMPL3). Custo de aquisição: R$ 25.000,00, preço médio de R$ 10,00 por ação.",
    );
    const one = asset({ current: { quantity: 1, total_cost: 10, average_price: 10 } });
    expect(discrimination(one, 2026, REAL)).toMatch(/^1 ação \(/);
  });

  it("diz quando não há posição no fim do ano, com a do ano anterior", () => {
    expect(discrimination(asset({ current: null }), 2026, REAL)).toBe(
      "Sem posição em 31/12/2026. Em 31/12/2025: 100 ações (EMPRESA EXEMPLO S.A., CNPJ 00.000.000/0001-91, código de negociação XMPL3). Custo de aquisição: R$ 1.500,00, preço médio de R$ 15,00 por ação.",
    );
    expect(discrimination(asset({ current: null, previous: null }), 2026, REAL)).toBe("Sem posição em 31/12/2026.");
  });

  it("escreve cripto pela sigla, fundo e ETF sem o que o Prumo não tem", () => {
    const btc = asset({
      symbol: "BTC",
      instrument: "crypto",
      listed: false,
      cnpj: null,
      name: null,
      current: { quantity: 0.05, total_cost: 15000, average_price: 300000 },
    });
    expect(discrimination(btc, 2026, REAL)).toBe(
      "0,05 BTC. Custo de aquisição: R$ 15.000,00, preço médio de R$ 300.000,00 por unidade.",
    );
    const etf = asset({ symbol: "EEEE11", instrument: "etf", cnpj: null, name: null });
    expect(discrimination(etf, 2026, REAL)).toMatch(/^2\.500 cotas de ETF \(código de negociação EEEE11\)\./);
    const fii = asset({ symbol: "FFFF11", instrument: "real_estate_fund", name: "FUNDO EXEMPLO FII" });
    expect(discrimination(fii, 2026, REAL)).toMatch(/^2\.500 cotas \(FUNDO EXEMPLO FII,/);
  });

  it("cabe nos 512 caracteres do programa, tirando o nome quando é longo", () => {
    const long = asset({ name: "EMPRESA ".repeat(80) });
    const text = discrimination(long, 2026, REAL);
    expect(text.length).toBeLessThanOrEqual(MAX_DISCRIMINATION);
    expect(text).not.toContain("EMPRESA");
    expect(text).toContain("CNPJ 00.000.000/0001-91");
  });

  it("com o olho fechado, mascara quantidade e valores na tela", () => {
    const text = discrimination(asset(), 2026, HIDDEN);
    expect(text).not.toMatch(/2\.500|25\.000|R\$\s*\d/);
    expect(text).toContain("•• ações");
  });
});

describe("campos de Bens e Direitos", () => {
  it("vêm na ordem da ficha, com as duas situações", () => {
    const fields = assetFields(asset(), 2026, REAL);
    expect(fields.map((f) => f.label)).toEqual([
      "Grupo",
      "Código",
      "Localização (país)",
      "CNPJ",
      "Negociados em bolsa?",
      "Código de negociação",
      "Discriminação",
      "Situação em 31/12/2025 (R$)",
      "Situação em 31/12/2026 (R$)",
    ]);
    expect(fields[0]).toMatchObject({ shown: "03 – Participações societárias", copy: "03" });
    expect(fields[1]?.shown).toBe("01 – Ações (inclusive as listadas em bolsa)");
    expect(fields[2]).toMatchObject({ shown: "105 – Brasil", copy: "105" });
    expect(fields.at(-2)).toMatchObject({ copy: "1500,00" });
    expect(fields.at(-1)).toMatchObject({ copy: "25000,00" });
  });

  it("sem CNPJ, pede para conferir; cripto não tem bolsa nem CNPJ; vendido fica com zero", () => {
    const fields = assetFields(asset({ cnpj: null, current: null }), 2026, REAL);
    const cnpj = fields.find((f) => f.label === "CNPJ");
    expect(cnpj?.copy).toBeNull();
    expect(cnpj?.hint).toMatch(/Confira/);
    expect(fields.at(-1)).toMatchObject({ copy: "0,00" });
    const crypto = assetFields(asset({ symbol: "BTC", instrument: "crypto", group: "08", listed: false }), 2026, REAL);
    expect(crypto.map((f) => f.label)).not.toContain("CNPJ");
    expect(crypto[0]?.shown).toBe("08 – Criptoativos");
  });

  it("a tela mascara e o que se copia é o de verdade", () => {
    const fields = assetFields(asset(), 2026, HIDDEN);
    const last = fields.at(-1);
    expect(last?.shown).toBe("R$ ••••");
    expect(last?.copy).toBe("25000,00");
    const text = fields.find((f) => f.label === "Discriminação");
    expect(text?.copy).toContain("R$ 25.000,00");
  });
});

const income = (code: string, group: string, overrides: Partial<IrpfIncome> = {}): IrpfIncome => ({
  group,
  code,
  label: "x",
  code_source: "x",
  gross: 0,
  withheld: 0,
  net: 0,
  by_payer: [],
  ...overrides,
});

describe("rendimentos", () => {
  const payer = { symbols: ["XMPL3"], cnpj: null, name: null, payer_source: null, gross: 300, withheld: 0, net: 300, above_threshold: [] };
  const rows = incomeRows(
    [
      income("99", "isentos", { net: 50, by_payer: [{ ...payer, symbols: ["FFFF11"], cnpj: "22.222.222/0001-22", name: "FUNDO", net: 50 }] }),
      income("09", "isentos", { net: 300, by_payer: [payer] }),
      income("20", "isentos", { gross: 900, net: 900 }),
      income("05", "isentos"),
    ],
    [income("10", "exclusiva", { gross: 200, withheld: 35, net: 165, by_payer: [{ ...payer, gross: 200, withheld: 35, net: 165 }] })],
  );

  it("uma linha por fonte, em ordem de código, sem código vazio", () => {
    expect(rows.map((r) => `${r.sheet}/${r.code}`)).toEqual(["isentos/09", "isentos/20", "isentos/99", "exclusiva/10"]);
    expect(rows[1]).toMatchObject({ cnpj: null, symbols: [], value: 900 });
    expect(rows[3]).toMatchObject({ value: 165, gross: 200, withheld: 35 });
  });

  it("os campos: tipo, CNPJ e nome da fonte e o valor", () => {
    const [dividend, ownGains, fund] = rows;
    if (!dividend || !ownGains || !fund) throw new Error("faltou linha");
    expect(incomeFields(fund, REAL).map((f) => [f.label, f.copy])).toEqual([
      ["Tipo de rendimento", "99"],
      ["CNPJ da fonte pagadora", "22.222.222/0001-22"],
      ["Nome da fonte pagadora", "FUNDO"],
      ["Valor (R$)", "50,00"],
    ]);
    expect(incomeFields(dividend, REAL)[1]).toMatchObject({ shown: "Não encontrado (XMPL3)", copy: null });
    expect(incomeFields(ownGains, REAL).map((f) => f.label)).toEqual(["Tipo de rendimento", "Valor (R$)"]);
  });

  it("o CSV tem a ficha, o código, a fonte e o valor", () => {
    const csv = incomeCsv(rows);
    expect(csv).toContain("Rendimentos Isentos e Não Tributáveis;99;Outros: rendimentos de FII e Fiagro;22.222.222/0001-22;FUNDO;FFFF11;50,00;300,00;0,00");
    expect(csv).toContain("Rendimentos Sujeitos à Tributação Exclusiva;10;Juros sobre capital próprio;;;XMPL3;165,00;200,00;35,00");
  });
});

describe("renda variável", () => {
  it("operações comuns: o que se digita e o que o programa calcula", () => {
    const may = month({
      common: pool({ result: 3000, base: 3000, tax: 450 }),
      withholding: { origin: "rule", informed: null, common: 1.2, day_trade: 0, real_estate_fund: 0, agribusiness_fund: 0 },
    });
    const [block] = variableBlocks(may, REAL);
    expect(block?.title).toBe("Operações comuns e day trade");
    // Sem day trade no mês, os campos do day trade não aparecem.
    expect(block?.entries.map((f) => [f.label, f.copy])).toEqual([
      ["Mercado à vista – ações (operações comuns)", "3000,00"],
      ["Imposto retido na fonte (Lei 11.033/2004) no mês", "1,20"],
    ]);
    expect(block?.entries.at(-1)?.hint).toMatch(/Pela regra/);
    expect(block?.computed.columns).toEqual(["Operações comuns"]);
    const tax = block?.computed.rows.find((r) => r.label === "Imposto devido");
    expect(tax?.cells[0]).toMatchObject({ label: "Imposto devido", copy: "450,00" });
    const rate = block?.computed.rows.find((r) => r.label === "Alíquota do imposto");
    expect(rate?.cells[0]).toMatchObject({ shown: "15%", copy: null });
    expect(variableBlocks(may, REAL)).toHaveLength(1);
  });

  it("com day trade, os campos e a coluna dele aparecem", () => {
    const busy = month({
      common: pool({ result: 100, base: 100, tax: 15 }),
      day_trade: pool({ result: 50, base: 50, tax: 10, rate: 0.2 }),
      withholding: { origin: "rule", informed: null, common: 0, day_trade: 0.5, real_estate_fund: 0, agribusiness_fund: 0 },
    });
    const [block] = variableBlocks(busy, REAL);
    expect(block?.entries.map((f) => f.label)).toEqual([
      "Mercado à vista – ações (operações comuns)",
      "Mercado à vista – ações (day trade)",
      "IR fonte de day trade no mês",
      "Imposto retido na fonte (Lei 11.033/2004) no mês",
    ]);
    expect(block?.computed.columns).toEqual(["Operações comuns", "Day trade"]);
    const tax = block?.computed.rows.find((r) => r.label === "Imposto devido");
    expect(tax?.cells.map((c) => [c.label, c.copy])).toEqual([
      ["Imposto devido (operações comuns)", "15,00"],
      ["Imposto devido (day trade)", "10,00"],
    ]);
  });

  it("em janeiro, o resultado negativo de antes também se digita", () => {
    const january = month({
      month: 1,
      common: pool({ loss_before: 500, loss_after: 500 }),
      day_trade: pool({ loss_before: 30, loss_after: 30, rate: 0.2 }),
      real_estate_fund: pool({ loss_before: 80, loss_after: 80, rate: 0.2 }),
    });
    const blocks = variableBlocks(january, REAL);
    expect(blocks.map((b) => b.key)).toEqual(["common", "real_estate_fund"]);
    expect(blocks[0]?.entries.map((f) => f.label)).toContain("Resultado negativo até o mês anterior (operações comuns)");
    expect(blocks[0]?.entries.map((f) => f.label)).toContain("Resultado negativo até o mês anterior (day trade)");
    expect(blocks[1]?.computed.columns).toEqual(["FII"]);
    expect(blocks[1]?.entries.map((f) => [f.label, f.copy])).toEqual([
      ["Resultado líquido do mês", "0,00"],
      ["Resultado negativo até o mês anterior", "80,00"],
      ["Imposto retido no mês (Lei 11.033/2004)", "0,00"],
    ]);
  });

  it("o total da nota que não se separa pede o valor de cada ficha", () => {
    const mixed = month({
      common: pool({ result: 100 }),
      agribusiness_fund: pool({ result: -20, loss_after: 20, rate: 0.2 }),
      withholding: { origin: "informed", informed: 2.56, common: null, day_trade: null, real_estate_fund: null, agribusiness_fund: null },
    });
    const blocks = variableBlocks(mixed, REAL);
    expect(blocks.map((b) => b.title)).toEqual(["Operações comuns e day trade", "Fiagro"]);
    const field = blocks[1]?.entries.at(-1);
    expect(field).toMatchObject({ shown: "Separe na nota", copy: null });
    expect(field?.hint).toContain("R$ 2,56");
    expect(variableBlocks(mixed, HIDDEN)[1]?.entries.at(-1)?.hint).not.toMatch(/R\$\s*\d/);
    const informed = month({
      common: pool({ result: 100 }),
      withholding: { origin: "informed", informed: 1, common: 1, day_trade: 0, real_estate_fund: 0, agribusiness_fund: 0 },
    });
    expect(variableBlocks(informed, REAL)[0]?.entries.at(-1)?.hint).toBe("Da nota, como você informou.");
  });

  it("o DARF 6015 pago é o imposto pago do mês", () => {
    const paid = { amount: 16, paid_at: "2026-05-20T12:00:00Z", same_amount: true };
    const darf = { code: "6015" as const, regime: "exchange_net_gain" as const, amount: 16, due_date: "2026-05-29", paid };
    expect(paidExchangeDarf(month({ darfs: [darf] }))).toBe(16);
    expect(paidExchangeDarf(month({ darfs: [{ ...darf, paid: null }] }))).toBeNull();
    expect(paidExchangeDarf(month())).toBeNull();
  });
});

describe("CSV", () => {
  it("abre certo no Excel em português: BOM, ponto e vírgula, CRLF e vírgula decimal", () => {
    const text = csvText([
      ["a", "b"],
      [1.5, "x"],
    ]);
    expect(text.startsWith("\uFEFF")).toBe(true);
    expect(text).toBe("\uFEFFa;b\r\n1,50;x\r\n");
  });

  it("protege o texto: aspas, separador, quebra e fórmula", () => {
    expect(csvCell('diz "oi"; tchau')).toBe('"diz ""oi""; tchau"');
    expect(csvCell("=HYPERLINK(1)")).toBe("'=HYPERLINK(1)");
    expect(csvCell("-1")).toBe("'-1");
    expect(csvCell(-1)).toBe("-1,00");
    expect(csvCell(null)).toBe("");
    expect(csvCell(" espaço")).toBe('" espaço"');
  });

  it("Bens e Direitos, renda variável e DARFs", () => {
    const assets = assetsCsv([asset(), asset({ symbol: "BTC", instrument: "crypto", listed: false, cnpj: null, name: null })], 2026);
    const lines = assets.replace("\uFEFF", "").split("\r\n");
    expect(lines[0]).toBe(
      "Ativo;Grupo;Código;Localização (país);CNPJ;Negociados em bolsa;Código de negociação;Discriminação;Situação em 31/12/2025 (R$);Situação em 31/12/2026 (R$)",
    );
    expect(lines[1]).toMatch(/^XMPL3;03;01;105;00\.000\.000\/0001-91;Sim;XMPL3;2\.500 ações .*;1500,00;25000,00$/);
    expect(lines[2]).toMatch(/^BTC;03;01;105;;;;/);

    const paid = { amount: 16, paid_at: "2026-05-20T12:00:00Z", same_amount: true };
    const april = month({
      month: 4,
      common: pool({ result: 66.67, base: 66.67, tax: 10 }),
      darfs: [{ code: "6015", regime: "exchange_net_gain", amount: 16, due_date: "2026-05-29", paid }],
    });
    const quiet = month({ month: 6, has_entries: false });
    const variable = variableIncomeCsv([april, quiet]);
    expect(variable).toContain("Operações comuns e day trade;abril;Mercado à vista – ações (operações comuns);66,67;");
    expect(variable).toContain("Operações comuns e day trade;abril;Alíquota do imposto;15%;");
    expect(variable).toContain("DARF 6015;abril;Imposto pago;16,00;");
    expect(variable).not.toContain("junho");

    const darfs = darfsCsv([april, month({ month: 5, darfs: [{ code: "6015", regime: "exchange_net_gain", amount: 448.8, due_date: "2026-06-30", paid: null }] })], 2026);
    expect(darfs).toContain("04/2026;6015;29/05/2026;16,00;Sim;16,00");
    expect(darfs).toContain("05/2026;6015;30/06/2026;448,80;Não;");
  });
});
