import { describe, expect, it } from "vitest";
import type { DayReference } from "../api/panelTypes";
import type { Asset } from "../api/types";
import { ASSET_CLASSES } from "./assetClasses";
import {
  classDays,
  compare,
  dayMovers,
  dayTotal,
  directionWord,
  expectedMovers,
  hasChange,
  monthName,
  newestDay,
  patrimonyChange,
  previousMonthStart,
  quoteDay,
  rankedMovers,
  shownDay,
  signDirection,
  staleNames,
  topMovers,
  unmeasuredNames,
} from "./panel";

const asset = (over: Partial<Asset>): Asset =>
  ({
    id: "a",
    asset_class: "br_stocks",
    symbol: "AAA3",
    display_name: "Aaa",
    quantity: 10,
    unit_price: 11,
    price_source: "quote",
    quote_updated_at: "2026-11-25T17:30:00Z",
    listed_on_b3: true,
    treasury: false,
    ...over,
  }) as Asset;

describe("sentido", () => {
  it("compara com tolerância e escreve a palavra", () => {
    expect(compare(10, 9)).toBe("above");
    expect(compare(9, 10)).toBe("below");
    expect(compare(10.001, 10)).toBe("equal");
    expect(directionWord("above")).toBe("acima");
    expect(directionWord("below")).toBe("abaixo");
    expect(directionWord("equal")).toBe("igual");
    expect(signDirection(-3)).toBe("below");
    expect(signDirection(0)).toBe("equal");
  });
});

describe("patrimônio no mês", () => {
  it("é a diferença e o percentual sobre o fim do mês anterior", () => {
    expect(patrimonyChange(1100, 1000)).toEqual({ delta: 100, percent: 10 });
    expect(patrimonyChange(900, 1000)).toEqual({ delta: -100, percent: -10 });
  });

  it("sem base (ou base zero) não há comparação", () => {
    expect(patrimonyChange(1000, null)).toBeNull();
    expect(patrimonyChange(1000, 0)).toBeNull();
  });
});

describe("meses", () => {
  it("dá o nome do mês e o anterior, virando o ano", () => {
    expect(monthName("2026-11-01")).toBe("novembro");
    expect(monthName("2026-03-01")).toBe("março");
    expect(previousMonthStart("2026-11-01")).toBe("2026-10-01");
    expect(previousMonthStart("2027-01-01")).toBe("2026-12-01");
  });
});

const ref = (over: Partial<DayReference> & { asset_id: string }): DayReference => ({
  previous_close: 10,
  date: "2026-11-24",
  previous_quantity: 10,
  bought: 0,
  sold: 0,
  ...over,
});

describe("o dia dos ativos", () => {
  const refs = [
    ref({ asset_id: "up", previous_close: 10, previous_quantity: 10 }),
    ref({ asset_id: "down", previous_close: 20, previous_quantity: 5 }),
    ref({ asset_id: "flat", previous_close: 5, previous_quantity: 4 }),
    ref({ asset_id: "manual", previous_close: 5 }),
    ref({ asset_id: "empty", previous_close: 5, previous_quantity: 0 }),
  ];
  const assets = [
    asset({ id: "up", symbol: "UP3", quantity: 10, unit_price: 11 }),
    asset({ id: "down", symbol: "DN3", asset_class: "br_reits", quantity: 5, unit_price: 19 }),
    asset({ id: "flat", symbol: "FL3", quantity: 4, unit_price: 5.001 }),
    asset({ id: "manual", price_source: "manual", unit_price: 6 }),
    asset({ id: "empty", quantity: 0, unit_price: 6 }),
    asset({ id: "norefs", unit_price: 6 }),
  ];

  it("mede só ativo com cotação, referência e posição (no fechamento ou comprada depois)", () => {
    const movers = dayMovers(assets, refs);
    expect(movers.map((m) => m.id)).toEqual(["up", "down", "flat"]);
    const up = movers[0];
    expect(up?.changePercent).toBeCloseTo(10);
    expect(up?.delta).toBeCloseTo(10);
    expect(up?.base).toBe(100);
    expect(up?.since).toBe("2026-11-24");
    expect(movers[1]?.changePercent).toBeCloseTo(-5);
    expect(movers[1]?.delta).toBeCloseTo(-5);
  });

  it("a compra do dia ganha a partir do preço pago, com as taxas, não do fechamento", () => {
    // Tinha 10 a 10,00; comprou 5 hoje a 10,80 (+ R$ 1 de taxa); agora 11,00.
    const [m] = dayMovers(
      [asset({ id: "x", quantity: 15, unit_price: 11 })],
      [ref({ asset_id: "x", previous_quantity: 10, bought: 55 })],
    );
    // 10 × 1,00 + 5 × 0,20 − 1 = 10.
    expect(m?.delta).toBeCloseTo(10);
    expect(m?.base).toBe(155);
    // A variação do preço continua a do ativo.
    expect(m?.changePercent).toBeCloseTo(10);
  });

  it("a venda do dia realiza até o preço de venda", () => {
    // Tinha 10 a 10,00; vendeu tudo hoje por R$ 104 líquidos; agora 11,00.
    const [m] = dayMovers([asset({ id: "x", quantity: 0, unit_price: 11 })], [ref({ asset_id: "x", sold: 104 })]);
    expect(m?.delta).toBeCloseTo(4);
    // Fora da carteira agora: não vai para as listas de altas e baixas.
    expect(m?.changePercent).toBeNull();
    expect(topMovers(m ? [m] : [], 5)).toEqual({ gainers: [], losers: [] });
  });

  it("ativo comprado pela primeira vez hoje entra só pelo negócio", () => {
    const [m] = dayMovers(
      [asset({ id: "x", quantity: 2, unit_price: 11 })],
      [ref({ asset_id: "x", previous_close: null, previous_quantity: 0, bought: 21 })],
    );
    expect(m?.delta).toBeCloseTo(1);
    expect(m?.base).toBe(21);
    expect(m?.changePercent).toBeNull();
    // Sem fechamento, cotas que já havia (saldo inicial de hoje) valem o preço de agora: zero.
    const [opening] = dayMovers(
      [asset({ id: "y", quantity: 7, unit_price: 11 })],
      [ref({ asset_id: "y", previous_close: null, previous_quantity: 5, bought: 21 })],
    );
    expect(opening?.delta).toBeCloseTo(1);
    expect(opening?.base).toBe(76);
  });

  it("soma o dia da carteira e mede contra o fechamento mais recente", () => {
    expect(dayTotal([])).toBeNull();
    const movers = dayMovers(
      [asset({ id: "a", quantity: 10, unit_price: 11 }), asset({ id: "b", quantity: 5, unit_price: 19 })],
      [ref({ asset_id: "a" }), ref({ asset_id: "b", previous_close: 20, previous_quantity: 5, date: "2026-11-23" })],
    );
    const total = dayTotal(movers);
    expect(total?.delta).toBeCloseTo(5);
    expect(total?.percent).toBeCloseTo((5 / 200) * 100);
    expect(total?.count).toBe(2);
    expect(total?.since).toBe("2026-11-24");
  });

  it("ordena altas e baixas e deixa de fora o que a tela mostra como 0,0%", () => {
    const movers = dayMovers(assets, refs);
    const { gainers, losers } = topMovers(movers, 5);
    expect(gainers.map((m) => m.label)).toEqual(["UP3"]);
    expect(losers.map((m) => m.label)).toEqual(["DN3"]);
    expect(topMovers(movers, 0)).toEqual({ gainers: [], losers: [] });
  });

  it("soma o dia por classe sobre a posição do fechamento anterior", () => {
    const days = classDays(dayMovers(assets, refs), ASSET_CLASSES);
    expect(days.map((d) => d.assetClass)).toEqual(["br_stocks", "br_reits"]);
    // Ações: +10,00 (UP) +0,004 (FL) sobre 100 + 20.
    expect(days[0]?.delta).toBeCloseTo(10.004);
    expect(days[0]?.percent).toBeCloseTo((10.004 / 120) * 100);
    expect(days[1]?.percent).toBeCloseTo(-5);
    expect(days[1]?.count).toBe(1);
  });
});

describe("quem não tem com o que comparar", () => {
  it("com alguém medido há o que listar; com zero medido, também: zero é uma variação", () => {
    expect(hasChange([])).toBe(false);
    expect(hasChange([{ changePercent: null }])).toBe(false);
    expect(hasChange([{ changePercent: null }, { changePercent: 0 }])).toBe(true);
  });

  it("nomeia o ativo com cotas e cotação sem fechamento anterior, e só ele", () => {
    const assets = [
      asset({ id: "a", symbol: "AAA3" }),
      asset({ id: "b", symbol: "BBB3" }),
      asset({ id: "c", symbol: "CCC3" }),
      // Sem cotas, com preço manual e sem negócio no dia: nenhum deles espera um fechamento.
      asset({ id: "d", symbol: "DDD3", quantity: 0 }),
      asset({ id: "e", symbol: "EEE3", price_source: "manual" }),
      asset({ id: "f", symbol: "FFF3", quote_updated_at: "2026-11-24T17:30:00Z" }),
    ];
    const reference = (asset_id: string, previous_close: number | null): DayReference => ({ asset_id, date: "2026-11-24", previous_close, previous_quantity: previous_close === null ? 0 : 10, bought: previous_close === null ? 100 : 0, sold: 0 });
    // AAA3 mediu; BBB3 foi comprado hoje; CCC3 o servidor não mede.
    const movers = dayMovers(assets, [reference("a", 10), reference("b", null)]);
    expect(unmeasuredNames(assets, movers)).toEqual(["BBB3", "CCC3"]);
    expect(staleNames(movers)).toEqual(["FFF3"]);
  });
});

describe("o dia que a tela mostra", () => {
  const MONDAY = "2026-12-21";
  const FRIDAY = "2026-12-18";
  const at = (day: string) => `${day}T17:30:00Z`;
  const paper = (symbol: string, day: string, over: Partial<Asset> = {}) => asset({ id: symbol, symbol, display_name: symbol, quote_updated_at: at(day), ...over });
  const coin = (day: string) => paper("BTC", day, { asset_class: "crypto", listed_on_b3: false });
  const treasury = (day: string) =>
    paper("TD-SELIC-20290301", day, { display_name: "Tesouro Selic 2029", asset_class: "fixed_income", listed_on_b3: false, treasury: true });
  const closes = (dates: Record<string, string>) => Object.entries(dates).map(([asset_id, date]) => ref({ asset_id, date }));

  it("o dia da cotação é o de Brasília; sem cotação, não há dia", () => {
    expect(quoteDay(asset({ quote_updated_at: "2026-12-21T23:00:00Z" }))).toBe(MONDAY);
    expect(quoteDay(asset({ quote_updated_at: "2026-12-22T02:00:00Z" }))).toBe(MONDAY);
    expect(quoteDay(asset({ price_source: "manual" }))).toBeNull();
    expect(quoteDay(asset({ unit_price: null }))).toBeNull();
    expect(quoteDay(asset({ quote_updated_at: null }))).toBeNull();
    expect(newestDay([null, FRIDAY, MONDAY, null])).toBe(MONDAY);
    expect(newestDay([])).toBeNull();
  });

  it("é o mais novo entre os papéis da B3: cripto e papel dos EUA não decidem", () => {
    const us = paper("ACME", MONDAY, { asset_class: "intl_stocks", listed_on_b3: false });
    expect(shownDay([paper("AAA3", FRIDAY), paper("BBB3", FRIDAY), coin("2026-12-20"), us])).toEqual({ day: FRIDAY, ownHours: false });
    expect(shownDay([paper("AAA3", MONDAY), paper("BBB3", FRIDAY)])).toEqual({ day: MONDAY, ownHours: false });
  });

  it("sem nenhum papel da B3 com cotação, é o da cotação mais nova, e a tela sabe que não é um pregão", () => {
    const manual = paper("AAA3", MONDAY, { price_source: "manual" });
    expect(shownDay([manual, coin("2026-12-20"), treasury(FRIDAY)])).toEqual({ day: "2026-12-20", ownHours: true });
    expect(shownDay([manual])).toBeNull();
    expect(shownDay([])).toBeNull();
  });

  it("na segunda depois do Natal, o fechamento escrito é o do pregão de quarta, e não o domingo da cripto", () => {
    const stock = paper("AAA3", "2026-12-28");
    const btc = coin("2026-12-28");
    const references = closes({ AAA3: "2026-12-23", BTC: "2026-12-27" });
    expect(dayTotal(dayMovers([stock, btc], references))).toMatchObject({ count: 2, since: "2026-12-23" });
    // Sem papel da B3, vale o de quem tem preço do dia; sem nenhum dele medido, o que houver.
    expect(dayTotal(dayMovers([btc], references))).toMatchObject({ count: 1, since: "2026-12-27" });
    expect(dayTotal(dayMovers([paper("AAA3", "2026-12-23"), btc], closes({ BTC: "2026-12-27" })))).toMatchObject({ count: 1, since: "2026-12-27" });
  });

  it("o papel da lista, sem nenhuma cota, não decide o dia de quem só tem cripto", () => {
    const wish = paper("AAA3", FRIDAY, { quantity: 0 });
    expect(shownDay([wish, coin("2026-12-20")])).toEqual({ day: "2026-12-20", ownHours: true });
    // Nem o de quem tem papel da B3: a cotação nova é a do que ela ainda não comprou.
    expect(shownDay([paper("BBB3", FRIDAY), paper("AAA3", MONDAY, { quantity: 0 })])).toEqual({ day: FRIDAY, ownHours: false });
    // Sem nenhuma cota de nada, o dia é o que houver.
    expect(shownDay([wish])).toEqual({ day: FRIDAY, ownHours: false });
  });

  it("segunda às 10h05, com todas as cotações de sexta: o dia é sexta, contra quinta", () => {
    const assets = [paper("AAA3", FRIDAY), paper("BBB3", FRIDAY)];
    const movers = dayMovers(assets, closes({ AAA3: "2026-12-17", BBB3: "2026-12-17" }));
    expect(dayTotal(movers)).toMatchObject({ count: 2, since: "2026-12-17" });
    expect(staleNames(movers)).toEqual([]);
  });

  it("segunda às 11h, com um papel ainda em sexta: ele não soma, pesa na base e fica pelo nome", () => {
    const assets = [paper("AAA3", MONDAY), paper("BBB3", FRIDAY), paper("CCC3", FRIDAY, { quantity: 0 })];
    const movers = dayMovers(assets, closes({ AAA3: FRIDAY, BBB3: "2026-12-17" }));
    expect(movers.map((m) => [m.label, m.timing, m.changePercent === null, m.delta])).toEqual([
      ["AAA3", "day", false, 10],
      ["BBB3", "stale", true, 0],
    ]);
    const total = dayTotal(movers);
    expect(total).toMatchObject({ delta: 10, count: 1, since: FRIDAY });
    // R$ 10,00 sobre os R$ 100,00 do fechamento de um e os R$ 110,00 do outro, que está parado.
    expect(total?.percent).toBeCloseTo((10 / 210) * 100);
    expect(topMovers(movers, 5).gainers.map((m) => m.label)).toEqual(["AAA3"]);
    // O que a pessoa não tem mais não é citado.
    expect(staleNames(movers)).toEqual(["BBB3"]);
  });

  it("a classe em que ninguém negociou no dia fica de fora", () => {
    const fund = paper("FND11", FRIDAY, { asset_class: "br_reits" });
    const movers = dayMovers([paper("AAA3", MONDAY), fund], closes({ AAA3: FRIDAY, FND11: "2026-12-17" }));
    expect(classDays(movers, ASSET_CLASSES).map((day) => day.assetClass)).toEqual(["br_stocks"]);
  });

  it("o papel dos EUA ainda no preço de sexta também não é de hoje", () => {
    const us = paper("ACME", FRIDAY, { asset_class: "intl_stocks", listed_on_b3: false });
    const movers = dayMovers([paper("AAA3", MONDAY), us], closes({ AAA3: FRIDAY, ACME: "2026-12-17" }));
    expect(movers.find((m) => m.id === "ACME")?.timing).toBe("stale");
    expect(staleNames(movers)).toEqual(["ACME"]);
  });

  it("no sábado, a cripto soma com a variação dela, fora da comparação, e o fechamento escrito é o do pregão de sexta", () => {
    const assets = [paper("AAA3", FRIDAY), coin("2026-12-19")];
    const movers = dayMovers(assets, closes({ AAA3: "2026-12-17", BTC: FRIDAY }));
    expect(movers.map((m) => [m.timing, m.calendar, m.day])).toEqual([
      ["day", null, FRIDAY],
      ["after", "crypto", "2026-12-19"],
    ]);
    expect(dayTotal(movers)).toMatchObject({ delta: 20, count: 2, since: "2026-12-17" });
    expect(rankedMovers(movers).map((m) => m.label)).toEqual(["AAA3"]);
    expect(staleNames(movers)).toEqual([]);
  });

  it("o título do Tesouro, que sai um dia depois, conta uma vez, no dia em que chega", () => {
    const assets = [paper("AAA3", MONDAY), treasury(FRIDAY)];
    const movers = dayMovers(assets, closes({ AAA3: FRIDAY, "TD-SELIC-20290301": "2026-12-17" }));
    expect(movers.map((m) => [m.timing, m.calendar])).toEqual([
      ["day", null],
      ["late", "treasury"],
    ]);
    expect(dayTotal(movers)).toMatchObject({ delta: 20, since: FRIDAY });
    expect(rankedMovers(movers).map((m) => m.label)).toEqual(["AAA3"]);
    expect(staleNames(movers)).toEqual([]);
  });

  it("o título com o preço do dia mostrado já saído se compara com os outros", () => {
    const assets = [paper("AAA3", FRIDAY), treasury(FRIDAY)];
    const movers = dayMovers(assets, closes({ AAA3: "2026-12-17", "TD-SELIC-20290301": "2026-12-17" }));
    expect(rankedMovers(movers).map((m) => m.label)).toEqual(["AAA3", "Tesouro Selic 2029"]);
  });

  it("o título de preço tão velho que o servidor não o mede conta como parado, e só depois da resposta", () => {
    const assets = [paper("AAA3", FRIDAY), treasury("2026-12-04")];
    const answered = dayMovers(assets, closes({ AAA3: "2026-12-17" }));
    expect(staleNames(answered)).toEqual(["Tesouro Selic 2029"]);
    // Nenhum real, e os R$ 110,00 dele na base.
    const total = dayTotal(answered);
    expect(total).toMatchObject({ delta: 10, count: 1 });
    expect(total?.percent).toBeCloseTo((10 / 210) * 100);
    // A resposta a caminho ainda não diz nada dele.
    expect(staleNames(dayMovers(assets, closes({ AAA3: "2026-12-17" }), false))).toEqual([]);
  });

  it("cada ativo com cotas e cotação está num lugar só: nas listas, embaixo delas com número ou sem preço", () => {
    const us = paper("ACME", "2026-12-17", { asset_class: "intl_stocks", listed_on_b3: false });
    const assets = [paper("AAA3", FRIDAY), paper("BBB3", "2026-12-16"), coin("2026-12-19"), us, treasury("2026-12-17")];
    const movers = dayMovers(assets, closes({ AAA3: "2026-12-17", BTC: FRIDAY, "TD-SELIC-20290301": "2026-12-16" }));
    expect(movers.map((m) => [m.label, m.timing])).toEqual([
      ["AAA3", "day"],
      ["BBB3", "stale"],
      ["BTC", "after"],
      ["ACME", "stale"],
      ["Tesouro Selic 2029", "late"],
    ]);
  });

  it("antes de o fechamento chegar, as cotações já dizem quem vai contar, sem número nenhum", () => {
    const movers = expectedMovers([paper("AAA3", FRIDAY), coin("2026-12-19"), paper("BBB3", "2026-12-16")]);
    expect(movers.map((m) => [m.label, m.timing, m.delta])).toEqual([
      ["AAA3", "day", 0],
      ["BTC", "after", 0],
      ["BBB3", "stale", 0],
    ]);
  });

  it("só cripto: o dia dela, medido contra o fechamento dela", () => {
    const movers = dayMovers([coin("2026-12-19")], closes({ BTC: FRIDAY }));
    expect(dayTotal(movers)).toMatchObject({ delta: 10, count: 1, since: FRIDAY });
  });

  it("a referência que não é de antes da cotação não mede nada: é a de um preço que a tela ainda não tem", () => {
    expect(dayMovers([paper("AAA3", FRIDAY)], closes({ AAA3: FRIDAY }))).toEqual([]);
  });

  it("todos parados ou sem referência: não há resultado", () => {
    const movers = dayMovers([paper("AAA3", MONDAY), paper("BBB3", FRIDAY)], []);
    expect(movers.map((m) => m.timing)).toEqual(["stale"]);
    expect(dayTotal(movers)).toBeNull();
  });
});
