import { describe, expect, it } from "vitest";
import type { BenchmarkReturn, ReturnWindow } from "../../api/marketTypes";
import type { SymbolSuggestion } from "../../api/types";
import returnsSource from "../../../../backend/src/domain/returns.rs?raw";
import { GLOSSARY } from "../../lib/glossary";
import { BANNED } from "../../test/bannedWords";
import { screenerSubtitle } from "./marketStory";
import { formatIndicator, fromCriterion, gapText, INDICATOR, toCriterion } from "./marketText";
import {
  acceptsAsReference,
  addReference,
  backToDefaultLabel,
  chipLabel,
  dateNote,
  excessNames,
  excessRangeHint,
  excessRangeName,
  failureNotice,
  INDEX_NAMES,
  LIMIT_NOTICE,
  normalizeReference,
  NOT_A_REFERENCE,
  pendingCount,
  pendingNotice,
  periodStatus,
  readReferences,
  REFERENCES_HELP,
  referenceCriteria,
  referencesOf,
  referencesStatus,
  referencesStoreId,
  returnsSentence,
  saveReferences,
  savedOptionLabel,
  tallySentence,
  toggleReference,
  topReference,
  windowDates,
} from "./returnsText";

const STORAGE_ID = referencesStoreId("stocks");

/** Uma função do servidor (`backend/src/domain/returns.rs`), da assinatura ao fim dela. */
function rustFunction(name: string): string {
  const start = returnsSource.indexOf(`fn ${name}(`);
  if (start < 0) throw new Error(`${name} sumiu de returns.rs`);
  return returnsSource.slice(start, returnsSource.indexOf("\n    }\n", start));
}

const money = { brl: (value: number) => `R$ ${value}`, compact: (value: number) => `R$ ${value}` } as Parameters<typeof formatIndicator>[2];

const YTD: ReturnWindow = { code: "ytd", base_date: "2025-12-31", base_session: "2025-12-30", end_date: "2026-12-10" };
const TWELVE: ReturnWindow = { code: "12m", base_date: "2025-12-10", base_session: "2025-12-10", end_date: "2026-12-10" };

function kindOf(code: string): BenchmarkReturn["kind"] {
  if (code === "CDI") return "rate";
  return /\d/.test(code) ? "asset" : "index";
}

function bench(code: string, total: number | null, extra: Partial<BenchmarkReturn> = {}): BenchmarkReturn {
  const kind = kindOf(code);
  return { code, label: code, kind, total_return: total, base_date: null, end_date: null, value_as_of: "2026-12-10", gap: null, ...extra };
}

const IBOV = bench("IBOV", 0.184);
const CDI = bench("CDI", 0.1102);
const ITUB4 = bench("ITUB4", 0.251);

/** Linhas só com a diferença para a referência (fração). */
const rows = (...excess: Array<number | undefined>) => excess.map((value) => ({ values: value === undefined ? {} : { excess_return: value } }));

const suggestion = (symbol: string, extra: Partial<SymbolSuggestion> = {}): SymbolSuggestion => ({
  symbol,
  display_name: symbol,
  exchange: "SAO",
  suggested_class: "br_stocks",
  listed_on_b3: true,
  treasury: false,
  ...extra,
});

describe("as células do retorno", () => {
  it("escrevem % e p.p. com sinal e 2 casas, e o filtro vai em fração", () => {
    expect(formatIndicator("price_return", 0.1234, money)).toBe("+12,34%");
    expect(formatIndicator("total_return", -0.4812, money)).toBe("−48,12%");
    expect(formatIndicator("excess_return", 0.0421, money)).toBe("+4,21 p.p.");
    expect(formatIndicator("excess_return", 0, money)).toBe("0,00 p.p.");
    expect(formatIndicator("excess_return", 0.00004, money)).toBe("0,00 p.p.");
    expect(toCriterion("price_return", 10)).toBe(0.1);
    expect(toCriterion("excess_return", 4)).toBe(0.04);
    expect(fromCriterion("excess_return", 0.04)).toBe(4);
    expect(fromCriterion("price_return", 0.1)).toBe(10);
  });

  it("dizem o motivo do sem número; no retorno total, o dos proventos do período", () => {
    expect(gapText("listed_after_base_date", "price_return")).toBe("sem pregão até a data-base: começou a ser negociado depois dela");
    expect(gapText("no_trade_near_base_date", "total_return")).toBe("sem negócio nos 10 pregões até a data-base");
    expect(gapText("history_pending", "price_return")).toBe("histórico de pregões ainda em leitura");
    expect(gapText("no_dividend_data", "total_return")).toBe("proventos do período ainda sem leitura completa na B3");
    expect(gapText("no_dividend_data", "dividend_yield")).toBe("a página do emissor na B3 ainda não foi lida");
    expect(gapText("unadjusted_corporate_event", "excess_return")).toBe("cisão, resgate ou outro evento no período que o Prumo não ajusta");
    expect(gapText("benchmark_unavailable", "excess_return")).toBe("a referência está sem número no período");
    expect(gapText("session_unavailable", "price_return")).toBe("a B3 não tem mais o arquivo de um pregão do período");
    // Todo motivo do servidor (`Gap::as_str` em returns.rs) tem a frase dele.
    const codes = [...returnsSource.matchAll(/Gap::\w+ => "([a-z_]+)"/g)].map((m) => m[1] ?? "");
    expect(codes).toContain("session_unavailable");
    for (const code of codes) expect(gapText(code, "price_return"), code).not.toBe("sem número");
  });

  it("escrevem a data da linha que foge da janela comum", () => {
    expect(dateNote({ base: "2025-12-23", end: "2026-12-10" }, YTD)).toBe("desde 23/12/2025");
    expect(dateNote({ base: "2025-12-30", end: "2026-12-05" }, YTD)).toBe("até 05/12/2026");
    expect(dateNote({ base: "2025-12-23", end: "2026-12-05" }, YTD)).toBe("de 23/12/2025 a 05/12/2026");
    expect(dateNote({ base: "2025-12-30", end: "2026-12-10" }, YTD)).toBeNull();
    expect(dateNote(null, YTD)).toBeNull();
    // Sem a base efetiva comum, só o fim vale.
    expect(dateNote({ base: "2025-12-23", end: "2026-12-10" }, { ...YTD, base_session: null })).toBeNull();
  });

  it("sem janela (tabela ainda não montada), nenhuma data e nada quebra", () => {
    // O que um servidor de antes mandava num banco sem rodada: o código com as datas nulas.
    const empty: ReturnWindow = { code: "12m", base_date: null, base_session: null, end_date: null };
    for (const window of [empty, { ...YTD, end_date: null }, { ...YTD, base_date: null }, null, undefined]) {
      expect(windowDates(window)).toBeNull();
      expect(dateNote({ base: "2025-12-23", end: "2026-12-10" }, window)).toBeNull();
      expect(periodStatus(window)).toBe("");
      expect(returnsSentence({ universe: "stocks", window, benchmarks: [IBOV], rows: [] })).toBe("");
    }
  });
});

describe("as referências", () => {
  it("vão ao pedido como o servidor entende: nada, benchmark ou beat", () => {
    expect(referenceCriteria("stocks", ["IBOV"])).toEqual({});
    expect(referenceCriteria("funds", ["IFIX"])).toEqual({});
    expect(referenceCriteria("stocks", ["CDI"])).toEqual({ benchmark: "CDI" });
    expect(referenceCriteria("funds", ["IBOV"])).toEqual({ benchmark: "IBOV" });
    expect(referenceCriteria("stocks", ["IBOV", "CDI", "ITUB4"])).toEqual({ beat: ["IBOV", "CDI", "ITUB4"] });
  });

  it("voltam de um filtro guardado na ordem das fichas, com os outros nomes dos índices", () => {
    expect(referencesOf("stocks", {})).toEqual(["IBOV"]);
    expect(referencesOf("funds", {})).toEqual(["IFIX"]);
    expect(referencesOf("stocks", { benchmark: "cdi" })).toEqual(["CDI"]);
    expect(referencesOf("stocks", { beat: ["itub4", "CDI", "Ibovespa", "small cap", "IBrX-100"] })).toEqual(["IBOV", "IBXX", "SMLL", "CDI", "ITUB4"]);
  });

  it("dobram os nomes dos índices como o servidor: a mesma lista e os mesmos caracteres de ReferenceIndex::from_name", () => {
    const symbols = new Map([...rustFunction("symbol").matchAll(/ReferenceIndex::(\w+) => "([A-Z]+)"/g)].map((m): [string, string] => [m[1] ?? "", m[2] ?? ""]));
    const fromName = rustFunction("from_name");
    const names = [...fromName.matchAll(/((?:"[a-z0-9]+" \| )*"[a-z0-9]+") => Some\(ReferenceIndex::(\w+)\)/g)].flatMap((arm) =>
      [...(arm[1] ?? "").matchAll(/"([a-z0-9]+)"/g)].map((name): [string, string | undefined] => [name[1] ?? "", symbols.get(arm[2] ?? "")]),
    );
    expect(names.length).toBe(12);
    expect(new Map(names)).toEqual(INDEX_NAMES);
    // Os caracteres que o servidor tira do nome antes de comparar.
    const dropped = [...(fromName.match(/matches!\(c, ([^)]+)\)/)?.[1] ?? "").matchAll(/'(.)'/g)].map((m) => m[1] ?? "");
    expect(dropped).toEqual([" ", "-", "_", "."]);
    for (const char of dropped) expect(normalizeReference(`IBrX${char}100`)).toBe("IBXX");
    // As grafias que um filtro guardado pelo MCP pode trazer.
    const spellings: ReadonlyArray<readonly [string, string]> = [
      ["IBrX", "IBXX"],
      ["ibrx_100", "IBXX"],
      ["IBrX 100", "IBXX"],
      ["Small Caps", "SMLL"],
      ["smallcap", "SMLL"],
      ["Ibovespa", "IBOV"],
      [" cdi ", "CDI"],
      ["itub4", "ITUB4"],
      [" knri11 ", "KNRI11"],
      ["IBOV11", "IBOV11"],
      ["constructor", "CONSTRUCTOR"],
    ];
    for (const [text, code] of spellings) expect(normalizeReference(text), text).toBe(code);
    // O mesmo índice por dois nomes é uma referência só (o servidor recusaria o repetido).
    expect(referencesOf("stocks", { beat: ["IBrX", "IBXX", "ibrx_100"] })).toEqual(["IBXX"]);
  });

  it("ficam lembradas por tabela; a padrão sozinha não ocupa lugar, e o que não vale é apagado", () => {
    saveReferences("stocks", ["IBOV", "CDI"]);
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('["IBOV","CDI"]');
    expect(readReferences("stocks")).toEqual(["IBOV", "CDI"]);
    saveReferences("stocks", ["IBOV"]);
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();
    window.localStorage.setItem(STORAGE_ID, "{quebrado");
    expect(readReferences("stocks")).toBeNull();
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();
    window.localStorage.setItem(STORAGE_ID, "[]");
    expect(readReferences("stocks")).toBeNull();
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();
  });

  it("nunca ficam menos de uma nem mais de seis", () => {
    expect(toggleReference(["IBOV"], "IBOV")).toEqual({ notice: "Fica pelo menos uma referência: escolha outra antes de tirar o Ibovespa." });
    expect(toggleReference(["ITUB4"], "ITUB4")).toEqual({ notice: "Fica pelo menos uma referência: escolha outra antes de tirar ITUB4." });
    expect(toggleReference(["IBOV"], "CDI")).toEqual({ refs: ["IBOV", "CDI"] });
    expect(toggleReference(["CDI", "ITUB4"], "IBOV")).toEqual({ refs: ["IBOV", "CDI", "ITUB4"] });
    expect(toggleReference(["IBOV", "CDI"], "IBOV")).toEqual({ refs: ["CDI"] });
    const six = ["IBOV", "IBXX", "SMLL", "IDIV", "IFIX", "CDI"];
    expect(toggleReference(six, "ITUB4")).toEqual({ notice: LIMIT_NOTICE });
    expect(addReference(six, suggestion("ITUB4"))).toEqual({ notice: LIMIT_NOTICE });
  });

  it("vale ação, unit, FII ou ETF da B3; BDR, EUA e cripto não", () => {
    expect(addReference(["IBOV"], suggestion("ITUB4"))).toEqual({ refs: ["IBOV", "ITUB4"] });
    expect(addReference(["IBOV"], suggestion("KNRI11", { suggested_class: "br_reits" }))).toEqual({ refs: ["IBOV", "KNRI11"] });
    expect(addReference(["IBOV"], suggestion("BOVA11"))).toEqual({ refs: ["IBOV", "BOVA11"] });
    // O ETF que a busca classifica pelo que ele guarda (S&P 500) continua sendo da B3.
    expect(acceptsAsReference(suggestion("IVVB11", { suggested_class: "intl_stocks" }))).toBe(true);
    expect(addReference(["IBOV"], suggestion("AAPL34", { suggested_class: "intl_stocks" }))).toEqual({ notice: NOT_A_REFERENCE });
    expect(addReference(["IBOV"], suggestion("AAPL", { exchange: "NMS", suggested_class: "intl_stocks", listed_on_b3: false }))).toEqual({ notice: NOT_A_REFERENCE });
    expect(addReference(["IBOV"], suggestion("BTC", { exchange: "CCC", suggested_class: "crypto", listed_on_b3: false }))).toEqual({ notice: NOT_A_REFERENCE });
    expect(addReference(["IBOV", "ITUB4"], suggestion("itub4"))).toEqual({ notice: "ITUB4 já está na comparação." });
    expect(NOT_A_REFERENCE).toBe("Como referência, vale uma ação, unit, FII ou ETF da B3.");
  });

  it("dão nome à coluna, à faixa e às fichas", () => {
    expect(excessNames("stocks", undefined)).toEqual({ header: "Contra o Ibovespa", sort: "Diferença para o Ibovespa (p.p.)" });
    expect(excessNames("funds", [bench("IFIX", 0.08)])).toEqual({ header: "Contra o IFIX", sort: "Diferença para o IFIX (p.p.)" });
    expect(excessNames("stocks", [ITUB4])).toEqual({ header: "Contra ITUB4", sort: "Diferença para ITUB4 (p.p.)" });
    expect(excessNames("stocks", [IBOV, CDI, ITUB4])).toEqual({
      header: "Contra ITUB4",
      sub: "a maior de 3",
      sort: "Diferença para a maior referência, ITUB4 (p.p.)",
    });
    expect(excessNames("stocks", [IBOV, CDI])).toMatchObject({ header: "Contra o Ibovespa", sub: "a maior de 2" });
    // No empate, a primeira na ordem das fichas.
    expect(topReference([bench("IBXX", 0.2), bench("CDI", 0.2)])?.code).toBe("IBXX");
    expect(excessRangeName(["IBOV"])).toBe("Diferença para o Ibovespa");
    expect(excessRangeName(["IBOV", "CDI"])).toBe("Diferença para a maior referência");
    expect(excessRangeHint(["IBOV"])).toBe("Mínimo 0: acima do Ibovespa ou empatado; máximo 0: abaixo ou empatado.");
    expect(excessRangeHint(["ITUB4"])).toBe("Mínimo 0: acima de ITUB4 ou empatado; máximo 0: abaixo ou empatado.");
    expect(excessRangeHint(["IBOV", "CDI"])).toBe("Mínimo 0: acima de todas ou empatado com a maior; máximo 0: abaixo da maior ou empatado.");
    expect(chipLabel("stocks", "IBOV")).toBe("Ibovespa · padrão");
    expect(chipLabel("funds", "IBOV")).toBe("Ibovespa");
    expect(chipLabel("funds", "IFIX")).toBe("IFIX · padrão");
    expect(chipLabel("stocks", "IBXX")).toBe("IBrX 100");
    expect(backToDefaultLabel("stocks")).toBe("Voltar ao padrão (Ibovespa)");
    expect(backToDefaultLabel("funds")).toBe("Voltar ao padrão (IFIX)");
  });
});

describe("o subtítulo", () => {
  it("diz a janela e o retorno de cada referência", () => {
    const view = (benchmarks: BenchmarkReturn[], window = TWELVE) => returnsSentence({ universe: "stocks", window, benchmarks, rows: [] });
    expect(view([IBOV])).toBe("Retorno em 12 meses, de 10/12/2025 a 10/12/2026; Ibovespa no período: +18,40%.");
    expect(view([IBOV], YTD)).toBe("Retorno no ano, de 30/12/2025 a 10/12/2026; Ibovespa no período: +18,40%.");
    expect(view([CDI], YTD)).toBe("Retorno no ano, de 30/12/2025 a 10/12/2026; CDI no período: +11,02%.");
    expect(view([ITUB4], YTD)).toBe("Retorno no ano, de 30/12/2025 a 10/12/2026; ITUB4 no período: +25,10% (retorno total).");
    expect(view([IBOV, CDI, bench("ITUB4", 0.098)], YTD)).toBe(
      "Retorno no ano, de 30/12/2025 a 10/12/2026; no período, Ibovespa +18,40% (a maior), CDI +11,02% e ITUB4 +9,80%.",
    );
    expect(view([bench("IBOV", 0.181, { value_as_of: "2026-12-09" })])).toBe(
      "Retorno em 12 meses, de 10/12/2025 a 10/12/2026; Ibovespa no período: +18,10% (até 09/12/2026, o último publicado).",
    );
    expect(view([bench("IBOV", null, { value_as_of: null, gap: "history_pending" })])).toBe(
      "Retorno em 12 meses, de 10/12/2025 a 10/12/2026; Ibovespa sem número no período: a leitura do índice ainda não terminou.",
    );
    // Sem a base efetiva, a nominal.
    expect(view([IBOV], { ...YTD, base_session: null })).toContain("de 31/12/2025 a 10/12/2026");
    expect(returnsSentence({ universe: "stocks", window: null, benchmarks: [IBOV], rows: [] })).toBe("");
  });

  it("conta quem ficou acima, abaixo, empatado e sem número, com o arredondamento da célula", () => {
    expect(tallySentence("stocks", rows(0.1, 0.02, -0.03, 0.00004, undefined), ["IBOV"])).toBe(
      "Dos 5 papéis da tabela, 2 ficaram acima, 1 abaixo, 1 empatado e 1 sem número.",
    );
    expect(tallySentence("stocks", rows(-0.1, -0.2, undefined, undefined), ["IBOV"])).toBe("Dos 4 papéis da tabela, 2 ficaram abaixo e 2 sem número.");
    expect(tallySentence("stocks", rows(0.1, -0.2), ["IBOV"])).toBe("Dos 2 papéis da tabela, 1 ficou acima e 1 abaixo.");
    expect(tallySentence("stocks", rows(0.1, -0.2, 0, 0), ["IBOV", "CDI"])).toBe(
      "Dos 4 papéis da tabela, 1 ficou acima de todas, 1 abaixo da maior e 2 empatados com a maior.",
    );
    expect(tallySentence("funds", rows(0.1, 0.2, -0.1), ["IFIX"])).toBe("Dos 3 FIIs da tabela, 2 ficaram acima e 1 abaixo.");
    expect(tallySentence("stocks", rows(0.1), ["IBOV"])).toBe("O papel da tabela ficou acima do Ibovespa.");
    expect(tallySentence("stocks", rows(-0.1), ["ITUB4"])).toBe("O papel da tabela ficou abaixo de ITUB4.");
    expect(tallySentence("stocks", rows(undefined), ["IBOV"])).toBe("O papel da tabela ficou sem número.");
    expect(tallySentence("stocks", rows(0), ["IBOV"])).toBe("O papel da tabela ficou empatado com o Ibovespa.");
    expect(tallySentence("funds", rows(0.1), ["IFIX", "CDI"])).toBe("O FII da tabela ficou acima de todas.");
    expect(tallySentence("stocks", [], ["IBOV"])).toBe("");
  });

  it("junta a medida de sempre e a frase do retorno; igual com o olho fechado (não há R$)", () => {
    const text = screenerSubtitle("2026-12-10", { universe: "stocks", window: TWELVE, benchmarks: [IBOV], rows: rows(0.1, -0.1, undefined) });
    expect(text).toBe(
      "Fechamento de 10/12/2026; liquidez média diária dos últimos 30 pregões; DY pelos proventos que a B3 lista em 12 meses. " +
        "Retorno em 12 meses, de 10/12/2025 a 10/12/2026; Ibovespa no período: +18,40%. Dos 3 papéis da tabela, 1 ficou acima, 1 abaixo e 1 sem número.",
    );
    expect(text).not.toContain("R$");
    // A referência sem número deixa toda linha sem número: sem a contagem.
    expect(returnsSentence({ universe: "stocks", window: TWELVE, benchmarks: [bench("IBOV", null)], rows: rows(undefined, undefined) })).not.toContain("Dos 2");
    expect(screenerSubtitle(null)).toBe("Fechamento do último pregão lido; liquidez média diária dos últimos 30 pregões; DY pelos proventos que a B3 lista em 12 meses.");
  });

  it("a região de status diz o período e a comparação", () => {
    expect(periodStatus(YTD)).toBe("Retorno no ano, de 30/12/2025 a 10/12/2026.");
    expect(referencesStatus([IBOV])).toBe("Comparando com o Ibovespa, +18,40% no período.");
    expect(referencesStatus([IBOV, CDI, bench("ITUB4", 0.098)])).toBe(
      "Comparando com o Ibovespa, o CDI e ITUB4; a coluna Contra usa a maior, o Ibovespa, +18,40%.",
    );
  });
});

describe("quando a comparação não vale", () => {
  const without = { code: "benchmark_without_return", benchmark: "NOVO3", gap: "listed_after_base_date" };
  it("diz por quê e com o que a comparação continua", () => {
    expect(failureNotice(without, "12m", { kind: "references", shown: ["IBOV"] })).toBe(
      "NOVO3 não tem retorno em 12 meses: sem pregão até a data-base, começou a ser negociado depois dela. A comparação continua com o Ibovespa.",
    );
    expect(failureNotice({ code: "benchmark_unavailable", benchmark: "SMLL", gap: "history_pending" }, "ytd", { kind: "references", shown: ["IBOV"] })).toBe(
      "O SMLL está sem número no ano por enquanto: a leitura do índice na B3 ainda não terminou ou falhou. A comparação continua com o Ibovespa.",
    );
    expect(failureNotice({ code: "benchmark_unknown", benchmark: "XPTO3" }, "12m", { kind: "references", shown: ["IBOV", "CDI", "ITUB4"] })).toBe(
      "XPTO3 não está entre os papéis da B3 que o Prumo acompanha. A comparação continua com o Ibovespa, o CDI e ITUB4.",
    );
    expect(failureNotice({ ...without, benchmark: "ITUB4", gap: "no_trade_near_base_date" }, "ytd", { kind: "period", from: "12m" })).toBe(
      "ITUB4 não tem retorno no ano: sem negócio nos 10 pregões até a data-base. O período continua em 12 meses; para ver o ano, tire ITUB4 da comparação.",
    );
    expect(failureNotice(without, "ytd", { kind: "saved", name: "Bancos no ano", fallback: ["IBOV"] })).toBe(
      "O filtro “Bancos no ano” compara com NOVO3, que não tem retorno no ano (sem pregão até a data-base, começou a ser negociado depois dela). A comparação ficou com o Ibovespa; o resto do filtro foi aplicado.",
    );
    expect(failureNotice(without, "12m", { kind: "remembered", fallback: "IBOV" })).toBe(
      "A comparação lembrada (com NOVO3) não vale agora: sem pregão até a data-base, começou a ser negociado depois dela. Voltou ao padrão, o Ibovespa.",
    );
    expect(failureNotice({ code: "benchmark_unknown" }, "12m", { kind: "references", shown: ["IBOV"] })).toBe(
      "Não deu para comparar com essa escolha agora. A comparação continua com o Ibovespa.",
    );
  });
});

describe("o aviso do histórico em leitura", () => {
  it("aparece com 5% ou mais do universo pendente", () => {
    expect(pendingNotice("stocks", 312, 361, false)).toBe(
      "Histórico em leitura: 312 de 361 ações ainda estão sem retorno porque o Prumo está lendo os pregões dos últimos 13 meses. Na primeira leitura, isso leva algumas horas; os números aparecem sozinhos.",
    );
    expect(pendingNotice("funds", 11, 220, false)).toMatch(/^Histórico em leitura: 11 de 220 FIIs ainda estão sem retorno/);
    expect(pendingNotice("stocks", 1, 20, false)).toMatch(/1 de 20 ações ainda está sem retorno/);
    expect(pendingNotice("stocks", 17, 361, false)).toBeNull();
    expect(pendingNotice("stocks", 312, 361, true)).toMatch(/Com uma faixa de retorno, quem está sem número fica fora, a menos que você marque “incluir quem não tem o dado”\.$/);
    expect(pendingCount(rows(undefined).map(() => ({ gaps: { price_return: "history_pending" } })), undefined)).toBe(1);
    expect(pendingCount([], 7)).toBe(7);
  });
});

describe("o filtro guardado", () => {
  it("mostra o período quando ele foi gravado", () => {
    expect(savedOptionLabel("Bancos", { universe: "stocks", period: "ytd" })).toBe("Bancos (ações, no ano)");
    expect(savedOptionLabel("Bancos", { universe: "funds", period: "12m" })).toBe("Bancos (FIIs, 12 meses)");
    expect(savedOptionLabel("Bancos", { universe: "stocks" })).toBe("Bancos (ações)");
  });
});

describe("informa, nunca recomenda", () => {
  it("nenhum texto novo tem palavra de juízo", () => {
    const judging = /\b(melhor(es)?|pior(es)?|superou|bateu|vencedor(es|as?)?|barat[oa]s?|car[oa]s?)\b/i;
    const window = YTD;
    const texts = [
      REFERENCES_HELP,
      LIMIT_NOTICE,
      NOT_A_REFERENCE,
      ...["price_return", "total_return", "excess_return"].flatMap((key) => [INDICATOR[key as "price_return"].label, INDICATOR[key as "price_return"].long]),
      returnsSentence({ universe: "stocks", window, benchmarks: [IBOV, CDI, ITUB4], rows: rows(0.1, -0.1, 0, undefined) }),
      returnsSentence({ universe: "funds", window, benchmarks: [bench("IFIX", null)], rows: rows(undefined) }),
      tallySentence("stocks", rows(0.1), ["IBOV"]),
      pendingNotice("stocks", 300, 361, true) ?? "",
      failureNotice(without(), "ytd", { kind: "saved", name: "x", fallback: ["IBOV"] }),
      failureNotice(without(), "ytd", { kind: "period", from: "12m" }),
      referencesStatus([IBOV, CDI]),
      excessRangeHint(["IBOV", "CDI"]),
      ...["valorizacao", "retorno-total", "contra-referencia", "data-base", "smll", "idiv", "ibrx100", "benchmark"].flatMap((id) => {
        const entry = GLOSSARY.find((one) => one.id === id);
        return entry ? [entry.what, entry.how] : [`falta ${id}`];
      }),
    ];
    for (const text of texts) {
      expect(text, text).not.toMatch(judging);
      expect(text, text).not.toMatch(BANNED);
    }
  });
});

function without() {
  return { code: "benchmark_without_return", benchmark: "NOVO3", gap: "listed_after_base_date" };
}
