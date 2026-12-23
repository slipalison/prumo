import { describe, expect, it } from "vitest";
import type { MovementRow, SessionState } from "../../api/movementTypes";
import { CRASH, LAST_SESSION } from "../../test/movementFake";
import { MOVEMENT_SCENARIOS } from "../../test/movementHandlers";
import { marketMovements, portfolioMovement } from "../../test/movementMarket";
import { filterCounts, filterRows, NO_FILTERS, periodStart, readAddress, writeAddress, type MovementFilters } from "./movementFilter";
import {
  dayDetail,
  dayTitle,
  directionCounts,
  inGroup,
  leftOutText,
  listTitle,
  marketAnswer,
  mineEmptyText,
  ownedEmpty,
  ownedLinkText,
  ownedMarketText,
  ownedTitle,
  pageMomentText,
  periodRangeText,
  readingCounts,
  sectorParts,
  sectorsTitle,
  sessionReadout,
  sessionsTitle,
  strongText,
  uncoveredReasons,
  uncoveredText,
  unusualCount,
  volumeBand,
} from "./pageStory";
import { READINGS } from "./movementText";

const TODAY = "2026-12-23";
const idle = (over: Partial<SessionState> = {}): SessionState => ({ state: "idle", today: TODAY, closure: null, last_session: LAST_SESSION, computing: null, ...over });
const options = { last: LAST_SESSION, owned: ["FORT3", "ALFA4"], covered: 9, uncovered: [] };
const calm = marketMovements(idle(), LAST_SESSION, options);
const crash = marketMovements(idle({ today: "2026-10-27", last_session: CRASH }), CRASH, { ...options, last: CRASH });
const total = (rows: readonly MovementRow[]) => Object.values(readingCounts(rows)).reduce((sum, count) => sum + count, 0);

describe("a resposta do cabeçalho", () => {
  it("num pregão calmo, os papéis; no dia extremo, o mercado primeiro", () => {
    expect(marketAnswer(calm, "all", TODAY)).toMatch(/^\d+ de \d+ papéis se mexeram fora do comum na terça, 22\/12: \d+ em euforia e \d+ em pânico\.$/);
    const extreme = marketAnswer(crash, "all", "2026-10-27");
    expect(extreme).toMatch(/^O mercado inteiro caiu .*metade das ações caiu .* ou mais, e metade dos FIIs, .* ou mais\. /);
    expect(extreme).toContain("de um jeito diferente do mercado");
    expect(marketAnswer(crash, "stocks", "2026-10-27")).toMatch(/^O mercado de ações caiu/);
  });

  it("um só, nenhum, e nenhum nos extremos", () => {
    const only = (rows: MovementRow[]) => ({ ...calm, rows });
    const common = calm.rows.filter((row) => row.reading === "common").slice(0, 4);
    const fragile = calm.rows.filter((row) => row.reading === "fragile").slice(0, 1);
    expect(marketAnswer(only([...common, ...fragile]), "all", TODAY)).toBe("1 de 5 papéis se mexeu fora do comum na terça, 22/12: nenhum em euforia nem em pânico.");
    expect(marketAnswer(only(common), "all", TODAY)).toBe("Nenhum de 4 papéis se mexeu fora do comum na terça, 22/12.");
  });
});

describe("as contas fecham", () => {
  it("as leituras somam a lista inteira, e Fora desta lista mais a lista também", () => {
    for (const group of ["all", "stocks", "funds"] as const) {
      const rows = calm.rows.filter((row) => inGroup(group, row.group));
      expect(total(rows)).toBe(rows.length);
      const left = [...(leftOutText(rows, "day") ?? "").matchAll(/\d[\d.]*/g)].reduce((sum, [text]) => sum + Number(text.replace(".", "")), 0);
      expect(left + unusualCount(rows)).toBe(rows.length);
    }
  });

  it("as fichas de Todos somam Todos, com filtro ou sem", () => {
    for (const over of [{}, { side: "up" as const }, { mine: true }, { sectors: ["Financeiro"] }]) {
      const filters: MovementFilters = { ...NO_FILTERS, everyone: true, ...over };
      const counts = filterCounts(calm.rows, filters, "day");
      const chips = READINGS.reduce((sum, reading) => sum + counts.readings[reading], 0);
      expect(chips).toBe(filterRows(calm.rows, filters, "day").length);
      expect(counts.everyone).toBe(chips);
    }
  });

  it("quem subiu, caiu e ficou igual soma quem tem leitura", () => {
    const stocks = calm.rows.filter((row) => row.group === "stocks");
    const { up, down, flat } = directionCounts(stocks);
    const readable = stocks.filter((row) => row.reading !== "no_reading" && row.reading !== "no_trade").length;
    expect(up + down + flat).toBe(readable);
  });

  it("nenhuma linha de euforia caiu, nem de pânico subiu", () => {
    for (const row of [...calm.rows, ...crash.rows]) {
      if (row.reading === "euphoria") expect(row.change_percent).toBeGreaterThan(0);
      if (row.reading === "panic") expect(row.change_percent).toBeLessThan(0);
    }
  });
});

describe("os outros títulos", () => {
  it("os 60 pregões contra o pregão comum, e um pregão por extenso", () => {
    expect(sessionsTitle(calm.sessions, "all", LAST_SESSION)).toMatch(/^\d+ fora do comum; num pregão comum são \d+$/);
    expect(sessionsTitle(calm.sessions, "all", "2020-01-02")).toMatch(/^Num pregão comum, \d+ fora do comum$/);
    const last = calm.sessions.at(-1);
    expect(last && sessionReadout(last, "all", TODAY)).toMatch(/^ter\., 22\/12 · \d+ fora do comum: \d+ altas? e \d+ quedas?; /);
  });

  it("o setor que mais andou; sem número em nenhum, diz", () => {
    const sector = (name: string, change: number | null, group: "stocks" | "funds" = "stocks") => ({ group, name, papers: 8, change_percent: change, volume_ratio: null, strong_up: 0, strong_down: 0, unusual: 0 });
    expect(sectorsTitle([sector("Saúde", 0.4), sector("Financeiro", -2.31)])).toBe("Financeiro foi o setor que mais caiu: −2,31%");
    expect(sectorsTitle([sector("Papel", 0.9, "funds")])).toBe("Papel foi o tipo de FII que mais subiu: +0,90%");
    expect(sectorsTitle([sector("Outros", null)])).toBe("Nenhum setor com papéis bastantes para comparar");
  });

  it("as medidas do setor em texto: a parte das fortes só com o lado que tem", () => {
    const base = { group: "stocks" as const, name: "Saúde", papers: 8, change_percent: 0.4, volume_ratio: 1.1, unusual: 2, strong_up: 0, strong_down: 0 };
    expect(sectorParts(base)).toEqual(["volume 1,1 vez", "2 fora do comum"]);
    expect(sectorParts({ ...base, strong_up: 2 })).toEqual(["volume 1,1 vez", "2 fora do comum", "2 altas fortes"]);
    expect(sectorParts({ ...base, strong_down: 1 })).toEqual(["volume 1,1 vez", "2 fora do comum", "1 queda forte"]);
    expect(sectorParts({ ...base, volume_ratio: null, unusual: 0 })).toEqual(["nenhum fora do comum"]);
  });

  it("os movimentos fortes com volume, em % do grupo", () => {
    const [stocks] = calm.groups;
    expect(stocks && strongText({ ...stocks, strong_up: 4, strong_down: 1, strong_base: 100 })).toBe("alta forte com volume 4%, queda 1%");
  });

  it("o título do dia: quem não mudou de preço, com um, vários e nenhum", () => {
    expect(dayTitle("stocks", { up: 168, down: 129, flat: 13 })).toBe("Ações: 168 subiram, 129 caíram e 13 não mudaram");
    expect(dayTitle("stocks", { up: 1, down: 1, flat: 1 })).toBe("Ações: 1 subiu, 1 caiu e 1 não mudou");
    expect(dayTitle("funds", { up: 168, down: 129, flat: 0 })).toBe("FIIs: 168 subiram e 129 caíram");
  });

  it("o detalhe do dia: o volume é o do papel do meio, e o texto diz de quem é", () => {
    const [stocks] = calm.groups;
    if (!stocks) throw new Error("O pregão calmo ficou sem o grupo das ações");
    const detail = (market: number | null, volume: number | null) => dayDetail({ ...stocks, market_change_percent: market, volume_ratio: volume }).replaceAll("\u00a0", " ");
    expect(detail(-0.97, 0.6)).toBe("Metade caiu 0,97% ou mais · volume do papel do meio: 0,6 vez o normal dele");
    expect(detail(0.41, 2.6)).toBe("Metade subiu 0,41% ou mais · volume do papel do meio: 2,6 vezes o normal dele");
    expect(detail(0, 1.1)).toBe("O papel do meio da fila ficou no mesmo lugar · volume do papel do meio: 1,1 vez o normal dele");
    expect(detail(-0.97, null)).toBe("Metade caiu 0,97% ou mais");
  });

  it("no banco falso, setor com 5 papéis e um sem volume normal tem variação e não tem volume", () => {
    const scenario = MOVEMENT_SCENARIOS["setor-sem-volume"];
    const { sectors } = marketMovements(scenario.session_state, LAST_SESSION, { ...options, sectorWithoutVolume: true });
    const blank = sectors.filter((sector) => sector.change_percent !== null && sector.volume_ratio === null);
    expect(blank.map((sector) => sector.name)).toEqual(["Comunicações"]);
    expect(calm.sectors.filter((sector) => sector.change_percent !== null && sector.volume_ratio === null)).toEqual([]);
  });

  it("a lista: grupo, meus, período e nenhum", () => {
    const base = { count: 45, filter: "all" as const, everyone: false, mine: false, period: "day" as const };
    expect(listTitle(base)).toBe("45 papéis fora do comum");
    expect(listTitle({ ...base, count: 1 })).toBe("1 papel fora do comum");
    expect(listTitle({ ...base, everyone: true, count: 617 })).toBe("617 papéis");
    expect(listTitle({ ...base, mine: true, count: 3, period: "5" })).toBe("3 dos seus papéis fora do comum em 5 pregões");
    expect(listTitle({ ...base, filter: "stocks", count: 0 })).toBe("Nenhuma ação fora do comum");
    expect(listTitle({ ...base, filter: "stocks", mine: true, count: 0 })).toBe("Nenhuma das suas ações fora do comum");
  });

  it("a partida do período é a da maioria, e sem nenhuma o texto diz só até quando", () => {
    const from = (start: string | null) => ({ periods: { "5": { from: start } } }) as MovementRow;
    const rows = [from("2026-12-11"), from(null), from("2026-12-15"), from("2026-12-15")];
    expect(periodStart(rows, "5")).toBe("2026-12-15");
    expect(periodStart(rows, "20")).toBeNull();
    expect(periodStart(rows, "day")).toBeNull();
    expect(periodStart([from(null)], "5")).toBeNull();
    expect(periodRangeText("2026-12-15", LAST_SESSION)).toMatch(/^De 15\/12 a 22\/12\/2026\. No período não há/);
    expect(periodRangeText(null, LAST_SESSION)).toMatch(/^Até 22\/12\/2026\. No período não há/);
    expect(calm.rows.find((row) => row.symbol === "FORT3")?.periods["5"]?.from).toBe("2026-12-15");
  });

  it("as faixas de volume pelos cortes", () => {
    expect([3, 2.99, 1.5, 1.49, 0.75, 0.74, null].map(volumeBand)).toEqual(["far_above", "above", "above", "normal", "normal", "below", null]);
  });

  it("o pregão que falta: o de hoje em andamento, o de hoje fechado e o de ontem atrasado", () => {
    expect(pageMomentText(idle())).toBeNull();
    expect(pageMomentText(idle({ state: "open" }))).toMatch(/está em andamento/);
    expect(pageMomentText(idle({ state: "awaiting_file" }))).toMatch(/^O pregão de hoje fechou/);
    expect(pageMomentText(idle({ state: "awaiting_file", last_session: "2026-12-21" }))).toMatch(/ainda não saiu/);
  });
});

describe("os ativos da pessoa", () => {
  const mine = (name: keyof typeof MOVEMENT_SCENARIOS) => {
    const scenario = { ...MOVEMENT_SCENARIOS.calmo, ...MOVEMENT_SCENARIOS[name] };
    return portfolioMovement(scenario.session_state, { last: scenario.session_state.last_session ?? LAST_SESSION, quiet: scenario.quiet, owned: scenario.owned ?? [], covered: scenario.covered ?? 9, uncovered: scenario.uncovered ?? [] });
  };

  it("com linhas, sem nenhum, sem tipo coberto e calculando", () => {
    expect(ownedTitle(mine("meus-oito"))).toBe("Fora do comum em 22/12");
    expect(ownedEmpty(mine("meus-oito"))).toBeNull();
    expect(ownedEmpty(mine("meus-nenhum"))).toBe("Nenhum dos seus 9 ativos com leitura se mexeu fora do comum.");
    expect(ownedEmpty(mine("sem-carteira"))).toBe("Seus ativos são de tipos que ficam fora desta leitura.");
    expect(ownedEmpty(mine("primeiro-uso"))).toBe("Calculando a primeira leitura.");
    expect(mineEmptyText(1, LAST_SESSION, TODAY)).toBe("O seu único ativo com leitura não se mexeu fora do comum em 22/12.");
    expect([ownedLinkText(3), ownedLinkText(8)]).toEqual(["Ver em Movimentos", "Ver os 8 em Movimentos"]);
  });

  it("no dia do mercado inteiro, quantos foram junto", () => {
    const data = { ...mine("meus-oito"), covered: 9, with_market: 5, market: [{ group: "stocks" as const, change_percent: -6.1, times_usual: 5 }] };
    expect(ownedMarketText(data)).toBe("O mercado inteiro caiu: 5 dos seus 9 ativos foram junto.");
    expect(ownedMarketText(mine("meus-oito"))).toBeNull();
  });

  it("os de fora, contados e com o motivo", () => {
    const uncovered = [{ coverage: "etf" as const, count: 3 }, { coverage: "crypto" as const, count: 1 }];
    expect(uncoveredText(uncovered)).toBe("Os outros 4 são de tipos que ficam fora desta leitura");
    expect(uncoveredText([])).toBeNull();
    expect(uncoveredReasons(uncovered)[0]).toMatch(/^3 ETFs\. /);
  });
});

describe("o recorte no endereço", () => {
  it("vai e volta, com setor que tem vírgula no nome e o que não é desta tela no lugar", () => {
    const start = new URLSearchParams("movimento=calmo&pregao=2026-12-01&periodo=5&ver=todos&meus=1&lado=quedas&leitura=panic,fragile&grupo=acoes");
    start.append("setor", "Petróleo, Gás e Biocombustíveis");
    start.append("setor", "Saúde");
    const address = readAddress(start);
    expect(address).toMatchObject({ session: "2026-12-01", period: "5", group: "stocks" });
    expect(address.filters).toMatchObject({ everyone: true, mine: true, side: "down", readings: ["panic", "fragile"], sectors: ["Petróleo, Gás e Biocombustíveis", "Saúde"] });
    const back = writeAddress(start, address);
    expect(readAddress(back)).toEqual(address);
    expect(back.get("movimento")).toBe("calmo");
  });

  it("o que o endereço inventa não vale, e o recorte de sempre não vai escrito", () => {
    const address = readAddress(new URLSearchParams("pregao=ontem&periodo=7&lado=x&leitura=euphoria,nada&grupo=z"));
    expect(address).toMatchObject({ session: null, period: "day", group: null });
    expect(address.filters.readings).toEqual(["euphoria"]);
    expect(writeAddress(new URLSearchParams(), readAddress(new URLSearchParams())).toString()).toBe("");
  });
});

describe("os filtros", () => {
  const rows = calm.rows;
  it("a busca procura em todas as leituras, sem acento", () => {
    const found = filterRows(rows, { ...NO_FILTERS, search: "industria" }, "day");
    expect(found.map((row) => row.symbol)).toContain("FORT3");
    expect(filterRows(rows, { ...NO_FILTERS, search: "alfa4" }, "day").map((row) => row.reading)).toEqual(["common"]);
  });

  it("altas e quedas não contam quem ficou igual", () => {
    const counts = filterCounts(rows, { ...NO_FILTERS, everyone: true }, "day");
    expect(counts.sides.up + counts.sides.down).toBeLessThan(counts.sides.both);
  });

  it("no período, as faixas de volume filtram e as leituras não", () => {
    const all = filterRows(rows, { ...NO_FILTERS, readings: ["panic"] }, "5");
    expect(all.length).toBeGreaterThan(0);
    const band = filterRows(rows, { ...NO_FILTERS, everyone: true, volumes: ["far_above"] }, "5");
    expect(band.every((row) => (row.periods["5"]?.volume_ratio ?? 0) >= 3)).toBe(true);
  });
});
