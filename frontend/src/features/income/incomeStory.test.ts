import { describe, expect, it } from "vitest";
import type { HistoryBucket } from "../../api/incomeHistoryTypes";
import type { IncomeEstimate, IncomeGoal, IncomeMonth } from "../../api/incomeTypes";
import type { IncomeProjection } from "../../api/projectionTypes";
import { shiftMonth, type Series } from "../../lib/incomeHistory";
import { createMoney } from "../../lib/money";
import {
  changePercent,
  closedMonths,
  estimateSubtitle,
  estimateTitle,
  estimateUnavailable,
  lastPaymentWhen,
  historyAnswer,
  historyStory,
  historyWindows,
  incomeAnswer,
  inWindow,
  monthlySubtitle,
  monthlyTitle,
  monthRange,
  monthsAtGoal,
  payersTitle,
  peakMonth,
  projectionReading,
  projectionSubtitle,
  projectionTitle,
} from "./incomeStory";

const money = createMoney(false);
const hidden = createMoney(true);
const TODAY = "2026-11-30";

/** Doze meses fictícios: novembro é o mês de hoje (com parte a receber). */
const MONTHS: IncomeMonth[] = [
  { month: "2025-12", received: 0, upcoming: 0 },
  { month: "2026-01", received: 380, upcoming: 0 },
  { month: "2026-02", received: 420, upcoming: 0 },
  { month: "2026-03", received: 0, upcoming: 0 },
  { month: "2026-04", received: 520, upcoming: 0 },
  { month: "2026-05", received: 560, upcoming: 0 },
  { month: "2026-06", received: 0, upcoming: 0 },
  { month: "2026-07", received: 600, upcoming: 0 },
  { month: "2026-08", received: 620, upcoming: 0 },
  { month: "2026-09", received: 0, upcoming: 0 },
  { month: "2026-10", received: 640, upcoming: 0 },
  { month: "2026-11", received: 700, upcoming: 900 },
];

const FULL = MONTHS.map((m) => ({ ...m, received: m.received || 150 }));

describe("changePercent", () => {
  it("é a mudança em % contra a janela anterior; sem ela, ou com ela zerada, não há", () => {
    expect(changePercent(1175, 940)).toBe(25);
    expect(changePercent(900, 1000)).toBeCloseTo(-10);
    expect(changePercent(0, 1000)).toBe(-100);
    expect(changePercent(500, null)).toBeNull();
    expect(changePercent(500, 0)).toBeNull();
  });
});

describe("meses fechados", () => {
  it("são os anteriores ao mês de hoje", () => {
    expect(closedMonths(MONTHS, TODAY)).toHaveLength(11);
    expect(monthsAtGoal(MONTHS, TODAY, 500)).toEqual(new Set(["2026-04", "2026-05", "2026-07", "2026-08", "2026-10"]));
    expect(monthRange(FULL, TODAY)).toMatchObject({ min: { month: "2025-12" }, max: { month: "2026-10" } });
    expect(monthRange([], TODAY)).toBeNull();
  });
});

describe("monthlyTitle", () => {
  it("com meta: em quantos meses fechados o recebido chegou a ela", () => {
    expect(monthlyTitle(MONTHS, TODAY, 500, money)).toMatch(/^5 dos 11 meses fechados chegaram à meta de R\$\s500,00$/);
    expect(monthlyTitle(MONTHS, TODAY, 630, money)).toMatch(/^1 dos 11 meses fechados chegou à meta de R\$\s630,00$/);
    expect(monthlyTitle(MONTHS, TODAY, 5000, money)).toMatch(/^Nenhum dos 11 meses fechados chegou à meta de R\$\s5\smil$/);
    expect(monthlyTitle(FULL, TODAY, 100, money)).toMatch(/^Todos os 11 meses fechados chegaram à meta de R\$\s100,00$/);
  });

  it("um mês fechado só", () => {
    const two = MONTHS.slice(-2);
    expect(monthlyTitle(two, TODAY, 500, money)).toMatch(/^O único mês fechado chegou à meta/);
    expect(monthlyTitle(two, TODAY, 5000, money)).toMatch(/^O único mês fechado não chegou à meta/);
    expect(monthlyTitle(two, TODAY, null, money)).toMatch(/^A renda foi de R\$\s640,00 no mês fechado$/);
  });

  it("sem meta: os meses sem provento ou de quanto a quanto a renda foi", () => {
    expect(monthlyTitle(MONTHS, TODAY, null, money)).toBe("4 dos 11 meses fechados ficaram sem provento");
    expect(monthlyTitle(MONTHS.map((m, i) => (i === 0 ? m : { ...m, received: m.received || 90 })), TODAY, null, money)).toBe(
      "1 dos 11 meses fechados ficou sem provento",
    );
    expect(monthlyTitle(FULL, TODAY, null, money)).toMatch(/^A renda foi de R\$\s150,00 a R\$\s640,00 por mês nos 11 meses fechados$/);
  });

  it("nada recebido ou nenhum mês fechado", () => {
    const zero = MONTHS.map((m) => ({ ...m, received: 0 }));
    expect(monthlyTitle(zero, TODAY, 500, money)).toBe("Nenhum provento nos 11 meses fechados");
    expect(monthlyTitle(zero.slice(-2), TODAY, 500, money)).toBe("O único mês fechado ficou sem provento");
    expect(monthlyTitle(MONTHS.slice(-1), TODAY, 500, money)).toBe("Renda por mês");
  });

  it("olho fechado: a meta e os valores saem com a máscara, a contagem fica", () => {
    expect(monthlyTitle(MONTHS, TODAY, 500, hidden)).toBe("5 dos 11 meses fechados chegaram à meta de R$ ••••");
    expect(monthlyTitle(FULL, TODAY, null, hidden)).toBe("A renda foi de R$ •••• a R$ •••• por mês nos 11 meses fechados");
  });
});

describe("monthlySubtitle", () => {
  it("diz o que o gráfico mede e de quando a quando", () => {
    expect(monthlySubtitle(MONTHS)).toBe("Proventos líquidos por mês, de dez/2025 a nov/2026");
    expect(monthlySubtitle([])).toBe("Proventos líquidos por mês");
  });
});

// ------------------------------------------------------------ topo da tela

const NBSP = String.fromCharCode(160);
/** O `Intl` põe espaço inseparável depois do "R$" e antes do "mil". */
const plain = (text: string | undefined) => (text ?? "").split(NBSP).join(" ");

const estimate = (monthly: number, extra: Partial<IncomeEstimate> = {}): IncomeEstimate => ({
  monthly,
  monthly_gross: monthly,
  above_usual_monthly: 0,
  updated_at: null,
  assets: [],
  missing: [],
  ...extra,
});

const goal = (extra: Partial<IncomeGoal> = {}): IncomeGoal => ({
  id: "g",
  target: 500,
  mode: "average",
  achieved_at: null,
  current_monthly: 381.25,
  basis: "received",
  percent: 76.25,
  reached: false,
  ...extra,
});

describe("incomeAnswer", () => {
  const received = { total_12m: 4575, monthly_average: 381.25, estimate: estimate(2052.4) };

  it("o recebido de 12 meses e a média; com meta, quanto disso é a meta", () => {
    expect(plain(incomeAnswer({ ...received, goal: null }, money))).toBe("Em 12 meses entraram R$ 4,6 mil (R$ 381,25 por mês, em média).");
    expect(plain(incomeAnswer({ ...received, goal: goal() }, money))).toBe(
      "Em 12 meses entraram R$ 4,6 mil (R$ 381,25 por mês, em média): 76% da meta de R$ 500,00 por mês.",
    );
  });

  it("na meta pelo piso, a frase diz o menor mês, que é o que a meta mede", () => {
    expect(plain(incomeAnswer({ ...received, goal: goal({ mode: "floor", current_monthly: 150, percent: 30 }) }, money))).toBe(
      "Em 12 meses entraram R$ 4,6 mil (R$ 381,25 por mês, em média); o menor mês, R$ 150,00, ficou em 30% da meta de R$ 500,00.",
    );
  });

  it("a meta medida pela estimativa diz que é estimativa", () => {
    expect(plain(incomeAnswer({ ...received, goal: goal({ basis: "estimate", percent: 82.1 }) }, money))).toBe(
      "Em 12 meses entraram R$ 4,6 mil (R$ 381,25 por mês, em média); pela estimativa, a carteira de hoje chega a 82% da meta de R$ 500,00 por mês.",
    );
  });

  it("sem nada recebido, a estimativa com o til e a etiqueta escrita; sem estimativa, só o fato", () => {
    const none = { total_12m: 0, monthly_average: 0 };
    expect(plain(incomeAnswer({ ...none, estimate: estimate(410.5), goal: null }, money))).toBe(
      "Nenhum provento recebido em 12 meses; pela estimativa, a carteira de hoje paga ~R$ 410,50 por mês.",
    );
    expect(plain(incomeAnswer({ ...none, estimate: estimate(410.5), goal: goal({ basis: "estimate", percent: 82.1 }) }, money))).toBe(
      "Nenhum provento recebido em 12 meses; pela estimativa, a carteira de hoje paga ~R$ 410,50 por mês: 82% da meta de R$ 500,00.",
    );
    expect(incomeAnswer({ ...none, estimate: estimate(0), goal: null }, money)).toBe("Nenhum provento recebido em 12 meses.");
  });

  it("olho fechado: todo R$ sai com a máscara, o percentual fica", () => {
    expect(incomeAnswer({ ...received, goal: goal() }, hidden)).toBe("Em 12 meses entraram R$ •••• (R$ •••• por mês, em média): 76% da meta de R$ •••• por mês.");
  });
});

// ------------------------------------------------------------ quem pagou

describe("payersTitle", () => {
  const payer = (label: string, percent: number) => ({ label, percent });

  it("o maior pagador e a parte dele; com os três maiores acima de metade, a parte deles", () => {
    expect(payersTitle([payer("ALFA3", 17.1), payer("BRAV11", 12.2), payer("CEDR4", 9), payer("DUNA3", 7.7)])).toBe(
      "ALFA3 pagou 17,1% da renda dos últimos 12 meses",
    );
    expect(payersTitle([payer("A", 30), payer("B", 15), payer("C", 10), payer("D", 5)])).toBe(
      "A pagou 30,0% da renda dos últimos 12 meses; os três maiores, 55,0%",
    );
    // Com três ou menos, os três maiores são tudo: a segunda parte não diz nada.
    expect(payersTitle([payer("KNRI11", 60), payer("ITSA4", 30), payer("MXRF11", 10)])).toBe("KNRI11 pagou 60,0% da renda dos últimos 12 meses");
  });

  it("um pagador só, ou nenhum", () => {
    expect(payersTitle([payer("KNRI11", 100)])).toBe("KNRI11 pagou toda a renda dos últimos 12 meses");
    expect(payersTitle([])).toBe("Quem pagou");
  });
});

// ------------------------------------------------------------ estimativa

describe("estimateTitle e estimateSubtitle", () => {
  it("o número é o título, com o til; o bruto vai no subtítulo quando difere", () => {
    expect(plain(estimateTitle(estimate(2052.4), money))).toBe("~R$ 2,1 mil por mês com a carteira de hoje");
    expect(plain(estimateSubtitle(estimate(410.5, { monthly_gross: 440 }), money))).toBe("Por mês, líquido do IR retido na fonte; bruto ~R$ 440,00");
    expect(estimateSubtitle(estimate(410.5), money)).toBe("Por mês, líquido do IR retido na fonte");
  });

  it("indisponível ou sem renda: o título diz o que o painel é", () => {
    const pending = estimate(0, { missing: ["KNRI11"] });
    expect(estimateUnavailable(pending)).toBe(true);
    expect(estimateTitle(pending, money)).toBe("Estimativa da carteira de hoje");
    expect(estimateTitle(estimate(0), money)).toBe("Nenhuma renda estimada com a carteira de hoje");
  });

  it("olho fechado", () => {
    expect(estimateTitle(estimate(2052.4), hidden)).toBe("~R$ •••• por mês com a carteira de hoje");
    expect(estimateSubtitle(estimate(410.5, { monthly_gross: 440 }), hidden)).toBe("Por mês, líquido do IR retido na fonte; bruto ~R$ ••••");
  });
});

// ------------------------------------------------------------ renda projetada

describe("lastPaymentWhen", () => {
  const last = { per_unit: 0.1, per_unit_gross: 0.1, record_date: "2026-10-31", ex_date: "2026-11-03", pay_date: "2026-11-14" };
  it("diz se o último pagamento já caiu ou ainda vai cair (no dia, já caiu)", () => {
    expect(lastPaymentWhen(last, "2026-11-25")).toBe("pago em 14/11");
    expect(lastPaymentWhen(last, "2026-11-14")).toBe("pago em 14/11");
    expect(lastPaymentWhen(last, "2026-11-13")).toBe("a pagar em 14/11");
  });
  it("sem data de pagamento, a data com; na fonte que só tem a data ex, ela", () => {
    expect(lastPaymentWhen({ ...last, pay_date: null }, "2026-11-25")).toBe("data com 31/10, pagamento a definir");
    expect(lastPaymentWhen({ ...last, pay_date: null, record_date: null }, "2026-11-25")).toBe("data ex 03/11");
  });
});

describe("projectionTitle e projectionSubtitle", () => {
  const months = [
    { month: "2026-12", base: 200, low: 196, high: 204 },
    { month: "2027-05", base: 500, low: 490, high: 510 },
    { month: "2027-11", base: 500, low: 490, high: 510 },
  ];
  const data = {
    totals: { low: 2936.81, base: 2971.42, high: 3005.83 },
    premises: { horizon_months: 12 } as IncomeProjection["premises"],
    assets: [{}] as IncomeProjection["assets"],
    months: months.map((m) => ({ ...m, by_group: {} })),
  };

  it("o título é o cenário base, com a palavra cenário; o subtítulo, o período e os outros dois cenários", () => {
    expect(plain(projectionTitle(data, money))).toBe("Cenário base: R$ 3 mil em 12 meses, R$ 247,62 por mês em média");
    expect(plain(projectionSubtitle(data, money))).toBe(
      "Proventos líquidos por mês, de dez/2026 a nov/2027. Pessimista: R$ 2.936,81; otimista: R$ 3.005,83.",
    );
  });

  it("sem ativo para projetar, só o nome e nenhum subtítulo", () => {
    const empty = { ...data, assets: [] };
    expect(projectionTitle(empty, money)).toBe("Renda projetada");
    expect(projectionSubtitle(empty, money)).toBeUndefined();
  });

  it("olho fechado", () => {
    expect(projectionTitle(data, hidden)).toBe("Cenário base: R$ •••• em 12 meses, R$ •••• por mês em média");
    expect(projectionSubtitle(data, hidden)).toBe("Proventos líquidos por mês, de dez/2026 a nov/2027. Pessimista: R$ ••••; otimista: R$ ••••.");
  });

  it("o mês mais alto do base: o primeiro, no empate; nenhum sem renda", () => {
    expect(peakMonth(months)).toBe(1);
    expect(peakMonth([{ base: 0 }, { base: 0 }])).toBeNull();
    expect(peakMonth([])).toBeNull();
  });
});

// ------------------------------------------------------------ histórico

/** Um intervalo do histórico, com as partes por grupo (o total soma as partes). */
function bucket(start: string, parts: Array<[string, number, number?]>): HistoryBucket {
  const groups = parts.map(([key, received, upcoming = 0]) => ({ key, received, upcoming }));
  return {
    start,
    received: groups.reduce((acc, g) => acc + g.received, 0),
    upcoming: groups.reduce((acc, g) => acc + g.upcoming, 0),
    groups,
  };
}

/** Meses seguidos a partir de `first`, com o mesmo valor em cada um (ou o que `value` disser). */
function monthsFrom(first: string, count: number, value: (month: string) => Array<[string, number, number?]>): HistoryBucket[] {
  return Array.from({ length: count }, (_, i) => {
    const month = shiftMonth(first, i);
    return bucket(month, value(month));
  });
}

const TOTAL: Series[] = [{ key: "total", label: "Proventos", color: "var(--series-context)", members: ["total"] }];
const HIST_TODAY = "2026-11-25";

describe("historyWindows", () => {
  it("por mês, os 12 meses até o de hoje contra os 12 de antes", () => {
    expect(historyWindows("month", HIST_TODAY)).toEqual({
      recent: { first: "2025-12", last: "2026-11" },
      previous: { first: "2024-12", last: "2025-11" },
    });
  });

  it("por trimestre, semestre e ano, os intervalos fechados do último ano", () => {
    expect(historyWindows("quarter", HIST_TODAY)).toEqual({ recent: { first: "2025-10", last: "2026-07" }, previous: { first: "2024-10", last: "2025-07" } });
    expect(historyWindows("half_year", HIST_TODAY)).toEqual({ recent: { first: "2025-07", last: "2026-01" }, previous: { first: "2024-07", last: "2025-01" } });
    expect(historyWindows("year", HIST_TODAY)).toEqual({ recent: { first: "2025-01", last: "2025-01" }, previous: { first: "2024-01", last: "2024-01" } });
    expect(inWindow("2026-03", { first: "2025-12", last: "2026-11" })).toBe(true);
    expect(inWindow("2025-11", { first: "2025-12", last: "2026-11" })).toBe(false);
  });
});

describe("historyStory", () => {
  const story = (all: HistoryBucket[], extra: Partial<Parameters<typeof historyStory>[0]> = {}, m = money) =>
    historyStory({ all, visible: all, series: TOTAL, interval: "month", grouping: "total", today: HIST_TODAY, ...extra }, m);

  it("com dois anos à vista, compara os últimos 12 meses com os 12 anteriores e marca os recentes", () => {
    const all = monthsFrom("2024-12", 24, (m) => [["total", m >= "2025-12" ? 120 : 100]]);
    const result = story(all);
    expect(plain(result.title)).toBe("Nos últimos 12 meses entraram R$ 1,4 mil, 20% acima dos 12 anteriores");
    expect(result.focus.size).toBe(12);
    expect(result.focus.has("2025-12")).toBe(true);
    expect(result.focus.has("2025-11")).toBe(false);
    expect(result.focusLabel).toBe("Últimos 12 meses");
    expect(result.brackets?.recent).toMatchObject({ first: "2025-12", last: "2026-11", total: 1440, label: "Últimos 12 meses" });
    expect(result.brackets?.previous).toMatchObject({ first: "2024-12", last: "2025-11", total: 1200, label: "12 anteriores" });
  });

  it("abaixo, no mesmo nível, e o a receber de fora da conta (a frase é do recebido)", () => {
    const down = monthsFrom("2024-12", 24, (m) => [["total", m >= "2025-12" ? 90 : 100, m === "2026-11" ? 500 : 0]]);
    expect(plain(story(down).title)).toBe("Nos últimos 12 meses entraram R$ 1,1 mil, 10% abaixo dos 12 anteriores");
    const flat = monthsFrom("2024-12", 24, () => [["total", 100]]);
    expect(plain(story(flat).title)).toBe("Nos últimos 12 meses entraram R$ 1,2 mil, no mesmo nível dos 12 anteriores");
  });

  it("sem os 12 meses anteriores no livro ou à vista, só o recebido, sem marca", () => {
    const short = monthsFrom("2025-06", 18, () => [["total", 100]]);
    const result = story(short);
    expect(plain(result.title)).toBe("Nos últimos 12 meses entraram R$ 1,2 mil");
    expect(result.focus.size).toBe(0);
    expect(result.brackets).toBeNull();
    // O livro chega lá, mas o período à vista (12 meses) não mostra os anteriores.
    const all = monthsFrom("2024-12", 24, () => [["total", 100]]);
    expect(story(all, { visible: all.slice(12) }).brackets).toBeNull();
    // Os anteriores vazios: nada com o que comparar.
    const empty = monthsFrom("2024-12", 24, (m) => [["total", m >= "2025-12" ? 100 : 0]]);
    expect(plain(story(empty).title)).toBe("Nos últimos 12 meses entraram R$ 1,2 mil");
  });

  it("nada recebido na janela recente; nenhum intervalo fechado ainda", () => {
    const old = monthsFrom("2023-01", 12, () => [["total", 100]]).concat(monthsFrom("2024-01", 35, () => []));
    expect(story(old).title).toBe("Nenhum provento nos últimos 12 meses");
    const thisYear = [bucket("2026-01", [["total", 300, 50]])];
    expect(plain(story(thisYear, { interval: "year" }).title)).toBe("R$ 350,00 em proventos no período");
  });

  it("por ano e por trimestre, os intervalos fechados", () => {
    const years = [bucket("2024-01", [["total", 1000]]), bucket("2025-01", [["total", 1250]]), bucket("2026-01", [["total", 900]])];
    expect(plain(story(years, { interval: "year" }).title)).toBe("Em 2025 entraram R$ 1,3 mil, 25% acima de 2024");
    expect(story(years, { interval: "year" }).brackets?.recent.label).toBe("2025");
    const quarters = ["2024-10", "2025-01", "2025-04", "2025-07", "2025-10", "2026-01", "2026-04", "2026-07", "2026-10"].map((s) => bucket(s, [["total", 300]]));
    expect(plain(story(quarters, { interval: "quarter" }).title)).toBe("Nos 4 últimos trimestres fechados entraram R$ 1,2 mil, no mesmo nível dos 4 anteriores");
    const halves = ["2024-07", "2025-01", "2025-07", "2026-01", "2026-07"].map((s) => bucket(s, [["total", 600]]));
    expect(plain(story(halves, { interval: "half_year" }).title)).toBe("Nos 2 últimos semestres fechados entraram R$ 1,2 mil, no mesmo nível dos 2 anteriores");
  });

  it("agrupado, a frase é a do maior grupo; Outros só quando não há outro", () => {
    const series: Series[] = [
      { key: "class:br_reits", label: "FIIs", color: "var(--c-br_reits)", members: ["class:br_reits"] },
      { key: "class:br_stocks", label: "Ações BR", color: "var(--c-br_stocks)", members: ["class:br_stocks"] },
      { key: "others", label: "Outros (3)", color: "var(--cat-other)", members: ["a", "b", "c"] },
    ];
    const all = monthsFrom("2024-12", 24, (m) => [
      ["class:br_reits", m >= "2025-12" ? 60 : 50],
      ["class:br_stocks", 20],
      ["a", 100],
    ]);
    const result = story(all, { series, grouping: "class" });
    expect(plain(result.title)).toBe("Maior classe nos últimos 12 meses: FIIs, com R$ 720,00, 20% acima dos 12 anteriores");
    expect(result.focus.size).toBe(0);
    expect(result.brackets).toBeNull();
    expect(plain(story(all, { series, grouping: "segment", visible: all.slice(12) }).title)).toBe("Maior segmento nos últimos 12 meses: FIIs, com R$ 720,00");
    const onlyOthers = monthsFrom("2025-12", 12, () => [["a", 10]]);
    expect(plain(story(onlyOthers, { series, grouping: "asset" }).title)).toBe("Maior pagador nos últimos 12 meses: Outros (3), com R$ 120,00");
    expect(story(monthsFrom("2025-12", 12, () => []), { series, grouping: "asset" }).title).toBe("Nenhum provento nos últimos 12 meses");
  });

  it("olho fechado: o valor sai com a máscara, o percentual fica", () => {
    const all = monthsFrom("2024-12", 24, (m) => [["total", m >= "2025-12" ? 120 : 100]]);
    expect(story(all, {}, hidden).title).toBe("Nos últimos 12 meses entraram R$ ••••, 20% acima dos 12 anteriores");
  });
});

/** Palavras de conselho: o Prumo informa, não recomenda (docs/design.md, "Como ler"). */
const ADVICE = /\b(compre|venda|vender|comprar|barat[oa]s?|car[oa]s?|oportunidade|recomend\w*|você deve|evite|reduza|aumente|diversifique|saudável|bom|ruim|melhor|pior)\b/i;

describe("historyAnswer (a resposta de Renda › Histórico)", () => {
  const year = (y: number, total: number) => ({ year: y, months: Array(12).fill(0), total });

  it("desde quando há provento, quanto entrou e o ano de mais renda", () => {
    expect(plain(historyAnswer({ today: TODAY, years: [year(2024, 3200), year(2025, 6100), year(2026, 5800)] }, money))).toBe(
      "Desde 2024 entraram R$ 15,1 mil; o ano de mais renda foi 2025, com R$ 6,1 mil.",
    );
  });

  it("o ano de hoje, se for o de mais renda, diz que ainda está pela metade", () => {
    expect(plain(historyAnswer({ today: TODAY, years: [year(2025, 1000), year(2026, 1400)] }, money))).toBe(
      "Desde 2025 entraram R$ 2,4 mil; o ano de mais renda foi 2026, até aqui, com R$ 1,4 mil.",
    );
  });

  it("um ano só, e o de hoje", () => {
    expect(plain(historyAnswer({ today: TODAY, years: [year(2026, 640)] }, money))).toBe(
      "Em 2026, até aqui, entraram R$ 640,00: é o único ano com provento no livro.",
    );
    expect(plain(historyAnswer({ today: TODAY, years: [year(2024, 640), year(2025, 0)] }, money))).toBe(
      "Em 2024 entraram R$ 640,00: é o único ano com provento no livro.",
    );
  });

  it("sem provento no livro, nenhuma frase; com o olho fechado, nenhum real", () => {
    expect(historyAnswer({ today: TODAY, years: [] }, money)).toBeUndefined();
    expect(historyAnswer({ today: TODAY, years: [year(2025, 0)] }, money)).toBeUndefined();
    expect(historyAnswer({ today: TODAY, years: [year(2025, 1000), year(2026, 1400)] }, hidden)).toBe(
      "Desde 2025 entraram R$ ••••; o ano de mais renda foi 2026, até aqui, com R$ ••••.",
    );
  });
});

describe("projectionReading (o seu número da projeção)", () => {
  const base = {
    totals: { low: 2880, base: 3000, high: 3120 },
    premises: { horizon_months: 12 } as IncomeProjection["premises"],
    assets: [{}] as IncomeProjection["assets"],
    estimate_monthly: 260,
  };

  it("com a estimativa de hoje como referência: abaixo, acima e no mesmo nível", () => {
    expect(plain(projectionReading(base, money))).toBe(
      "No cenário base, a renda média por mês fica 4% abaixo da estimativa de hoje (R$ 260,00 por mês); entre o pessimista e o otimista, de R$ 240,00 a R$ 260,00 por mês.",
    );
    expect(plain(projectionReading({ ...base, estimate_monthly: 200 }, money))).toMatch(/^No cenário base, a renda média por mês fica 25% acima da estimativa de hoje/);
    expect(plain(projectionReading({ ...base, estimate_monthly: 250.5 }, money))).toMatch(/^No cenário base, a renda média por mês fica no nível da estimativa de hoje/);
  });

  it("sem estimativa de hoje (sem referência), só o cenário e a faixa", () => {
    expect(plain(projectionReading({ ...base, estimate_monthly: 0 }, money))).toBe(
      "No cenário base, a carteira de hoje pagaria R$ 250,00 por mês em média; entre o pessimista e o otimista, de R$ 240,00 a R$ 260,00 por mês.",
    );
  });

  it("sem ativo para projetar, nenhuma frase; com o olho fechado, nenhum real e o percentual fica", () => {
    expect(projectionReading({ ...base, assets: [] }, money)).toBeUndefined();
    const masked = projectionReading(base, hidden) ?? "";
    expect(masked).not.toMatch(/R\$\s*\d/);
    expect(masked).toContain("4% abaixo");
  });

  it("nunca dá conselho", () => {
    for (const estimate of [0, 200, 250, 260]) {
      expect(projectionReading({ ...base, estimate_monthly: estimate }, money)).not.toMatch(ADVICE);
    }
    expect(historyAnswer({ today: TODAY, years: [{ year: 2025, months: [], total: 10 }] }, money)).not.toMatch(ADVICE);
  });
});
