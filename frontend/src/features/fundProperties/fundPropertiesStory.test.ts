import { describe, expect, it } from "vitest";
import type { FundProperties } from "../../api/fundPropertiesTypes";
import { sampleFundProperties, sampleProperty, vacancyPoint } from "../../test/fundPropertiesHandlers";
import {
  availableViews,
  describeKinds,
  knownVacancy,
  listSubtitle,
  listTitle,
  locationNote,
  mainProperties,
  measureOf,
  noticeText,
  revenueNote,
  sectionMode,
  sortedProperties,
  staleNote,
  stateGroups,
  stateSubtitle,
  stateTitle,
  vacancyNote,
  vacancySubtitle,
  vacancyTitle,
} from "./fundPropertiesStory";

const known = (value: number) => ({ value, gap: null });
const missing = (gap: "not_reported" | "implausible") => ({ value: null, gap });

/** `n` imóveis para renda, com os estados dados (`null`: sem estado) e a receita igual para todos. */
function rental(states: Array<string | null>, share: number | null = null, area: number | null = null) {
  return states.map((state) => sampleProperty({ state, revenue_share: share, area }));
}

describe("listTitle", () => {
  it("conta os imóveis, os estados e o peso do maior pela receita", () => {
    expect(listTitle(sampleFundProperties())).toBe("4 imóveis, 3 deles em 2 estados; o maior responde por 40% da receita");
  });

  it("diz só 'em N estados' quando todos os endereços dizem o estado", () => {
    const properties = [
      sampleProperty({ state: "SP", revenue_share: 0.18 }),
      sampleProperty({ state: "RJ", revenue_share: 0.1 }),
      sampleProperty({ state: "SP", revenue_share: 0.12 }),
    ];
    expect(listTitle({ properties, revenue: known(0.4) })).toBe("3 imóveis em 2 estados; o maior responde por 18% da receita");
  });

  it("com um estado só, o diz pela sigla", () => {
    const properties = rental(["SP", "SP"], 0.4);
    expect(listTitle({ properties, revenue: known(0.8) })).toBe("2 imóveis em SP; o maior responde por 40% da receita");
  });

  it("um imóvel só: 'responde por', não 'o maior'", () => {
    const properties = [sampleProperty({ state: "MG", revenue_share: 0.97 })];
    expect(listTitle({ properties, revenue: known(0.97) })).toBe("1 imóvel em MG; responde por 97% da receita");
  });

  it("sem a receita informada, o maior é pela área; sem área, não diz do maior", () => {
    const properties = [
      sampleProperty({ state: "SP", area: 300, revenue_share: null }),
      sampleProperty({ state: "SP", area: 100, revenue_share: null }),
    ];
    expect(listTitle({ properties, revenue: missing("not_reported") })).toBe("2 imóveis em SP; o maior tem 75% da área");
    const noArea = [sampleProperty({ state: "SP", area: null }), sampleProperty({ state: "SP", area: 100 })];
    expect(listTitle({ properties: noArea, revenue: missing("not_reported") })).toBe("2 imóveis em SP");
  });

  it("não diz estado quando nenhum endereço o diz", () => {
    expect(listTitle({ properties: rental([null, null]), revenue: missing("not_reported") })).toBe("2 imóveis");
  });

  it("conta só os imóveis para renda acabados; os outros vão para o subtítulo", () => {
    const properties = [
      sampleProperty({ state: "SP", revenue_share: 0.5 }),
      sampleProperty({ kind: "rental_construction", state: "SP", revenue_share: null }),
      sampleProperty({ kind: "land", state: "SP" }),
      sampleProperty({ kind: "land", state: "RJ" }),
    ];
    const data = { properties, revenue: known(0.5), reference_date: "2026-09-30" };
    expect(listTitle(data)).toBe("1 imóvel em SP; responde por 50% da receita");
    expect(listSubtitle(data)).toBe(
      "Informe trimestral de 30/09/2026; mais 1 para renda em construção e 2 terrenos. Área em m²; o resto como o fundo declarou",
    );
  });

  it("sem imóvel para renda acabado, diz o que o fundo tem", () => {
    const properties = [
      sampleProperty({ kind: "rental_construction" }),
      sampleProperty({ kind: "sale" }),
      sampleProperty({ kind: "land" }),
    ];
    expect(listTitle({ properties, revenue: missing("not_reported") })).toBe(
      "Nenhum imóvel para renda acabado: 1 para renda em construção, 1 para venda e 1 terreno",
    );
    expect(mainProperties(properties)).toHaveLength(3);
  });

  it("sem imóvel nenhum, só diz o que a lista é", () => {
    expect(listTitle({ properties: [], revenue: missing("not_reported") })).toBe("Imóveis do fundo");
    expect(describeKinds([])).toBe("");
  });

  it("o subtítulo não repete os outros tipos quando só há imóvel para renda", () => {
    expect(listSubtitle({ properties: rental(["SP"]), reference_date: null })).toBe(
      "Informe trimestral. Área em m²; o resto como o fundo declarou",
    );
  });
});

describe("visão por estado", () => {
  it("agrupa pela receita quando ela é usável e deixa os sem estado por último", () => {
    const data = sampleFundProperties();
    const groups = stateGroups(mainProperties(data.properties), true);
    expect(groups.map((g) => [g.key, g.count])).toEqual([
      ["SP", 2],
      ["PR", 1],
      ["none", 1],
    ]);
    expect(groups[0]?.revenue).toBeCloseTo(0.7);
    expect(groups[0]?.area).toBe(42_000);
    expect(groups[2]?.label).toBe("Sem estado no endereço");
    expect(measureOf(data)).toBe("revenue");
    expect(stateTitle(data)).toBe("São Paulo responde por 70% da receita do fundo; 1 sem estado no endereço");
  });

  it("sem receita usável, agrupa e titula pela quantidade", () => {
    const properties = rental(["SP", "SP", "SP", "RJ", "PR"]);
    const data = { properties, revenue: missing("not_reported") };
    expect(measureOf(data)).toBe("count");
    expect(stateTitle(data)).toBe("São Paulo reúne 3 dos 5 imóveis");
    expect(stateSubtitle(data)).toContain("o fundo não informa a receita por imóvel de modo usável");
    expect(stateSubtitle({ revenue: known(0.9) })).toContain("Parte da receita do fundo");
  });

  it("empate no topo diz os dois", () => {
    const data = { properties: rental(["RJ", "SP", "RJ", "SP", "PR"]), revenue: missing("not_reported") };
    expect(stateTitle(data)).toBe("RJ e SP reúnem 2 imóveis cada");
  });

  it("um estado só, com todos os endereços dizendo, é uma frase", () => {
    expect(stateTitle({ properties: rental(["SP", "SP"]), revenue: missing("not_reported") })).toBe("Os 2 imóveis ficam em São Paulo");
    expect(stateTitle({ properties: rental(["SP"]), revenue: missing("not_reported") })).toBe("O imóvel fica em São Paulo");
  });

  it("sem nenhum estado nos endereços, não há título de estado", () => {
    expect(stateTitle({ properties: rental([null, null]), revenue: missing("not_reported") })).toBeNull();
  });

  it("a receita zerada num estado cai para a contagem", () => {
    const properties = rental(["SP", "SP", "RJ"], 0);
    expect(stateTitle({ properties, revenue: known(0.5) })).toBe("São Paulo reúne 2 dos 3 imóveis");
  });
});

describe("avisos", () => {
  it("diz quantos imóveis têm o estado lido do endereço", () => {
    expect(locationNote(rental(["SP", "SP"]))).toBeNull();
    expect(locationNote(rental(["SP", null, null]))).toBe("A CVM não tem coluna de estado: o Prumo o lê do endereço, e ele aparece em 1 dos 3 imóveis.");
    expect(locationNote(rental([null]))).toBe("Os endereços que o fundo declarou não dizem o estado.");
    expect(locationNote([])).toBeNull();
  });

  it("diz por que a receita por imóvel não aparece", () => {
    const properties = rental(["SP"]);
    expect(revenueNote({ properties, revenue: known(0.9) })).toBeNull();
    expect(revenueNote({ properties, revenue: missing("not_reported") })).toBe("O fundo não informou a receita por imóvel neste informe.");
    expect(revenueNote({ properties, revenue: missing("implausible") })).toContain("passa de 100%");
    expect(revenueNote({ properties: [], revenue: missing("not_reported") })).toBeNull();
  });

  it("avisa quando o informe do fundo é mais velho que o mais novo da CVM", () => {
    expect(staleNote({ reference_date: "2026-06-30", newest_reference_date: "2026-09-30" })).toBe(
      "O informe mais novo deste fundo é de 30/06/2026; o de 30/09/2026 já chegou à CVM para outros fundos e este ainda não.",
    );
    expect(staleNote({ reference_date: "2026-09-30", newest_reference_date: "2026-09-30" })).toBeNull();
    expect(staleNote({ reference_date: null, newest_reference_date: "2026-09-30" })).toBeNull();
  });
});

describe("vacância por trimestre", () => {
  it("diz de quanto a quanto, em quantos trimestres", () => {
    const points = [vacancyPoint("2026-03-31", 0.062), vacancyPoint("2026-06-30", 0.05), vacancyPoint("2026-09-30", 0.041)];
    expect(vacancyTitle(points)).toBe("A vacância caiu 2,1 p.p. em 2 trimestres, de 6,2% para 4,1%");
    expect(vacancySubtitle(points)).toBe(
      "Vacância física: % da área vaga dos imóveis para renda acabados, no fim de cada trimestre, de 31/03/2026 a 30/09/2026",
    );
  });

  it("sobe, fica e ignora trimestre sem imóvel para renda", () => {
    expect(vacancyTitle([vacancyPoint("2025-12-31", 0.02), vacancyPoint("2026-03-31", null), vacancyPoint("2026-09-30", 0.05)])).toBe(
      "A vacância subiu 3,0 p.p. em 3 trimestres, de 2,0% para 5,0%",
    );
    expect(vacancyTitle([vacancyPoint("2026-06-30", 0.0501), vacancyPoint("2026-09-30", 0.05)])).toBe("A vacância ficou em 5,0% em 1 trimestre");
  });

  it("com um ponto só, o número e a data; sem nenhum, só o que o gráfico é", () => {
    expect(vacancyTitle([vacancyPoint("2026-09-30", 0.041)])).toBe("Vacância de 4,1% no informe de 30/09/2026");
    expect(vacancyTitle([vacancyPoint("2026-09-30", null)])).toBe("Vacância do fundo por trimestre");
    expect(vacancyTitle([])).toBe("Vacância do fundo por trimestre");
    expect(vacancySubtitle([vacancyPoint("2026-09-30", 0.04)])).toBe(
      "Vacância física: % da área vaga dos imóveis para renda acabados, no fim de cada trimestre",
    );
    expect(knownVacancy([vacancyPoint("2026-09-30", null)])).toEqual([]);
  });
});

describe("seção e visões", () => {
  const data = (status: FundProperties["status"], fund_type: FundProperties["fund_type"]) => ({ status, fund_type });

  it("lista quando o informe lista imóveis, de qualquer tipo de fundo", () => {
    expect(sectionMode(data("ok", "brick"))).toBe("list");
    expect(sectionMode(data("ok", "paper"))).toBe("list");
    expect(sectionMode(data("ok", null))).toBe("list");
  });

  it("papel e fundo de fundos sem imóvel não ganham seção; tijolo e híbrido sem imóvel ganham o aviso", () => {
    expect(sectionMode(data("no_properties", "paper"))).toBe("hidden");
    expect(sectionMode(data("no_quarterly_report", "fund_of_funds"))).toBe("hidden");
    expect(sectionMode(data("no_properties", null))).toBe("hidden");
    expect(sectionMode(data("no_properties", "brick"))).toBe("notice");
    expect(sectionMode(data("no_quarterly_report", "hybrid"))).toBe("notice");
    expect(sectionMode(data("unknown_fund", "brick"))).toBe("hidden");
  });

  it("o aviso diz o informe, ou que o fundo não está nos informes", () => {
    expect(noticeText({ status: "no_properties", reference_date: "2026-09-30" })).toBe(
      "O informe trimestral de 30/09/2026 não lista imóveis deste fundo.",
    );
    expect(noticeText({ status: "no_quarterly_report", reference_date: null })).toBe(
      "Este fundo não aparece nos informes trimestrais da CVM que o Prumo leu.",
    );
  });

  it("só oferece as visões que têm dado", () => {
    expect(availableViews(sampleFundProperties())).toEqual(["list", "states", "vacancy"]);
    expect(availableViews({ properties: rental([null]), vacancy_history: [vacancyPoint("2026-09-30", 0.04)] })).toEqual(["list"]);
    expect(availableViews({ properties: rental(["SP"]), vacancy_history: [vacancyPoint("2026-06-30", 0.04), vacancyPoint("2026-09-30", null)] })).toEqual([
      "list",
      "states",
    ]);
  });
});

describe("sortedProperties", () => {
  const named = (name: string, overrides = {}) => sampleProperty({ name, ...overrides });

  it("põe o que rende primeiro e, em cada tipo, o que mais pesa na receita", () => {
    const list = [
      named("terreno", { kind: "land", revenue_share: null }),
      named("pequeno", { revenue_share: 0.1 }),
      named("obra", { kind: "rental_construction", revenue_share: null }),
      named("grande", { revenue_share: 0.6 }),
    ];
    expect(sortedProperties(list, true).map((p) => p.name)).toEqual(["grande", "pequeno", "obra", "terreno"]);
  });

  it("sem receita usável, ordena pela área, e o empate fica na ordem do informe", () => {
    const list = [named("a", { area: 100 }), named("b", { area: 900 }), named("c", { area: 100 })];
    expect(sortedProperties(list, false).map((p) => p.name)).toEqual(["b", "a", "c"]);
    expect(sortedProperties([named("sem", { area: null }), named("com", { area: 5 })], false).map((p) => p.name)).toEqual(["com", "sem"]);
  });
});

describe("vacancyNote", () => {
  const flagged = (date: string, properties: number) => ({
    reference_date: date,
    vacancy: { value: null, gap: "implausible" as const },
    properties,
  });

  it("explica o trimestre que ficou fora da linha porque todos os imóveis declaram 100% vagos", () => {
    const points = [vacancyPoint("2026-06-30", 0.052), flagged("2026-09-30", 19)];
    expect(vacancyNote(points, "latest")).toBe(
      'Em 30/09/2026 (19 imóveis), quase todos os imóveis declaram vacância de 100%, o que costuma ser o campo preenchido com "sim": o Prumo não usa esse trimestre na linha da vacância.',
    );
    // O título não conta o trimestre de fora: a linha vai do que ficou.
    expect(vacancyTitle(points)).toBe("Vacância de 5,2% no informe de 30/06/2026");
  });

  it("na lista só importa o último informe; na linha, todos os que aparecem", () => {
    const points = [flagged("2026-03-31", 4), vacancyPoint("2026-06-30", 0.05), vacancyPoint("2026-09-30", 0.04)];
    expect(vacancyNote(points, "latest")).toBeNull();
    expect(vacancyNote(points, "all")).toContain("Em 31/03/2026 (4 imóveis)");
    const two = [flagged("2026-03-31", 4), flagged("2026-09-30", 5)];
    expect(vacancyNote(two, "all")).toContain("Em 31/03/2026 (4 imóveis) e 30/09/2026 (5 imóveis)");
    expect(vacancyNote(two, "all")).toContain("esses trimestres");
  });

  it("sem trimestre de fora, não há aviso", () => {
    expect(vacancyNote([vacancyPoint("2026-09-30", 0.04), vacancyPoint("2026-06-30", null)], "all")).toBeNull();
  });
});
