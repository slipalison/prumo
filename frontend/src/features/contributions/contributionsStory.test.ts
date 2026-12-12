import { describe, expect, it } from "vitest";
import type { ContributionHistoryMonth, ContributionMonth, ContributionReference, ContributionsOverview } from "../../api/contributionsTypes";
import { createMoney } from "../../lib/money";
import { objectiveReference } from "../../test/contributionsHandlers";
import {
  answerText,
  calendarTitle,
  changePercent,
  contributionsAnswer,
  daysCountText,
  destinationTitle,
  entriesCountText,
  namedReferences,
  objectivesBridge,
  openingOnlyAnswer,
  performanceBridge,
  periodPhrase,
  previousReference,
  referenceName,
  compareOptionText,
  regularityLine,
  rhythmBuckets,
  rhythmTitle,
  sizeBins,
  sizesReading,
  sizesTitle,
  accumulatedTitle,
  pointsTitle,
  rollingInPeriod,
  rollingReading,
  rollingTitle,
  type NamedReference,
} from "./contributionsStory";

/*
 * As frases de Carteira › Aportes (proposta § 8). Fato, nunca conselho: toda
 * frase passa pela varredura de palavras de juízo no fim. FICTÍCIO.
 */

const money = createMoney(false);
const hidden = createMoney(true);

/** Palavras de juízo ou de conselho: a página informa, não recomenda. */
const ADVICE = /\b(alto|alta|baixo|baixa|bom|boa|ruim|melhor|pior|demais|deveria|recomend\w*)\b/i;

const produced: string[] = [];
/** A frase como a pessoa lê (o espaço fixo do R$ vira espaço comum), guardada para a varredura do fim. */
const say = (text: string | null) => {
  const flat = text === null ? null : text.replaceAll("\u00a0", " ");
  if (flat) produced.push(flat);
  return flat;
};

function overview(patch: Partial<ContributionsOverview> = {}): ContributionsOverview {
  return {
    today: "2026-11-25",
    period: { key: "12m", from: "2025-12-01", to: "2026-11-25", months: 12 },
    previous: { from: "2024-12-01", to: "2025-11-30", covered: true },
    first_buy: "2024-04-10",
    filtered: false,
    totals: {
      contributions: 14,
      contributions_unfiltered: 14,
      buys: 20,
      assets: 6,
      bought: 22_190.4,
      fees: 12.4,
      withdrawn: 2_250,
      net: 19_940.4,
      mean: 1_585.03,
      median: 1_200,
      monthly_mean: 1_849.2,
      largest: { date: "2026-03-10", portfolio_id: "p-1", value: 5_000 },
      months_with: 11,
      months_total: 12,
      streak: { months: 10, until: "2026-11" },
      last: { date: "2026-11-10", portfolio_id: "p-1", value: 1_850.4 },
    },
    previous_totals: { contributions: 12, bought: 18_800, withdrawn: 800, net: 18_000, mean: 1_566.67, median: 1_150, monthly_mean: 1_566.67, months_with: 10, months_total: 12 },
    months: [],
    history: [],
    rolling_12m: [],
    points: [],
    by_class: [],
    by_asset: [],
    by_portfolio: null,
    origins: { b3: 30, manual: 4, aportar: 3 },
    references: [],
    opening: null,
    excluded: { corporate_events: 0, adjustments: 0, transfers: 0, removed_assets: 0 },
    bridges: null,
    ...patch,
  };
}

const month = (key: string, bought: number, patch: Partial<ContributionMonth> = {}): ContributionMonth => ({
  month: key,
  bought,
  withdrawn: 0,
  net: bought,
  contributions: bought > 0 ? 1 : 0,
  until: null,
  by_class: null,
  by_portfolio: null,
  ...patch,
});

describe("a resposta do topo", () => {
  it("o período, o total, a contagem (que leva à lista), os meses e a média", () => {
    const pieces = contributionsAnswer(overview(), { name: null, any: false }, money);
    expect(say(answerText(pieces))).toBe("Em 12 meses, você aportou R$ 22,2 mil em 14 aportes, em 11 dos 12 meses: R$ 1.585,03 por aporte, em média.");
    expect(pieces.filter((p) => "count" in p)).toEqual([{ key: "count", count: "14 aportes" }]);
    // O lugar de cada pedaço é a chave dele na tela: um de cada, com o olho aberto ou fechado.
    expect(pieces.map((p) => p.key)).toEqual(["lead", "count", "tail"]);
    expect(contributionsAnswer(overview(), { name: null, any: false }, hidden).map((p) => p.key)).toEqual(["lead", "count", "tail"]);
  });

  it("com uma classe, diz o nome; com outros filtros, 'com esses filtros'", () => {
    expect(say(answerText(contributionsAnswer(overview(), { name: "Fundos Imobiliários", any: true }, money)))).toContain("R$ 22,2 mil em Fundos Imobiliários em 14 aportes");
    expect(say(answerText(contributionsAnswer(overview(), { name: null, any: true }, money)))).toContain("R$ 22,2 mil com esses filtros em 14 aportes");
  });

  it("com o olho fechado, a frase troca de forma e fica sem R$", () => {
    const text = say(answerText(contributionsAnswer(overview(), { name: null, any: false }, hidden)));
    expect(text).toBe("Em 12 meses, você fez 14 aportes, em 11 dos 12 meses.");
  });

  it("sem aporte no recorte: diz o último, quando há", () => {
    const none = overview({ totals: { ...overview().totals, contributions: 0, bought: 0, mean: null, last: { date: "2025-03-05", portfolio_id: "p-1", value: 1_200 } } });
    expect(say(answerText(contributionsAnswer(none, { name: null, any: true }, money)))).toBe(
      "Nenhum aporte em 12 meses com esses filtros. O último foi em 05/03/2025, de R$ 1.200,00.",
    );
    expect(say(answerText(contributionsAnswer(none, { name: null, any: true }, hidden)))).toBe("Nenhum aporte em 12 meses com esses filtros. O último foi em 05/03/2025.");
  });

  it("só saldo inicial", () => {
    const opening = { entries: 12, assets: 12, first: "2025-03-03", last: "2025-03-03", value_at_day_price: 48_300, unpriced_assets: 0, unknown_cost_assets: 4 };
    expect(say(openingOnlyAnswer(opening))).toBe("Nenhuma compra lançada ainda; 12 ativos entraram como saldo inicial em 03/03/2025.");
  });

  it("o período em palavras", () => {
    const at = (key: ContributionsOverview["period"]["key"], from = "2025-12-01", to = "2026-11-25") => periodPhrase(overview({ period: { key, from, to, months: 12 } }));
    expect(at("month", "2026-11-01")).toBe("em nov/2026");
    expect(at("ytd", "2026-01-01")).toBe("em 2026");
    expect(at("12m")).toBe("em 12 meses");
    expect(at("2y")).toBe("em 2 anos");
    expect(at("5y")).toBe("em 5 anos");
    expect(at("all")).toBe("desde abr/2024");
    expect(at("custom", "2026-03-01", "2026-06-30")).toBe("de 01/03/2026 a 30/06/2026");
  });
});

describe("Mês a mês", () => {
  const months = [month("2025-12", 1_000), month("2026-01", 0), month("2026-02", 3_000), month("2026-03", 2_000, { until: "2026-03-18" })];
  const context = { reference: null, grouping: "total" as const, interval: "month" as const, when: "em 12 meses", groupName: (k: string) => k };

  it("os meses com aporte e o maior; com o olho fechado, só os meses", () => {
    const buckets = rhythmBuckets(months, "month", "total");
    expect(say(rhythmTitle(buckets, context, money))).toBe("Você aportou em 3 dos 4 meses; o maior foi fev/2026, com R$ 3 mil");
    expect(say(rhythmTitle(buckets, context, hidden))).toBe("Você aportou em 3 dos 4 meses");
  });

  it("contra um objetivo: os meses fechados que chegaram ao valor dele", () => {
    const objective: NamedReference = { id: "objective_need:o-1", kind: "objective_need", name: "Patrimônio total", monthly: 1_500, notice: null, tag: null };
    const buckets = rhythmBuckets(months, "month", "total");
    expect(say(rhythmTitle(buckets, { ...context, reference: { kind: "objective", reference: objective } }, money))).toBe(
      "1 dos 3 meses fechados chegaram aos R$ 1,5 mil por mês que Patrimônio total pede",
    );
    // Sem valor por mês (sem linha), o título é o de sempre: o aviso fica no painel.
    const without = { kind: "objective" as const, reference: { ...objective, monthly: null, notice: "Sem linha", tag: "sem conta para o prazo" } };
    expect(say(rhythmTitle(buckets, { ...context, reference: without }, money))).toMatch(/^Você aportou em 3 dos 4 meses/);
  });

  it("as referências dos objetivos: todas entram, com o nome do servidor e a meta só entre objetivos de mesmo nome", () => {
    const need = objectiveReference("o-1", 2_950);
    const informed = objectiveReference("o-1", 2_400, { kind: "objective_informed", deadline: null });
    const income = objectiveReference("o-2", 610.5, { objective_kind: "monthly_income", label: "Renda mensal (todo mês)", target: 3_000 });
    const out = objectiveReference("o-3", null);
    const done = objectiveReference("o-4", 0, { already_enough: true });
    const references = [need, informed, income, out, done];
    // A necessidade e o informado do mesmo objetivo não são degraus; o o-3 é.
    expect(referenceName(need, [need, informed, income], money)).toBe("Patrimônio total");
    expect(referenceName(income, references, money)).toBe("Renda mensal (todo mês)");
    expect(referenceName(out, references, money)).toBe("Patrimônio total · R$\u00a01.000.000,00");
    // Degraus de renda: a meta por mês junto; o "todo mês" é outro nome.
    const step = objectiveReference("g-2", 100, { objective_kind: "monthly_income", target: 800 });
    const steps = [income, step, objectiveReference("g-3", 50, { objective_kind: "monthly_income", target: 900 })];
    expect(referenceName(step, steps, money)).toBe("Renda mensal (média) · R$\u00a0800,00 por mês");
    expect(referenceName(income, steps, money)).toBe("Renda mensal (todo mês)");
    const named = namedReferences(references, (r) => referenceName(r, references, money));
    const twin = "Patrimônio total · R$\u00a01.000.000,00";
    expect(named).toEqual([
      { id: "objective_need:o-1", kind: "objective_need", name: twin, monthly: 2_950, notice: null, tag: null },
      { id: "objective_informed:o-1", kind: "objective_informed", name: twin, monthly: 2_400, notice: null, tag: null },
      { id: "objective_need:o-2", kind: "objective_need", name: "Renda mensal (todo mês)", monthly: 610.5, notice: null, tag: null },
      {
        id: "objective_need:o-3",
        kind: "objective_need",
        name: twin,
        monthly: null,
        notice: `Sem linha para ${twin}: não há aporte que chegue em dez/2036, porque o aporte passaria do limite que o Prumo calcula, de um quatrilhão de reais por mês.`,
        tag: "sem conta para o prazo",
      },
      {
        id: "objective_need:o-4",
        kind: "objective_need",
        name: twin,
        monthly: null,
        notice: `Sem linha para ${twin}: no cenário base, a meta chega em dez/2036 sem aporte novo.`,
        tag: "chega sem aporte novo",
      },
    ]);
    expect(named.map(compareOptionText)).toEqual([
      `O que ${twin} pede`,
      `O informado em ${twin}`,
      "O que Renda mensal (todo mês) pede",
      `O que ${twin} pede (sem conta para o prazo)`,
      `O que ${twin} pede (chega sem aporte novo)`,
    ]);
  });

  it("o objetivo sem linha diz o motivo; o aporte de hoje já bastando mantém a linha e avisa", () => {
    const named = (reference: ContributionReference) => namedReferences([reference], (r) => r.label)[0];
    expect(named(objectiveReference("g-1", null, { objective_kind: "monthly_income", label: "Renda mensal (todo mês)", reason: "uncovered_month" }))).toMatchObject({
      monthly: null,
      notice:
        "Sem linha para Renda mensal (todo mês): não há aporte que chegue em dez/2036, porque em algum mês do ano a carteira não paga proventos, e a meta todo mês pede renda em todos os meses.",
    });
    expect(named(objectiveReference("g-1", null, { objective_kind: "monthly_income", label: "Renda mensal (média)", reason: "no_yield" }))?.notice).toMatch(/porque o dinheiro novo não rende proventos na conta/);
    expect(named(objectiveReference("o-1", 1_200, { already_enough: true }))).toMatchObject({
      monthly: 1_200,
      notice: "O aporte de hoje já basta para Patrimônio total chegar em dez/2036, no cenário base.",
      tag: "o aporte de hoje já basta",
    });
    // Sem prazo escrito, "no prazo"; nunca "atingido" (atingido é só pelo recebido).
    const noDate = named(objectiveReference("o-1", 0, { already_enough: true, deadline: null }));
    expect(noDate?.notice).toBe("Sem linha para Patrimônio total: no cenário base, a meta chega no prazo sem aporte novo.");
    expect(noDate?.notice).not.toMatch(/atingid/);
  });

  it("o ano soma os meses e marca o parcial", () => {
    const years = rhythmBuckets(months, "year", "total");
    expect(years.map((y) => [y.key, y.bought, y.partial])).toEqual([
      ["2025", 1_000, false],
      ["2026", 5_000, true],
    ]);
  });

  it("agrupado: o maior grupo, pelo nome", () => {
    const grouped = [month("2026-01", 3_000, { by_class: { br_reits: 2_000, br_stocks: 1_000 } }), month("2026-02", 1_500, { by_class: { br_stocks: 1_500 } })];
    const buckets = rhythmBuckets(grouped, "month", "class");
    expect(say(rhythmTitle(buckets, { ...context, grouping: "class", groupName: (k) => (k === "br_stocks" ? "Ações Nacionais" : "FIIs") }, money))).toBe(
      "Maior classe em 12 meses: Ações Nacionais, com R$ 2,5 mil",
    );
  });
});

describe("Para onde foi, Tamanho e Calendário", () => {
  it("o acumulado: as compras e, com retirada, o líquido; com o olho fechado, sem valor", () => {
    expect(say(accumulatedTitle(overview().totals, "em 12 meses", money))).toBe("Em 12 meses, as compras somaram R$ 22,2 mil; descontadas as retiradas, R$ 19,9 mil");
    expect(say(accumulatedTitle({ bought: 9_000, net: 9_000, withdrawn: 0 }, "desde abr/2024", money))).toBe("Desde abr/2024, as compras somaram R$ 9 mil, sem retiradas");
    expect(say(accumulatedTitle(overview().totals, "em 12 meses", hidden))).toBe("Compras e aporte líquido acumulados em 12 meses");
  });

  it("12 meses móveis: as janelas do período, o de ponta a ponta e o mesmo mês do ano anterior", () => {
    const rolling = [
      { month: "2025-11", bought: 18_800, net: 18_000 },
      { month: "2025-12", bought: 19_000, net: 18_200 },
      { month: "2026-11", bought: 22_190.4, net: 19_940.4 },
    ];
    // Só as janelas que terminam dentro do período (dez/2025 a nov/2026).
    const inPeriod = rollingInPeriod(rolling, "2025-12-01", "2026-11-25");
    expect(inPeriod.map((r) => r.month)).toEqual(["2025-12", "2026-11"]);
    expect(say(rollingTitle(inPeriod, money))).toBe("O aportado em 12 meses foi de R$ 19 mil (dez/2025) para R$ 22,2 mil (nov/2026)");
    // Uma janela só, ou o olho fechado: o título não compara.
    expect(say(rollingTitle(inPeriod.slice(-1), money))).toBe("Aportado em 12 meses, mês a mês");
    expect(say(rollingTitle(inPeriod, hidden))).toBe("Aportado em 12 meses, mês a mês");

    expect(say(rollingReading(rolling, money))).toBe("Nos 12 meses até nov/2026 você aportou R$ 22.190,40; nos 12 meses até nov/2025, R$ 18.800,00.");
    // Com o olho fechado, a diferença em percentual, numa frase que se lê ("acima do aportado", nunca "acima de o").
    expect(say(rollingReading(rolling, hidden))).toBe("O aportado nos 12 meses até nov/2026 ficou 18% acima do aportado nos 12 meses até nov/2025.");
    const lower = [{ month: "2025-11", bought: 24_000, net: 24_000 }, rolling[2] as (typeof rolling)[number]];
    expect(say(rollingReading(lower, hidden))).toBe("O aportado nos 12 meses até nov/2026 ficou 8% abaixo do aportado nos 12 meses até nov/2025.");
    const level = [{ month: "2025-11", bought: 22_200, net: 22_200 }, rolling[2] as (typeof rolling)[number]];
    expect(say(rollingReading(level, hidden))).toBe("O aportado nos 12 meses até nov/2026 ficou no mesmo nível do aportado nos 12 meses até nov/2025.");
    // Sem o mesmo mês do ano anterior, ou com ele zerado, só o de agora.
    expect(say(rollingReading(rolling.slice(1), money))).toBe("Nos 12 meses até nov/2026 você aportou R$ 22.190,40.");
    expect(say(rollingReading([{ month: "2025-11", bought: 0, net: 0 }, rolling[2] as (typeof rolling)[number]], hidden))).toBe("Nos 12 meses até nov/2026 você aportou R$ ••••.");
    expect(rollingReading([], money)).toBeNull();
  });

  it("o destino: o maior e, com mais de três, os três maiores", () => {
    const rows = [
      { key: "a", name: "Fundos Imobiliários", bought: 46, share: 46 },
      { key: "b", name: "Ações Nacionais", bought: 30, share: 30 },
      { key: "c", name: "Renda Fixa", bought: 14, share: 14 },
      { key: "d", name: "Cripto", bought: 10, share: 10 },
    ];
    expect(say(destinationTitle(rows, "em 12 meses"))).toBe("Fundos Imobiliários recebeu 46% do que você aportou em 12 meses; os três maiores, 90%");
    expect(say(destinationTitle(rows.slice(0, 1), "em 12 meses"))).toBe("Tudo o que você aportou em 12 meses foi para Fundos Imobiliários");
    expect(say(destinationTitle([], "em 12 meses"))).toBe("Nenhum aporte em 12 meses");
  });

  it("as faixas de valor cobrem do zero ao maior, e o título diz a mais cheia", () => {
    const points = [500, 1_100, 1_200, 1_300, 1_900, 5_000].map((value) => ({ value }));
    const bins = sizeBins(points);
    expect(bins[0]?.from).toBe(0);
    expect(bins.at(-1)?.to).toBeGreaterThanOrEqual(5_000);
    expect(bins.reduce((sum, b) => sum + b.count, 0)).toBe(6);
    expect(say(sizesTitle(bins, 6, "em 12 meses", money))).toMatch(/^\d dos 6 aportes ficaram entre R\$/);
    expect(say(sizesTitle(bins, 6, "em 12 meses", hidden))).toBe("Tamanho dos aportes em 12 meses");
  });

  it("O seu número do Tamanho: a mediana, a média e o que afasta as duas", () => {
    const points = [1_000, 1_100, 1_200, 1_300, 5_000].map((value) => ({ value }));
    expect(say(sizesReading(points, 1_920, 1_200, money))).toBe(
      "Metade dos seus aportes foi de até R$ 1.200,00; a média, R$ 1.920,00, fica acima porque 1 aporte passou de R$ 2.400,00.",
    );
    expect(say(sizesReading(points, 1_920, 1_200, hidden))).toBe("A média fica 60% acima da mediana: poucos aportes grandes puxam a média.");
    expect(sizesReading(points.slice(0, 1), 1_000, 1_000, money)).toBeNull();
    expect(sizesReading(points, 1_920, 0, money)).toBeNull();
  });

  it("O seu número do Tamanho nos outros casos: perto, acima sem ninguém passar da linha, abaixo", () => {
    const even = [1_000, 1_050, 1_100].map((value) => ({ value }));
    expect(say(sizesReading(even, 1_050, 1_040, money))).toBe("Metade dos seus aportes foi de até R$ 1.040,00; a média, R$ 1.050,00, fica perto dela: os aportes têm tamanhos parecidos.");
    expect(say(sizesReading(even, 1_050, 1_040, hidden))).toBe("A média fica perto da mediana: os aportes têm tamanhos parecidos.");
    // A média acima, mas ninguém passa do dobro da mediana.
    expect(say(sizesReading([1_000, 1_200, 1_900].map((value) => ({ value })), 1_366.67, 1_200, money))).toBe(
      "Metade dos seus aportes foi de até R$ 1.200,00; a média, R$ 1.366,67, fica acima: os aportes maiores puxam a média.",
    );
    const small = [100, 1_000, 1_100, 1_200].map((value) => ({ value }));
    expect(say(sizesReading(small, 850, 1_050, money))).toBe(
      "Metade dos seus aportes foi de até R$ 1.050,00; a média, R$ 850,00, fica abaixo porque 1 aporte ficou abaixo de R$ 530,00.",
    );
    expect(say(sizesReading(small, 850, 1_050, hidden))).toBe("A média fica 19% abaixo da mediana: poucos aportes pequenos puxam a média.");
    expect(say(sizesReading([700, 1_000, 1_100].map((value) => ({ value })), 933.33, 1_000, money))).toBe(
      "Metade dos seus aportes foi de até R$ 1.000,00; a média, R$ 933,33, fica abaixo: os aportes menores puxam a média.",
    );
  });

  it("Cada aporte: do menor ao maior no título; sem aporte ou de olho fechado, o nome do gráfico", () => {
    const points = [300, 1_200, 5_000].map((value) => ({ value }));
    expect(say(pointsTitle(points, "em 12 meses", money))).toBe(`Os aportes foram de ${say(money.axis(300))} a ${say(money.axis(5_000))} em 12 meses`);
    expect(say(pointsTitle(points, "em 12 meses", hidden))).toBe("Cada aporte em 12 meses");
    expect(say(pointsTitle([], "em 12 meses", money))).toBe("Cada aporte em 12 meses");
  });

  it("o calendário conta os meses desde a primeira compra", () => {
    const history: ContributionHistoryMonth[] = [
      { month: "2024-03", bought: 100, withdrawn: 0, net: 100, contributions: 1, until: null },
      { month: "2024-04", bought: 0, withdrawn: 0, net: 0, contributions: 0, until: null },
      { month: "2024-05", bought: 200, withdrawn: 0, net: 200, contributions: 2, until: "2024-05-20" },
    ];
    expect(say(calendarTitle(history))).toBe("Você aportou em 2 dos 3 meses desde mar/2024");
    expect(say(calendarTitle([]))).toBe("Nenhum aporte ainda");
  });
});

describe("os números e as pontes", () => {
  it("a regularidade: a sequência só a partir de 2 meses", () => {
    expect(say(regularityLine(overview().totals))).toBe("em 11 de 12 meses · 10 meses seguidos até nov/2026");
    expect(say(regularityLine({ ...overview().totals, streak: { months: 1, until: "2026-11" } }))).toBe("em 11 de 12 meses");
  });

  it("a comparação: a referência por período e a variação", () => {
    expect(previousReference(overview())).toBe("dos 12 meses anteriores");
    expect(previousReference(overview({ period: { key: "ytd", from: "2026-01-01", to: "2026-11-25", months: 11 }, previous: { from: "2025-01-01", to: "2025-11-25", covered: true } }))).toBe(
      "do mesmo trecho de 2025",
    );
    const period = (key: ContributionsOverview["period"]["key"]) => overview({ period: { key, from: "2026-03-01", to: "2026-06-30", months: 4 }, previous: { from: "2025-11-01", to: "2026-02-28", covered: true } });
    expect(previousReference(period("month"))).toBe("dos mesmos dias do mês anterior");
    expect(previousReference(period("2y"))).toBe("dos 2 anos anteriores");
    expect(previousReference(period("5y"))).toBe("dos 5 anos anteriores");
    expect(previousReference(period("custom"))).toBe("de 01/11/2025 a 28/02/2026");
    expect(previousReference(overview({ period: { key: "all", from: "2024-04-01", to: "2026-11-25", months: 32 }, previous: null }))).toBe("");
    expect(changePercent(1_200, 1_000)).toBeCloseTo(20);
    expect(changePercent(1_200, 0)).toBeNull();
    expect(changePercent(null, 1_000)).toBeNull();
  });

  it("a ponte com o Desempenho e com os Objetivos, com os números", () => {
    const bridges = {
      performance: { contributions: 21_090.4, net: 19_940.4, opening: 0, adjustments: 150, transfers: 1_000, other: 0 },
      objectives_monthly: { value: 1_850, months: 12, reinvest_income: true },
    };
    expect(say(performanceBridge(bridges, money))).toBe(
      "No Desempenho, os aportes do mesmo intervalo somam R$ 21.090,40: este aporte líquido, mais R$ 150,00 de ajuste de quantidade e mais R$ 1.000,00 de transferência entre carteiras, que lá entram pelo preço do dia.",
    );
    const out = { ...bridges, performance: { ...bridges.performance, contributions: 18_943.3, transfers: -1_000, adjustments: 0, other: 2.9 } };
    expect(say(performanceBridge(out, money))).toBe(
      "No Desempenho, os aportes do mesmo intervalo somam R$ 18.943,30: este aporte líquido, menos R$ 1.000,00 de transferência entre carteiras, que lá entram pelo preço do dia. Os outros R$ 2,90 vêm de cotação que faltou num dia e de arredondamento.",
    );
    expect(say(objectivesBridge(bridges, money))).toBe(
      "Os Objetivos usam R$ 1.850,00 por mês: as compras menos as retiradas e os proventos (que você reinveste) dos últimos 12 meses, divididas por 12.",
    );
    expect(performanceBridge(null, money)).toBeNull();
  });

  it("a contagem da lista: os blocos pelo que são, com qualquer recorte", () => {
    expect(say(daysCountText({ contribution: 25, withdrawal: 1, opening: 0, transfer: 0 }))).toBe("25 aportes e 1 retirada");
    expect(say(daysCountText({ contribution: 1, withdrawal: 0, opening: 1, transfer: 1 }))).toBe("1 aporte, 1 saldo inicial e 1 transferência");
    expect(say(daysCountText({ contribution: 0, withdrawal: 2, opening: 0, transfer: 0 }))).toBe("2 retiradas");
    expect(say(daysCountText({ contribution: 0, withdrawal: 0, opening: 0, transfer: 0 }))).toBe("0 aportes");
    expect(say(entriesCountText(41))).toBe("41 lançamentos");
  });
});

describe("fato, nunca conselho", () => {
  it("nenhuma frase da página julga ou recomenda", () => {
    expect(produced.length).toBeGreaterThan(15);
    for (const text of produced) expect(text, text).not.toMatch(ADVICE);
  });
});
